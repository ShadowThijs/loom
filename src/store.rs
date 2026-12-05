use flate2::{Compression, read::ZlibDecoder, write::ZlibEncoder};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use crate::error::Result;
use crate::hash::{ObjectId, hash};

#[derive(Debug)]
pub struct Store {
    root: PathBuf,
}

impl Store {
    pub fn new(root: &Path) -> Self {
        Store {
            root: root.to_path_buf(),
        }
    }
    fn object_path(&self, id: &ObjectId) -> PathBuf {
        let hex = id.to_string();
        self.root.join("objects").join(&hex[..2]).join(&hex[2..])
    }

    pub fn write(&self, bytes: &[u8]) -> Result<ObjectId> {
        let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
        let id = hash(bytes);
        let path = self.object_path(&id);
        if path.exists() {
            return Ok(id);
        }
        let hex = id.to_string();

        let parent = path.parent().expect("object path always has a parent!");
        fs::create_dir_all(parent)?;

        let tmp = parent.join(format!("{}.{}.tmp", hex, std::process::id()));
        let mut file = File::create(&tmp)?;
        encoder.write_all(bytes)?;
        let compressed = encoder.finish()?;
        file.write_all(&compressed)?;
        file.sync_all()?;
        fs::rename(&tmp, &path)?;

        Ok(id)
    }

    pub fn read(&self, id: &ObjectId) -> Result<Vec<u8>> {
        let path = self.object_path(&id);

        let compressed = fs::read(&path)?;
        let mut decoder = ZlibDecoder::new(&compressed[..]);
        let mut out = Vec::new();
        decoder.read_to_end(&mut out)?;
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Returns both TempDir and Store for tests
    fn temp_store() -> (tempfile::TempDir, Store) {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path());
        (dir, store)
    }

    #[test]
    fn check_correct_filepath_creation() {
        let (dir, store) = temp_store();

        let expected = dir
            .path()
            .join("objects")
            .join("aa")
            .join("f4c61ddcc5e8a2dabede0f3b482cd9aea9434d");

        assert!(*store.object_path(&hash(b"hello")) == *expected);
    }

    #[test]
    fn write_stores_content_under_its_hash() {
        let (_dir, store) = temp_store();

        assert_eq!(store.write(b"hello").unwrap(), hash(b"hello"));
    }

    #[test]
    fn is_file_created_after_write() {
        let (_dir, store) = temp_store();

        let id = store.write(b"hello").unwrap();
        assert_eq!(store.read(&id).unwrap(), b"hello");
    }

    #[test]
    fn does_read_return_same_bytes() {
        let (_dir, store) = temp_store();
        let text = b"hello";

        let id = store.write(text).unwrap();
        assert_eq!(store.read(&id).unwrap(), text);
    }

    #[test]
    fn never_written_returns_error() {
        let (_dir, store) = temp_store();

        assert!(matches!(
            store.read(&hash(b"never ever written")),
            Err(crate::error::Error::NotFound(_dir))
        ));
    }

    #[test]
    fn write_leaves_no_temp_files() {
        let (_dir, store) = temp_store();
        let id = store.write(b"hello").unwrap();

        let parent = store.object_path(&id).parent().unwrap().to_path_buf();
        let names: Vec<String> = fs::read_dir(&parent)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();

        assert_eq!(names, vec![id.to_string()[2..].to_string()]);
    }

    #[test]
    fn write_is_idempotent_for_same_bytes() {
        let (_dir, store) = temp_store();

        let first = store.write(b"hello").unwrap();
        let second = store.write(b"hello").unwrap();

        assert_eq!(first, second);
        assert_eq!(
            fs::read_dir(store.object_path(&first).parent().unwrap())
                .unwrap()
                .count(),
            1
        );
    }

    #[test]
    fn arbitrary_bytes_round_trip() {
        let (_dir, store) = temp_store();

        for input in [b"".as_slice(), b"\xff\x00\xfe", b"\n\r\t\x1b"] {
            let id = store.write(input).unwrap();
            assert_eq!(store.read(&id).unwrap(), input, "failed for {:?}", input);
        }
    }
}
