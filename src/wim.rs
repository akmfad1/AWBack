//! Calls to wimlib-imagex.exe, which is expected in a `wimlib` folder next to this program.

use anyhow::{Context, Result, bail};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::Command;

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

fn command<S: AsRef<OsStr>>(args: &[S]) -> Result<Command> {
    let mut cmd = Command::new(dir()?.join("wimlib-imagex.exe"));
    cmd.args(args);
    Ok(cmd)
}

/// Runs wimlib with its progress shown to the user.
pub fn run<S: AsRef<OsStr>>(args: &[S]) -> Result<()> {
    let status = command(args)?.status()?;
    if !status.success() {
        bail!("wimlib {} failed ({status})", args[0].as_ref().display());
    }
    Ok(())
}

pub fn images(wim: &Path) -> Result<Vec<Image>> {
    let out = command(&[OsStr::new("info"), wim.as_os_str()])?.output()?;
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
