//! A second copy of image files in a cloud: S3 storage, a server over SFTP, Google Drive, or several of them. The work is done by
//! restic.exe, which sends only new parts of a file and encrypts them, and rclone.exe, which restic needs for
//! Google Drive. Both are expected in a `cloud` folder next to this program; `cloud tools` downloads them.

use crate::{ask, backup, disk, quietly};
use anyhow::{Context, Error, Result, bail};
use serde_json::Value;
use std::io::{BufRead, BufReader};
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::ptr::{null, null_mut};
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::LocalFree;
use windows_sys::Win32::Security::Cryptography::{
    BCRYPT_SHA256_ALG_HANDLE, BCryptHash, CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
};
use windows_sys::Win32::Storage::FileSystem::FILE_SHARE_READ;
use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;

/// Copies of one image file that stay. The file itself holds many backups; the copy before the last one is
/// for the day the last one turns out to be damaged.
const KEEP: usize = 2;

/// Name of the Google Drive in the settings for rclone.
const DRIVE: &str = "awback";

/// Name, download, its SHA-256 as published by the makers, and the place of the program in it.
const TOOLS: [(&str, &str, &str, &str); 2] = [
    (
        "restic.exe",
        "https://github.com/restic/restic/releases/download/v0.20.0/restic_0.20.0_windows_amd64.zip",
        "bba9061c3dce081701ab353ec8cb73a78be73b71a538aad560f2d1067602b7fe",
        "restic_0.20.0_windows_amd64.exe",
    ),
    (
        "rclone.exe",
        "https://github.com/rclone/rclone/releases/download/v1.76.1/rclone-v1.76.1-windows-amd64.zip",
        "dd427474e0cdb8bf1461c742340c893f153ec7bede92e5c1c80659248ec1dfa8",
        "rclone-v1.76.1-windows-amd64/rclone.exe",
    ),
];

#[derive(clap::Subcommand)]
pub enum CloudCmd {
    /// Download the programs that the other commands need, if they are missing
    Tools {
        /// Also the one for Google Drive
        #[arg(long)]
        google: bool,
    },
    /// Connect a storage, one of each kind, or change its settings; asks for its secret key and for the password
    /// that encrypts the copies. An empty answer keeps the one of before
    Connect {
        #[command(subcommand)]
        storage: Storage,
    },
    /// Forget the storage and its passwords on this computer; the copies in it stay
    Disconnect {
        #[arg(value_parser = KINDS)]
        kind: String,
    },
    /// Send an image file now
    Send {
        image: PathBuf,
        #[command(flatten)]
        only: Only,
    },
    /// List the copies in the cloud
    List {
        #[command(flatten)]
        only: Only,
    },
    /// Download a copy; run it again to continue after an interruption
    Get {
        /// Id from `cloud list`
        id: String,
        /// Folder to download to
        #[arg(long)]
        to: PathBuf,
        #[command(flatten)]
        only: Only,
    },
    /// Remove one copy from the cloud; the image file on this computer stays
    Delete {
        /// Id from `cloud list`
        id: String,
        #[command(flatten)]
        only: Only,
    },
}

/// Kinds of storage. One of each can be connected.
pub const KINDS: [&str; 3] = ["s3", "sftp", "google"];

#[derive(clap::Args)]
pub struct Only {
    /// Only this storage, not all that are connected; can be repeated
    #[arg(long, value_name = "KIND", value_parser = KINDS)]
    cloud: Vec<String>,
}

#[derive(clap::Subcommand)]
pub enum Storage {
    /// Any storage that works like Amazon S3
    S3 {
        /// Address, such as https://s3.example.com
        #[arg(long)]
        endpoint: String,
        #[arg(long)]
        bucket: String,
        /// The access key; the secret key is asked for
        #[arg(long)]
        key_id: String,
    },
    /// A server with SSH, which must accept a key without a password
    Sftp {
        #[arg(long)]
        host: String,
        #[arg(long)]
        user: String,
        #[arg(long, default_value_t = 22)]
        port: u16,
        /// Folder on the server; in the home folder of the user if it does not start with /
        #[arg(long, default_value = "AWBack")]
        folder: String,
        /// File of the private key, if it is not one that ssh finds by itself
        #[arg(long)]
        key: Option<PathBuf>,
    },
    /// Google Drive; opens the browser to sign in
    Google {
        /// Of your own "Desktop app" in the Google Cloud console; the client secret is asked for
        #[arg(long)]
        client_id: String,
    },
}

/// Environment of restic and rclone: where the copies are and all secrets.
type Settings = Vec<(String, String)>;

pub fn run(command: &CloudCmd) -> Result<()> {
    match command {
        CloudCmd::Tools { google } => TOOLS[..if *google { 2 } else { 1 }].iter().try_for_each(download),
        CloudCmd::Connect { storage } => connect(storage),
        CloudCmd::Disconnect { kind } => Ok(std::fs::remove_file(file(kind))?),
        CloudCmd::Send { image, only } => send(image, &only.cloud).map(drop),
        CloudCmd::List { only } => {
            for kind in chosen(&only.cloud)? {
                for c in copies(&kind)? {
                    println!("{}  {}  {}  {kind}  {}", c.id, c.time, disk::gb(c.bytes), c.name);
                }
            }
            Ok(())
        }
        CloudCmd::Get { id, to, only } => get(id, to, &only.cloud),
        CloudCmd::Delete { id, only } => delete(id, &only.cloud),
    }
}

fn file(kind: &str) -> PathBuf {
    let of = |kind: &str| backup::log_folder().join(format!("cloud-{kind}.dat"));
    // Version 0.1.0 had one storage.
    let old = backup::log_folder().join("cloud.dat");
    if let Ok(settings) = read(&old) {
        let place = value(&settings, REPOSITORY);
        let _ = std::fs::rename(old, of(if place.starts_with("rclone:") { "google" } else { place.split(':').next().unwrap_or_default() }));
    }
    of(kind)
}

const REPOSITORY: &str = "RESTIC_REPOSITORY";

fn value<'a>(settings: &'a Settings, name: &str) -> &'a str {
    settings.iter().find(|(n, _)| n == name).map_or("", |(_, value)| value)
}

/// Encrypts for this Windows user, or decrypts.
fn protect(data: &[u8], encrypt: bool) -> Result<Vec<u8>> {
    let input = CRYPT_INTEGER_BLOB { cbData: data.len() as u32, pbData: data.as_ptr().cast_mut() };
    let mut output = CRYPT_INTEGER_BLOB { cbData: 0, pbData: null_mut() };
    let ok = unsafe {
        if encrypt {
            CryptProtectData(&input, null(), null(), null(), null(), CRYPTPROTECT_UI_FORBIDDEN, &mut output)
        } else {
            CryptUnprotectData(&input, null_mut(), null(), null(), null(), CRYPTPROTECT_UI_FORBIDDEN, &mut output)
        }
    };
    if ok == 0 {
        return Err(std::io::Error::last_os_error().into());
    }
    unsafe {
        let result = std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec();
        LocalFree(output.pbData.cast());
        Ok(result)
    }
}

fn save(kind: &str, settings: &Settings) -> Result<()> {
    let text: String = settings.iter().map(|(name, value)| format!("{name}={value}\n")).collect();
    std::fs::create_dir_all(backup::log_folder())?;
    Ok(std::fs::write(file(kind), protect(text.as_bytes(), true)?)?)
}

fn load(kind: &str) -> Result<Settings> {
    read(&file(kind))
}

fn read(file: &Path) -> Result<Settings> {
    let data = std::fs::read(file).context("no cloud storage is connected")?;
    let text = protect(&data, false).context("the cloud storage was connected by another Windows user; connect it again")?;
    let text = String::from_utf8(text)?;
    Ok(text.lines().filter_map(|line| line.split_once('=')).map(|(name, value)| (name.into(), value.into())).collect())
}

/// A storage, without its secrets.
pub struct Connected {
    pub kind: &'static str,
    pub place: String,
    /// Options of `cloud connect`.
    pub options: Vec<(&'static str, String)>,
}

pub fn connected() -> Vec<Connected> {
    let one = |kind| {
        let settings = load(kind).ok()?;
        Some(Connected { kind, place: value(&settings, REPOSITORY).into(), options: options(&settings) })
    };
    KINDS.into_iter().filter_map(one).collect()
}

/// The answers of `connect` again, for changing them.
fn options(settings: &Settings) -> Vec<(&'static str, String)> {
    let place = value(settings, REPOSITORY);
    let list = if let Some((endpoint, bucket)) = place.strip_prefix("s3:").and_then(|p| p.strip_suffix("/AWBack")?.rsplit_once('/')) {
        vec![("endpoint", endpoint), ("bucket", bucket), ("key-id", value(settings, "AWS_ACCESS_KEY_ID"))]
    } else if let Some((server, folder)) = place.strip_prefix("sftp://").and_then(|p| p.split_once('/')) {
        let (user, host) = server.rsplit_once('@').unwrap_or_default();
        let (host, port) = host.rsplit_once(':').unwrap_or_default();
        vec![("host", host), ("user", user), ("port", port), ("folder", folder), ("key", value(settings, SSH_KEY))]
    } else {
        vec![("client-id", value(settings, "RCLONE_DRIVE_CLIENT_ID"))]
    };
    list.into_iter().map(|(name, value)| (name, value.into())).collect()
}

/// These kinds, or all that are connected.
fn chosen(clouds: &[String]) -> Result<Vec<String>> {
    let kinds = if clouds.is_empty() { connected().iter().map(|c| c.kind.into()).collect() } else { clouds.to_vec() };
    if kinds.is_empty() {
        bail!("no cloud storage is connected");
    }
    Ok(kinds)
}

fn path_of(tool: &str) -> Result<PathBuf> {
    Ok(std::env::current_exe()?.with_file_name("cloud").join(tool))
}

/// False if the programs for this kind of storage have to be downloaded first.
pub fn has_tools(google: bool) -> bool {
    let there = |tool: &str| path_of(tool).is_ok_and(|path| path.exists());
    there("restic.exe") && (!google || there("rclone.exe"))
}

fn program(name: &str) -> Result<PathBuf> {
    let path = path_of(name)?;
    if !path.exists() {
        bail!("{} was not found; download it with `AWBack cloud tools`", path.display());
    }
    Ok(path)
}

/// Downloads a tool with the programs that Windows has for it, and refuses a file that is not the published one.
fn download((name, address, hash, inside): &(&str, &str, &str, &str)) -> Result<()> {
    let path = path_of(name)?;
    if path.exists() {
        return Ok(());
    }
    println!("Downloading {name}...");
    std::fs::create_dir_all(path.parent().unwrap())?;
    let (archive, partial) = (path.with_extension("zip"), path.with_extension("partial"));
    let result = (|| {
        fetch(address, &archive)?;
        if sha256(&std::fs::read(&archive)?) != *hash {
            bail!("the downloaded {name} is not the published file");
        }
        let mut tar = Command::new(system().join("tar.exe"));
        let status = tar.arg("-xOf").arg(&archive).arg(inside).creation_flags(CREATE_NO_WINDOW).stdout(std::fs::File::create(&partial)?).status()?;
        if !status.success() {
            bail!("could not unpack {name} ({status})");
        }
        Ok(std::fs::rename(&partial, &path)?)
    })();
    for file in [archive, partial] {
        let _ = std::fs::remove_file(file);
    }
    result
}

pub fn fetch(address: &str, to: &Path) -> Result<()> {
    let mut curl = Command::new(system().join("curl.exe"));
    curl.args(["--fail", "--location", "--silent", "--show-error", "--retry", "3", "--connect-timeout", "30", "--output"]);
    quietly(curl.arg(to).arg(address).creation_flags(CREATE_NO_WINDOW))
}

fn system() -> PathBuf {
    PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_default()).join("System32")
}

fn sha256(data: &[u8]) -> String {
    let mut hash = [0; 32];
    unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, null(), 0, data.as_ptr(), data.len() as u32, hash.as_mut_ptr(), 32) };
    hash.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn restic(settings: &Settings, args: &[&str]) -> Result<Command> {
    let mut command = Command::new(program("restic.exe")?);
    command.args(args).envs(settings.iter().map(|(name, value)| (name, value)));
    // For progress lines without a console.
    command.env("RESTIC_PROGRESS_FPS", "2");
    let place = value(settings, REPOSITORY);
    if place.starts_with("rclone:") {
        // Nothing of the settings goes into a file.
        command.env("RCLONE_CONFIG", "NUL");
        command.arg("-o").arg(option("rclone.program", &format!("\"{}\"", program("rclone.exe")?.display()).replace('\\', "/")));
    } else if place.starts_with("sftp:") {
        let mut ssh = "-o BatchMode=yes -o StrictHostKeyChecking=accept-new -o ConnectTimeout=30 -o ServerAliveInterval=60".to_string();
        if let Some((_, key)) = settings.iter().find(|(name, _)| name == SSH_KEY) {
            ssh += &format!(" -i \"{key}\"");
        }
        command.arg("-o").arg(option("sftp.args", &ssh));
    }
    command.stdin(Stdio::null()).creation_flags(CREATE_NO_WINDOW);
    Ok(command)
}

/// restic reads the value of `-o` as a line of a CSV file.
fn option(name: &str, value: &str) -> String {
    format!("\"{name}={}\"", value.replace('"', "\"\""))
}

/// Kept with the settings for restic, which does not know it.
const SSH_KEY: &str = "AWBACK_SSH_KEY";

/// Runs restic to its end and returns its summary. `progress` gets the other JSON lines.
fn follow(command: &mut Command, progress: impl Fn(&Value)) -> Result<Value> {
    let (output, writer) = std::io::pipe()?;
    let mut child = command.stdout(writer.try_clone()?).stderr(writer).spawn().context("could not start restic")?;
    // The command holds the writing ends of the pipe, and reading ends only when they are closed.
    command.stdout(Stdio::null()).stderr(Stdio::null());
    let (mut summary, mut errors) = (Value::Null, Vec::<String>::new());
    for line in BufReader::new(output).split(b'\n') {
        let line = line?;
        let line = String::from_utf8_lossy(&line);
        match serde_json::from_str::<Value>(&line) {
            Ok(value) if value["message_type"] == "status" => progress(&value),
            Ok(value) if value["message_type"] == "summary" => summary = value,
            Ok(value) => errors.extend(value["error"]["message"].as_str().or(value["message"].as_str()).map(String::from)),
            Err(_) if line.trim().is_empty() => {}
            Err(_) => errors.push(line.trim().into()),
        }
    }
    if !child.wait()?.success() {
        bail!("{}", errors[errors.len().saturating_sub(5)..].join("\n"));
    }
    Ok(summary)
}

/// Exit code of restic when there is no repository at the address.
const GONE: i32 = 10;

/// The answer of a short restic command.
fn answer(command: &mut Command) -> Result<Vec<u8>> {
    succeeded(command.output().context("could not start restic")?)
}

fn succeeded(out: Output) -> Result<Vec<u8>> {
    match out.status.code() {
        Some(0) => Ok(out.stdout),
        Some(12) => bail!("wrong password for the copies in this storage"),
        _ => bail!("{}", String::from_utf8_lossy(&out.stderr).trim()),
    }
}

fn connect(storage: &Storage) -> Result<()> {
    let kind = match storage {
        Storage::S3 { .. } => "s3",
        Storage::Sftp { .. } => "sftp",
        Storage::Google { .. } => "google",
    };
    let old = load(kind).unwrap_or_default();
    let secret = |name: &str, question: &str| ask(question).map(|new| if new.is_empty() { value(&old, name).into() } else { new });
    let mut settings = Settings::new();
    let mut set = |name: &str, value: &str| settings.push((name.into(), value.trim().into()));
    match storage {
        Storage::S3 { endpoint, bucket, key_id } => {
            set("RESTIC_REPOSITORY", &format!("s3:{}/{bucket}/AWBack", endpoint.trim_end_matches('/')));
            set("AWS_ACCESS_KEY_ID", key_id);
            set("AWS_SECRET_ACCESS_KEY", &secret("AWS_SECRET_ACCESS_KEY", "Secret key:")?);
        }
        Storage::Sftp { host, user, port, folder, key } => {
            set("RESTIC_REPOSITORY", &format!("sftp://{user}@{host}:{port}/{folder}"));
            if let Some(key) = key {
                set(SSH_KEY, &std::path::absolute(key)?.display().to_string().replace('\\', "/"));
            }
        }
        Storage::Google { client_id } => {
            set("RESTIC_REPOSITORY", &format!("rclone:{DRIVE}:AWBack"));
            set("RCLONE_DRIVE_CLIENT_ID", client_id);
            set("RCLONE_DRIVE_CLIENT_SECRET", &secret("RCLONE_DRIVE_CLIENT_SECRET", "Client secret:")?);
            // Only files made by AWBack, not the rest of the drive.
            set("RCLONE_DRIVE_SCOPE", "drive.file");
        }
    }
    let password = secret("RESTIC_PASSWORD", "Password that encrypts the copies; without it they are lost:")?;
    if password.chars().count() < 8 {
        bail!("the password must have at least 8 characters");
    }
    settings.push(("RESTIC_PASSWORD".into(), password));
    if let Storage::Google { .. } = storage {
        settings.extend(google_token(&settings)?);
    }
    println!("Opening the storage...");
    let mut open = restic(&settings, &["cat", "config"])?;
    let mut open = open.stdout(Stdio::null()).stderr(Stdio::piped()).spawn().context("could not start restic")?;
    // restic itself tries for a quarter of an hour, also with a wrong key.
    let started = Instant::now();
    while open.try_wait()?.is_none() {
        if started.elapsed() > Duration::from_secs(45) {
            open.kill()?;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let found = open.wait_with_output()?;
    match found.status.code() {
        Some(0) => println!("The storage already holds copies made with this password."),
        Some(GONE) => drop(answer(&mut restic(&settings, &["init"])?)?),
        Some(12) => bail!("the storage already holds copies made with another password"),
        _ => bail!("{}", String::from_utf8_lossy(&found.stderr).trim()),
    }
    save(kind, &settings)?;
    println!("The storage is connected.");
    Ok(())
}

/// Lets the user sign in to Google in the browser.
fn google_token(settings: &Settings) -> Result<Settings> {
    println!("Sign in to Google in the browser window that opens...");
    let config = std::env::temp_dir().join(format!("AWBack-{}-google.conf", std::process::id()));
    let mut rclone = Command::new(program("rclone.exe")?);
    rclone.args(["config", "create", DRIVE, "drive", "--config"]).arg(&config);
    rclone.envs(settings.iter().filter(|(name, _)| name.starts_with("RCLONE_")).map(|(name, value)| (name, value)));
    let out = rclone.stdin(Stdio::null()).creation_flags(CREATE_NO_WINDOW).output();
    let text = std::fs::read_to_string(&config).unwrap_or_default();
    let _ = std::fs::remove_file(&config);
    let out = out.context("could not start rclone")?;
    let token = text.lines().find_map(|line| line.strip_prefix("token = "));
    let Some(token) = token.filter(|_| out.status.success()) else {
        bail!("signing in to Google failed: {}", String::from_utf8_lossy(&out.stderr).trim());
    };
    Ok(vec![
        (format!("RCLONE_CONFIG_{}_TYPE", DRIVE.to_uppercase()), "drive".into()),
        (format!("RCLONE_CONFIG_{}_TOKEN", DRIVE.to_uppercase()), token.into()),
    ])
}

/// One copy of an image file in the cloud.
pub struct Copy {
    pub id: String,
    /// Name of the image file.
    pub name: String,
    pub time: String,
    pub bytes: u64,
}

/// Copies in this storage, oldest first.
pub fn copies(kind: &str) -> Result<Vec<Copy>> {
    copies_in(&load(kind)?)
}

fn copies_in(settings: &Settings) -> Result<Vec<Copy>> {
    let out = restic(settings, &["snapshots", "--json", "--no-lock"])?.output().context("could not start restic")?;
    // Removed by hand in the storage: there is nothing in it.
    if out.status.code() == Some(GONE) {
        return Ok(Vec::new());
    }
    parse_copies(&serde_json::from_slice(&succeeded(out)?)?)
}

/// Makes the place of the copies again when it was removed by hand in the storage.
fn create_if_gone(settings: &Settings) -> Result<()> {
    let out = restic(settings, &["cat", "config"])?.output().context("could not start restic")?;
    if out.status.code() == Some(GONE) {
        println!("The storage holds no copies any more; it is started again.");
        answer(&mut restic(settings, &["init"])?)?;
    }
    Ok(())
}

fn parse_copies(list: &Value) -> Result<Vec<Copy>> {
    let copy = |s: &Value| {
        Some(Copy {
            id: s["short_id"].as_str()?.into(),
            name: Path::new(s["paths"][0].as_str()?).file_name()?.to_str()?.into(),
            time: s["time"].as_str()?.get(..19)?.replace('T', " "),
            bytes: s["summary"]["total_bytes_processed"].as_u64()?,
        })
    };
    let mut copies: Vec<Copy> = list.as_array().context("unexpected restic output")?.iter().filter_map(copy).collect();
    copies.sort_by(|a, b| a.time.cmp(&b.time));
    Ok(copies)
}

/// Copies of one image file that are not needed any more. One without data is left by a read error.
fn superseded<'a>(copies: &'a [Copy], name: &str) -> Vec<&'a str> {
    let (good, empty): (Vec<&Copy>, Vec<&Copy>) = copies.iter().filter(|c| c.name == name).partition(|c| c.bytes > 0);
    let old = good.len().saturating_sub(KEEP);
    good[..old].iter().chain(&empty).map(|c| c.id.as_str()).collect()
}

/// Sends the parts of an image file that are not there yet to these storages, or to all. Returns their size.
/// One that fails does not keep the others from getting theirs.
pub fn send(image: &Path, clouds: &[String]) -> Result<u64> {
    let (mut sent, mut failures) = (0, Vec::new());
    for kind in chosen(clouds)? {
        match send_to(&kind, image) {
            Ok(bytes) => sent += bytes,
            Err(e) => failures.push(format!("{kind}: {e:#}")),
        }
    }
    if !failures.is_empty() {
        bail!("{}", failures.join("; "));
    }
    Ok(sent)
}

fn send_to(kind: &str, image: &Path) -> Result<u64> {
    let settings = load(kind)?;
    let title = format!("Sending to {kind}");
    let name = image.file_name().unwrap_or_default().to_string_lossy();
    // Nothing may write to the file meanwhile, or the copy would be useless.
    let source = std::fs::File::options().read(true).share_mode(FILE_SHARE_READ).open(image);
    let source = source.with_context(|| format!("cannot read {}", image.display()))?;
    let total = source.metadata()?.len();
    backup::show_progress(&title, 0, total);
    create_if_gone(&settings)?;
    // Given a path, restic would keep it with the copy and build all its folders again on the way back.
    let mut command = restic(&settings, &["backup", "--json", "--stdin", "--stdin-filename", &name])?;
    let summary = follow(command.stdin(source), |status| {
        backup::show_progress(&title, status["bytes_done"].as_u64().unwrap_or(0).min(total), total);
    })?;
    let sent = summary["data_added_packed"].as_u64().unwrap_or(0);
    println!("\nThe copy in {kind} is complete; {} were new", disk::gb(sent));
    if let Err(e) = tidy(&settings, &name) {
        println!("WARNING: the copy is good, but the space of old copies in the cloud was not freed: {e:#}");
    }
    Ok(sent)
}

fn tidy(settings: &Settings, name: &str) -> Result<()> {
    let copies = copies_in(settings)?;
    let old = superseded(&copies, name);
    if old.is_empty() {
        return Ok(());
    }
    println!("Removing old copies from the cloud...");
    remove(settings, &old)
}

/// The storage that holds this copy, and the copy.
fn find(id: &str, clouds: &[String]) -> Result<(Settings, Copy)> {
    let mut found = None;
    for kind in chosen(clouds)? {
        let settings = load(&kind)?;
        if let Some(copy) = copies_in(&settings)?.into_iter().find(|c| c.id == id) {
            found = Some((settings, copy));
            break;
        }
    }
    found.with_context(|| format!("there is no copy {id} in the cloud"))
}

/// Frees the space of one copy too; what other copies share with it stays.
fn remove(settings: &Settings, ids: &[&str]) -> Result<()> {
    // Only locks of runs that were killed go.
    answer(&mut restic(settings, &["unlock"])?)?;
    answer(restic(settings, &["forget", "--prune"])?.args(ids)).map(drop)
}

fn delete(id: &str, clouds: &[String]) -> Result<()> {
    let (settings, copy) = find(id, clouds)?;
    remove(&settings, &[&copy.id])?;
    println!("The copy of {} from {} is removed", copy.name, copy.time);
    Ok(())
}

fn get(id: &str, to: &Path, clouds: &[String]) -> Result<()> {
    let (settings, copy) = find(id, clouds)?;
    let target = to.join(&copy.name);
    if target.exists() {
        bail!("{} already exists; choose another folder", target.display());
    }
    // It stays after a failure: what is already there is not downloaded again.
    let partial = to.join(format!("{}.download", copy.name));
    std::fs::create_dir_all(&partial)?;
    let mut command = restic(&settings, &["restore", id, "--json"])?;
    follow(command.arg("--target").arg(&partial), |status| {
        let bytes = |name: &str| status[name].as_u64().unwrap_or(0);
        backup::show_progress("Downloading from the cloud", bytes("bytes_restored"), bytes("total_bytes"));
    })?;
    std::fs::rename(partial.join(&copy.name), &target)?;
    println!("\n{} is complete", target.display());
    std::fs::remove_dir(&partial).map_err(Error::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secrets_can_be_read_back_only_after_decrypting() {
        let sealed = protect("RESTIC_PASSWORD=رمز=1".as_bytes(), true).unwrap();
        assert!(!sealed.windows(6).any(|w| w == b"RESTIC"));
        assert_eq!(protect(&sealed, false).unwrap(), "RESTIC_PASSWORD=رمز=1".as_bytes());
    }

    #[test]
    fn options_of_a_storage_can_be_shown_again() {
        let of = |place: &str| options(&vec![(REPOSITORY.into(), place.into())]).into_iter().map(|(_, value)| value).collect::<Vec<_>>();
        assert_eq!(of("s3:https://s3.example.com:9000/b/AWBack")[..2], ["https://s3.example.com:9000", "b"]);
        assert_eq!(of("sftp://me@work@example.com:22//srv/x")[..4], ["example.com", "me@work", "22", "/srv/x"]);
    }

    #[test]
    fn hashes_are_like_published_ones() {
        assert_eq!(sha256(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }

    #[test]
    fn the_last_two_good_copies_of_a_file_stay() {
        let snapshot = |id: &str, day: u32, name: &str, bytes: u64| {
            serde_json::json!({"short_id": id, "time": format!("2026-12-{day:02}T10:00:00.5+03:30"),
                "paths": [format!("D:\\{name}")], "summary": {"total_bytes_processed": bytes}})
        };
        let list = serde_json::json!([
            snapshot("c", 3, "PC-C.wim", 5), snapshot("a", 1, "PC-C.wim", 5), snapshot("b", 2, "PC-C.wim", 5),
            snapshot("d", 4, "PC-C.wim", 0), snapshot("e", 1, "PC-کار.wim", 5),
        ]);
        let copies = parse_copies(&list).unwrap();
        assert_eq!(copies[0].time, "2026-12-01 10:00:00");
        assert_eq!(superseded(&copies, "PC-C.wim"), ["a", "d"]);
        assert!(superseded(&copies, "PC-کار.wim").is_empty());
    }
}
