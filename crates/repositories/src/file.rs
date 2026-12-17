//! Small local stores kept as JSON files in the app's config folder.

use std::path::PathBuf;
use std::sync::Mutex;

use rusty_models::PlaylistId;

use crate::{PinRepository, RepositoryError, RepositoryResult};

/// Pinned playlists, stored as a JSON list of ids. Spotify's Web API has no
/// pins, so they live on this computer only.
pub struct FilePins {
    path: PathBuf,
    /// Serialises writes from different threads.
    lock: Mutex<()>,
}

impl FilePins {
    /// Uses (and creates when first pinning) the file at `path`.
    pub fn new(path: PathBuf) -> Self {
        Self {
            path,
            lock: Mutex::new(()),
        }
    }
}

impl PinRepository for FilePins {
    fn pinned(&self) -> RepositoryResult<Vec<PlaylistId>> {
        let _guard = self.lock.lock().map_err(|_| poisoned())?;
        let bytes = match std::fs::read(&self.path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(RepositoryError::Backend(e.to_string())),
        };
        let ids: Vec<String> = serde_json::from_slice(&bytes)
            .map_err(|e| RepositoryError::Backend(format!("pins file unreadable: {e}")))?;
        Ok(ids.into_iter().map(PlaylistId::new).collect())
    }

    fn set_pinned(&self, pinned: &[PlaylistId]) -> RepositoryResult<()> {
        let _guard = self.lock.lock().map_err(|_| poisoned())?;
        let ids: Vec<&str> = pinned.iter().map(PlaylistId::as_str).collect();
        let bytes =
            serde_json::to_vec_pretty(&ids).map_err(|e| RepositoryError::Backend(e.to_string()))?;
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| RepositoryError::Backend(e.to_string()))?;
        }
        std::fs::write(&self.path, bytes).map_err(|e| RepositoryError::Backend(e.to_string()))
    }
}

fn poisoned() -> RepositoryError {
    RepositoryError::Backend("pins lock poisoned".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pins_round_trip_and_missing_file_is_empty() -> RepositoryResult<()> {
        let dir = std::env::temp_dir().join(format!("rusty-pins-test-{}", std::process::id()));
        let pins = FilePins::new(dir.join("pins.json"));
        assert!(pins.pinned()?.is_empty());
        let ids = vec![PlaylistId::new("b"), PlaylistId::new("a")];
        pins.set_pinned(&ids)?;
        assert_eq!(pins.pinned()?, ids);
        let _ = std::fs::remove_dir_all(dir);
        Ok(())
    }
}
