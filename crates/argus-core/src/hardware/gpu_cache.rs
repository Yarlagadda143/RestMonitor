//! Cache only static DirectX 12 capabilities. Telemetry always uses live probes.
use super::gpu::DirectXInfo;
use std::{
    fs::{self, File},
    hash::{DefaultHasher, Hash, Hasher},
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::OnceLock,
    time::Duration,
};

static CACHE: OnceLock<(PathBuf, &'static str)> = OnceLock::new();

/// Use the current application profile, including its test isolation boundary.
pub fn configure_gpu_cache(directory: PathBuf, os: &'static str) {
    let _ = CACHE.set((directory, os));
}

pub(super) fn lookup(
    luid: u64,
    device: Option<String>,
    driver: Option<&str>,
    probe: impl FnOnce() -> Option<DirectXInfo>,
) -> Option<DirectXInfo> {
    let (Some((root, os)), Some(id), Some(version)) = (CACHE.get(), device, driver) else {
        return probe();
    };
    if id.is_empty() || version.is_empty() {
        return probe();
    }
    let mut hash = DefaultHasher::new();
    id.hash(&mut hash);
    let path = root.join(format!("{:016x}.json", hash.finish()));
    let Ok(key) = serde_json::to_string(&(1, os, luid, id, version)) else {
        return probe();
    };
    cached(&path, &key, probe)
}

fn read(path: &Path, key: &str) -> Option<DirectXInfo> {
    let file = File::open(path).ok()?;
    let meta = file.metadata().ok()?;
    if !meta.is_file()
        || meta.len() > 4096
        || meta.modified().ok()?.elapsed().ok()? >= Duration::from_secs(86400)
    {
        return None;
    }
    let mut bytes = Vec::new();
    file.take(4097).read_to_end(&mut bytes).ok()?;
    let (saved, info): (String, DirectXInfo) = serde_json::from_slice(&bytes).ok()?;
    (saved == key
        && info.version == 12
        && matches!(
            info.feature_level.as_str(),
            "12.2" | "12.1" | "12.0" | "11.1" | "11.0"
        ))
    .then_some(info)
}

fn cached(
    path: &Path,
    key: &str,
    probe: impl FnOnce() -> Option<DirectXInfo>,
) -> Option<DirectXInfo> {
    if let Some(info) = read(path, key) {
        log::debug!("Reusing validated DirectX capability");
        return Some(info);
    }
    let info = probe()?;
    // A transient D3D12 failure can fall back to D3D11. Retry those next time.
    if info.version == 12 {
        let _ = save(path, key, &info);
    }
    Some(info)
}

fn save(path: &Path, key: &str, info: &DirectXInfo) -> std::io::Result<()> {
    if let Some(root) = path.parent() {
        fs::create_dir_all(root)?;
    }
    let temp = path.with_extension(format!("{}.tmp", std::process::id()));
    let mut file = File::create_new(&temp)?;
    let result = file.write_all(&serde_json::to_vec(&(key, info))?);
    drop(file);
    let result = result.and_then(|_| fs::rename(&temp, path));
    if result.is_err() {
        let _ = fs::remove_file(temp);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hits_only_for_matching_valid_capabilities() {
        let dir = std::env::temp_dir().join(format!(
            "restmonitor-dx-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&dir).unwrap();
        let path = dir.join("test.json");
        let info = DirectXInfo {
            version: 12,
            feature_level: "12.1".into(),
        };
        assert_eq!(
            cached(&path, "a", || Some(info.clone())),
            Some(info.clone())
        );
        assert_eq!(
            cached(&path, "a", || panic!("unexpected probe")),
            Some(info.clone())
        );
        assert_eq!(cached(&path, "b", || None), None);
        fs::write(&path, b"invalid").unwrap();
        assert_eq!(cached(&path, "a", || None), None);
        save(&path, "a", &info).unwrap();
        File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(std::time::SystemTime::now() - Duration::from_secs(90000))
            .unwrap();
        assert_eq!(cached(&path, "a", || None), None);
        fs::remove_file(path).unwrap();
        fs::remove_dir(dir).unwrap();
    }
}
