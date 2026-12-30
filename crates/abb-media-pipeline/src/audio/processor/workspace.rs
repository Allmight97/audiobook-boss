use std::path::{Path, PathBuf};

use crate::errors::{sanitize_path_for_display, Result};
use crate::execution::ProcessingContext;

pub(super) struct Workspace {
    dir: PathBuf,
    session_id: String,
    removed: bool,
}

impl Workspace {
    pub(super) fn open(context: &ProcessingContext) -> Result<Self> {
        let dir = super::staging::create_processing_workspace_dir(
            context.session.uuid(),
            context.processing_workspace_root(),
        )?;
        Ok(Self {
            dir,
            session_id: context.session.id(),
            removed: false,
        })
    }

    pub(super) fn dir(&self) -> &Path {
        &self.dir
    }

    pub(super) fn remove(&mut self) -> Result<()> {
        log::info!(
            "media_cleanup reason=session_end session_id={} pid={} artifact={} session_dir={:?}",
            self.session_id,
            std::process::id(),
            crate::diagnostics::artifact_id(&self.dir),
            sanitize_path_for_display(&self.dir)
        );
        crate::diagnostics::stage(
            "cleanup_remove",
            &self.dir,
            || match std::fs::remove_dir_all(&self.dir) {
                Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error.into()),
                Ok(()) | Err(_) => Ok(()),
            },
        )?;
        self.removed = true;
        Ok(())
    }
}

impl Drop for Workspace {
    fn drop(&mut self) {
        if self.removed {
            return;
        }
        if let Err(error) = self.remove() {
            log::error!(
                "media_cleanup status=left_in_place session_id={} error={error}",
                self.session_id
            );
        }
    }
}
