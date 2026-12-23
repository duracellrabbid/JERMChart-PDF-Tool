use crate::models::{OutputMode, UnlockErrorKind, UnlockResult};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static TEMP_NONCE: AtomicU64 = AtomicU64::new(1);

fn source_stem(source: &Path) -> io::Result<&str> {
    source
        .file_stem()
        .and_then(|s| s.to_str())
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "Invalid source filename"))
}

fn unique_pdf_path(dir: &Path, base_stem: &str) -> PathBuf {
    let first = dir.join(format!("{base_stem}.pdf"));
    if !first.exists() {
        return first;
    }
    let mut counter = 2u32;
    loop {
        let candidate = dir.join(format!("{base_stem} ({counter}).pdf"));
        if !candidate.exists() {
            return candidate;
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

pub fn resolve_unlocked_path(source: &Path, mode: &OutputMode) -> io::Result<PathBuf> {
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

pub fn resolve_copy_path(source: &Path, target_folder: &Path) -> io::Result<PathBuf> {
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

    let temp = make_temp_path(&dest);
    match fs::copy(source, &temp).and_then(|_| fs::rename(&temp, &dest)) {
        Ok(_) => UnlockResult {
            source_path: source_str,
            ok: true,
            output_path: Some(dest.to_string_lossy().into_owned()),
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
        assert_eq!(first, dir.path().join("deed_unlocked.pdf"));

        fs::write(&first, b"v1").unwrap();
        let second = resolve_unlocked_path(&src, &OutputMode::BesideOriginal).unwrap();
        assert_eq!(second, dir.path().join("deed_unlocked (2).pdf"));

        fs::write(&second, b"v2").unwrap();
        let third = resolve_unlocked_path(&src, &OutputMode::BesideOriginal).unwrap();
        assert_eq!(third, dir.path().join("deed_unlocked (3).pdf"));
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
        assert_eq!(unlocked, out_dir.path().join("minutes_unlocked.pdf"));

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
    }
}
