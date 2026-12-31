//! [`Folders`]: where a run's pictures go, and the ones they are compared with.

use std::fs;
use std::io;
use std::path::Path;

use crate::error::ShotError;

/// The folders a run writes into and compares against.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Folders<'a> {
    pub(crate) out: &'a Path,
    /// Where an earlier run's pictures are, each shot compared with the one of its name.
    pub(crate) against: Option<&'a Path>,
}

impl Folders<'_> {
    /// Create `out`, and refuse an `against` that is the same folder by any name.
    pub(crate) fn prepare(self) -> Result<(), ShotError> {
        fs::create_dir_all(self.out).map_err(|source| ShotError::Write {
            path: self.out.to_path_buf(),
            source,
        })?;
        let Some(against) = self.against else {
            return Ok(());
        };
        let earlier = match fs::canonicalize(against) {
            Ok(earlier) => earlier,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(source) => {
                return Err(ShotError::Read {
                    path: against.to_path_buf(),
                    source,
                });
            }
        };
        let out = fs::canonicalize(self.out).map_err(|source| ShotError::Read {
            path: self.out.to_path_buf(),
            source,
        })?;
        if earlier == out {
            return Err(ShotError::SameFolder(self.out.to_path_buf()));
        }
        Ok(())
    }
}
