//! The browser runs a second instance of the same module in a local Worker.
//! Send references to Files in, and a single Blob plus small receipts back.
//! No decoded picture, original metadata or download bytes in localStorage.
use super::{Format, Input, Options, PhotoCopy, Prepared, Receipt, Task, Update, encode::Picture};
use crate::archive;
use eframe::egui;
use std::{collections::HashSet, sync::mpsc};
use wasm_bindgen::{JsCast, prelude::*};
use web_sys::{Blob, ErrorEvent, MessageEvent, js_sys::Array};

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(catch, js_name = createLoomConversionWorker)]
    fn make_worker() -> Result<web_sys::Worker, JsValue>;
}

pub struct Worker {
    handle: web_sys::Worker,
    _messages: Closure<dyn FnMut(MessageEvent)>,
    _errors: Closure<dyn FnMut(ErrorEvent)>,
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.handle.set_onmessage(None);
        self.handle.set_onerror(None);
        self.handle.terminate();
    }
}

pub fn start(ctx: &egui::Context, inputs: Vec<Input>, options: Options) -> Result<Task, String> {
    let originals = Array::new();
    for input in &inputs {
        let crate::thumbs::Source::File(source) = &input.source;
        let file = source
            .web_file()
            .ok_or_else(|| format!("Select {} again to reconnect it.", input.name))?;
        originals.push(&Array::of2(&JsValue::from_str(&input.name), file));
    }
    let formats = Array::new();
    for (i, f) in Format::ALL.into_iter().enumerate() {
        if options.formats.contains(&f) {
            formats.push(&Array::of2(
                &JsValue::from(i as u32),
                &JsValue::from_str(f.label()),
            ));
        }
    }
    let args = Array::of3(&wasm_bindgen::module(), &originals, &formats);
    args.push(&JsValue::from(options.max_edge.unwrap_or(0)));
    args.push(&JsValue::from(options.quality));
    args.push(&JsValue::from(options.lossless));
    args.push(&JsValue::from(options.keep_exif));
    let (tx, queue) = mpsc::channel();
    let (errors, repaint) = (tx.clone(), ctx.clone());
    let on_error = Closure::new(move |e: ErrorEvent| {
        let _ = errors.send(Update::Prepared(Err(format!(
            "Couldn't convert the pictures. {}",
            e.message()
        ))));
        repaint.request_repaint();
    });
    let ctx = ctx.clone();
    let count = originals.length() * formats.length();
    let on_message = Closure::new(move |e: MessageEvent| {
        let data: Array = e.data().unchecked_into();
        let message = match data.get(0).as_string().as_deref() {
            Some("progress") => Update::Progress(
                data.get(1).as_f64().unwrap_or_default() as usize,
                data.get(2).as_string().unwrap_or_default(),
            ),
            Some("ready") => Update::Prepared(unpack(&data, count)),
            _ => Update::Prepared(Err(data
                .get(1)
                .as_string()
                .unwrap_or_else(|| "Conversion failed.".into()))),
        };
        let _ = tx.send(message);
        ctx.request_repaint();
    });
    let handle =
        make_worker().map_err(|_| "This browser couldn't start the local conversion worker.")?;
    let worker = Worker {
        handle,
        _messages: on_message,
        _errors: on_error,
    };
    worker
        .handle
        .set_onmessage(Some(worker._messages.as_ref().unchecked_ref()));
    worker
        .handle
        .set_onerror(Some(worker._errors.as_ref().unchecked_ref()));
    worker
        .handle
        .post_message(&args)
        .map_err(|_| "Couldn't pass the local pictures to the worker.")?;
    Ok(Task {
        queue,
        _worker: worker,
    })
}

fn unpack(data: &Array, expected: u32) -> Result<Prepared, String> {
    let records: Array = data
        .get(1)
        .dyn_into()
        .map_err(|_| "Missing copy details.")?;
    let archive: web_sys::Blob = data.get(2).dyn_into().map_err(|_| "Missing download.")?;
    if records.length() != expected || archive.size() == 0. {
        return Err("The download was incomplete.".into());
    }
    let mut files = Vec::new();
    for record in records.iter() {
        let row: Array = record.dyn_into().map_err(|_| "Missing copy details.")?;
        let name = row.get(0).as_string().ok_or("Missing original.")?;
        let copy = row
            .get(1)
            .as_string()
            .and_then(|s| PhotoCopy::from_record(&s))
            .ok_or("Incomplete copy details.")?;
        let exif = row.get(2).as_bool().unwrap_or(false);
        files.push(Receipt { name, copy, exif });
    }
    Ok(Prepared { files, archive })
}

pub fn download(batch: &Prepared) -> Result<(), String> {
    let name = if let [item] = batch.files.as_slice() {
        item.copy.filename()
    } else {
        format!(
            "loom-copies-{}.zip",
            chrono::Local::now().format("%Y%m%d-%H%M%S")
        )
    };
    archive::download_blob(&batch.archive, &name)
}

// Everything below runs in the worker. One source stays decoded at a time.
#[wasm_bindgen]
pub struct LoomConverter {
    options: Options,
    current: Option<Picture>,
    written: HashSet<String>,
    zip: Option<archive::web::Archive>,
    single: Vec<u8>,
}

#[wasm_bindgen]
impl LoomConverter {
    #[wasm_bindgen(constructor)]
    pub fn new(count: u32, max: u32, quality: u8, lossless: bool, keep_exif: bool) -> Self {
        Self {
            options: Options {
                formats: Format::ALL.to_vec(),
                max_edge: (max != 0).then_some(max),
                quality,
                lossless,
                keep_exif,
            },
            current: None,
            written: HashSet::new(),
            zip: (count > 1).then(archive::web::create),
            single: Vec::new(),
        }
    }

    pub fn read(&mut self, bytes: &[u8]) -> Result<(), JsValue> {
        self.current = Some(Picture::open(bytes, &self.options)?);
        Ok(())
    }

    pub fn write(&mut self, name: &str, slot: usize) -> Result<Array, JsValue> {
        let picture = self.current.as_ref().ok_or("Select an original.")?;
        let format = *Format::ALL.get(slot).ok_or("Unsupported format.")?;
        let output = picture.encode(name, format, &self.options)?;
        if self.written.insert(output.copy.filename()) {
            if let Some(zip) = &mut self.zip {
                archive::put(zip, &output.copy.filename(), &output.bytes)?;
            } else {
                self.single = output.bytes;
            }
        }
        let exif = format.supports_exif() && picture.exif.is_some();
        Ok(Array::of3(
            &JsValue::from_str(name),
            &JsValue::from_str(&output.copy.record()),
            &JsValue::from(exif),
        ))
    }

    pub fn release(&mut self) {
        self.current = None;
    }

    pub fn finish(self) -> Result<Blob, JsValue> {
        if let Some(zip) = self.zip {
            Ok(archive::web::finish(zip)?)
        } else {
            Ok(archive::web::blob(&self.single).map_err(|e| e.to_string())?)
        }
    }
}
