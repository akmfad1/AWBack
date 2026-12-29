//! Reads the registry file of a Windows that is not running, without `reg load`, which writes to the file.

use anyhow::{Result, bail};
use std::path::Path;

pub struct Hive(Vec<u8>);

impl Hive {
    pub fn open(file: &Path) -> Result<Hive> {
        let data = std::fs::read(file)?;
        if !data.starts_with(b"regf") {
            bail!("{} is not a registry file", file.display());
        }
        Ok(Hive(data))
    }

    /// The data of a value; None if there is no such value or the file is damaged.
    pub fn value(&self, key: &str, name: &str) -> Option<&[u8]> {
        let mut at = self.cell(0x24)?;
        for part in key.split('\\') {
            let same = |&key: &usize| self.is_named(key + 0x4c, key + 0x48, key + 2, 0x20, part);
            at = self.subkeys(self.cell(at + 0x1c)?)?.into_iter().find(same)?;
        }
        let values = self.cell(at + 0x28)?;
        for i in 0..self.number(at + 0x24, 4)? {
            let value = self.cell(values + 4 * i)?;
            if self.is_named(value + 0x14, value + 2, value + 0x10, 1, name) {
                let size = self.number(value + 4, 4)?;
                // Up to four bytes are in the place of their address.
                let data = if size >> 31 == 1 { value + 8 } else { self.cell(value + 8)? };
                return self.bytes(data, size & 0x7fff_ffff);
            }
        }
        None
    }

    fn bytes(&self, at: usize, length: usize) -> Option<&[u8]> {
        self.0.get(at..at + length)
    }

    fn number(&self, at: usize, length: usize) -> Option<usize> {
        Some(self.bytes(at, length)?.iter().rev().fold(0, |n, &b| n << 8 | b as usize))
    }

    /// Follows the address at `at`. Addresses count from the end of the header, and a size comes before the content.
    fn cell(&self, at: usize) -> Option<usize> {
        Some(self.number(at, 4)? + 0x1000 + 4)
    }

    fn subkeys(&self, list: usize) -> Option<Vec<usize>> {
        let cells = |list: usize| {
            // The kinds lf and lh have a hash after each address.
            let step = if matches!(self.bytes(list, 2)?, b"lf" | b"lh") { 8 } else { 4 };
            (0..self.number(list + 2, 2)?).map(|i| self.cell(list + 4 + step * i)).collect::<Option<Vec<_>>>()
        };
        if self.bytes(list, 2)? != b"ri" {
            return cells(list);
        }
        // A list of lists.
        cells(list)?.into_iter().map(cells).collect::<Option<Vec<_>>>().map(|lists| lists.concat())
    }

    /// Compares a name whose length and flags are at these places; `short` is the flag for one byte per character.
    fn is_named(&self, at: usize, length: usize, flags: usize, short: usize, name: &str) -> bool {
        let found = || {
            let text = self.bytes(at, self.number(length, 2)?)?;
            Some(if self.number(flags, 2)? & short != 0 { text.iter().map(|&b| b as char).collect() } else { utf16(text) })
        };
        found().is_some_and(|found: String| found.eq_ignore_ascii_case(name))
    }
}

/// Text of a name or a value, without the zero at its end.
pub fn utf16(data: &[u8]) -> String {
    let units: Vec<_> = data.chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]])).collect();
    String::from_utf16_lossy(&units).trim_end_matches('\0').to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_are_read_from_a_registry_file() {
        // The settings that new users get; every Windows has them, and nobody uses the file.
        let hive = Hive::open(Path::new(r"C:\Users\Default\NTUSER.DAT")).unwrap();
        assert_eq!(utf16(hive.value("environment", "Temp").unwrap()), r"%USERPROFILE%\AppData\Local\Temp");
        assert!(hive.value(r"Control Panel\Desktop", "WallPaper").is_some());
        assert!(hive.value(r"Control Panel\Nothing", "WallPaper").is_none());
        assert!(hive.value("Environment", "Nothing").is_none());
    }

    #[test]
    fn a_damaged_file_gives_nothing() {
        let mut data = b"regf".to_vec();
        data.resize(0x2000, 0xff);
        assert!(Hive(data).value("Select", "Current").is_none());
    }
}
