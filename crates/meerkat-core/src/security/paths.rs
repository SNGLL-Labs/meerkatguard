use crate::{MeerkatError, Result};
use std::path::{Component, Path, PathBuf};

/// Canonicalize `root` (must exist) and verify `candidate` (joined under it,
/// `..` resolved lexically before canonicalization) stays inside it.
///
/// Symlinks escaping the root are rejected via canonicalize comparison.
pub fn ensure_inside(root: &Path, candidate: &Path) -> Result<PathBuf> {
    let root_canon = root.canonicalize()?;
    let joined = if candidate.is_absolute() {
        candidate.to_path_buf()
    } else {
        root_canon.join(candidate)
    };
    // Lexical normalization of `.` / `..` (no FS access yet).
    let mut normalized = PathBuf::new();
    for comp in joined.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                normalized.pop();
            }
            other => normalized.push(other.as_os_str()),
        }
    }
    // If the file exists, canonicalize collapses symlinks; if not (to-be-created
    // by an approved plan), compare against the canonical root prefix.
    let resolved = match normalized.canonicalize() {
        Ok(p) => p,
        Err(_) => normalized.clone(),
    };
    if resolved == root_canon || resolved.starts_with(&root_canon) {
        Ok(resolved)
    } else {
        Err(MeerkatError::PathEscape(format!(
            "{} is outside {}",
            resolved.display(),
            root_canon.display()
        )))
    }
}

/// Resolve a project-relative path for reading/writing scanned files.
pub fn canonical_project_file(project_root: &Path, relative: &Path) -> Result<PathBuf> {
    if relative.is_absolute() {
        return Err(MeerkatError::PathEscape(
            "absolute paths are not allowed inside a project".into(),
        ));
    }
    ensure_inside(project_root, relative)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn traversal_is_rejected() {
        let root = std::env::temp_dir();
        assert!(
            ensure_inside(&root, Path::new("../outside.txt")).is_err()
                || ensure_inside(&root, Path::new("a/../../outside.txt"))
                    .map(|p| p.starts_with(root.canonicalize().unwrap()))
                    .unwrap_or(false)
        );
        assert!(canonical_project_file(&root, Path::new("/etc/passwd")).is_err());
    }
    #[test]
    fn inside_file_ok() {
        let root = std::env::temp_dir();
        let p = ensure_inside(&root, Path::new("src/main.rs")).unwrap();
        assert!(p.starts_with(root.canonicalize().unwrap()));
    }
}
