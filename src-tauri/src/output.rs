use crate::models::{OutputMode, UnlockErrorKind, UnlockResult};
use std::collections::HashSet;
use std::fs;
use std::io;
use std::ops::Deref;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

static TEMP_NONCE: AtomicU64 = AtomicU64::new(1);
static RESERVED_PATHS: OnceLock<Mutex<HashSet<PathBuf>>> = OnceLock::new();

fn reserved_paths() -> &'static Mutex<HashSet<PathBuf>> {
    RESERVED_PATHS.get_or_init(|| Mutex::new(HashSet::new()))
}

#[derive(Debug)]
pub struct ReservedOutputPath {
    path: PathBuf,
}

impl ReservedOutputPath {
    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Deref for ReservedOutputPath {
    type Target = Path;

    fn deref(&self) -> &Self::Target {
        &self.path
    }
}

impl AsRef<Path> for ReservedOutputPath {
    fn as_ref(&self) -> &Path {
        &self.path
    }
}

impl Drop for ReservedOutputPath {
    fn drop(&mut self) {
        let mut reserved = reserved_paths()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        reserved.remove(&self.path);
    }
}

fn source_stem(source: &Path) -> io::Result<&str> {
    source
        .file_stem()
        .and_then(|s| s.to_str())
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "Invalid source filename"))
}

fn unique_pdf_path(dir: &Path, base_stem: &str) -> ReservedOutputPath {
    let mut reserved = reserved_paths()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let first = dir.join(format!("{base_stem}.pdf"));
    if !first.exists() && !reserved.contains(&first) {
        reserved.insert(first.clone());
        return ReservedOutputPath { path: first };
    }
    let mut counter = 2u32;
    loop {
        let candidate = dir.join(format!("{base_stem} ({counter}).pdf"));
        if !candidate.exists() && !reserved.contains(&candidate) {
            reserved.insert(candidate.clone());
            return ReservedOutputPath { path: candidate };
        }
        counter += 1;
    }
}

fn io_error_result(source_path: String, prefix: &str, err: io::Error) -> UnlockResult {
    let kind = if err.kind() == io::ErrorKind::PermissionDenied {
        UnlockErrorKind::PermissionDenied
    } else {
        UnlockErrorKind::IoError
    };
    UnlockResult {
        source_path,
        ok: false,
        output_path: None,
        error_kind: Some(kind),
        error_message: Some(format!("{prefix}: {err}")),
        error_details: Some(err.to_string()),
    }
}

pub fn resolve_unlocked_path(source: &Path, mode: &OutputMode) -> io::Result<ReservedOutputPath> {
    let stem = source_stem(source)?;

    let target_dir: PathBuf = match mode {
        OutputMode::BesideOriginal => source
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .ok_or_else(|| {
                io::Error::new(io::ErrorKind::InvalidInput, "Missing parent directory")
            })?
            .to_path_buf(),
        OutputMode::CustomFolder { folder } => PathBuf::from(folder),
    };

    fs::create_dir_all(&target_dir)?;
    Ok(unique_pdf_path(&target_dir, &format!("{stem}_unlocked")))
}

pub fn resolve_copy_path(source: &Path, target_folder: &Path) -> io::Result<ReservedOutputPath> {
    let stem = source_stem(source)?;
    fs::create_dir_all(target_folder)?;
    Ok(unique_pdf_path(target_folder, stem))
}

pub fn make_temp_path(final_path: &Path) -> PathBuf {
    let parent = final_path.parent().unwrap_or_else(|| Path::new("."));
    let stem = final_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("pdf");
    let pid = std::process::id();
    let nonce = TEMP_NONCE.fetch_add(1, Ordering::Relaxed);
    parent.join(format!(".{stem}.jermpdf.{pid}.{nonce}.tmp"))
}

pub fn copy_pdf_file(source: &Path, target_folder: &Path) -> UnlockResult {
    let source_str = source.to_string_lossy().into_owned();
    let dest = match resolve_copy_path(source, target_folder) {
        Ok(p) => p,
        Err(e) => {
            return io_error_result(source_str, "Could not prepare destination folder", e);
        }
    };

    let temp = make_temp_path(dest.path());
    match fs::copy(source, &temp).and_then(|_| fs::rename(&temp, dest.path())) {
        Ok(_) => UnlockResult {
            source_path: source_str,
            ok: true,
            output_path: Some(dest.path().to_string_lossy().into_owned()),
            error_kind: None,
            error_message: None,
            error_details: None,
        },
        Err(e) => {
            let _ = fs::remove_file(&temp);
            io_error_result(source_str, "Failed to copy PDF", e)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::tempdir;

    #[test]
    fn appends_unlocked_suffix_and_increments_on_collision() {
        let dir = tempdir().unwrap();
        let src = dir.path().join("deed.pdf");
        fs::write(&src, b"orig").unwrap();

        let first = resolve_unlocked_path(&src, &OutputMode::BesideOriginal).unwrap();
        assert_eq!(first.path(), dir.path().join("deed_unlocked.pdf"));

        fs::write(first.path(), b"v1").unwrap();
        let second = resolve_unlocked_path(&src, &OutputMode::BesideOriginal).unwrap();
        assert_eq!(second.path(), dir.path().join("deed_unlocked (2).pdf"));

        fs::write(second.path(), b"v2").unwrap();
        let third = resolve_unlocked_path(&src, &OutputMode::BesideOriginal).unwrap();
        assert_eq!(third.path(), dir.path().join("deed_unlocked (3).pdf"));
    }

    #[test]
    fn concurrent_reservations_for_same_stem_return_distinct_paths_until_dropped() {
        let dir = tempdir().unwrap();
        let src = dir.path().join("deed.pdf");
        fs::write(&src, b"orig").unwrap();

        let first = resolve_unlocked_path(&src, &OutputMode::BesideOriginal).unwrap();
        let second = resolve_unlocked_path(&src, &OutputMode::BesideOriginal).unwrap();
        assert_eq!(first.path(), dir.path().join("deed_unlocked.pdf"));
        assert_eq!(second.path(), dir.path().join("deed_unlocked (2).pdf"));

        drop(first);
        let third = resolve_unlocked_path(&src, &OutputMode::BesideOriginal).unwrap();
        assert_eq!(third.path(), dir.path().join("deed_unlocked.pdf"));
    }

    #[test]
    fn resolves_into_custom_folder_and_copies_ready_pdf_safely() {
        let src_dir = tempdir().unwrap();
        let out_dir = tempdir().unwrap();
        let src = src_dir.path().join("minutes.pdf");
        fs::write(&src, b"%PDF-1.7 test").unwrap();

        let unlocked = resolve_unlocked_path(
            &src,
            &OutputMode::CustomFolder {
                folder: out_dir.path().to_string_lossy().into_owned(),
            },
        )
        .unwrap();
        assert_eq!(unlocked.path(), out_dir.path().join("minutes_unlocked.pdf"));

        let res1 = copy_pdf_file(&src, out_dir.path());
        assert!(res1.ok);
        assert_eq!(
            PathBuf::from(res1.output_path.unwrap()),
            out_dir.path().join("minutes.pdf")
        );

        let res2 = copy_pdf_file(&src, out_dir.path());
        assert!(res2.ok);
        assert_eq!(
            PathBuf::from(res2.output_path.unwrap()),
            out_dir.path().join("minutes (2).pdf")
        );
    }

    #[test]
    fn temp_path_lives_in_same_directory_as_final_path() {
        let dir = tempdir().unwrap();
        let final_path = dir.path().join("statement_unlocked.pdf");
        let tmp = make_temp_path(&final_path);
        assert_eq!(tmp.parent(), final_path.parent());
        assert!(tmp.file_name().unwrap().to_string_lossy().ends_with(".tmp"));

        // Root path has no parent, falls back to "."
        let root_tmp = make_temp_path(Path::new("/"));
        assert!(root_tmp.to_string_lossy().ends_with(".tmp"));
    }

    #[test]
    fn reserved_output_path_supports_deref_and_as_ref() {
        let dir = tempdir().unwrap();
        let src = dir.path().join("ledger.pdf");
        fs::write(&src, b"orig").unwrap();

        let reserved = resolve_unlocked_path(&src, &OutputMode::BesideOriginal).unwrap();
        let deref_path: &Path = &reserved;
        let as_ref_path: &Path = reserved.as_ref();
        assert_eq!(deref_path, reserved.path());
        assert_eq!(as_ref_path, reserved.path());
    }

    #[test]
    fn handles_invalid_source_paths_and_copy_errors() {
        let dir = tempdir().unwrap();
        let blocker_file = dir.path().join("not_a_dir");
        fs::write(&blocker_file, b"file").unwrap();

        // Missing filename stem
        assert!(resolve_unlocked_path(Path::new(""), &OutputMode::BesideOriginal).is_err());

        // Missing parent directory for BesideOriginal
        assert!(
            resolve_unlocked_path(Path::new("orphan.pdf"), &OutputMode::BesideOriginal).is_err()
        );

        // Destination folder is an existing regular file
        let valid_src = dir.path().join("valid.pdf");
        fs::write(&valid_src, b"%PDF-1.4").unwrap();
        let err_res = copy_pdf_file(&valid_src, &blocker_file);
        assert!(!err_res.ok);
        assert_eq!(err_res.error_kind, Some(UnlockErrorKind::IoError));

        // Source file does not exist during copy
        let missing_src = dir.path().join("missing.pdf");
        let out_dir = tempdir().unwrap();
        let missing_res = copy_pdf_file(&missing_src, out_dir.path());
        assert!(!missing_res.ok);
        assert_eq!(missing_res.error_kind, Some(UnlockErrorKind::IoError));
    }

    #[test]
    fn io_error_result_maps_permission_denied_and_generic_errors() {
        let perm = io_error_result(
            "a.pdf".into(),
            "Failed to copy PDF",
            io::Error::new(io::ErrorKind::PermissionDenied, "denied"),
        );
        assert!(!perm.ok);
        assert_eq!(perm.error_kind, Some(UnlockErrorKind::PermissionDenied));

        let other = io_error_result(
            "b.pdf".into(),
            "Failed to copy PDF",
            io::Error::new(io::ErrorKind::Other, "disk full"),
        );
        assert!(!other.ok);
        assert_eq!(other.error_kind, Some(UnlockErrorKind::IoError));
    }
}
