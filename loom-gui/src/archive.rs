//! Local ZIP exports shared by website images and Instagram packages.
use std::io::{Seek, Write};
use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

pub fn start<W: Write + Seek>(zip: &mut ZipWriter<W>, name: &str) -> Result<(), String> {
    zip.start_file(
        name,
        SimpleFileOptions::default().compression_method(CompressionMethod::Stored),
    )
    .map_err(|e| e.to_string())
}

pub fn put<W: Write + Seek>(
    zip: &mut ZipWriter<W>,
    name: &str,
    bytes: &[u8],
) -> Result<(), String> {
    start(zip, name)?;
    zip.write_all(bytes).map_err(|e| e.to_string())
}

/// Finish the ZIP before making a new name visible. Never overwrite an export.
#[cfg(not(target_arch = "wasm32"))]
pub fn save(
    dir: &std::path::Path,
    name: &str,
    write: impl FnOnce(&mut ZipWriter<std::fs::File>) -> Result<(), String>,
) -> Result<std::path::PathBuf, String> {
    use std::fs::{self, OpenOptions};
    let err = |e: std::io::Error| e.to_string();
    fs::create_dir_all(dir).map_err(err)?;
    let path = dir.join(name);
    let tmp = dir.join(format!(".{name}.saving"));
    let file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&tmp)
        .map_err(err)?;
    let result = (|| {
        let mut zip = ZipWriter::new(file);
        write(&mut zip)?;
        zip.finish()
            .map_err(|e| e.to_string())?
            .sync_all()
            .map_err(err)?;
        fs::hard_link(&tmp, &path).map_err(err)?;
        Ok(path)
    })();
    let _ = fs::remove_file(tmp);
    result
}

#[cfg(any(test, target_arch = "wasm32"))]
pub mod web;

#[cfg(target_arch = "wasm32")]
pub fn download_blob(blob: &web_sys::Blob, name: &str) -> Result<(), String> {
    use eframe::wasm_bindgen::{JsCast as _, JsValue};
    use web_sys::{HtmlAnchorElement, Url};
    let err = |_: JsValue| "The browser could not start the download.".to_string();
    let document = web_sys::window()
        .and_then(|w| w.document())
        .ok_or("No browser window.")?;
    let a = document
        .create_element("a")
        .map_err(err)?
        .dyn_into::<HtmlAnchorElement>()
        .map_err(|_| "No download link.")?;
    let url = Url::create_object_url_with_blob(blob).map_err(err)?;
    a.set_href(&url);
    a.set_download(name);
    a.click();
    let _ = Url::revoke_object_url(&url);
    Ok(())
}
