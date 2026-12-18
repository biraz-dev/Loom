//! Small local preview for a Reel without a separate cover. Only the movie
//! goes into the queue. A failed preview never prevents local playback.

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn frame(path: &std::path::Path) -> Result<image::RgbaImage, String> {
    // Runs on the existing thumbnail workers, with their normal cache limits.
    let filter = format!(
        "scale={}:{}:force_original_aspect_ratio=decrease",
        super::THUMB_SIZE,
        super::THUMB_SIZE
    );
    let output = std::process::Command::new("ffmpeg")
        .args([
            "-nostdin",
            "-loglevel",
            "error",
            "-threads",
            "1",
            "-protocol_whitelist",
            "file,pipe",
            "-f",
            "mov",
            "-i",
        ])
        .arg(path)
        .args([
            "-an",
            "-sn",
            "-frames:v",
            "1",
            "-vf",
            &filter,
            "-f",
            "image2pipe",
            "-vcodec",
            "png",
            "-",
        ])
        .output()
        .map_err(|e| e.to_string())?;
    if !output.status.success() {
        return Err("No readable video frame.".into());
    }
    image::load_from_memory_with_format(&output.stdout, image::ImageFormat::Png)
        .map(|img| img.into_rgba8())
        .map_err(|e| e.to_string())
}

#[cfg(target_arch = "wasm32")]
use eframe::{
    egui,
    wasm_bindgen::{JsCast, JsValue, closure::Closure},
};
#[cfg(target_arch = "wasm32")]
use web_sys::{CanvasRenderingContext2d, Document, HtmlCanvasElement, HtmlVideoElement, Url};

#[cfg(target_arch = "wasm32")]
fn capture(doc: &Document, video: &HtmlVideoElement) -> Result<egui::ColorImage, JsValue> {
    let (w, h) = (video.video_width(), video.video_height());
    if w == 0 || h == 0 {
        return Err(JsValue::NULL);
    }
    let scale = (super::THUMB_SIZE as f64 / w.max(h) as f64).min(1.);
    let w = (w as f64 * scale).round().max(1.) as u32;
    let h = (h as f64 * scale).round().max(1.) as u32;
    let canvas = doc
        .create_element("canvas")?
        .dyn_into::<HtmlCanvasElement>()?;
    canvas.set_width(w);
    canvas.set_height(h);
    let g = canvas
        .get_context("2d")?
        .ok_or(JsValue::NULL)?
        .dyn_into::<CanvasRenderingContext2d>()?;
    g.draw_image_with_html_video_element_and_dw_and_dh(video, 0., 0., w as f64, h as f64)?;
    let pixels = g.get_image_data(0., 0., w as f64, h as f64)?.data();
    Ok(egui::ColorImage::from_rgba_unmultiplied(
        [w as usize, h as usize],
        &pixels.0,
    ))
}

#[cfg(target_arch = "wasm32")]
pub(super) fn request(
    file: &web_sys::File,
    complete: impl FnOnce(Result<egui::ColorImage, String>) + 'static,
) {
    let setup = || {
        let window = web_sys::window()?;
        let doc = window.document()?;
        let video = doc
            .create_element("video")
            .ok()?
            .dyn_into::<HtmlVideoElement>()
            .ok()?;
        let url = Url::create_object_url_with_blob(file).ok()?;
        Some((window, doc, video, url))
    };
    let Some((window, doc, video, url)) = setup() else {
        complete(Err("Video unavailable.".into()));
        return;
    };
    let timer = std::rc::Rc::new(std::cell::Cell::new(0));
    let timeout = timer.clone();
    let finish_window = window.clone();
    let node = video.clone();
    video.set_muted(true);
    video.set_preload("auto");
    video.set_src(&url);
    let finish = Closure::once_into_js(move || {
        finish_window.clear_timeout_with_handle(timeout.get());
        node.set_onloadeddata(None);
        node.set_onerror(None);
        let result = capture(&doc, &node).map_err(|_| "No readable video frame.".to_string());
        let _ = node.remove_attribute("src");
        node.load();
        let _ = Url::revoke_object_url(&url);
        complete(result);
    });
    video.set_onloadeddata(Some(finish.unchecked_ref()));
    video.set_onerror(Some(finish.unchecked_ref()));
    if let Ok(id) =
        window.set_timeout_with_callback_and_timeout_and_arguments_0(finish.unchecked_ref(), 12000)
    {
        timer.set(id);
    }
}
