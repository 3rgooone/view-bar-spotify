//! Small persistent disk cache next to `settings.ini` for resolved clip URLs and TTML lyrics.
//! Keys are hashed (FNV-1a 64-bit) so no track names ever appear in filenames.
use crate::settings;
use std::{fs, path::PathBuf, time::{Duration, SystemTime}};

const MAX_BYTES: usize = 2_000_000;
const TTL: Duration = Duration::from_secs(7 * 24 * 60 * 60);

fn hash_key(kind: &str, key: &str) -> String {
    let mut h = 0xcbf29ce484222325u64;
    for b in kind.bytes().chain([0]).chain(key.to_lowercase().bytes()) {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{h:016x}")
}

fn path(kind: &str, key: &str) -> PathBuf {
    settings::dir().join("cache").join(kind).join(format!("{}.cache", hash_key(kind, key)))
}

pub fn get(kind: &str, key: &str) -> Option<String> {
    let p = path(kind, key);
    let age = SystemTime::now().duration_since(fs::metadata(&p).ok()?.modified().ok()?).ok()?;
    if age > TTL {
        let _ = fs::remove_file(&p);
        return None;
    }
    let data = fs::read_to_string(&p).ok()?;
    (!data.is_empty() && data.len() <= MAX_BYTES).then_some(data)
}

pub fn set(kind: &str, key: &str, value: &str) {
    if value.is_empty() || value.len() > MAX_BYTES { return }
    let p = path(kind, key);
    if let Some(parent) = p.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let tmp = p.with_extension("tmp");
    if fs::write(&tmp, value).is_ok() {
        let _ = fs::rename(&tmp, &p);
    }
}

pub fn clear() {
    let dir = settings::dir().join("cache");
    if dir.is_dir() {
        let _ = fs::remove_dir_all(dir);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hash_key_is_case_insensitive_and_safe() {
        assert_eq!(hash_key("ttml", "Artist\tTitle"), hash_key("ttml", "artist\ttitle"));
        assert_ne!(hash_key("ttml", "a"), hash_key("clip", "a"));
        assert_eq!(hash_key("ttml", "../evil/path").len(), 16);
    }
}
