//! Where the paths of a manifest may lead.

use anyhow::{Context, Result, bail};
use std::path::{Component, Path, PathBuf};

/// Join a configured path to the directory of its manifest.
///
/// A manifest names files of its own project. An absolute path, `..`, or a symbolic link on the
/// way that leads out of `root` is an error. The file itself does not have to exist yet.
pub(crate) fn inside(root: &Path, configured: &Path) -> Result<PathBuf> {
    if !configured
        .components()
        .all(|part| matches!(part, Component::Normal(_) | Component::CurDir))
    {
        bail!(
            "{} is not a relative path below the directory of the manifest",
            configured.display()
        );
    }
    // Without a name this is the directory itself, and a temporary file would land next to it.
    if configured.file_name().is_none() {
        bail!("{:?} names no file", configured.display().to_string());
    }
    let real_root = root
        .canonicalize()
        .with_context(|| format!("resolving {}", root.display()))?;
    let joined = root.join(configured);
    let reached = joined.ancestors().find_map(|path| path.canonicalize().ok());
    if !reached.is_some_and(|path| path.starts_with(&real_root)) {
        bail!("{} leads outside {}", configured.display(), root.display());
    }
    Ok(joined)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::TempDir;

    #[test]
    fn a_configured_path_stays_below_the_root() {
        let dir = TempDir::new().unwrap();
        let root = dir.path().join("project");
        fs::create_dir(&root).unwrap();
        fs::write(dir.path().join("private.toml"), "").unwrap();

        for path in ["stats.json", "./docs/new/stats.json", "docs/..json"] {
            assert_eq!(inside(&root, Path::new(path)).unwrap(), root.join(path));
        }
        for path in ["/etc/passwd", "../private.toml", "docs/../../private.toml"] {
            let err = inside(&root, Path::new(path)).unwrap_err().to_string();
            assert!(err.contains("not a relative path"), "{path}: {err}");
        }
        for path in ["", ".", "./"] {
            let err = inside(&root, Path::new(path)).unwrap_err().to_string();
            assert!(err.contains("names no file"), "{path}: {err}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_link_out_of_the_root_is_refused() {
        use std::os::unix::fs::symlink;

        let dir = TempDir::new().unwrap();
        let root = dir.path().join("project");
        fs::create_dir_all(root.join("docs")).unwrap();
        fs::write(dir.path().join("private.toml"), "").unwrap();
        symlink("docs", root.join("pages")).unwrap();
        symlink(dir.path(), root.join("site")).unwrap();
        symlink("../private.toml", root.join("citations.toml")).unwrap();

        assert!(inside(&root, Path::new("pages/new/stats.json")).is_ok());
        for path in ["site/stats.json", "site/new/stats.json", "citations.toml"] {
            let err = inside(&root, Path::new(path)).unwrap_err().to_string();
            assert!(err.contains("leads outside"), "{path}: {err}");
        }
    }
}
