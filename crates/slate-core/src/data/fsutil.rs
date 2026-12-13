//! Crash-safe file writing: everything is written to a temporary file in the target's
//! directory, flushed and fsynced, then atomically renamed over the target. A failure at
//! any point removes the temporary file, so a half-written target can never appear.
use std::fs::{File, OpenOptions};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};

use crate::error::{CoreError, CoreResult};

/// Temporary sibling path for `target`: hidden, unique, same directory (same filesystem,
/// so the final rename is atomic).
pub(crate) fn temp_sibling(target: &Path) -> CoreResult<PathBuf> {
    let dir = parent_dir(target)?;
    let name = target
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("slate");
    Ok(dir.join(format!(".{name}.{}.tmp", uuid::Uuid::new_v4().simple())))
}

pub(crate) fn parent_dir(target: &Path) -> CoreResult<PathBuf> {
    if target.file_name().is_none() {
        return Err(CoreError::invalid("target path has no file name"));
    }
    Ok(match target.parent() {
        Some(p) if !p.as_os_str().is_empty() => p.to_path_buf(),
        _ => PathBuf::from("."),
    })
}

/// Removes the wrapped path on drop unless disarmed.
pub(crate) struct TempGuard(Option<PathBuf>);

impl TempGuard {
    pub(crate) fn new(path: PathBuf) -> Self {
        Self(Some(path))
    }
    pub(crate) fn path(&self) -> &Path {
        self.0.as_deref().expect("guard armed")
    }
    pub(crate) fn disarm(&mut self) {
        self.0 = None;
    }
}

impl Drop for TempGuard {
    fn drop(&mut self) {
        if let Some(p) = self.0.take() {
            if let Err(e) = std::fs::remove_file(&p) {
                if e.kind() != std::io::ErrorKind::NotFound {
                    log::warn!("could not remove temporary file: {e}");
                }
            }
        }
    }
}

/// A file being written atomically. Call [`AtomicFile::commit`] to publish it.
pub(crate) struct AtomicFile {
    target: PathBuf,
    writer: Option<BufWriter<File>>,
    guard: TempGuard,
    bytes: u64,
}

impl AtomicFile {
    pub(crate) fn create(target: &Path) -> CoreResult<Self> {
        let tmp = temp_sibling(target)?;
        let file = OpenOptions::new().write(true).create_new(true).open(&tmp)?;
        let guard = TempGuard::new(tmp);
        Ok(Self {
            target: target.to_path_buf(),
            writer: Some(BufWriter::with_capacity(64 * 1024, file)),
            guard,
            bytes: 0,
        })
    }

    /// Flush, fsync, rename over the target and fsync the directory. Returns bytes written.
    pub(crate) fn commit(mut self) -> CoreResult<u64> {
        let writer = self.writer.take().expect("writer present");
        let file = writer
            .into_inner()
            .map_err(|e| CoreError::Io(e.into_error()))?;
        file.sync_all()?;
        drop(file);
        std::fs::rename(self.guard.path(), &self.target)?;
        self.guard.disarm();
        sync_dir(&parent_dir(&self.target)?);
        Ok(self.bytes)
    }
}

impl Write for AtomicFile {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        let n = self.writer.as_mut().expect("writer present").write(buf)?;
        self.bytes += n as u64;
        Ok(n)
    }
    fn flush(&mut self) -> std::io::Result<()> {
        self.writer.as_mut().expect("writer present").flush()
    }
}

/// fsync a directory so a completed rename survives power loss (no-op where unsupported).
pub(crate) fn sync_dir(dir: &Path) {
    #[cfg(unix)]
    if let Ok(d) = File::open(dir) {
        let _ = d.sync_all();
    }
    #[cfg(not(unix))]
    let _ = dir;
}

/// fsync an existing file by path.
pub(crate) fn sync_file(path: &Path) -> CoreResult<()> {
    OpenOptions::new()
        .read(true)
        .write(true)
        .open(path)?
        .sync_all()?;
    Ok(())
}

/// Serialize JSON into a writer, keeping I/O failures (disk full, permission) as I/O errors
/// rather than format errors.
pub(crate) fn write_json<W: Write, T: serde::Serialize + ?Sized>(
    w: &mut W,
    value: &T,
) -> CoreResult<()> {
    serde_json::to_writer(w, value).map_err(|e| {
        if e.is_io() {
            CoreError::Io(e.into())
        } else {
            e.into()
        }
    })
}
