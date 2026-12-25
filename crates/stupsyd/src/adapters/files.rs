//! The data directory: learned policy, endpoint file and instance lock.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use stupsy_core::domain::bandit::ContextualBandit;
use stupsy_core::ports::PolicyStorePort;

use crate::proto::v1::Endpoint;

/// Creates and returns the per-user data directory. Clients look here too, so the location is part
/// of the contract in `stupsy.proto`.
pub fn data_dir() -> io::Result<PathBuf> {
    let base = if cfg!(windows) {
        std::env::var_os("LOCALAPPDATA").map(PathBuf::from)
    } else {
        std::env::home_dir().map(|home| home.join("Library/Application Support"))
    };
    let dir = base
        .ok_or_else(|| io::Error::other("cannot find the user's data directory"))?
        .join("stupsy");
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

/// Makes sure only one stupsyd runs per user. Hold on to the file: dropping it frees the lock.
pub fn lock_instance(dir: &Path) -> io::Result<Option<File>> {
    let file = File::create(dir.join("stupsyd.lock"))?;
    match file.try_lock() {
        Ok(()) => Ok(Some(file)),
        Err(fs::TryLockError::WouldBlock) => Ok(None),
        Err(fs::TryLockError::Error(e)) => Err(e),
    }
}

pub fn write_endpoint(dir: &Path, endpoint: &Endpoint) -> io::Result<()> {
    replace(
        &dir.join("endpoint.json"),
        &serde_json::to_vec_pretty(endpoint)?,
    )
}

/// Keeps the bandit in `bandit_state.json`.
pub struct FilePolicyStore {
    path: PathBuf,
}

impl FilePolicyStore {
    pub fn new(dir: &Path) -> Self {
        Self {
            path: dir.join("bandit_state.json"),
        }
    }
}

impl PolicyStorePort for FilePolicyStore {
    fn load(&self) -> Option<ContextualBandit> {
        serde_json::from_slice(&fs::read(&self.path).ok()?).ok()
    }

    fn save(&self, bandit: &ContextualBandit) {
        let result = serde_json::to_vec_pretty(bandit)
            .map_err(io::Error::from)
            .and_then(|json| replace(&self.path, &json));
        if let Err(e) = result {
            eprintln!("stupsyd: cannot save {}: {e}", self.path.display());
        }
    }
}

/// Replaces a file in one step, readable by the current user only. On Windows the data directory
/// already is.
fn replace(path: &Path, content: &[u8]) -> io::Result<()> {
    let temp = path.with_extension("tmp");
    let mut options = OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(&temp)?.write_all(content)?;
    fs::rename(temp, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn policy_survives_a_restart_and_a_second_instance_is_refused() {
        let dir = std::env::temp_dir().join(format!("stupsy-files-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();

        let store = FilePolicyStore::new(&dir);
        assert!(store.load().is_none());
        store.save(&ContextualBandit::default());
        assert!(store.load().is_some());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&store.path).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }

        let first = lock_instance(&dir).unwrap();
        assert!(first.is_some());
        assert!(lock_instance(&dir).unwrap().is_none());
        drop(first);
        fs::remove_dir_all(&dir).unwrap();
    }
}
