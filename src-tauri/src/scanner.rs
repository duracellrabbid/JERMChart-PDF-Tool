use std::collections::HashSet;
use std::path::{Path, PathBuf};
use walkdir::{DirEntry, WalkDir};

#[derive(Debug, Default, PartialEq, Eq)]
pub struct ScanPathsResult {
    pub pdf_paths: Vec<PathBuf>,
    pub skipped_non_pdf_count: usize,
}

fn is_ignored_dir(entry: &DirEntry) -> bool {
    if !entry.file_type().is_dir() {
        return false;
    }
    matches!(
        entry.file_name().to_str(),
        Some(".git" | "node_modules" | "__MACOSX")
    )
}

fn is_pdf_file(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|ext| ext.eq_ignore_ascii_case("pdf"))
        .unwrap_or(false)
}

fn canonical_clean(path: &Path) -> PathBuf {
    let canonical = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    #[cfg(windows)]
    {
        let s = canonical.to_string_lossy();
        if let Some(rest) = s.strip_prefix(r"\\?\UNC\") {
            return PathBuf::from(format!(r"\\{rest}"));
        }
        if let Some(rest) = s.strip_prefix(r"\\?\") {
            return PathBuf::from(rest);
        }
    }
    canonical
}

fn record_candidate(
    path: &Path,
    seen: &mut HashSet<PathBuf>,
    pdf_paths: &mut Vec<PathBuf>,
    skipped_non_pdf_count: &mut usize,
) {
    if is_pdf_file(path) {
        let canonical = canonical_clean(path);
        if seen.insert(canonical.clone()) {
            pdf_paths.push(canonical);
        }
    } else {
        *skipped_non_pdf_count += 1;
    }
}

pub fn collect_pdf_paths(inputs: &[String]) -> ScanPathsResult {
    let mut seen: HashSet<PathBuf> = HashSet::new();
    let mut pdf_paths: Vec<PathBuf> = Vec::new();
    let mut skipped_non_pdf_count: usize = 0;

    for raw in inputs {
        let path = PathBuf::from(raw);
        if !path.exists() {
            continue;
        }
        if path.is_file() {
            record_candidate(&path, &mut seen, &mut pdf_paths, &mut skipped_non_pdf_count);
        } else if path.is_dir() {
            let walker = WalkDir::new(&path)
                .follow_links(false)
                .into_iter()
                .filter_entry(|e| e.depth() == 0 || !is_ignored_dir(e));

            for entry in walker.flatten() {
                if !entry.file_type().is_file() {
                    continue;
                }
                record_candidate(
                    entry.path(),
                    &mut seen,
                    &mut pdf_paths,
                    &mut skipped_non_pdf_count,
                );
            }
        }
    }

    ScanPathsResult {
        pdf_paths,
        skipped_non_pdf_count,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::tempdir;

    #[test]
    fn discovers_pdfs_recursively_skips_non_pdfs_and_deduplicates() {
        let dir = tempdir().unwrap();
        let root = dir.path();
        fs::create_dir_all(root.join("sub")).unwrap();
        fs::create_dir_all(root.join(".git")).unwrap();

        let p1 = root.join("alpha.pdf");
        let p2 = root.join("sub").join("BETA.PDF");
        let ignored_txt = root.join("notes.txt");
        let ignored_git = root.join(".git").join("hidden.pdf");

        fs::write(&p1, b"%PDF-1.4").unwrap();
        fs::write(&p2, b"%PDF-1.4").unwrap();
        fs::write(&ignored_txt, b"hello").unwrap();
        fs::write(&ignored_git, b"%PDF-1.4").unwrap();

        // Pass both the folder AND p1 explicitly to verify deduplication
        let inputs = vec![
            root.to_string_lossy().into_owned(),
            p1.to_string_lossy().into_owned(),
        ];

        let res = collect_pdf_paths(&inputs);
        assert_eq!(res.pdf_paths.len(), 2);
        assert_eq!(res.skipped_non_pdf_count, 1);
    }

    #[test]
    fn counts_non_pdf_direct_file_inputs() {
        let dir = tempdir().unwrap();
        let docx = dir.path().join("report.docx");
        fs::write(&docx, b"not a pdf").unwrap();

        let res = collect_pdf_paths(&[docx.to_string_lossy().into_owned()]);
        assert!(res.pdf_paths.is_empty());
        assert_eq!(res.skipped_non_pdf_count, 1);
    }

    #[test]
    fn ignores_missing_paths_duplicates_and_excluded_directories() {
        let dir = tempdir().unwrap();
        let root = dir.path();
        fs::create_dir_all(root.join("node_modules")).unwrap();
        fs::create_dir_all(root.join("__MACOSX")).unwrap();

        let real_pdf = root.join("doc.pdf");
        let no_ext = root.join("README");
        fs::write(&real_pdf, b"%PDF-1.4").unwrap();
        fs::write(&no_ext, b"no extension").unwrap();
        fs::write(root.join("node_modules").join("dep.pdf"), b"%PDF-1.4").unwrap();
        fs::write(root.join("__MACOSX").join("._doc.pdf"), b"%PDF-1.4").unwrap();

        let missing = root.join("does_not_exist.pdf");
        let inputs = vec![
            missing.to_string_lossy().into_owned(),
            real_pdf.to_string_lossy().into_owned(),
            real_pdf.to_string_lossy().into_owned(),
            no_ext.to_string_lossy().into_owned(),
            root.to_string_lossy().into_owned(),
        ];

        let res = collect_pdf_paths(&inputs);
        assert_eq!(res.pdf_paths.len(), 1);
        assert_eq!(res.skipped_non_pdf_count, 2);

        // Fallback when canonicalize fails on a missing path
        let missing_clean = canonical_clean(&missing);
        assert_eq!(missing_clean, missing);
    }
}
