//! The play log's format: one line per play, `<time>\tplay\t<file hash>\t<clip id>\t<file>`.
//! The time is RFC 3339 in UTC to the second, the hash the SHA-256 of the file's content, the
//! clip id 0 for the file's own clip. The file name is only there for people reading the log.
//! Lines that can't be read (cut off by a crash or a sync, written by a newer version) are
//! skipped.

use std::fmt;
use std::fs::File;
use std::io::{self, Read};
use std::path::Path;
use std::str::FromStr;

use jiff::Timestamp;
use sha2::{Digest, Sha256};

const PREFIX: &str = ".soundboars-plays-";
const EXTENSION: &str = ".log";
const DEVICE_ID_LEN: usize = 8;
const PLAY: &str = "play";

/// The SHA-256 of a sound file's content: plays belong to the content, not the file's name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct FileHash([u8; 32]);

impl FileHash {
    pub fn of(bytes: &[u8]) -> Self {
        Self(Sha256::digest(bytes).into())
    }
}

impl fmt::Display for FileHash {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.iter().try_for_each(|byte| write!(f, "{byte:02x}"))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("not a SHA-256 in lowercase hex")]
pub struct InvalidHash;

impl FromStr for FileHash {
    type Err = InvalidHash;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let valid = text.len() == 64 && text.bytes().all(is_lower_hex);
        if !valid {
            return Err(InvalidHash);
        }
        let mut bytes = [0; 32];
        for (byte, pair) in bytes.iter_mut().zip(text.as_bytes().chunks(2)) {
            let pair = std::str::from_utf8(pair).map_err(|_| InvalidHash)?;
            *byte = u8::from_str_radix(pair, 16).map_err(|_| InvalidHash)?;
        }
        Ok(Self(bytes))
    }
}

fn is_lower_hex(byte: u8) -> bool {
    byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte)
}

pub fn hash_file(path: &Path) -> io::Result<FileHash> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0; 64 * 1024];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            return Ok(FileHash(hasher.finalize().into()));
        }
        hasher.update(&buffer[..read]);
    }
}

/// One play of a clip.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlayRecord {
    pub at: Timestamp,
    pub hash: FileHash,
    pub clip: u32,
}

/// The log line for `record` of the file at `file_key` (relative to the tab folder), with its
/// line break.
pub fn format_line(record: &PlayRecord, file_key: &str) -> String {
    let at = whole_seconds(record.at);
    let file_key = file_key.replace(['\t', '\n', '\r'], " ");
    format!(
        "{at}\t{PLAY}\t{}\t{}\t{file_key}\n",
        record.hash, record.clip
    )
}

/// `at` without fractions of a second: precise enough for plays, and it keeps the lines short.
pub fn whole_seconds(at: Timestamp) -> Timestamp {
    Timestamp::from_second(at.as_second()).unwrap_or(at)
}

/// The play on `line` (without its line break), `None` if it isn't one.
pub fn parse_line(line: &str) -> Option<PlayRecord> {
    let mut fields = line.splitn(5, '\t');
    let at = fields.next()?.parse().ok()?;
    if fields.next()? != PLAY {
        return None;
    }
    let hash = fields.next()?.parse().ok()?;
    let clip = fields.next()?.parse().ok()?;
    Some(PlayRecord { at, hash, clip })
}

pub fn parse_log(text: &str) -> Vec<PlayRecord> {
    text.lines().filter_map(parse_line).collect()
}

pub fn log_file_name(device_id: &str) -> String {
    format!("{PREFIX}{device_id}{EXTENSION}")
}

pub fn is_device_id(id: &str) -> bool {
    id.len() == DEVICE_ID_LEN && id.bytes().all(is_lower_hex)
}

/// A device's play log. Copies a sync tool makes on conflicts are not, so no play counts twice.
pub fn is_log_file(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
        return false;
    };
    let id = name
        .strip_prefix(PREFIX)
        .and_then(|rest| rest.strip_suffix(EXTENSION));
    id.is_some_and(is_device_id)
}

/// A play log or a copy of one: nothing the library has to know about.
pub fn is_plays_file(path: &Path) -> bool {
    path.file_name()
        .is_some_and(|name| name.to_string_lossy().starts_with(PREFIX))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hash(text: &[u8]) -> FileHash {
        FileHash::of(text)
    }

    fn record(clip: u32) -> PlayRecord {
        PlayRecord {
            at: "2026-12-07T14:03:12Z".parse().expect("timestamp"),
            hash: hash(b"abc"),
            clip,
        }
    }

    const ABC: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

    #[test]
    fn hashes_are_sha256_in_lowercase_hex() {
        assert_eq!(hash(b"abc").to_string(), ABC);
        assert_eq!(ABC.parse::<FileHash>().ok(), Some(hash(b"abc")));
        assert!("ABC".parse::<FileHash>().is_err());
        assert!(ABC.to_uppercase().parse::<FileHash>().is_err());
    }

    #[test]
    fn hashes_files_by_their_content() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("a.wav");
        std::fs::write(&path, b"abc").expect("write");
        assert_eq!(hash_file(&path).ok(), Some(hash(b"abc")));
    }

    #[test]
    fn formats_a_line() {
        assert_eq!(
            format_line(&record(7), "A\tb\nc.wav"),
            format!("2026-12-07T14:03:12Z\tplay\t{ABC}\t7\tA b c.wav\n")
        );
    }

    #[test]
    fn drops_fractions_of_seconds() {
        let mut played = record(0);
        played.at = "2026-12-07T14:03:12.987Z".parse().expect("timestamp");
        assert!(format_line(&played, "a.wav").starts_with("2026-12-07T14:03:12Z\t"));
    }

    #[test]
    fn parses_what_it_formats() {
        let line = format_line(&record(2_918_374_012), "a.wav");
        assert_eq!(parse_line(line.trim_end()), Some(record(2_918_374_012)));
    }

    #[test]
    fn skips_lines_it_cant_read() {
        let good = format_line(&record(1), "a.wav");
        let text = [
            good.as_str(),
            "garbage\n",
            &format!("2026-12-07T14:03:12Z\tforget\t{ABC}\t1\ta.wav\n"),
            &format!("2026-12-07T14:03:12Z\tplay\t{ABC}\n"),
            "2026-12-07T14:03:12Z\tplay\tnothex\t1\ta.wav\n",
            &format!("yesterday\tplay\t{ABC}\t1\ta.wav\n"),
            &format!("2026-12-07T14:03:12Z\tplay\t{ABC}\tone\ta.wav\n"),
            "\n",
            "2026-12-07T14:0",
        ]
        .concat();
        assert_eq!(parse_log(&text), vec![record(1)]);
    }

    #[test]
    fn the_file_name_is_optional_when_reading() {
        assert_eq!(
            parse_line(&format!("2026-12-07T14:03:12Z\tplay\t{ABC}\t3")),
            Some(record(3))
        );
    }

    #[test]
    fn log_files_are_named_after_the_device() {
        assert_eq!(log_file_name("3f9a1c7e"), ".soundboars-plays-3f9a1c7e.log");
        let log = |name: &str| is_log_file(std::path::Path::new("/tab").join(name).as_path());
        assert!(log(".soundboars-plays-3f9a1c7e.log"));
        assert!(!log(
            ".soundboars-plays-3f9a1c7e.sync-conflict-20261207-1.log"
        ));
        assert!(!log(".soundboars-plays-3F9A1C7E.log"));
        assert!(!log(".soundboars-plays-3f9a.log"));
        assert!(!log("soundboars-plays-3f9a1c7e.log"));
    }

    #[test]
    fn every_plays_file_is_recognized() {
        let plays = |name: &str| is_plays_file(std::path::Path::new("/tab").join(name).as_path());
        assert!(plays(".soundboars-plays-3f9a1c7e.log"));
        assert!(plays(
            ".soundboars-plays-3f9a1c7e.sync-conflict-20261207-1.log"
        ));
        assert!(!plays(".soundboars.toml"));
        assert!(!plays("Airhorn.wav"));
    }
}
