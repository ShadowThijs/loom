use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};

use crate::error::Result;
use crate::hash::ObjectId;

#[derive(Debug)]
pub struct Refs {
    root: PathBuf,
}

impl Refs {
    /// New refs
    pub fn new(path: &Path) -> Self {
        Refs {
            root: path.to_path_buf(),
        }
    }

    /// Reads a branch from path
    pub fn read(&self, name: &str) -> Result<Option<ObjectId>> {
        let path = self.root.join(name);
        let text = match fs::read_to_string(&path) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e.into()),
        };
        Ok(Some(text.trim().parse::<ObjectId>()?))
    }

    /// Resolve HEAD
    pub fn head(&self) -> Result<Option<ObjectId>> {
        let path = self.root.join("HEAD");
        let text = match fs::read_to_string(&path) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Err(crate::error::Error::NotFound(String::from(
                    "HEAD not found - not a loom repository?",
                )));
            }
            Err(e) => return Err(e.into()),
        };
        let text = text.trim();
        match text.strip_prefix("ref: ") {
            Some(inner) => self.read(inner.trim()),
            None => Ok(Some(text.parse::<ObjectId>()?)),
        }
    }

    pub fn write(&self, name: &str, id: &ObjectId) -> Result<()> {
        let path = self.root.join(name);
        let parent = path.parent().expect("refs path always has a parent!");
        fs::create_dir_all(parent)?;

        let hex = id.to_string();

        let tmp = parent.join(format!("{}.{}.tmp", hex, std::process::id()));
        let mut file = File::create(&tmp)?;
        write!(file, "{}\n", hex)?;
        file.sync_all()?;
        fs::rename(&tmp, &path)?;
        Ok(())
    }

    pub fn set_head(&self, target: &str) -> Result<()> {
        let path = self.root.join("HEAD");
        let parent = path.parent().expect("refs path always has a parent!");
        fs::create_dir_all(parent)?;

        let tmp = parent.join(format!("{}.tmp", std::process::id()));
        let mut file = File::create(&tmp)?;
        write!(file, "ref: {target}\n")?;
        file.sync_all()?;
        fs::rename(&tmp, &path)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_refs() -> (tempfile::TempDir, Refs) {
        // Returned, not dropped: the guard deletes the directory on drop.
        let dir = tempfile::tempdir().unwrap();
        let refs = Refs::new(dir.path());
        (dir, refs)
    }

    #[test]
    fn read_missing_ref_is_unborn_not_an_error() {
        let (_dir, refs) = temp_refs();

        assert_eq!(refs.read("refs/heads/main").unwrap(), None);
    }

    #[test]
    fn read_rejects_garbage_content() {
        let (dir, refs) = temp_refs();
        fs::create_dir_all(dir.path().join("refs/heads")).unwrap();
        fs::write(dir.path().join("refs/heads/main"), "not a hash\n").unwrap();

        assert!(matches!(
            refs.read("refs/heads/main"),
            Err(crate::error::Error::InvalidId(_))
        ));
    }

    #[test]
    fn write_then_read_round_trip() {
        let (dir, refs) = temp_refs();
        let id = crate::hash::hash(b"x");

        refs.write("refs/heads/main", &id).unwrap();

        assert_eq!(refs.read("refs/heads/main").unwrap(), Some(id));
        // The file must land under root, not the process CWD.
        assert_eq!(
            fs::read_to_string(dir.path().join("refs/heads/main"))
                .unwrap()
                .trim(),
            id.to_string()
        );
    }

    #[test]
    fn write_creates_missing_directories() {
        let (dir, refs) = temp_refs();
        let id = crate::hash::hash(b"x");

        refs.write("refs/heads/feature/deep/nested", &id).unwrap();

        assert!(dir.path().join("refs/heads/feature/deep/nested").is_file());
    }

    #[test]
    fn write_leaves_no_temp_file() {
        let (_dir, refs) = temp_refs();
        let id = crate::hash::hash(b"x");

        refs.write("refs/heads/main", &id).unwrap();

        let names: Vec<String> = fs::read_dir(refs.root.join("refs/heads"))
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();

        assert_eq!(names, vec![String::from("main")]);
        assert!(names.iter().all(|n| !n.ends_with(".tmp")));
    }

    #[test]
    fn head_follows_symbolic_ref() {
        let (dir, refs) = temp_refs();
        let id = crate::hash::hash(b"x");

        refs.write("refs/heads/main", &id).unwrap();
        fs::write(dir.path().join("HEAD"), "ref: refs/heads/main\n").unwrap();

        assert_eq!(refs.head().unwrap(), Some(id));
    }

    #[test]
    fn head_reads_detached_id() {
        let (dir, refs) = temp_refs();
        let id = crate::hash::hash(b"x");

        fs::write(dir.path().join("HEAD"), format!("{}\n", id)).unwrap();

        assert_eq!(refs.head().unwrap(), Some(id));
    }

    #[test]
    fn head_missing_is_an_error() {
        let (_dir, refs) = temp_refs();

        assert!(matches!(refs.head(), Err(crate::error::Error::NotFound(_))));
    }

    #[test]
    fn head_returns_none_for_unborn_branch() {
        let (dir, refs) = temp_refs();
        fs::write(dir.path().join("HEAD"), "ref: refs/heads/main\n").unwrap();

        assert_eq!(refs.head().unwrap(), None);
    }

    #[test]
    fn set_head_writes_symbolic_head() {
        let (dir, refs) = temp_refs();
        refs.set_head("refs/heads/main").unwrap();

        assert_eq!(
            fs::read_to_string(dir.path().join("HEAD")).unwrap(),
            "ref: refs/heads/main\n"
        );
    }
}
