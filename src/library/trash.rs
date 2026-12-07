//! Deleting sound files: they go to the desktop's trash (freedesktop.org trash spec), so they can
//! be restored from the file manager.

use std::path::Path;

#[derive(Debug, thiserror::Error)]
#[error("{0}")]
pub struct TrashError(String);

impl TrashError {
    pub fn new(message: impl Into<String>) -> Self {
        Self(message.into())
    }
}

pub trait Trash: Send {
    /// Moves the file at `path` to the trash.
    fn trash(&self, path: &Path) -> Result<(), TrashError>;
}

/// The desktop's trash, via the `trash` crate.
pub struct SystemTrash;

impl Trash for SystemTrash {
    fn trash(&self, path: &Path) -> Result<(), TrashError> {
        trash::delete(path).map_err(|error| TrashError(error.to_string()))
    }
}
