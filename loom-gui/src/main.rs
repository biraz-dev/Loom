//! Loom GUI entry points for desktop and web.

mod app;
mod archive;
#[cfg(not(target_arch = "wasm32"))]
mod consolidate;
mod convert;
mod icons;
mod images;
#[cfg(not(target_arch = "wasm32"))]
mod recent;
mod store;
mod theme;
mod thumbs;
mod web_images;
mod widgets;

#[cfg(not(target_arch = "wasm32"))]
fn main() -> eframe::Result {
    // `loom-gui <folder>` opens a folder's sequence; `loom-gui a.jpg b.jpg …`
    // opens with those images.
    // With nothing given, reopen the library from last time.
    let mut paths: Vec<std::path::PathBuf> = std::env::args_os().skip(1).map(Into::into).collect();
    if paths.is_empty()
        && let Some(last) = recent::load()
    {
        paths.push(last);
    }
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("Loom")
            .with_inner_size([1400.0, 880.0])
            .with_min_inner_size([900.0, 600.0])
            .with_drag_and_drop(true),
        ..Default::default()
    };
    eframe::run_native(
        "Loom",
        options,
        Box::new(|cc| {
            let mut app = app::LoomApp::new(cc);
            app.open_paths(paths);
            Ok(Box::new(app))
        }),
    )
}

#[cfg(target_arch = "wasm32")]
fn main() {
    use eframe::wasm_bindgen::JsCast as _;

    // A conversion worker reuses the same compiled module without a canvas.
    if web_sys::window().is_none() {
        return;
    }

    wasm_bindgen_futures::spawn_local(async {
        let canvas = web_sys::window()
            .and_then(|w| w.document())
            .and_then(|d| d.get_element_by_id("loom_canvas"))
            .and_then(|e| e.dyn_into::<web_sys::HtmlCanvasElement>().ok())
            .expect("no <canvas id=\"loom_canvas\"> in index.html");

        let result = eframe::WebRunner::new()
            .start(
                canvas,
                eframe::WebOptions::default(),
                Box::new(|cc| Ok(Box::new(app::LoomApp::new(cc)))),
            )
            .await;

        if let Some(loading) = web_sys::window()
            .and_then(|w| w.document())
            .and_then(|d| d.get_element_by_id("loading"))
        {
            match result {
                Ok(()) => loading.remove(),
                Err(e) => loading.set_inner_html(&format!("Loom failed to start: {e:?}")),
            }
        }
    });
}
