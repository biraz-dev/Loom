//! Browser ZIPs. Keep the current header writable for zip's size and checksum
//! patch. Large bodies go straight to immutable browser storage, so a batch
//! of movies never has to fit in a single Wasm allocation.
use std::io::{self, Cursor, Read, Seek, SeekFrom, Write};
use zip::ZipWriter;

#[cfg(target_arch = "wasm32")]
use web_sys::{
    Blob,
    js_sys::{Array, Uint8Array},
};

// Exercise the same Seek / Write implementation with a real ZIP reader on desktop.
#[cfg(not(target_arch = "wasm32"))]
type Blob = Vec<u8>;

#[cfg(target_arch = "wasm32")]
pub fn blob(bytes: &[u8]) -> io::Result<Blob> {
    Blob::new_with_u8_array_sequence(&Array::of1(&Uint8Array::from(bytes)))
        .map_err(|_| io::Error::other("Couldn't stage the download. Try a smaller batch."))
}

#[cfg(not(target_arch = "wasm32"))]
fn blob(bytes: &[u8]) -> io::Result<Blob> {
    Ok(bytes.to_vec())
}

pub type Archive = ZipWriter<Parts>;

pub fn create() -> Archive {
    let mut zip = ZipWriter::new(Parts::default());
    zip.set_flush_on_finish_file(true);
    zip
}

fn assemble(zip: Archive) -> Result<Vec<Blob>, String> {
    let mut parts = zip.finish().map_err(|e| e.to_string())?;
    parts.flush().map_err(|e| e.to_string())?;
    Ok(parts.complete)
}

#[cfg(target_arch = "wasm32")]
pub fn finish(zip: Archive) -> Result<Blob, String> {
    let parts: Array = assemble(zip)?.into_iter().collect();
    Blob::new_with_blob_sequence(&parts).map_err(|_| "Couldn't assemble the download.".to_owned())
}

#[derive(Default)]
pub struct Parts {
    complete: Vec<Blob>,
    committed: u64,
    // Cursor positions within this entry include the streamed body.
    prefix: Cursor<Vec<u8>>,
    body: Vec<Blob>,
    body_len: u64,
}

impl Parts {
    fn len(&self) -> u64 {
        self.prefix.get_ref().len() as u64 + self.body_len
    }
}

impl Read for Parts {
    fn read(&mut self, into: &mut [u8]) -> io::Result<usize> {
        if self.prefix.position() >= self.prefix.get_ref().len() as u64
            && self.prefix.position() < self.len()
        {
            return Err(io::Error::other("Cannot reread a streamed ZIP body."));
        }
        self.prefix.read(into)
    }
}

impl Write for Parts {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let position = self.prefix.position();
        if position == self.len() && (bytes.len() >= 64 * 1024 || !self.body.is_empty()) {
            self.body.push(blob(bytes)?);
            self.body_len += bytes.len() as u64;
            self.prefix.set_position(self.len());
            return Ok(bytes.len());
        }
        if !self.body.is_empty()
            && position + bytes.len() as u64 > self.prefix.get_ref().len() as u64
        {
            return Err(io::Error::other("Cannot rewrite a streamed ZIP body."));
        }
        self.prefix.write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        if self.prefix.position() != self.len() {
            return Err(io::Error::other("Incomplete ZIP entry."));
        }
        if !self.prefix.get_ref().is_empty() {
            self.complete.push(blob(self.prefix.get_ref())?);
        }
        self.complete.append(&mut self.body);
        self.committed += self.len();
        self.body_len = 0;
        self.prefix.set_position(0);
        self.prefix.get_mut().clear();
        Ok(())
    }
}

impl Seek for Parts {
    fn seek(&mut self, position: SeekFrom) -> io::Result<u64> {
        let offset = match position {
            SeekFrom::Start(n) => n.checked_sub(self.committed),
            SeekFrom::Current(n) => self.prefix.position().checked_add_signed(n),
            SeekFrom::End(n) => self.len().checked_add_signed(n),
        }
        .filter(|n| *n <= self.len())
        .ok_or_else(|| io::Error::other("Cannot seek outside the active ZIP entry."))?;
        self.prefix.set_position(offset);
        Ok(self.committed + offset)
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;

    #[test]
    fn movie_chunks_allow_header_repairs_without_buffering_the_body() {
        let mut file = Parts::default();
        file.write_all(b"header").unwrap();
        for _ in 0..8 {
            file.write_all(&[9; 65536]).unwrap();
        }
        file.write_all(b"end").unwrap();
        assert_eq!(file.prefix.get_ref().len(), 6);
        let end = file.stream_position().unwrap();
        file.seek(SeekFrom::Start(1)).unwrap();
        file.write_all(b"i").unwrap();
        file.seek(SeekFrom::End(-10)).unwrap();
        assert!(file.write_all(b"X").is_err());
        assert_eq!(file.seek(SeekFrom::End(0)).unwrap(), end);
        file.flush().unwrap();
        assert_eq!(file.stream_position().unwrap(), end);
        assert!(file.seek(SeekFrom::Start(0)).is_err());
        assert_eq!(file.complete[0], b"hiader");
    }

    #[test]
    fn mixed_downloads_have_valid_offsets_lengths_checksums_and_contents() {
        let mut zip = create();
        let movie = (0..500_123).map(|i| (i % 251) as u8).collect::<Vec<_>>();
        crate::archive::put(&mut zip, "queue.json", b"{}").unwrap();
        crate::archive::start(&mut zip, "media/film.mp4").unwrap();
        for part in movie.chunks(131072) {
            zip.write_all(part).unwrap();
        }
        crate::archive::put(&mut zip, "media/cover.jpg", &movie[..75000]).unwrap();
        crate::archive::put(&mut zip, "index.html", b"ok").unwrap();
        let data = assemble(zip).unwrap().concat();
        let mut read = zip::ZipArchive::new(Cursor::new(data)).unwrap();
        assert_eq!(read.len(), 4);
        for (name, expected) in [
            ("queue.json", &b"{}"[..]),
            ("media/film.mp4", movie.as_slice()),
            ("media/cover.jpg", &movie[..75000]),
            ("index.html", b"ok"),
        ] {
            let mut actual = Vec::new();
            read.by_name(name)
                .unwrap()
                .read_to_end(&mut actual)
                .unwrap();
            assert_eq!(actual, expected);
        }
    }
}
