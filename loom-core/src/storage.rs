//! I/O abstraction. `loom-core` never touches the filesystem itself; the
//! desktop app, the CLI and the browser build each implement [`Storage`].

use crate::library::Library;
use crate::manifest::{Manifest, ParseError};
use std::fmt;

/// Minimal key/value text and byte storage. Keys are relative paths such as
/// `"manifest.loom"` or `"images/harbour.jpg"`.
pub trait Storage {
    type Error: fmt::Display;

    fn read_text(&self, key: &str) -> Result<String, Self::Error>;
    fn write_text(&mut self, key: &str, text: &str) -> Result<(), Self::Error>;
    fn read_bytes(&self, key: &str) -> Result<Vec<u8>, Self::Error>;
}

/// Either the storage failed or the manifest text was invalid.
#[derive(Debug)]
pub enum LoadError<E> {
    Storage(E),
    Parse(ParseError),
}

impl<E: fmt::Display> fmt::Display for LoadError<E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LoadError::Storage(e) => write!(f, "{e}"),
            LoadError::Parse(e) => write!(f, "{e}"),
        }
    }
}

pub fn load_manifest<S: Storage>(s: &S, key: &str) -> Result<Manifest, LoadError<S::Error>> {
    let text = s.read_text(key).map_err(LoadError::Storage)?;
    Manifest::parse(&text).map_err(LoadError::Parse)
}

pub fn save_manifest<S: Storage>(s: &mut S, key: &str, m: &Manifest) -> Result<(), S::Error> {
    s.write_text(key, &m.to_text())
}

pub fn load_library<S: Storage>(s: &S, key: &str) -> Result<Library, LoadError<S::Error>> {
    let text = s.read_text(key).map_err(LoadError::Storage)?;
    Library::parse(&text).map_err(LoadError::Parse)
}

pub fn save_library<S: Storage>(s: &mut S, key: &str, lib: &Library) -> Result<(), S::Error> {
    s.write_text(key, &lib.to_text())
}

/// In-memory storage, useful for tests and for the browser prototype.
#[derive(Debug, Default, Clone)]
pub struct MemoryStorage {
    files: std::collections::BTreeMap<String, Vec<u8>>,
}

impl MemoryStorage {
    pub fn insert(&mut self, key: impl Into<String>, bytes: impl Into<Vec<u8>>) {
        self.files.insert(key.into(), bytes.into());
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MemoryError {
    NotFound(String),
    NotUtf8(String),
}

impl fmt::Display for MemoryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MemoryError::NotFound(k) => write!(f, "{k}: not found"),
            MemoryError::NotUtf8(k) => write!(f, "{k}: not valid UTF-8"),
        }
    }
}

impl Storage for MemoryStorage {
    type Error = MemoryError;

    fn read_text(&self, key: &str) -> Result<String, MemoryError> {
        let bytes = self.read_bytes(key)?;
        String::from_utf8(bytes).map_err(|_| MemoryError::NotUtf8(key.into()))
    }

    fn write_text(&mut self, key: &str, text: &str) -> Result<(), MemoryError> {
        self.insert(key, text);
        Ok(())
    }

    fn read_bytes(&self, key: &str) -> Result<Vec<u8>, MemoryError> {
        self.files
            .get(key)
            .cloned()
            .ok_or_else(|| MemoryError::NotFound(key.into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Entry;

    #[test]
    fn save_then_load() {
        let mut s = MemoryStorage::default();
        let m = Manifest {
            entries: vec![Entry::new("a.jpg"), Entry::new("b.jpg")],
        };
        save_manifest(&mut s, "manifest.loom", &m).unwrap();
        assert_eq!(load_manifest(&s, "manifest.loom").unwrap(), m);
    }

    #[test]
    fn library_save_then_load() {
        let mut s = MemoryStorage::default();
        let mut lib = Library::default();
        lib.add_sequence("2026").unwrap();
        lib.insert(
            &crate::ListId::Sequence("2026".into()),
            0,
            Entry::new("a.jpg"),
        );
        lib.inbox.push(Entry::new("b.jpg"));
        save_library(&mut s, "library.loom", &lib).unwrap();
        assert_eq!(load_library(&s, "library.loom").unwrap(), lib);
    }

    #[test]
    fn load_reports_errors() {
        let mut s = MemoryStorage::default();
        assert!(matches!(
            load_manifest(&s, "missing"),
            Err(LoadError::Storage(MemoryError::NotFound(_)))
        ));
        s.insert("bad", "only | two");
        assert!(matches!(load_manifest(&s, "bad"), Err(LoadError::Parse(_))));
    }
}
