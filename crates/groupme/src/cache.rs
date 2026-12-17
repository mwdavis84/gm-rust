//! Best-effort per-account cache. No credentials, headers or raw API responses.
use serde::{Serialize, de::DeserializeOwned};
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::Duration,
};

pub const DAY: u64 = 86400;
const MAX_BYTES: u64 = 192 * 1024 * 1024;
#[derive(Clone)]
pub struct Cache {
    root: PathBuf,
    writer: Arc<Mutex<()>>,
}

fn hash(s: &str) -> String {
    format!("{:x}", Sha256::digest(s.as_bytes()))
}
fn directory() -> Option<PathBuf> {
    let env = |k| {
        std::env::var_os(k)
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
    };
    if cfg!(windows) {
        env("LOCALAPPDATA")
    } else if cfg!(target_os = "macos") {
        env("HOME").map(|p| p.join("Library/Caches"))
    } else {
        env("XDG_CACHE_HOME").or_else(|| env("HOME").map(|p| p.join(".cache")))
    }
}
fn cache_base(parent: &Path) -> PathBuf {
    let base = parent.join("CrabMe/cache-v1");
    // Move existing read markers with the cache. Never merge two caches or
    // replace an existing CrabMe cache. Keep using the old path if it is busy.
    let old = parent.join("gm-rust/cache-v1");
    if !base.exists() && old.is_dir() {
        let _ = fs::create_dir_all(parent.join("CrabMe"));
        if fs::rename(&old, &base).is_err() && !base.exists() {
            return old;
        }
    }
    base
}
fn prune(root: &Path) {
    let Ok(items) = fs::read_dir(root) else {
        return;
    };
    let mut files = items
        .flatten()
        .filter_map(|entry| {
            let m = entry.metadata().ok()?;
            m.is_file()
                .then_some((m.modified().ok()?, entry.path(), m.len()))
        })
        .collect::<Vec<_>>();
    files.sort_unstable_by_key(|file| std::cmp::Reverse(file.0));
    let mut size = 0;
    for (modified, path, bytes) in files {
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
        // Keep messages and previews only for the most recent 24h.
        if ext == "read" {
            continue;
        }
        let ttl = if ext == "page" { DAY } else { 3 * DAY };
        if modified.elapsed().unwrap_or_default() >= Duration::from_secs(ttl)
            || ext == "tmp"
            || size + bytes > MAX_BYTES
        {
            let _ = fs::remove_file(path);
        } else {
            size += bytes;
        }
    }
}
impl Cache {
    pub async fn open(id: &str) -> Option<Self> {
        let parent = directory()?;
        let account = hash(id);
        tokio::task::spawn_blocking(move || {
            let base = cache_base(&parent);
            let root = base.join(account);
            #[cfg(unix)]
            {
                use std::os::unix::fs::DirBuilderExt;
                fs::DirBuilder::new()
                    .recursive(true)
                    .mode(0o700)
                    .create(&root)
                    .ok()?;
            }
            #[cfg(not(unix))]
            fs::create_dir_all(&root).ok()?;
            for dir in fs::read_dir(base).ok()?.flatten() {
                if dir.file_type().is_ok_and(|f| f.is_dir()) {
                    prune(&dir.path())
                }
            }
            Some(Self {
                root,
                writer: Default::default(),
            })
        })
        .await
        .ok()?
    }
    fn path(&self, key: &str) -> PathBuf {
        let p = self.root.join(hash(key));
        if key == "read-markers" {
            p.with_extension("read")
        } else if key.starts_with("history/") || key == "groups" {
            p.with_extension("page")
        } else {
            p
        }
    }
    pub async fn get(&self, key: &str, age: u64) -> Option<Vec<u8>> {
        let path = self.path(key);
        let age = age.min(if key == "read-markers" {
            u64::MAX
        } else if path.extension().is_some() {
            DAY
        } else {
            DAY * 3
        });
        tokio::task::spawn_blocking(move || {
            let meta = path.metadata().ok()?;
            if meta.len() > chat_service::MAX_IMAGE_BYTES as u64
                || meta.modified().ok()?.elapsed().ok()?.as_secs() >= age
            {
                return None;
            }
            fs::read(path).ok()
        })
        .await
        .ok()?
    }
    pub async fn json<T: DeserializeOwned>(&self, key: &str, age: u64) -> Option<T> {
        serde_json::from_slice(&self.get(key, age).await?).ok()
    }
    pub async fn save(&self, key: &str, value: &impl Serialize) {
        if let Ok(b) = serde_json::to_vec(value) {
            self.put(key, b).await;
        }
    }
    pub async fn put(&self, key: &str, b: Vec<u8>) {
        let path = self.path(key);
        let lock = self.writer.clone();
        let _ = tokio::task::spawn_blocking(move || {
            let Ok(_guard) = lock.lock() else { return };
            let temp = path.with_extension("tmp");
            if fs::write(&temp, b).is_ok() {
                let _ = fs::rename(temp, &path);
            }
            prune(path.parent().unwrap());
        })
        .await;
    }
    pub async fn invalidate(&self, key: &str) {
        let path = self.path(key);
        let _ = tokio::task::spawn_blocking(move || fs::remove_file(path)).await;
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn moves_legacy_read_markers_once_without_replacing_a_new_cache() {
        let parent = std::env::temp_dir().join(format!("CrabMe-{}", getrandom::u64().unwrap()));
        let old = parent.join("gm-rust/cache-v1");
        let new = parent.join("CrabMe/cache-v1");
        fs::create_dir_all(old.join("account")).unwrap();
        fs::write(old.join("account/a.read"), b"first").unwrap();
        assert_eq!(cache_base(&parent), new);
        fs::create_dir_all(old.join("account")).unwrap();
        fs::write(old.join("account/a.read"), b"second").unwrap();
        assert_eq!(cache_base(&parent), new);
        assert_eq!(fs::read(new.join("account/a.read")).unwrap(), b"first");
        assert_eq!(fs::read(old.join("account/a.read")).unwrap(), b"second");
        fs::remove_dir_all(parent).unwrap();
    }

    #[tokio::test]
    async fn writes_are_isolated_expire_and_recover_from_corrupt_data() {
        let root = std::env::temp_dir().join(format!(
            "CrabMe-{}-{}",
            std::process::id(),
            getrandom::u64().unwrap()
        ));
        fs::create_dir(&root).unwrap();
        let c = Cache {
            root: root.clone(),
            writer: Default::default(),
        };
        let key = "history/../99";
        assert_eq!(c.path(key).parent(), Some(root.as_path()));
        c.save(key, &vec![1, 2]).await;
        assert_eq!(c.json::<Vec<i32>>(key, DAY).await.unwrap(), vec![1, 2]);
        c.put(key, b"bad".to_vec()).await;
        assert!(c.json::<Vec<i32>>(key, DAY).await.is_none());
        let f = fs::OpenOptions::new()
            .write(true)
            .open(c.path(key))
            .unwrap();
        f.set_modified(std::time::SystemTime::now() - Duration::from_secs(DAY + 20))
            .unwrap();
        drop(f);
        assert!(c.get(key, 3 * DAY).await.is_none());
        c.put("photo", vec![1]).await;
        assert!(!c.path(key).exists());
        c.invalidate("photo").await;
        fs::remove_dir(root).unwrap();
    }
}
