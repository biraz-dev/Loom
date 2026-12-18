//! The Loom window, laid out after the design mockup:
//!
//! - a sidebar with the sequences (newest first), the library (Inbox,
//!   Unplaced) and a card showing how full the current page is;
//! - a top bar with the title, Grid / Flip, Select and a view menu;
//! - the grid of tiles (or one image at a time in Flip);
//! - a floating bar for whatever is selected.
//!
//! Everything saves itself; the file format is never shown.

mod convert;
mod details;
mod flip;
mod grid;
mod import;
mod instagram;
mod overlays;
mod reels;
mod sidebar;
mod topbar;
mod website;

use crate::images::Images;
use crate::store::{self, Store};
use crate::theme::{self, BG, PANEL};
use crate::thumbs::Source;
use eframe::egui::{self, Frame, Key, Margin, Rect, Vec2};
use loom_core::photo::is_image;
use loom_core::site::{FontSource, Site};
use loom_core::{Entry, Library, ListId, PAGE_SIZE, page_count, page_range};
use std::collections::HashSet;
use std::ops::Range;

/// Wait this long after a change before saving.
pub(crate) const SAVE_DELAY: f64 = 0.8;
/// Grid scale limits (1.0 = five across).
pub(crate) const MIN_SCALE: f32 = 0.3;
pub(crate) const MAX_SCALE: f32 = 4.0;
/// Each step of "Zoom in" / "Zoom out".
pub(crate) const ZOOM_STEP: f32 = 1.25;
const TOAST_SECONDS: f64 = 2.8;
/// Space left and right of the main area, and between the top bar and it.
pub(crate) const MAIN_MARGIN: i8 = 22;
pub(crate) const TOP_BAR_GAP: i8 = 18;

/// What the main area shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Screen {
    /// A sequence, the Inbox or Unplaced.
    Library,
    /// The website settings.
    Website,
    /// A visual plan independent of the website sequences.
    Instagram,
    /// A reel, or the list of them.
    Reels,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mode {
    Grid,
    Flip,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TileShape {
    Portrait,
    Square,
    Original,
}

impl TileShape {
    pub(crate) const ALL: [TileShape; 3] =
        [TileShape::Portrait, TileShape::Square, TileShape::Original];

    pub(crate) fn label(self) -> &'static str {
        match self {
            TileShape::Portrait => "Uniform 4:5",
            TileShape::Square => "Uniform 1:1",
            TileShape::Original => "Original shape",
        }
    }
}

/// Tiles being moved by hand.
pub(crate) struct Drag {
    /// The tile in hand.
    pub name: String,
    /// Everything moving with it, in sequence order (just `name` when an
    /// unselected tile is dragged; the whole selection otherwise).
    pub names: Vec<String>,
    /// Where the pointer grabbed the tile, from its top-left corner.
    pub grab: Vec2,
    pub size: Vec2,
}

/// Selecting by sweeping: a marquee box, or painting across tiles.
pub(crate) struct Sweep {
    pub kind: SweepKind,
    pub op: SelectOp,
    /// The selection when the sweep began.
    pub base: Vec<String>,
    /// Where it began and where the pointer was last, in grid coordinates
    /// (so it keeps working while the grid scrolls).
    pub start: Vec2,
    pub last: Vec2,
    /// Tiles painted over so far.
    pub painted: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SweepKind {
    Marquee,
    Paint,
}

/// What a sweep does to the selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SelectOp {
    /// Select exactly what's swept.
    Replace,
    /// Add what's swept (Shift, or Select mode).
    Add,
    /// Unselect what's swept (⌘/Ctrl).
    Remove,
}

impl SelectOp {
    pub(crate) fn apply(self, base: &[String], swept: &[String]) -> Vec<String> {
        match self {
            SelectOp::Replace => swept.to_vec(),
            SelectOp::Add => {
                let mut selected: HashSet<_> = base.iter().collect();
                let mut out = base.to_vec();
                out.extend(swept.iter().filter(|s| selected.insert(s)).cloned());
                out
            }
            SelectOp::Remove => {
                let remove: HashSet<_> = swept.iter().collect();
                base.iter()
                    .filter(|b| !remove.contains(b))
                    .cloned()
                    .collect()
            }
        }
    }
}

/// Desktop: the Consolidate window, from choosing to done.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) enum Consolidating {
    Setup {
        /// Destination folder, as typed.
        to: String,
        /// The library folder is already a consolidated library: bring
        /// outside images into it rather than making a new one.
        in_place: bool,
        web: bool,
        format: loom_core::photo::WebFormat,
        error: Option<String>,
        stats: Stats,
    },
    Running {
        task: crate::consolidate::Task,
        stage: crate::consolidate::Stage,
        done: usize,
        total: usize,
        item: String,
        stopping: bool,
    },
    Finished {
        title: String,
        body: String,
        folder: Option<std::path::PathBuf>,
    },
}

/// What Consolidate would do, shown before it starts.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Default)]
pub(crate) struct Stats {
    pub images: usize,
    pub to_copy: usize,
    pub kept: usize,
    pub missing: usize,
    pub bytes: u64,
    pub on_pages: usize,
}

/// The website's font file, as loaded for the Website page.
pub(crate) struct SiteFont {
    /// Which file, in which library: it loads again when either changes.
    pub key: String,
    /// What the file is, or why Loom can't use it.
    pub info: Result<loom_core::font::FontInfo, String>,
    /// Size of the file, in bytes.
    pub size: usize,
    /// Installed as the preview's font (only TrueType and OpenType files;
    /// Loom can't unpack the web wrappers).
    pub drawn: bool,
}

/// A font file dropped in the browser, read once the browser hands it over.
#[cfg(target_arch = "wasm32")]
type FontDrop = (String, Result<Vec<u8>, String>);

/// The Renamer: a sequence's naming rule, being edited.
pub(crate) struct NamingDialog {
    pub sequence: String,
    pub rule: String,
}

/// The plain text files Loom keeps for a library.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SavedFile {
    Library,
    Site,
    Instagram,
}

impl SavedFile {
    pub(crate) fn name(self) -> &'static str {
        match self {
            SavedFile::Library => store::LIBRARY_FILE,
            SavedFile::Site => loom_core::site::SITE_FILE,
            SavedFile::Instagram => loom_core::instagram::FILE,
        }
    }
}

pub(crate) enum Dialog {
    /// A saved file changed outside Loom while Loom had unsaved changes to
    /// it too: which should stay?
    Changed(SavedFile),
    NewSequence {
        text: String,
        error: Option<String>,
    },
    Rename {
        old: String,
        text: String,
        error: Option<String>,
    },
    Delete {
        name: String,
    },
    DeleteReel {
        name: String,
    },
}

pub struct LoomApp {
    pub(crate) lib: Library,
    pub(crate) images: Images,

    // Where we are.
    pub(crate) screen: Screen,
    pub(crate) view: ListId,
    pub(crate) page: usize,
    pub(crate) history: Vec<(ListId, usize)>,
    pub(crate) mode: Mode,
    pub(crate) flip_at: usize,

    // Selection and editing.
    pub(crate) selection: Vec<String>,
    pub(crate) select_mode: bool,
    pub(crate) details_open: bool,
    /// (image, year as typed) so half-typed years aren't lost.
    pub(crate) year_edit: Option<(String, String)>,
    pub(crate) drag: Option<Drag>,
    pub(crate) sweep: Option<Sweep>,
    /// The last tile clicked: Shift-click selects from here.
    pub(crate) anchor: Option<String>,

    // View options (the ··· menu).
    pub(crate) show_numbers: bool,
    pub(crate) show_titles: bool,
    pub(crate) show_years: bool,
    pub(crate) shape: TileShape,
    /// Grid tile size: 1.0 is five across, as in the design.
    pub(crate) scale: f32,
    /// Where to scroll the grid next frame (keeps the picture under the
    /// pointer in place while zooming).
    pub(crate) pending_scroll: Option<f32>,
    /// A grid size asked for by a key or the menu, applied (anchored) by
    /// the grid on its next frame.
    pub(crate) scale_target: Option<f32>,
    /// Flip close-up: 1.0 fits the picture; more zooms in.
    pub(crate) flip_zoom: f32,
    pub(crate) flip_pan: Vec2,
    /// Which picture the close-up belongs to (it resets when you flip).
    pub(crate) flip_zoom_at: usize,

    // Chrome.
    pub(crate) sidebar_open: bool,
    pub(crate) sequences_open: bool,
    pub(crate) menu_open: bool,
    pub(crate) grid_options_open: bool,
    pub(crate) menu_button: Rect,
    pub(crate) move_menu_open: bool,
    pub(crate) move_button: Rect,
    pub(crate) action_rect: Rect,
    pub(crate) dialog: Option<Dialog>,
    pub(crate) naming: Option<NamingDialog>,
    pub(crate) library_menu_open: bool,
    pub(crate) library_button: Rect,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) consolidating: Option<Consolidating>,
    pub(crate) toast: Option<(String, f64)>,
    /// Sidebar rows an image can be dragged onto, refreshed every frame.
    pub(crate) drop_targets: Vec<(Rect, ListId)>,
    pub(crate) scroll_to: Option<String>,
    /// The area right of the sidebar, for placing floating bars.
    pub(crate) main_rect: Rect,

    // The website settings, and their colours as typed.
    pub(crate) site: Site,
    icon_picker: website::IconPicker,
    web_export: website::WebExport,
    pub(crate) site_dirty: bool,
    pub(crate) site_hex: [String; 3],
    web_preview: website::Preview,
    /// The website's font file, once loaded.
    pub(crate) site_font: Option<SiteFont>,
    /// A font that couldn't be kept with the library, used for this visit.
    pub(crate) font_in_memory: Option<(String, Vec<u8>)>,
    #[cfg(target_arch = "wasm32")]
    pub(crate) font_drops: (
        std::sync::mpsc::Sender<FontDrop>,
        std::sync::mpsc::Receiver<FontDrop>,
    ),

    checking: Option<import::Checking>,
    converting: Option<convert::Dialog>,
    pub(crate) instagram: instagram::Editor,

    // Reels.
    pub(crate) reel: Option<reels::ReelView>,
    pub(crate) reel_names: Vec<String>,
    pub(crate) reels_open: bool,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) making: Option<reels::Making>,
    /// Whether ffmpeg is installed, once asked.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) ffmpeg: Option<bool>,

    // Saving.
    pub(crate) store: Option<Store>,
    pub(crate) dirty: bool,
    pub(crate) changed_at: Option<f64>,
    pub(crate) problem: Option<String>,
    /// Why site.loom can't be read (the reason, as the parser says it);
    /// while set, it is never written over.
    pub(crate) site_problem: Option<String>,
    /// Fingerprints of library.loom and site.loom as Loom last read or
    /// wrote them, to notice changes made elsewhere.
    pub(crate) library_seen: Option<u64>,
    pub(crate) site_seen: Option<u64>,
    /// The window had focus last frame (coming back means a look at the
    /// files, in case they were changed elsewhere).
    pub(crate) focused: bool,
    pub(crate) this_year: i32,
}

impl LoomApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::apply(&cc.egui_ctx);
        theme::install_fonts(&cc.egui_ctx, None);
        // ⌘/Ctrl + and − scale the pictures, not the whole interface.
        cc.egui_ctx.options_mut(|o| o.zoom_with_keyboard = false);
        let mut app = Self {
            lib: Library::default(),
            images: Images::new(&cc.egui_ctx),
            screen: Screen::Library,
            view: ListId::Inbox,
            page: 0,
            history: Vec::new(),
            mode: Mode::Grid,
            flip_at: 0,
            selection: Vec::new(),
            select_mode: false,
            details_open: false,
            year_edit: None,
            drag: None,
            sweep: None,
            anchor: None,
            show_numbers: true,
            show_titles: false,
            show_years: false,
            shape: TileShape::Portrait,
            scale: 1.0,
            pending_scroll: None,
            scale_target: None,
            flip_zoom: 1.0,
            flip_pan: Vec2::ZERO,
            flip_zoom_at: 0,
            sidebar_open: true,
            sequences_open: true,
            menu_open: false,
            grid_options_open: false,
            menu_button: Rect::NOTHING,
            move_menu_open: false,
            move_button: Rect::NOTHING,
            action_rect: Rect::NOTHING,
            dialog: None,
            naming: None,
            library_menu_open: false,
            library_button: Rect::NOTHING,
            #[cfg(not(target_arch = "wasm32"))]
            consolidating: None,
            toast: None,
            drop_targets: Vec::new(),
            scroll_to: None,
            main_rect: Rect::NOTHING,
            site: Site::default(),
            icon_picker: Default::default(),
            web_export: Default::default(),
            site_dirty: false,
            site_hex: Default::default(),
            web_preview: Default::default(),
            site_font: None,
            font_in_memory: None,
            #[cfg(target_arch = "wasm32")]
            font_drops: std::sync::mpsc::channel(),
            checking: None,
            converting: None,
            instagram: instagram::Editor::default(),
            reel: None,
            reel_names: Vec::new(),
            reels_open: true,
            #[cfg(not(target_arch = "wasm32"))]
            making: None,
            #[cfg(not(target_arch = "wasm32"))]
            ffmpeg: None,
            store: None,
            dirty: false,
            changed_at: None,
            problem: None,
            site_problem: None,
            library_seen: None,
            site_seen: None,
            focused: true,
            this_year: store::this_year(),
        };
        #[cfg(target_arch = "wasm32")]
        {
            app.attach_store(Store);
            match web_sys::window()
                .and_then(|w| w.location().hash().ok())
                .as_deref()
            {
                Some("#instagram" | "#marquee") => app.open_instagram(),
                Some("#website") => app.open_website(),
                _ => {}
            }
        }
        app.ensure_sequence();
        app.view = app.default_view();
        app
    }

    // ----- where we are -------------------------------------------------

    fn default_view(&self) -> ListId {
        self.lib
            .current()
            .map(|n| ListId::Sequence(n.to_string()))
            .unwrap_or(ListId::Inbox)
    }

    /// Start with one sequence for this year, so there's somewhere to put work.
    fn ensure_sequence(&mut self) {
        if self.lib.sequences.is_empty() {
            let _ = self.lib.add_sequence(&self.this_year.to_string());
        }
    }

    pub(crate) fn view_entries(&self) -> &[Entry] {
        self.lib.list(&self.view).unwrap_or(&[])
    }

    pub(crate) fn is_sequence(&self) -> bool {
        matches!(self.view, ListId::Sequence(_))
    }

    pub(crate) fn pages(&self) -> usize {
        page_count(self.view_entries().len())
    }

    pub(crate) fn page_range(&self) -> Range<usize> {
        page_range(self.page.min(self.pages() - 1), self.view_entries().len())
    }

    pub(crate) fn go(&mut self, to: ListId) {
        self.screen = Screen::Library;
        if to == self.view {
            return;
        }
        self.history.push((self.view.clone(), self.page));
        if self.history.len() > 50 {
            self.history.remove(0);
        }
        self.view = to;
        self.page = 0;
        self.flip_at = 0;
        self.clear_selection();
    }

    pub(crate) fn back(&mut self) {
        while let Some((view, page)) = self.history.pop() {
            if self.lib.list(&view).is_some() {
                self.view = view;
                self.page = page;
                self.flip_at = page * PAGE_SIZE;
                self.clear_selection();
                return;
            }
        }
    }

    /// Show the website settings.
    pub(crate) fn open_website(&mut self) {
        self.screen = Screen::Website;
        self.web_preview.enter(&self.lib, &self.view, self.page);
        self.clear_selection();
        self.menu_open = false;
        self.select_mode = false;
    }

    /// The website settings changed: save them soon.
    pub(crate) fn site_changed(&mut self) {
        self.site_dirty = true;
    }

    /// Load the website's font file when it (or the library) changes, and
    /// draw the preview with it if Loom can.
    fn sync_site_font(&mut self, ctx: &egui::Context) {
        let file = self.site.font_file.clone();
        let wanted = (!file.is_empty()).then(|| format!("{}|{file}", self.store_key()));
        if wanted == self.site_font.as_ref().map(|f| f.key.clone()) {
            return;
        }
        let was_drawn = self.site_font.as_ref().is_some_and(|f| f.drawn);
        let mut draw = None;
        self.site_font = wanted.map(|key| match self.read_font(&file) {
            Ok(bytes) => {
                let size = bytes.len();
                let info = loom_core::font::inspect(&bytes)
                    .map_err(|p| format!("Loom can't use this file: {p}."));
                let drawn = info.as_ref().is_ok_and(|i| i.kind.is_plain());
                if drawn {
                    draw = Some(bytes);
                }
                SiteFont {
                    key,
                    info,
                    size,
                    drawn,
                }
            }
            Err(_) => SiteFont {
                key,
                info: Err("Loom can't find this file. Drop it on Loom again.".into()),
                size: 0,
                drawn: false,
            },
        });
        if draw.is_some() || was_drawn {
            theme::install_fonts(ctx, draw);
        }
    }

    /// Which library fonts are read from.
    fn store_key(&self) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        return self
            .store
            .as_ref()
            .map(|s| s.folder.to_string_lossy().into_owned())
            .unwrap_or_default();
        #[cfg(target_arch = "wasm32")]
        "browser".into()
    }

    fn read_font(&self, path: &str) -> Result<Vec<u8>, String> {
        if let Some((p, bytes)) = &self.font_in_memory
            && p == path
        {
            return Ok(bytes.clone());
        }
        let store = self.store.as_ref().ok_or("no library yet")?;
        store::load_font(store, path)
    }

    /// A font file was dropped on Loom: keep it with the library, make it
    /// the website's font, and show the Website page.
    pub(crate) fn add_font_file(&mut self, ctx: &egui::Context, file_name: &str, bytes: Vec<u8>) {
        let info = match loom_core::font::inspect(&bytes) {
            Ok(info) => info,
            Err(problem) => {
                self.toast(ctx, format!("Couldn't use {file_name}: {problem}."));
                return;
            }
        };
        #[cfg(not(target_arch = "wasm32"))]
        if self.store.is_none() && self.problem.is_none() {
            self.attach_folder(crate::recent::default_home(), false);
        }
        let saved = match &mut self.store {
            Some(store) => store::save_font(store, file_name, &bytes),
            None => Err("there's no library to keep it in".into()),
        };
        let name = info
            .family
            .clone()
            .unwrap_or_else(|| name_from_file(file_name));
        let message = match saved {
            Ok(path) => {
                self.site.font_file = path;
                self.font_in_memory = None;
                format!("Font added: {name}")
            }
            Err(e) => {
                // No room for it (the browser's storage is small): use it
                // until Loom closes.
                let path = format!("{}/{file_name}", store::FONTS_FOLDER);
                self.site.font_file = path.clone();
                self.font_in_memory = Some((path, bytes));
                format!("Using {name} for now, but it couldn't be kept: {e}")
            }
        };
        self.site.font_source = FontSource::File;
        self.site.font_name = name;
        self.site_changed();
        self.site_font = None; // load it afresh, even if the name is the same
        self.open_website();
        self.toast(ctx, message);
    }

    /// Web: font files the browser has finished reading.
    #[cfg(target_arch = "wasm32")]
    fn take_font_drops(&mut self, ctx: &egui::Context) {
        while let Ok((name, bytes)) = self.font_drops.1.try_recv() {
            match bytes {
                Ok(bytes) => self.add_font_file(ctx, &name, bytes),
                Err(e) => self.toast(ctx, format!("Couldn't read {name}: {e}")),
            }
        }
    }

    pub(crate) fn set_page(&mut self, page: usize) {
        self.page = page.min(self.pages() - 1);
        self.flip_at = self.page * PAGE_SIZE;
    }

    pub(crate) fn set_mode(&mut self, mode: Mode) {
        if mode == self.mode {
            return;
        }
        match mode {
            Mode::Flip => {
                let entries = self.view_entries();
                self.flip_at = self
                    .selection
                    .first()
                    .and_then(|s| entries.iter().position(|e| &e.filename == s))
                    .unwrap_or(self.page_range().start);
                self.details_open = false;
                self.select_mode = false;
            }
            Mode::Grid => {
                if let Some(e) = self.view_entries().get(self.flip_at) {
                    let name = e.filename.clone();
                    self.page = self.flip_at / PAGE_SIZE;
                    self.selection = vec![name.clone()];
                    self.scroll_to = Some(name);
                }
            }
        }
        self.menu_open = false;
        self.mode = mode;
    }

    /// Zoom by a factor: the grid tiles, or the picture in Flip.
    pub(crate) fn zoom_by(&mut self, factor: f32) {
        match self.mode {
            Mode::Grid => {
                let from = self.scale_target.unwrap_or(self.scale);
                self.scale_target = Some((from * factor).clamp(MIN_SCALE, MAX_SCALE));
            }
            Mode::Flip => {
                self.flip_zoom = (self.flip_zoom * factor).clamp(1.0, flip::MAX_ZOOM);
                if self.flip_zoom == 1.0 {
                    self.flip_pan = Vec2::ZERO;
                }
            }
        }
    }

    /// Back to the default size (the F key).
    pub(crate) fn reset_zoom(&mut self) {
        match self.mode {
            Mode::Grid => self.scale_target = Some(1.0),
            Mode::Flip => {
                self.flip_zoom = 1.0;
                self.flip_pan = Vec2::ZERO;
            }
        }
    }

    pub(crate) fn can_zoom(&self, factor: f32) -> bool {
        match self.mode {
            Mode::Grid if factor > 1.0 => self.scale < MAX_SCALE,
            Mode::Grid => self.scale > MIN_SCALE,
            Mode::Flip if factor > 1.0 => self.flip_zoom < flip::MAX_ZOOM,
            Mode::Flip => self.flip_zoom > 1.0,
        }
    }

    /// A window that takes over (Consolidate, the Renamer) is open.
    pub(crate) fn busy(&self) -> bool {
        if self.checking.is_some() || self.converting.is_some() {
            return true;
        }
        #[cfg(not(target_arch = "wasm32"))]
        return self.consolidating.is_some() || self.naming.is_some();
        #[cfg(target_arch = "wasm32")]
        self.naming.is_some()
    }

    /// Open the Renamer for a sequence.
    pub(crate) fn open_naming(&mut self, sequence: &str) {
        let rule = self
            .lib
            .naming(&ListId::Sequence(sequence.to_string()))
            .to_string();
        self.menu_open = false;
        self.naming = Some(NamingDialog {
            sequence: sequence.to_string(),
            rule,
        });
    }

    /// Save the rule; on desktop, also rename the masters already in the
    /// library to follow it.
    pub(crate) fn save_naming(&mut self, ctx: &egui::Context, rename_files: bool) {
        let Some(dialog) = self.naming.take() else {
            return;
        };
        if self
            .lib
            .set_naming(&dialog.sequence, Some(&dialog.rule))
            .is_err()
        {
            self.naming = Some(dialog); // the window shows what's wrong
            return;
        }
        self.changed();
        #[allow(unused_mut)] // only changed on desktop, where files are renamed
        let mut message = format!("Naming rule saved for {}", dialog.sequence);
        #[cfg(not(target_arch = "wasm32"))]
        if rename_files && let Some(folder) = self.store.as_ref().map(|s| s.folder.clone()) {
            let plan = loom_core::consolidate::rename_plan(&self.lib, &dialog.sequence);
            if !plan.is_empty() {
                if !self.flush() {
                    self.toast(ctx, "Resolve the unsaved changes before renaming pictures.");
                    return;
                }
                let out = crate::consolidate::rename_masters(&folder, &plan);
                self.images.rename(
                    out.done
                        .iter()
                        .map(|(old, new)| {
                            (old.clone(), new.clone(), Source::Path(folder.join(new)))
                        })
                        .collect(),
                );
                self.lib = loom_core::consolidate::renamed(&self.lib, &out.done);
                let reels_failed = self.carry_reels(&folder, &out.done);
                self.instagram.follow(&out.done);
                self.selection.clear();
                self.changed();
                self.flush();
                message = format!("Renamed {} in {}", files(out.done.len()), dialog.sequence);
                if out.failed > 0 {
                    message += &format!(" · {} couldn't be renamed", files(out.failed));
                }
                if reels_failed > 0 {
                    message += &format!(" · Couldn't update {} in Reels", files(reels_failed));
                }
            }
        }
        #[cfg(target_arch = "wasm32")]
        let _ = rename_files;
        self.toast(ctx, message);
    }

    pub(crate) fn is_default_zoom(&self) -> bool {
        match self.mode {
            Mode::Grid => self.scale == 1.0,
            Mode::Flip => self.flip_zoom == 1.0,
        }
    }

    fn keep_view_valid(&mut self) {
        if self.lib.list(&self.view).is_none() {
            self.view = self.default_view();
            self.page = 0;
        }
        self.page = self.page.min(self.pages() - 1);
        let entries = self.lib.list(&self.view).unwrap_or(&[]);
        if self.selection.len() > 8 {
            let present: HashSet<_> = entries.iter().map(|e| &e.filename).collect();
            self.selection.retain(|s| present.contains(s));
        } else {
            self.selection
                .retain(|s| entries.iter().any(|e| &e.filename == s));
        }
        if self.selection.len() != 1 {
            self.details_open = false;
        }
    }

    // ----- changes ------------------------------------------------------

    pub(crate) fn changed(&mut self) {
        self.dirty = true;
    }

    pub(crate) fn clear_selection(&mut self) {
        self.selection.clear();
        self.details_open = false;
        self.move_menu_open = false;
    }

    pub(crate) fn toast(&mut self, ctx: &egui::Context, message: impl Into<String>) {
        let until = ctx.input(|i| i.time) + TOAST_SECONDS;
        self.toast = Some((message.into(), until));
    }

    /// Selected images in the order they appear.
    pub(crate) fn selection_in_order(&self) -> Vec<String> {
        let selected: HashSet<_> = self.selection.iter().collect();
        self.view_entries()
            .iter()
            .filter(|e| selected.contains(&e.filename))
            .map(|e| e.filename.clone())
            .collect()
    }

    /// Move the selection to the start of a page (newest first).
    pub(crate) fn move_selection(&mut self, ctx: &egui::Context, to: ListId, page: usize) {
        let names = self.selection_in_order();
        let moved = self.lib.move_to_page(&names, &to, page);
        self.clear_selection();
        if moved > 0 {
            self.changed();
            self.toast(ctx, format!("Moved {} to {}", count(moved), to.label()));
        }
    }

    /// Off a sequence (or the inbox) into Unplaced; from Unplaced, out of
    /// Loom altogether. Image files are never touched.
    pub(crate) fn remove_selection(&mut self, ctx: &egui::Context) {
        let names = self.selection_in_order();
        let message = if self.view == ListId::Unplaced {
            let n = self.lib.forget(&names);
            for name in &names {
                self.images.forget(name);
            }
            format!("Removed {} from Loom. The files are untouched.", count(n))
        } else {
            let n = self.lib.move_to(&names, &ListId::Unplaced, 0);
            format!("Moved {} to Unplaced", count(n))
        };
        self.clear_selection();
        self.changed();
        self.toast(ctx, message);
    }

    // ----- bringing images in --------------------------------------------

    /// New images go to the start of the page being looked at.
    fn accept_dropped_files(&mut self, ctx: &egui::Context) {
        let dropped = ctx.input_mut(|i| std::mem::take(&mut i.raw.dropped_files));
        if dropped.is_empty() {
            return;
        }
        // Consolidate works from a snapshot. Imports or a library switch
        // behind the modal would be lost when that snapshot comes back.
        if self.busy() || self.dialog.is_some() {
            self.toast(ctx, "Close the dialog first, then drop the files again.");
            return;
        }
        let on_instagram = self.screen == Screen::Instagram;
        let mut movies = Vec::new();
        let mut incoming: Vec<(String, Source)> = Vec::new();
        #[allow(unused_mut)] // only counted on desktop
        let mut not_images = 0;
        #[cfg(not(target_arch = "wasm32"))]
        {
            let mut paths = Vec::new();
            for file in &dropped {
                let path = file.path().to_path_buf();
                if is_font(&path) {
                    // A font: the website's type.
                    let name = display_name(&path.to_string_lossy()).to_string();
                    match std::fs::read(&path) {
                        Ok(bytes) => self.add_font_file(ctx, &name, bytes),
                        Err(e) => self.toast(ctx, format!("Couldn't read {name}: {e}")),
                    }
                    continue;
                }
                if on_instagram && loom_core::instagram::valid_video(&path.to_string_lossy()) {
                    movies.push(self.library_name(&path));
                    continue;
                }
                if path.is_dir() && path.join(store::LIBRARY_FILE).is_file() {
                    // A Loom library: open it instead.
                    self.open_library(ctx, path);
                    return;
                }
                // A dropped folder brings in the images inside it.
                if path.is_dir() {
                    paths.extend(image_files(&path));
                } else if is_image(&path) {
                    paths.push(path);
                } else {
                    not_images += 1;
                }
            }
            if self.store.is_none() && self.problem.is_none() && !paths.is_empty() {
                self.attach_folder(crate::recent::default_home(), false);
            }
            for p in paths {
                incoming.push((self.library_name(&p), Source::Path(p)));
            }
        }
        #[cfg(target_arch = "wasm32")]
        for file in &dropped {
            let path = file.path();
            let Some(name) = path.file_name().map(|n| n.to_string_lossy().into_owned()) else {
                continue;
            };
            if is_font(path) {
                // Browsers hand files over in their own time.
                let (file, tx, ctx) = (file.clone(), self.font_drops.0.clone(), ctx.clone());
                wasm_bindgen_futures::spawn_local(async move {
                    let _ = tx.send((name, file.bytes_async().await));
                    ctx.request_repaint();
                });
                continue;
            }
            if on_instagram && loom_core::instagram::valid_video(&name) {
                self.instagram.cache_clip(&name, file.clone());
                self.images.set_source(&name, Source::File(file.clone()));
                movies.push(name);
            } else if is_image(path) {
                incoming.push((name, Source::File(file.clone())));
            } else {
                not_images += 1;
            }
        }

        self.check_copies(
            ctx,
            import::DropBatch {
                incoming,
                movies,
                not_images,
            },
        );
    }

    fn import_batch(&mut self, ctx: &egui::Context, batch: import::DropBatch, linked: usize) {
        let import::DropBatch {
            incoming,
            movies,
            not_images,
        } = batch;
        let on_instagram = self.screen == Screen::Instagram;
        let destination = if on_instagram {
            ListId::Inbox
        } else {
            self.view.clone()
        };
        let at = if on_instagram {
            0
        } else {
            self.page_range().start
        };
        let mut names = Vec::new();
        let mut additions = Vec::new();
        let mut batch = HashSet::with_capacity(incoming.len());
        let known = import::membership(&self.lib, incoming.len());
        let (mut found, mut already) = (0, 0);
        for (name, source) in &incoming {
            // A photo and a folder containing it can arrive together.
            if !batch.insert(name) {
                already += 1;
                continue;
            }
            let exists = known(name);
            let available = self.images.has_picture(name);
            // Reconnecting originals in the browser must not turn old
            // covers, slides or removed photos into new posts.
            let reconnecting = cfg!(target_arch = "wasm32") && exists && !available;
            if on_instagram && (!movies.is_empty() || self.instagram.use_drop(name, reconnecting)) {
                names.push(name.clone());
            }
            if exists && available {
                already += 1;
                continue;
            }
            if exists {
                found += 1;
            } else {
                additions.push(Entry::new(name));
            }
            self.images.set_source(name, source.clone());
        }
        drop(known);
        let added = self.lib.insert_many(&destination, at, additions);
        if added > 0 {
            self.changed();
        }
        if on_instagram && (!names.is_empty() || !movies.is_empty()) {
            let message = self.instagram.drop_media(&names, &movies);
            if !message.is_empty() {
                self.toast(ctx, message)
            }
            return;
        }
        let mut parts = Vec::new();
        if added > 0 {
            parts.push(format!("Added {} to {}", count(added), destination.label()));
        }
        if found > 0 {
            parts.push(format!("Found {}", count(found)));
        }
        if already > 0 {
            parts.push(format!("{} already here", count(already)));
        }
        if linked > 0 {
            parts.push(if linked == 1 {
                "1 copy already linked".into()
            } else {
                format!("{linked} copies already linked")
            });
        }
        if not_images > 0 {
            parts.push(format!("{not_images} not an image"));
        }
        if !parts.is_empty() {
            self.toast(ctx, parts.join(" · "));
        }
    }

    /// Desktop: how an image is named in the library. Inside the library
    /// folder, by its path from there; anywhere else, by its full path, so
    /// Loom can find it again (and Consolidate can copy it in).
    #[cfg(not(target_arch = "wasm32"))]
    fn library_name(&self, path: &std::path::Path) -> String {
        if let Some(store) = &self.store {
            let inside = |p: &std::path::Path| {
                let rel = p.strip_prefix(&store.folder).ok()?;
                let parts: Vec<String> = rel
                    .components()
                    .map(|c| c.as_os_str().to_string_lossy().into_owned())
                    .collect();
                Some(parts.join("/"))
            };
            // The path as given usually does; only ask the system for the
            // real path (a slower call) when it doesn't.
            if let Some(name) = inside(path).or_else(|| {
                std::fs::canonicalize(path)
                    .ok()
                    .and_then(|real| inside(&real))
            }) {
                return name;
            }
        }
        // Launch arguments can be relative to the shell. They must keep
        // pointing at the same photo when reopened from a different cwd.
        std::path::absolute(path)
            .unwrap_or_else(|_| path.to_path_buf())
            .to_string_lossy()
            .into_owned()
    }

    /// Desktop: where an image named in the library is on disk.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn path_of(&self, name: &str) -> Option<std::path::PathBuf> {
        let p = std::path::Path::new(name);
        if p.is_absolute() {
            Some(p.to_path_buf())
        } else {
            self.store.as_ref().map(|s| s.folder.join(p))
        }
    }

    /// Changes waiting to be saved (website settings that can't be read
    /// don't count: they can't be saved, and the Website page says so).
    fn unsaved(&self) -> bool {
        self.dirty || (self.site_dirty && self.site_problem.is_none()) || self.instagram.unsaved()
    }

    /// Save now. A file that changed outside Loom is never written over:
    /// that asks first. Returns true if nothing is left unsaved.
    pub(crate) fn flush(&mut self) -> bool {
        let reel_saved = self.save_reel();
        let Some(store) = self.store.as_mut() else {
            return reel_saved;
        };
        let mut failed = None;
        let mut ask = None;
        let asking = match self.dialog {
            Some(Dialog::Changed(file)) => Some(file),
            _ => None,
        };
        if self.dirty && asking != Some(SavedFile::Library) {
            match store::read(store, store::LIBRARY_FILE) {
                Ok(Some(text)) if store::fingerprint(Some(&text)) != self.library_seen => {
                    ask = Some(SavedFile::Library);
                }
                Ok(_) => match store::save(store, &self.lib) {
                    Ok(seen) => {
                        self.library_seen = seen;
                        self.dirty = false;
                    }
                    Err(e) => failed = Some(e),
                },
                Err(e) => failed = Some(e),
            }
        }
        if self.site_dirty && self.site_problem.is_none() && asking != Some(SavedFile::Site) {
            match store::read(store, loom_core::site::SITE_FILE) {
                Ok(Some(text)) if store::fingerprint(Some(&text)) != self.site_seen => {
                    ask.get_or_insert(SavedFile::Site);
                }
                Ok(_) => match store::save_site(store, &self.site) {
                    Ok(seen) => {
                        self.site_seen = seen;
                        self.site_dirty = false;
                    }
                    Err(e) => failed = Some(e),
                },
                Err(e) => failed = Some(e),
            }
        }
        if self.instagram.unsaved() && asking != Some(SavedFile::Instagram) {
            match self.instagram.save(store) {
                Ok(true) => {}
                Ok(false) => {
                    ask.get_or_insert(SavedFile::Instagram);
                }
                Err(e) => failed = Some(e),
            }
        }
        if let Some(file) = ask
            && self.dialog.is_none()
        {
            self.dialog = Some(Dialog::Changed(file));
        }
        self.problem = match (failed, ask.or(asking)) {
            (Some(e), _) => Some(format!("Couldn't save: {e}")),
            (None, Some(file)) => Some(format!(
                "Not saved yet: {} was changed outside Loom.",
                file.name()
            )),
            (None, None) => None,
        };
        reel_saved && !self.unsaved()
    }

    /// Anything keeping Loom from saving, to show.
    pub(crate) fn save_problems(&self) -> Option<String> {
        let site = self.site_problem.as_ref().map(|reason| {
            format!(
                "Couldn't read the website settings, so they won't be saved until that's \
                 fixed. ({reason})"
            )
        });
        let problems = [
            self.problem.as_ref(),
            site.as_ref(),
            self.instagram.problem.as_ref(),
        ]
        .into_iter()
        .flatten()
        .map(String::as_str)
        .collect::<Vec<_>>();
        (!problems.is_empty()).then(|| problems.join("\n"))
    }

    /// Coming back to Loom: take in changes made elsewhere to library.loom
    /// and site.loom. With nothing unsaved here the file simply wins; with
    /// unsaved changes on both sides, ask.
    fn take_outside_changes(&mut self, ctx: &egui::Context) {
        let Some(store) = &self.store else {
            return;
        };
        let library = store::read(store, store::LIBRARY_FILE).ok().flatten();
        let site = store::read(store, loom_core::site::SITE_FILE)
            .ok()
            .flatten();
        let plan = store::read(store, loom_core::instagram::FILE);
        if let Some(text) = library
            && store::fingerprint(Some(&text)) != self.library_seen
        {
            if self.dirty {
                self.ask(SavedFile::Library);
            } else {
                self.reload_library(ctx, &text);
            }
        }
        if let Some(text) = site
            && store::fingerprint(Some(&text)) != self.site_seen
        {
            if self.site_dirty && self.site_problem.is_none() {
                self.ask(SavedFile::Site);
            } else {
                self.reload_site(ctx, &text);
            }
        }
        if let Ok(text) = plan
            && store::fingerprint(text.as_deref()) != self.instagram.seen
        {
            if self.instagram.unsaved() {
                self.ask(SavedFile::Instagram);
            } else {
                self.instagram.load(text.as_deref());
            }
        }
        self.reels_outside_changes();
    }

    fn ask(&mut self, file: SavedFile) {
        if self.dialog.is_none() {
            self.dialog = Some(Dialog::Changed(file));
        }
    }

    /// Read library.loom again (it changed outside Loom). Returns false if
    /// it can't be read as it is now; then it's left alone, and not saved over.
    fn reload_library(&mut self, ctx: &egui::Context, text: &str) -> bool {
        match store::parse_library(text) {
            Ok(lib) => {
                self.lib = lib;
                self.library_seen = store::fingerprint(Some(text));
                self.dirty = false;
                self.problem = None;
                self.ensure_sequence();
                #[cfg(not(target_arch = "wasm32"))]
                self.find_pictures();
                self.toast(
                    ctx,
                    "library.loom was changed outside Loom, so it was read again.",
                );
                true
            }
            Err(e) => {
                self.problem = Some(format!(
                    "library.loom was changed outside Loom and can't be read as it is, so Loom \
                     won't save over it. ({e})"
                ));
                false
            }
        }
    }

    /// Read site.loom again (it changed outside Loom).
    fn reload_site(&mut self, ctx: &egui::Context, text: &str) -> bool {
        match store::parse_site(text) {
            Ok(site) => {
                self.site_seen = store::fingerprint(Some(text));
                self.site = site;
                self.site_dirty = false;
                self.site_problem = None;
                self.site_hex = Default::default();
                self.toast(
                    ctx,
                    "site.loom was changed outside Loom, so it was read again.",
                );
                true
            }
            Err(e) => {
                // A failed "Use the file" must leave the pending edit
                // eligible for "Keep Loom's" or recovery on exit.
                if !self.site_dirty {
                    self.site_seen = store::fingerprint(Some(text));
                    self.site_problem = Some(e);
                }
                false
            }
        }
    }

    /// Settle a file changed both here and outside. Whichever version goes
    /// is kept beside it (`library.loom.unsaved`, `library.loom.outside`),
    /// so nothing is lost.
    pub(crate) fn settle(&mut self, ctx: &egui::Context, file: SavedFile, keep_loom: bool) {
        let Some(store) = self.store.as_mut() else {
            self.dialog = None;
            return;
        };
        let name = file.name();
        let Ok(current) = store::read(store, name) else {
            self.toast(
                ctx,
                "The file could not be read. Both versions are unchanged.",
            );
            return;
        };
        let outside = current.as_deref().unwrap_or_default();
        let ours = match file {
            SavedFile::Library => self.lib.to_text(),
            SavedFile::Site => self.site.to_text(),
            SavedFile::Instagram => self.instagram.plan.to_text(),
        };
        if keep_loom {
            let aside = match store::preserve(store, &format!("{name}.outside"), outside) {
                Ok(aside) => aside,
                Err(e) => {
                    self.toast(ctx, format!("Couldn't preserve the other version. {e}"));
                    return;
                }
            };
            let seen = store::fingerprint(current.as_deref());
            match file {
                SavedFile::Library => self.library_seen = seen,
                SavedFile::Site => self.site_seen = seen,
                SavedFile::Instagram => self.instagram.seen = seen,
            }
            self.dialog = None;
            self.flush();
            let pending = match file {
                SavedFile::Library => self.dirty,
                SavedFile::Site => self.site_dirty,
                SavedFile::Instagram => self.instagram.unsaved(),
            };
            let state = if pending {
                "Loom's changes are still unsaved."
            } else {
                "Kept Loom's version."
            };
            self.toast(ctx, format!("{state} The other version is in {aside}."));
        } else {
            let aside = match store::preserve(store, &format!("{name}.unsaved"), &ours) {
                Ok(aside) => aside,
                Err(e) => {
                    self.toast(ctx, format!("Couldn't keep the unsaved version. {e}"));
                    return;
                }
            };
            let read = match file {
                SavedFile::Library => self.reload_library(ctx, outside),
                SavedFile::Site => self.reload_site(ctx, outside),
                SavedFile::Instagram => self.instagram.load(current.as_deref()),
            };
            if read {
                self.dialog = None;
                // Clear the stale warning and check for another conflict.
                self.flush();
                self.toast(
                    ctx,
                    format!("Using the file. Loom's changes are in {aside}."),
                );
            } else {
                self.toast(
                    ctx,
                    format!("{name} can't be read as it is. Fix it, or keep Loom's."),
                );
            }
        }
    }

    /// Desktop: where each image in the library is, now that it's known
    /// where the library lives.
    #[cfg(not(target_arch = "wasm32"))]
    fn find_pictures(&mut self) {
        for name in self.lib.entries().map(|e| e.filename.as_str()) {
            if self.images.has_picture(name) {
                continue;
            }
            match self.path_of(name) {
                Some(p) if p.is_file() => self.images.set_source(name, Source::Path(p)),
                _ => self.images.mark_missing(name),
            }
        }
    }

    /// Desktop: close this library and open the one in `folder`.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn open_library(&mut self, ctx: &egui::Context, folder: std::path::PathBuf) {
        if !self.flush() {
            // Never let go of changes that couldn't be saved.
            self.toast(
                ctx,
                "This library has changes that aren't saved yet, so the other one wasn't opened.",
            );
            return;
        }
        self.lib = Library::default();
        self.images.clear();
        self.store = None;
        self.problem = None;
        self.site_problem = None;
        self.library_seen = None;
        self.site_seen = None;
        self.dirty = false;
        self.changed_at = None;
        self.history.clear();
        self.clear_selection();
        self.page = 0;
        self.site = Site::default();
        self.instagram = instagram::Editor::default();
        self.site_dirty = false;
        self.site_font = None;
        self.font_in_memory = None;
        self.stop_making(false);
        self.reel = None;
        self.reel_names.clear();
        self.attach_folder(folder, true);
        self.view = self.default_view();
        if let Some(store) = &self.store {
            self.toast(ctx, format!("Opened {}", store.name()));
        }
    }

    /// Start saving to `store`, first taking in anything already saved there
    /// so it is never overwritten.
    fn attach_store(&mut self, store: Store) {
        self.icon_picker = Default::default();
        self.web_export = Default::default();
        self.web_preview = Default::default();
        let loaded = store::load(&store, self.this_year);
        match loaded.value {
            Ok(saved) => {
                self.library_seen = loaded.seen;
                if let Some(mut saved) = saved {
                    // Keep anything added before we knew where to save.
                    let pending: Vec<(ListId, Vec<Entry>)> = self
                        .lib
                        .lists()
                        .filter(|(_, l)| !l.is_empty())
                        .map(|(id, l)| (id, l.to_vec()))
                        .collect();
                    let mut kept = 0;
                    for (id, entries) in pending {
                        if let ListId::Sequence(name) = &id
                            && saved.list(&id).is_none()
                        {
                            let _ = saved.add_sequence(name);
                        }
                        kept += saved.insert_many(&id, 0, entries);
                    }
                    self.lib = saved;
                    if kept > 0 {
                        self.changed();
                    }
                }
                let site = store::load_site(&store);
                self.site_seen = site.seen;
                self.site_problem = None;
                match site.value {
                    Ok(Some(site)) => self.site = site,
                    // Nothing saved there yet: keep (and save) what's here.
                    Ok(None) => self.site_dirty = self.site != Site::default(),
                    Err(e) => self.site_problem = Some(e),
                }
                self.instagram.attach(&store);
                self.reel_names = store::reel_names(&store);
                self.store = Some(store);
            }
            Err(e) => {
                self.problem = Some(format!(
                    "Couldn't read the saved library, so nothing will be saved until it's \
                     fixed. ({e})"
                ));
            }
        }
        self.ensure_sequence();
        if self.lib.list(&self.view).is_none() {
            self.view = self.default_view();
        }
    }

    /// Desktop: `loom-gui <folder>` or `loom-gui <images…>`.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn open_paths(&mut self, paths: Vec<std::path::PathBuf>) {
        match paths.as_slice() {
            [] => {}
            [dir] if dir.is_dir() => self.attach_folder(dir.clone(), true),
            _ => {
                if self.store.is_none() {
                    self.attach_folder(crate::recent::default_home(), false);
                }
                let copies = import::Copies::new(&self.lib);
                let mut additions = Vec::new();
                let known = import::membership(&self.lib, paths.len());
                for p in paths.into_iter().filter(|p| is_image(p)) {
                    let name = self.library_name(&p);
                    if !known(&name) && copies.includes(&p) {
                        continue;
                    }
                    self.images.set_source(&name, Source::Path(p));
                    additions.push(Entry::new(name));
                }
                drop(known);
                if self.lib.insert_many(&ListId::Inbox, 0, additions) > 0 {
                    self.changed();
                }
            }
        }
        self.view = self.default_view();
    }

    /// Desktop: use `folder` for saving and for finding images. With
    /// `scan`, images in the folder that Loom doesn't know yet go to the
    /// inbox, newest first.
    #[cfg(not(target_arch = "wasm32"))]
    fn attach_folder(&mut self, folder: std::path::PathBuf, scan: bool) {
        let _ = std::fs::create_dir_all(&folder);
        let folder = std::fs::canonicalize(&folder).unwrap_or(folder);
        self.attach_store(Store {
            folder: folder.clone(),
        });
        if self.store.is_none() {
            return;
        }
        crate::recent::save(&folder);
        self.find_pictures();
        if !scan {
            return;
        }
        let known: HashSet<_> = self.lib.entries().map(|e| e.filename.as_str()).collect();
        let copies = import::Copies::new(&self.lib);
        let mut new: Vec<_> = image_files(&folder)
            .into_iter()
            .filter_map(|p| {
                let name = self.library_name(&p);
                if known.contains(name.as_str()) || copies.includes(&p) {
                    return None;
                }
                let modified = std::fs::metadata(&p)
                    .and_then(|m| m.modified())
                    .unwrap_or(std::time::UNIX_EPOCH);
                Some((modified, p, name))
            })
            .collect();
        new.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
        let additions = new
            .into_iter()
            .map(|(_, p, name)| {
                self.images.set_source(&name, Source::Path(p));
                Entry::new(name)
            })
            .collect();
        if self.lib.insert_many(&ListId::Inbox, 0, additions) > 0 {
            self.changed();
        }
    }

    // ----- consolidating (desktop) ---------------------------------------

    /// Open the Consolidate window with what it would do.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn open_consolidate(&mut self) {
        use loom_core::consolidate::is_master;
        let folder = self.store.as_ref().map(|s| s.folder.clone());
        let names: Vec<String> = self
            .lib
            .lists()
            .flat_map(|(_, l)| l.iter().map(|e| e.filename.clone()))
            .collect();
        // Already a consolidated library (everything is in masters/ or
        // somewhere else entirely): bring things in here.
        let in_place = folder.is_some()
            && names
                .iter()
                .all(|n| is_master(n) || std::path::Path::new(n).is_absolute());
        let mut stats = Stats {
            images: names.len(),
            on_pages: self.lib.sequences.iter().map(|s| s.entries.len()).sum(),
            ..Stats::default()
        };
        for n in &names {
            if in_place && is_master(n) {
                stats.kept += 1;
                continue;
            }
            match self.path_of(n).and_then(|p| std::fs::metadata(p).ok()) {
                Some(m) if m.is_file() => {
                    stats.to_copy += 1;
                    stats.bytes += m.len();
                }
                _ => stats.missing += 1,
            }
        }
        let to = match (&folder, in_place) {
            (Some(f), true) => f.clone(),
            (Some(f), false) => {
                let name = self.store.as_ref().map(|s| s.name()).unwrap_or_default();
                next_free(f.parent().unwrap_or(f), &format!("{name} Library"))
            }
            (None, _) => next_free(
                crate::recent::default_home()
                    .parent()
                    .unwrap_or(std::path::Path::new(".")),
                "Loom Library",
            ),
        };
        self.library_menu_open = false;
        self.consolidating = Some(Consolidating::Setup {
            to: to.to_string_lossy().into_owned(),
            in_place,
            web: true,
            format: self.site.web_format,
            error: None,
            stats,
        });
    }

    /// Check the destination and set the work going.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn start_consolidate(&mut self, ctx: &egui::Context) {
        let Some(Consolidating::Setup {
            to,
            in_place,
            web,
            format,
            ..
        }) = &self.consolidating
        else {
            return;
        };
        let (in_place, web) = (*in_place, web.then_some(*format));
        let to = std::path::PathBuf::from(to.trim());
        let problem = if to.as_os_str().is_empty() {
            Some("Choose where the new library should go.".to_string())
        } else if !to.is_absolute() {
            Some("Please give the full path of the folder.".to_string())
        } else if !in_place
            && std::fs::read_dir(&to)
                .is_ok_and(|mut d| d.any(|e| e.is_ok_and(|e| e.file_name() != ".DS_Store")))
        {
            Some("That folder already has things in it. Choose a new folder.".to_string())
        } else {
            None
        };
        if let Some(problem) = problem {
            if let Some(Consolidating::Setup { error, .. }) = &mut self.consolidating {
                *error = Some(problem);
            }
            return;
        }
        if let Some(format) = web
            && self.site.web_format != format
            && self.site_problem.is_none()
        {
            self.site.web_format = format;
            self.site_changed();
        }
        if !self.flush() {
            if self.dialog.is_some() {
                self.consolidating = None;
            } else if let Some(Consolidating::Setup { error, .. }) = &mut self.consolidating {
                *error = Some("Resolve the unsaved changes before consolidating.".into());
            }
            return;
        }
        let from = self
            .store
            .as_ref()
            .map(|s| s.folder.clone())
            .unwrap_or_else(|| to.clone());
        let task = crate::consolidate::Task::start(
            ctx,
            crate::consolidate::Request {
                expected_library: if in_place { self.library_seen } else { None },
                library: self.lib.clone(),
                from,
                to,
                web,
            },
        );
        self.clear_selection();
        self.consolidating = Some(Consolidating::Running {
            task,
            stage: crate::consolidate::Stage::Copying,
            done: 0,
            total: 0,
            item: String::new(),
            stopping: false,
        });
    }

    /// Follow the work; when it's done, work from the new library.
    #[cfg(not(target_arch = "wasm32"))]
    fn poll_consolidate(&mut self) {
        use crate::consolidate::Message;
        let Some(Consolidating::Running { task, .. }) = &self.consolidating else {
            return;
        };
        for message in task.poll() {
            match message {
                Message::Step {
                    stage: s,
                    done: d,
                    total: t,
                    item: i,
                } => {
                    if let Some(Consolidating::Running {
                        stage,
                        done,
                        total,
                        item,
                        ..
                    }) = &mut self.consolidating
                    {
                        (*stage, *done, *total, *item) = (s, d, t, i);
                    }
                }
                Message::Done(Ok(outcome)) => self.finish_consolidate(outcome),
                Message::Done(Err(e)) => {
                    self.consolidating = Some(Consolidating::Finished {
                        title: "Consolidate didn't finish".into(),
                        body: format!(
                            "{e}\n\nLoom is still working from your current library, and your \
                             originals are untouched."
                        ),
                        folder: None,
                    });
                }
            }
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn finish_consolidate(&mut self, out: crate::consolidate::Outcome) {
        let place = out
            .folder
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        if out.stopped_copying {
            self.consolidating = Some(Consolidating::Finished {
                title: "Stopped".into(),
                body: format!(
                    "{} copied into “{place}” before stopping. Loom is still working from your \
                     current library; nothing else changed.",
                    count(out.copied)
                ),
                folder: Some(out.folder),
            });
            return;
        }
        // The website's font file moves along with the settings; settings
        // that couldn't be read go along as they are, to be fixed there.
        self.save_reel();
        let old_folder = self.store.as_ref().map(|s| s.folder.clone());
        let font_left_behind = old_folder
            .as_ref()
            .is_some_and(|old| !carry_font(old, &out.folder, &self.site.font_file));
        if self.site_problem.is_some()
            && let Some(old) = &old_folder
        {
            carry_font(old, &out.folder, loom_core::site::SITE_FILE);
        }
        // Work from the consolidated library from now on, keeping every
        // picture already loaded.
        self.images.rename(
            out.renames
                .iter()
                .map(|(old, new)| {
                    let path = crate::consolidate::resolve(new, &out.folder);
                    (old.clone(), new.clone(), Source::Path(path))
                })
                .collect(),
        );
        self.instagram
            .consolidate(old_folder.as_deref(), &out.folder, &out.renames);
        self.lib = out.library;
        let store = Store {
            folder: out.folder.clone(),
        };
        // Record only what this operation wrote. A later outside change
        // still needs to be detected when the next edit is saved.
        self.library_seen = store::fingerprint(Some(&self.lib.to_text()));
        let moved = old_folder.as_deref() != Some(out.folder.as_path());
        if moved {
            self.site_seen = None;
        }
        self.store = Some(store);
        let reels_left_behind = old_folder
            .as_ref()
            .map_or(0, |old| self.carry_reels(old, &out.renames));
        self.dirty = false;
        self.changed_at = None;
        self.problem = None;
        // The website settings move along too (unless they couldn't be read).
        self.site_dirty = moved && self.site_problem.is_none();
        crate::recent::save(&out.folder);

        let mut lines = vec![if out.copied > 0 {
            format!("{} copied into “{place}”.", count(out.copied))
        } else {
            format!("Everything was already in “{place}”.")
        }];
        if out.kept > 0 && out.copied > 0 {
            lines.push(format!("{} were already here.", count(out.kept)));
        }
        if out.web > 0 {
            lines.push(format!("{} web images made for the site.", out.web));
        }
        if out.stopped_web {
            lines.push("Stopped. Any previous web images were kept.".into());
        }
        if let Some(error) = out.web_problem {
            lines.push(error);
        }
        if let Some(path) = out.web_backup {
            lines.push(format!("Kept the older web export in {}.", path.display()));
        }
        if out.missing > 0 {
            let place = if out.missing == 1 {
                "where it was"
            } else {
                "where they were"
            };
            lines.push(format!(
                "{} couldn't be found, so Loom still points to {place}.",
                count(out.missing)
            ));
        }
        if out.web_failed > 0 {
            lines.push(format!(
                "{} couldn't be made into web images.",
                count(out.web_failed)
            ));
        }
        if reels_left_behind > 0 {
            lines.push(format!(
                "{} couldn't be copied; {} in the old library's reels folder.",
                if reels_left_behind == 1 {
                    "A reel".to_string()
                } else {
                    format!("{reels_left_behind} reels")
                },
                if reels_left_behind == 1 {
                    "it's still"
                } else {
                    "they're still"
                },
            ));
        }
        if font_left_behind {
            lines.push(
                "The website's font file couldn't be copied. Drop it on Loom again to add it."
                    .into(),
            );
        }
        lines.push("Loom is now working from this library. Your originals are untouched.".into());
        self.consolidating = Some(Consolidating::Finished {
            title: "Consolidated".into(),
            body: lines.join("\n"),
            folder: Some(out.folder),
        });
    }

    // ----- saving ---------------------------------------------------------

    fn autosave(&mut self, ctx: &egui::Context) {
        if !self.unsaved()
            || self.drag.is_some()
            || self.store.is_none()
            || matches!(self.dialog, Some(Dialog::Changed(_)))
        {
            return;
        }
        let now = ctx.input(|i| i.time);
        let since = *self.changed_at.get_or_insert(now);
        let wait = SAVE_DELAY - (now - since);
        if wait > 0. {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(wait));
            return;
        }
        if self.flush() {
            self.changed_at = None;
        } else {
            self.changed_at = Some(now + 5.0); // try again in a few seconds
        }
        // Autosave runs after the overlays were drawn. Show a conflict or
        // updated save status even when the artist has stopped interacting.
        ctx.request_repaint();
    }

    // ----- keyboard -------------------------------------------------------

    fn keyboard(&mut self, ctx: &egui::Context) {
        let (escape, select_all, zoom_in, zoom_out, fit, space) = ctx.input(|i| {
            let cmd = i.modifiers.command;
            (
                i.key_pressed(Key::Escape),
                cmd && i.key_pressed(Key::A),
                cmd && (i.key_pressed(Key::Plus) || i.key_pressed(Key::Equals)),
                cmd && i.key_pressed(Key::Minus),
                !cmd && !i.modifiers.alt && i.key_pressed(Key::F),
                !cmd && i.key_pressed(Key::Space),
            )
        });
        if escape && self.dialog.is_none() && !self.busy() {
            if self.screen == Screen::Website && self.web_preview.escape() {
                return;
            } else if self.menu_open || self.move_menu_open {
                self.menu_open = false;
                self.move_menu_open = false;
            } else if self.details_open {
                self.details_open = false;
            } else if !self.selection.is_empty() {
                self.clear_selection();
            } else if self.select_mode {
                self.select_mode = false;
            } else if self.mode == Mode::Flip {
                self.set_mode(Mode::Grid);
            }
        }
        if ctx.text_edit_focused() || self.dialog.is_some() || self.busy() {
            return;
        }
        if self.screen == Screen::Instagram {
            self.instagram.keys(ctx);
            return;
        }
        if self.screen == Screen::Reels {
            // Unless a control has the keyboard (then space is its click).
            if space && ctx.memory(|m| m.focused().is_none()) {
                self.play_or_pause();
            }
            return;
        }
        if select_all && self.mode == Mode::Grid && self.screen == Screen::Library {
            let range = self.page_range();
            self.selection = self.view_entries()[range]
                .iter()
                .map(|e| e.filename.clone())
                .collect();
        }
        if zoom_in {
            self.zoom_by(ZOOM_STEP);
        }
        if zoom_out {
            self.zoom_by(1.0 / ZOOM_STEP);
        }
        if fit {
            self.reset_zoom();
        }
    }
}

/// "1 file", "3 files".
pub(crate) fn files(n: usize) -> String {
    if n == 1 {
        "1 file".into()
    } else {
        format!("{n} files")
    }
}

/// "1 image", "3 images".
pub(crate) fn count(n: usize) -> String {
    if n == 1 {
        "1 image".into()
    } else {
        format!("{n} images")
    }
}

/// `parent/name`, or `parent/name 2`, `name 3`… if that's taken.
#[cfg(not(target_arch = "wasm32"))]
fn next_free(parent: &std::path::Path, name: &str) -> std::path::PathBuf {
    let first = parent.join(name);
    if !first.exists() {
        return first;
    }
    (2..)
        .map(|n| parent.join(format!("{name} {n}")))
        .find(|p| !p.exists())
        .expect("some name is free")
}

/// Open a folder in the system's file browser.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn reveal(folder: &std::path::Path) {
    let program = if cfg!(target_os = "macos") {
        "open"
    } else if cfg!(windows) {
        "explorer"
    } else {
        "xdg-open"
    };
    let _ = std::process::Command::new(program).arg(folder).spawn();
}

/// The last part of an image's name: "masters/2024/harbour.jpg" → "harbour.jpg".
pub(crate) fn display_name(name: &str) -> &str {
    name.rsplit(['/', '\\']).next().unwrap_or(name)
}

/// A font file, by its name. Collections (.ttc) count, so they're turned
/// away with a reason rather than taken for pictures.
fn is_font(p: &std::path::Path) -> bool {
    let name = p.to_string_lossy();
    loom_core::font::FontKind::from_name(&name).is_some()
        || p.extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("ttc") || e.eq_ignore_ascii_case("otc"))
}

/// A name for a font from its file name: "Fraunces-Regular.ttf" →
/// "Fraunces Regular".
pub(crate) fn name_from_file(file_name: &str) -> String {
    let stem = file_name
        .rsplit_once('.')
        .map_or(file_name, |(stem, _)| stem);
    let name = stem.replace(['-', '_'], " ");
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    if name.is_empty() {
        "Site font".into()
    } else {
        name
    }
}

/// Desktop: copy the website's font file (a path inside the library) from
/// one library folder to another. False if it was there but couldn't be
/// copied.
#[cfg(not(target_arch = "wasm32"))]
fn carry_font(from: &std::path::Path, to: &std::path::Path, file: &str) -> bool {
    if file.is_empty() || from == to {
        return true;
    }
    let (source, dest) = (from.join(file), to.join(file));
    if !source.is_file() || dest.exists() {
        return true;
    }
    dest.parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|()| std::fs::copy(&source, &dest))
        .is_ok()
}

#[cfg(not(target_arch = "wasm32"))]
fn image_files(folder: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut files: Vec<_> = std::fs::read_dir(folder)
        .map(|rd| rd.filter_map(Result::ok).map(|d| d.path()).collect())
        .unwrap_or_default();
    files.retain(|p: &std::path::PathBuf| p.is_file() && is_image(p));
    files.sort();
    files
}

impl eframe::App for LoomApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.images.poll(&ctx);
        #[cfg(not(target_arch = "wasm32"))]
        self.poll_consolidate();
        // Back from another app: the files may have been changed there.
        // Check for outside changes after the current batch has settled.
        let focused =
            ctx.input(|i| i.focused) && self.converting.is_none() && self.checking.is_none();
        if focused && !self.focused {
            self.take_outside_changes(&ctx);
        }
        self.focused = focused;
        self.poll_imports(&ctx);
        self.accept_dropped_files(&ctx);
        #[cfg(target_arch = "wasm32")]
        self.take_font_drops(&ctx);
        self.sync_site_font(&ctx);
        self.poll_favicon(&ctx);
        self.poll_web_export(&ctx);
        self.keep_view_valid();
        self.keyboard(&ctx);
        self.reels_tick(&ctx);
        self.instagram.poll(&ctx);

        // Leave room for the editors on small screens and for the expanded
        // website preview without changing the library's sidebar setting.
        let compact = (self.screen == Screen::Instagram && ui.available_width() < 930.)
            || (self.screen == Screen::Website
                && (ui.available_width() < 1030. || self.web_preview.expanded));
        if self.sidebar_open && !compact {
            egui::Panel::left("sidebar")
                .exact_size(280.0)
                .resizable(false)
                .show_separator_line(false)
                .frame(Frame::NONE.fill(PANEL).inner_margin(Margin {
                    left: 14,
                    right: 14,
                    top: 16,
                    bottom: 14,
                }))
                .show(ui, |ui| self.sidebar(ui));
        } else {
            self.drop_targets.clear();
            self.instagram.drop_target = Rect::NOTHING;
        }
        self.main_rect = ui.available_rect_before_wrap();
        let side_margin = if compact && self.main_rect.width() < 480. {
            10
        } else {
            MAIN_MARGIN
        };

        egui::Panel::top("top")
            .show_separator_line(false)
            .frame(Frame::NONE.fill(BG).inner_margin(Margin {
                left: side_margin,
                right: side_margin,
                top: 18,
                bottom: TOP_BAR_GAP,
            }))
            .show(ui, |ui| self.top_bar(ui));

        if self.details_open && self.mode == Mode::Grid && self.screen == Screen::Library {
            egui::Panel::right("details")
                .exact_size(330.0)
                .resizable(false)
                .show_separator_line(false)
                .frame(Frame::NONE.fill(PANEL).inner_margin(Margin::same(20)))
                .show(ui, |ui| {
                    egui::ScrollArea::vertical()
                        .id_salt("picture-details")
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width() - 12.);
                            self.details(ui);
                            ui.add_space(84.);
                        });
                });
        }

        egui::CentralPanel::default()
            .frame(Frame::NONE.fill(BG).inner_margin(Margin {
                left: side_margin,
                right: side_margin,
                top: 0,
                bottom: 0,
            }))
            .show(ui, |ui| match (self.screen, self.mode) {
                (Screen::Website, _) => self.website(ui),
                (Screen::Instagram, _) => self.instagram_screen(ui),
                (Screen::Reels, _) => self.reels_screen(ui),
                (Screen::Library, Mode::Grid) => self.grid_view(ui),
                (Screen::Library, Mode::Flip) => self.flip_view(ui),
            });

        self.overlays(&ctx);
        self.checking_window(&ctx);
        self.conversion_window(&ctx);
        self.images.end_frame();
        self.autosave(&ctx);
    }

    /// Quitting: save what's left. Anything that can't be written where it
    /// belongs is kept beside it, so nothing is lost.
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        #[cfg(not(target_arch = "wasm32"))]
        self.stop_making(true);
        if self.flush() {
            return;
        }
        let (lib, site) = (self.lib.to_text(), self.site.to_text());
        let (library_unsaved, site_unsaved) =
            (self.dirty, self.site_dirty && self.site_problem.is_none());
        if let Some(store) = self.store.as_mut() {
            if let Some(view) = &self.reel
                && view.changed_at.is_some()
            {
                let key = format!("{}.unsaved", store::reel_key(&view.name));
                let _ = store::preserve(store, &key, &view.reel.to_text());
            }
            if library_unsaved {
                let _ = store::preserve(store, &format!("{}.unsaved", store::LIBRARY_FILE), &lib);
            }
            if self.instagram.unsaved() {
                let _ = store::preserve(
                    store,
                    "instagram.loom.unsaved",
                    &self.instagram.plan.to_text(),
                );
            }
            if site_unsaved {
                let _ = store::preserve(
                    store,
                    &format!("{}.unsaved", loom_core::site::SITE_FILE),
                    &site,
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn file_drops_do_not_change_the_library_behind_consolidate() {
        #[derive(Debug)]
        struct DropImage;
        impl egui::DroppedFile for DropImage {
            fn path(&self) -> &std::path::Path {
                std::path::Path::new("/tmp/loom-test-drop.jpg")
            }
            fn bytes(&self) -> Result<Vec<u8>, String> {
                unreachable!()
            }
        }
        let ctx = egui::Context::default();
        let mut app = LoomApp::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
        app.store = Some(Store {
            folder: std::env::temp_dir(),
        });
        app.open_consolidate();
        let drop_file =
            || ctx.input_mut(|i| i.raw.dropped_files.push(std::sync::Arc::new(DropImage)));
        drop_file();
        app.accept_dropped_files(&ctx);
        assert_eq!(app.lib.image_count(), 0);
        app.consolidating = None;
        drop_file();
        app.accept_dropped_files(&ctx);
        assert_eq!(app.lib.image_count(), 1);
    }

    #[test]
    fn font_names_from_file_names() {
        assert_eq!(name_from_file("Fraunces-Regular.ttf"), "Fraunces Regular");
        assert_eq!(name_from_file("space_grotesk.woff2"), "space grotesk");
        assert_eq!(name_from_file("Plain"), "Plain");
        assert_eq!(name_from_file(".ttf"), "Site font");
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn the_font_moves_with_a_consolidated_library() {
        let base = std::env::temp_dir().join(format!("loom-test-carry-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let (from, to) = (base.join("old"), base.join("new"));
        std::fs::create_dir_all(from.join("fonts")).unwrap();
        std::fs::create_dir_all(&to).unwrap();
        std::fs::write(from.join("fonts/Fraunces.ttf"), b"font").unwrap();
        assert!(carry_font(&from, &to, "fonts/Fraunces.ttf"));
        assert_eq!(
            std::fs::read(to.join("fonts/Fraunces.ttf")).unwrap(),
            b"font"
        );
        // Nothing to carry, or the same folder: fine.
        assert!(carry_font(&from, &to, ""));
        assert!(carry_font(&from, &from, "fonts/Fraunces.ttf"));
        // Already there: left alone.
        std::fs::write(to.join("fonts/Fraunces.ttf"), b"theirs").unwrap();
        assert!(carry_font(&from, &to, "fonts/Fraunces.ttf"));
        assert_eq!(
            std::fs::read(to.join("fonts/Fraunces.ttf")).unwrap(),
            b"theirs"
        );
        let _ = std::fs::remove_dir_all(&base);
    }
}
