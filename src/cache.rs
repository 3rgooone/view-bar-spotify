//! Small persistent disk cache next to `settings.ini` for resolved clip URLs and TTML lyrics.
//! Keys are hashed (FNV-1a 64-bit) so no track names ever appear in filenames.
use crate::settings;
use std::{fs, path::{Path, PathBuf}, time::{Duration, SystemTime}};

const MAX_ENTRY_BYTES: usize = 2_000_000;
const DEFAULT_QUOTA_MB: u64 = 250;
const TTL: Duration = Duration::from_secs(7 * 24 * 60 * 60);
static TMP_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

fn hash_key(kind: &str, key: &str) -> String {
    let mut h = 0xcbf29ce484222325u64;
    for b in kind.bytes().chain([0]).chain(key.to_lowercase().bytes()) {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{h:016x}")
}

fn root() -> PathBuf {
    settings::dir().join("cache")
}

fn path(kind: &str, key: &str) -> PathBuf {
    root().join(kind).join(format!("{}.cache", hash_key(kind, key)))
}

pub fn max_bytes() -> u64 {
    let mb = settings::text("cache_max_mb")
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(DEFAULT_QUOTA_MB)
        .clamp(10, 2000);
    mb * 1024 * 1024
}

fn collect(dir: &Path, out: &mut Vec<(PathBuf, u64, SystemTime)>) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            collect(&p, out);
        } else if let Ok(meta) = entry.metadata() {
            let mtime = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
            out.push((p, meta.len(), mtime));
        }
    }
}

pub fn stats() -> (u64, usize) {
    let mut files = vec![];
    collect(&root(), &mut files);
    let total = files.iter().map(|f| f.1).sum();
    (total, files.len())
}

pub fn size_label() -> String {
    let (bytes, _) = stats();
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1024 * 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    }
}

fn prune_dir(dir: &Path, max_bytes: u64) -> u64 {
    let mut files = vec![];
    collect(dir, &mut files);
    let now = SystemTime::now();
    let mut kept = Vec::with_capacity(files.len());
    let mut total = 0u64;
    for (p, len, mtime) in files {
        if now.duration_since(mtime).is_ok_and(|age| age > TTL) {
            let _ = fs::remove_file(&p);
        } else {
            total = total.saturating_add(len);
            kept.push((p, len, mtime));
        }
    }
    if total > max_bytes {
        kept.sort_by_key(|f| f.2);
        for (p, len, _) in kept {
            if total <= max_bytes { break }
            if fs::remove_file(&p).is_ok() {
                total = total.saturating_sub(len);
            }
        }
    }
    total
}

pub fn prune() {
    prune_dir(&root(), max_bytes());
}

pub fn get(kind: &str, key: &str) -> Option<String> {
    let p = path(kind, key);
    let age = SystemTime::now().duration_since(fs::metadata(&p).ok()?.modified().ok()?).ok()?;
    if age > TTL {
        let _ = fs::remove_file(&p);
        return None;
    }
    let data = fs::read_to_string(&p).ok()?;
    (!data.is_empty() && data.len() <= MAX_ENTRY_BYTES).then_some(data)
}

pub fn set(kind: &str, key: &str, value: &str) {
    if value.is_empty() || value.len() > MAX_ENTRY_BYTES { return }
    let p = path(kind, key);
    if let Some(parent) = p.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let id = TMP_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let tmp = p.with_extension(format!("{id}.tmp"));
    if fs::write(&tmp, value).is_ok() {
        if fs::rename(&tmp, &p).is_err() {
            let _ = fs::remove_file(&tmp);
        }
        prune();
    }
}

pub fn clear() {
    let dir = root();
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

    #[test]
    fn prune_enforces_quota() {
        let dir = std::env::temp_dir().join(format!("vbs-cache-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("a.cache"), vec![b'a'; 60]).unwrap();
        std::thread::sleep(Duration::from_millis(20));
        fs::write(dir.join("b.cache"), vec![b'b'; 60]).unwrap();
        let left = prune_dir(&dir, 80);
        assert!(left <= 80);
        assert!(!dir.join("a.cache").exists());
        assert!(dir.join("b.cache").exists());
        let _ = fs::remove_dir_all(&dir);
    }
}
