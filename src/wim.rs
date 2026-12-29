//! Calls to wimlib-imagex.exe, which is expected in a `wimlib` folder next to this program.

use anyhow::{Context, Error, Result, bail};
use std::ffi::OsStr;
use std::io::{BufRead, BufReader, Write};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;

pub struct Image {
    pub index: u32,
    pub name: String,
    pub description: String,
    /// Uncompressed size, with hard links counted once.
    pub bytes: u64,
}

pub fn dir() -> Result<PathBuf> {
    let dir = std::env::current_exe()?.with_file_name("wimlib");
    if !dir.join("wimlib-imagex.exe").exists() {
        bail!("wimlib-imagex.exe was not found in {}", dir.display());
    }
    Ok(dir)
}

pub fn command<S: AsRef<OsStr>>(args: &[S]) -> Result<Command> {
    let mut cmd = Command::new(dir()?.join("wimlib-imagex.exe"));
    cmd.args(args);
    Ok(cmd)
}

/// Runs wimlib with its progress shown to the user. Its last messages go into the error, which is what the log gets.
pub fn run<S: AsRef<OsStr>>(args: &[S]) -> Result<()> {
    let mut child = command(args)?.stderr(Stdio::piped()).spawn()?;
    let mut errors = BufReader::new(child.stderr.take().context("no messages of wimlib")?);
    let (mut line, mut messages) = (vec![], vec![]);
    while errors.read_until(b'\n', &mut line)? > 0 {
        let _ = std::io::stderr().write_all(&line);
        messages.push(String::from_utf8_lossy(&line).trim().to_string());
        line.clear();
    }
    let status = child.wait()?;
    if !status.success() {
        let last = messages[messages.len().saturating_sub(5)..].join(" ");
        bail!("wimlib {} failed ({status}): {last}", args[0].as_ref().display());
    }
    Ok(())
}

/// Whether wimlib ended because it could not open (47) or read (50) a file.
pub fn could_not_read(error: &Error) -> bool {
    let text = error.to_string();
    ["(exit code: 47)", "(exit code: 50)"].iter().any(|code| text.contains(code))
}

pub fn images(wim: &Path) -> Result<Vec<Image>> {
    let out = command(&[OsStr::new("info"), wim.as_os_str()])?.creation_flags(CREATE_NO_WINDOW).output()?;
    if !out.status.success() {
        bail!("cannot read {}:\n{}", wim.display(), String::from_utf8_lossy(&out.stderr));
    }
    parse_info(&String::from_utf8_lossy(&out.stdout))
}

fn parse_info(text: &str) -> Result<Vec<Image>> {
    let mut images: Vec<Image> = vec![];
    for line in text.lines() {
        let Some((key, value)) = line.split_once(':') else { continue };
        let value = value.trim();
        if key == "Index" {
            images.push(Image {
                index: value.parse().context("unexpected wimlib output")?,
                name: String::new(),
                description: String::new(),
                bytes: 0,
            });
        }
        let Some(image) = images.last_mut() else { continue };
        match key {
            "Name" => image.name = value.into(),
            "Description" => image.description = value.into(),
            "Total Bytes" => image.bytes = value.parse()?,
            "Hard Link Bytes" => image.bytes = image.bytes.saturating_sub(value.parse()?),
            _ => {}
        }
    }
    Ok(images)
}

/// Removes a backup without rewriting the file, which would need as much free space again.
pub fn delete(wim: &Path, index: u32) -> Result<()> {
    run(&[OsStr::new("delete"), wim.as_os_str(), index.to_string().as_ref(), "--soft".as_ref()])
}

pub fn verify(wim: &Path) -> Result<()> {
    run(&[OsStr::new("verify"), wim.as_os_str()])
}

/// Rewrites the file without the data of removed backups. The old file stays until the new one is complete.
pub fn compact(wim: &Path) -> Result<()> {
    run(&[OsStr::new("optimize"), wim.as_os_str()])
}

pub fn extract(wim: &Path, index: u32, to: &Path, paths: &[String]) -> Result<()> {
    let mut names = std::collections::HashSet::new();
    for path in paths {
        let name = path.trim_end_matches(['\\', '/']).rsplit(['\\', '/']).next().unwrap_or_default();
        if name.is_empty() {
            bail!("choose files or folders, not the whole backup; `restore` does that");
        }
        if to.join(name).exists() {
            bail!("{} already exists; choose another folder", to.join(name).display());
        }
        if !names.insert(name.to_lowercase()) {
            bail!("{name} was chosen from two folders; copy them one after the other to different folders");
        }
    }
    std::fs::create_dir_all(to)?;
    let index = index.to_string();
    let mut args = vec![OsStr::new("extract"), wim.as_os_str(), index.as_ref()];
    args.extend(paths.iter().map(OsStr::new));
    // Without the old permissions, or files of another user or computer could not be opened.
    args.extend(["--no-globs", "--no-acls", "--dest-dir"].map(OsStr::new));
    args.push(to.as_os_str());
    run(&args)
}

pub fn contains(wim: &Path, index: u32, path: &str) -> Result<bool> {
    let index = index.to_string();
    let path = format!("--path={path}");
    let out = command(&[OsStr::new("dir"), wim.as_os_str(), index.as_ref(), path.as_ref()])?.output()?;
    match out.status.code() {
        Some(0) => Ok(true),
        Some(49) => Ok(false), // WIMLIB_ERR_PATH_DOES_NOT_EXIST
        _ => bail!("cannot read {}:\n{}", wim.display(), String::from_utf8_lossy(&out.stderr)),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn info_output_is_parsed_per_image() {
        let text = "WIM Information:\nImage Count:    2\n\nIndex:                  1\nName:                   2026-12-27 20:00:01\n\
                    Description:            C: of PC\nTotal Bytes:            1000\nHard Link Bytes:        400\n\n\
                    Index:                  2\nName:                   second\nTotal Bytes:            7\n";
        let images = super::parse_info(text).unwrap();
        assert_eq!(images.len(), 2);
        assert_eq!((images[0].index, images[0].bytes), (1, 600));
        assert_eq!(images[0].name, "2026-12-27 20:00:01");
        assert_eq!(images[0].description, "C: of PC");
        assert_eq!((images[1].index, images[1].bytes), (2, 7));
    }
}
