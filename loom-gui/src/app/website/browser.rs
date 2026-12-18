//! Browser glue for file pickers, a local tab and a background image worker.
//! The gallery itself contains no code from the application.
use super::{
    export::{Contents, Outcome, Pages, picture_files},
    favicon,
};
use crate::{archive, thumbs, web_images};
use loom_core::{photo::WebFormat, site::Favicon};
use wasm_bindgen::{JsCast, prelude::*};
use wasm_bindgen_futures::JsFuture;
use web_sys::{
    File,
    js_sys::{Array, Promise, Uint8Array},
};

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_name = canSaveLoomFolder)]
    pub(super) fn can_save_folder() -> bool;
    #[wasm_bindgen(js_name = chooseLoomFavicon)]
    fn pick_icon(wasm: JsValue) -> Promise;

    type Encoder;
    #[wasm_bindgen(catch, js_name = loomSiteEncoder)]
    fn encoder(wasm: JsValue) -> Result<Encoder, JsValue>;
    #[wasm_bindgen(method)]
    fn encode(this: &Encoder, file: &File, extension: &str, website: bool) -> Promise;
    #[wasm_bindgen(method)]
    fn stop(this: &Encoder);

    type Destination;
    #[wasm_bindgen(catch, js_name = openLoomPreview)]
    fn open_tab(page: usize) -> Result<Destination, JsValue>;
    #[wasm_bindgen(catch, js_name = pickLoomFolder)]
    fn pick_folder() -> Result<Destination, JsValue>;
    #[wasm_bindgen(method)]
    fn ready(this: &Destination) -> Promise;
    #[wasm_bindgen(method, catch)]
    fn progress(this: &Destination, i: usize, count: usize) -> Result<(), JsValue>;
    #[wasm_bindgen(method)]
    fn put(this: &Destination, name: &str, bytes: &Uint8Array) -> Promise;
    #[wasm_bindgen(method)]
    fn finish(this: &Destination) -> Promise;
    #[wasm_bindgen(method)]
    fn fail(this: &Destination, message: &str) -> Promise;
}

fn message(error: JsValue) -> String {
    error
        .dyn_ref::<web_sys::js_sys::Error>()
        .map(|e| e.message().into())
        .or_else(|| error.as_string())
        .unwrap_or_else(|| "The browser couldn't prepare the website.".into())
}

async fn wait(promise: Promise) -> Result<JsValue, String> {
    JsFuture::from(promise).await.map_err(message)
}

pub(super) fn choose_icon(done: impl FnOnce(Result<Option<Favicon>, String>) + 'static) {
    let picked = pick_icon(wasm_bindgen::module());
    wasm_bindgen_futures::spawn_local(async move {
        done(wait(picked).await.and_then(|pixels| {
            if pixels.is_undefined() {
                return Ok(None);
            }
            Favicon::from_rgba(Uint8Array::new(&pixels).to_vec())
                .map(Some)
                .ok_or_else(|| "The favicon was incomplete.".into())
        }));
    });
}

// The two entry points below run inside the worker.
#[wasm_bindgen(js_name = loomIcon)]
pub fn icon(bytes: &[u8]) -> Result<Vec<u8>, JsValue> {
    Ok(favicon::from_picture(bytes)?.pixels().to_vec())
}

#[wasm_bindgen(js_name = loomWebPhoto)]
pub async fn web_photo(file: File, extension: String, website: bool) -> Result<Array, JsValue> {
    let format = WebFormat::from_extension(&extension).ok_or("Unknown website format.")?;
    let bytes = Uint8Array::new(&JsFuture::from(file.array_buffer()).await?).to_vec();
    let decoded = thumbs::decode_browser(&bytes, Some(&file), Some(web_images::WEB_FULL)).await?;
    let copies = web_images::make_pairs(decoded, format, website)?;
    let result = Array::of2(&copies.size.0.into(), &copies.size.1.into());
    for (full, thumb) in [Some(copies.primary), copies.fallback]
        .into_iter()
        .flatten()
    {
        result.push(&Uint8Array::from(full.as_slice()));
        result.push(&Uint8Array::from(thumb.as_slice()));
    }
    Ok(result)
}

struct Worker(Encoder);

impl Drop for Worker {
    fn drop(&mut self) {
        self.0.stop();
    }
}

impl Worker {
    async fn photo(
        &self,
        file: &File,
        format: WebFormat,
        website: bool,
    ) -> Result<web_images::WebCopies, String> {
        let data: Array = wait(self.0.encode(file, format.extension(), website))
            .await?
            .dyn_into()
            .map_err(|_| "Missing website copies.")?;
        let fallback = website && format == WebFormat::JpegXl;
        if data.length() != if fallback { 6 } else { 4 } {
            return Err("Incomplete website copies.".into());
        }
        let dimension = |i| {
            data.get(i)
                .as_f64()
                .map(|n| n as u32)
                .filter(|n| *n > 0)
                .ok_or("Missing photo size.")
        };
        let bytes = |i| {
            data.get(i)
                .dyn_into::<Uint8Array>()
                .map(|a| a.to_vec())
                .map_err(|_| "Missing photo.")
        };
        Ok(web_images::WebCopies {
            size: (dimension(0)?, dimension(1)?),
            primary: (bytes(2)?, bytes(3)?),
            fallback: if fallback {
                Some((bytes(4)?, bytes(5)?))
            } else {
                None
            },
        })
    }
}

pub(super) struct Output {
    target: Option<Destination>,
    contents: Contents,
    name: String,
}

impl Output {
    pub(super) fn begin(contents: Contents, name: String) -> Result<Self, String> {
        let target = match contents {
            Contents::Preview(page) => Some(open_tab(page).map_err(message)?),
            Contents::Folder => Some(pick_folder().map_err(message)?),
            _ => None,
        };
        Ok(Self {
            target,
            contents,
            name,
        })
    }

    pub(super) async fn export(
        self,
        files: Vec<File>,
        pages: Pages,
        format: WebFormat,
        progress: impl Fn(usize, usize) -> Result<(), String>,
    ) -> Result<Outcome, String> {
        let result = self.build(files, pages, format, progress).await;
        if let Err(error) = &result
            && let Some(target) = &self.target
        {
            let _ = wait(target.fail(error)).await;
        }
        result.map(Outcome::Notice)
    }

    async fn build(
        &self,
        files: Vec<File>,
        pages: Pages,
        format: WebFormat,
        progress: impl Fn(usize, usize) -> Result<(), String>,
    ) -> Result<String, String> {
        if let Some(target) = &self.target
            && wait(target.ready()).await?.as_bool() != Some(true)
        {
            return Ok("Publish cancelled.".into());
        }
        let worker = Worker(encoder(wasm_bindgen::module()).map_err(message)?);
        let website = self.contents != Contents::Images;
        let mut zip = self.target.is_none().then(archive::web::create);
        let count = files.len();
        let mut sizes = Vec::with_capacity(count);
        for (i, (item, file)) in pages.plan.images().iter().zip(files).enumerate() {
            progress(i + 1, count)?;
            if let Some(target) = &self.target {
                target.progress(i + 1, count).map_err(message)?;
            }
            let copies = worker
                .photo(&file, format, website)
                .await
                .map_err(|e| format!("{} · {e}", crate::app::display_name(&item.image)))?;
            sizes.push(copies.size);
            for (path, bytes) in picture_files(item, copies) {
                self.write(&mut zip, &path, &bytes).await?;
            }
        }
        drop(worker);
        for (path, bytes) in pages.finish(&sizes)? {
            self.write(&mut zip, &path, &bytes).await?;
        }
        if let Some(target) = &self.target {
            return wait(target.finish())
                .await?
                .as_string()
                .ok_or_else(|| "Couldn’t finish the site.".into());
        }
        let data = archive::web::finish(zip.unwrap())?;
        archive::download_blob(&data, &self.name)?;
        Ok(if website {
            "Website ZIP requested. Unzip it and open index.html.".to_owned()
        } else {
            format!("Download requested for {count} pictures and their thumbnails.")
        })
    }

    async fn write(
        &self,
        zip: &mut Option<archive::web::Archive>,
        path: &str,
        bytes: &[u8],
    ) -> Result<(), String> {
        if let Some(target) = &self.target {
            wait(target.put(path, &Uint8Array::from(bytes))).await?;
            Ok(())
        } else {
            archive::put(zip.as_mut().unwrap(), path, bytes)
        }
    }
}
