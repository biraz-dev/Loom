//! Playback is initiated by a click. The browser hands its original File
//! directly to a video element and revokes its local URL on close.
use super::LoomApp;

impl LoomApp {
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn play_instagram(&self, name: &str) -> Result<(), String> {
        let path = self.path_of(name).filter(|p| p.is_file()).ok_or_else(|| {
            format!(
                "Make or reconnect {} first.",
                crate::app::display_name(name)
            )
        })?;
        crate::app::reveal(&path);
        Ok(())
    }

    #[cfg(target_arch = "wasm32")]
    pub(super) fn play_instagram(&self, name: &str) -> Result<(), String> {
        let file = self
            .instagram
            .clips
            .get(name)
            .and_then(|handle| handle.web_file())
            .ok_or_else(|| format!("Drop {name} again to reconnect the video."))?;
        show(file).map_err(|_| "Could not open the local video player.".into())
    }
}

#[cfg(target_arch = "wasm32")]
fn show(file: &web_sys::File) -> Result<(), eframe::wasm_bindgen::JsValue> {
    use eframe::wasm_bindgen::{JsCast as _, JsValue, closure::Closure};
    use web_sys::{HtmlDialogElement, HtmlMediaElement, Url};
    let doc = web_sys::window()
        .and_then(|window| window.document())
        .ok_or(JsValue::NULL)?;
    let body = doc.body().ok_or(JsValue::NULL)?;
    let dialog = doc
        .create_element("dialog")?
        .dyn_into::<HtmlDialogElement>()?;
    dialog.set_attribute("style","background:#121212;border:0;padding:14px;border-radius:16px;color:white;box-shadow:0 0 0 120vmax #000a")?;
    dialog.set_inner_html(r#"<video playsinline controls autoplay loop style="display:block;max-width:80vw;max-height:78vh;border-radius:6px"></video>
    <form method="dialog" style="text-align:center"><button style="margin-top:10px;border:0;background:#333;padding:9px 25px;border-radius:30px;color:white;font:15px system-ui">Close</button></form>"#);
    let video = dialog
        .query_selector("video")?
        .ok_or(JsValue::NULL)?
        .dyn_into::<HtmlMediaElement>()?;
    body.append_child(&dialog)?;
    if let Err(e) = dialog.show_modal() {
        dialog.remove();
        return Err(e);
    }
    let url = match Url::create_object_url_with_blob(file) {
        Ok(url) => url,
        Err(e) => {
            dialog.remove();
            return Err(e);
        }
    };
    video.set_src(&url);
    let node = dialog.clone();
    let cleanup = Closure::once_into_js(move || {
        let _ = video.pause();
        let _ = video.remove_attribute("src");
        video.load();
        node.remove();
        let _ = Url::revoke_object_url(&url);
    });
    dialog.set_onclose(Some(cleanup.unchecked_ref()));
    Ok(())
}

impl super::Editor {
    pub(super) fn request_video(&mut self, _ctx: &eframe::egui::Context) {
        self.show_tab(super::ProfileTab::Reels);
        self.view.focus_controls = true;
        #[cfg(target_arch = "wasm32")]
        {
            use eframe::wasm_bindgen::JsCast as _;
            if let Some(picker) = web_sys::window()
                .and_then(|win| win.document())
                .and_then(|doc| doc.get_element_by_id("loom-videos"))
                .and_then(|input| input.dyn_into::<web_sys::HtmlElement>().ok())
            {
                picker.click();
            } else {
                self.view.message = "Drop an MP4 or MOV here.".into();
            }
        }
        #[cfg(target_os = "linux")]
        if self.video_picker.is_none() {
            let (tx, rx) = std::sync::mpsc::channel();
            self.video_picker = Some(rx);
            let ctx = _ctx.clone();
            std::thread::spawn(move || {
                let result = std::process::Command::new("zenity")
                    .args([
                        "--file-selection",
                        "--multiple",
                        "--separator=\n",
                        "--title=Choose Reels",
                        "--file-filter=Videos | *.[mM][pP]4 *.[mM][oO][vV]",
                    ])
                    .output();
                let files = match result {
                    Ok(result) if result.status.success() => {
                        Ok(String::from_utf8_lossy(&result.stdout)
                            .lines()
                            .filter(|p| std::path::Path::new(p).is_file())
                            .map(str::to_owned)
                            .collect())
                    }
                    Ok(result) if result.status.code() == Some(1) => Ok(Vec::new()),
                    _ => Err("File chooser unavailable. Drop an MP4 or MOV here.".to_string()),
                };
                let _ = tx.send(files);
                ctx.request_repaint();
            });
        }
        #[cfg(not(any(target_os = "linux", target_arch = "wasm32")))]
        {
            self.view.message = "Drop an MP4 or MOV here.".into();
        }
    }
}

#[cfg(target_os = "linux")]
impl LoomApp {
    pub(super) fn video_selection(&mut self) {
        let Some(rx) = &self.instagram.video_picker else {
            return;
        };
        let message = match rx.try_recv() {
            Ok(Ok(files)) => {
                // Resolve names exactly like a file drop, including movies inside the library.
                let names: Vec<_> = files
                    .iter()
                    .map(|file| self.library_name(std::path::Path::new(file)))
                    .collect();
                self.instagram.drop_media(&[], &names)
            }
            Ok(Err(e)) => e,
            Err(std::sync::mpsc::TryRecvError::Empty) => return,
            Err(_) => "File chooser closed.".into(),
        };
        self.instagram.video_picker = None;
        self.instagram.view.message = message;
    }
}
