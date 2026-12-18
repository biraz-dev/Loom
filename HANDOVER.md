# Loom developer handover

## Start here

Read [the project rules](CLAUDE.md) first. For the current app, see
[the guide](README.md), [Instagram planning](INSTAGRAM.md) and
[build checks](BUILDING.md). The December update added photo conversion,
a separate Instagram plan, and static website preview and publishing.
The browser app runs at [Loom](https://biraz.dev/Loom/).

The public repository starts with fresh history under Biraz Dev. Earlier
commits remain in the private `Loom-archive` repository and the verified
local bundle `~/Archives/Loom-history-2026-12-17.bundle`. To inspect them,
clone the bundle into a separate folder. Keep that history private.
[HISTORY.md](HISTORY.md) tells the story of those commits, with their messages,
for everyone.

## Original design notes

Claude wrote the following account on 14 December 2026 about the work
through 10 November. It records the artist’s design decisions, the file
formats and the reasoning behind the safeguards. Personal details and
quotes have been edited for privacy and clarity. Sections 7–10 describe
the November build. The current guides above cover later changes.

1. [What Loom is for](#1-what-loom-is-for)
2. [How the artist wants Loom to feel](#2-how-the-artist-wants-loom-to-feel)
3. [Working with the artist](#3-working-with-the-artist)
4. [Architecture](#4-architecture)
5. [The files Loom keeps](#5-the-files-loom-keeps)
6. [Decisions, and why](#6-decisions-and-why)
7. [Discussed but never built](#7-discussed-but-never-built)
8. [Known limitations](#8-known-limitations)
9. [Outstanding work](#9-outstanding-work)
10. [Checks and testing](#10-checks-and-testing)
11. [Gotchas](#11-gotchas)
12. [History](#12-history)

---

## 1. What Loom is for

On 8 November the artist asked for a tool to sequence pictures for a
visual diary and eventually export its pages. The examples use “Gallery”
as a stand-in for the site title. Desktop was the long-term target.
The browser build let the artist try the interface. Each page would hold
90 images, newest first, with thumbnails
and full-size images in AVIF and JPEG, and possibly JPEG XL. The artist
wanted to settle the editing experience before building the exporter.

Loom is a personal tool, shared as it is. The artist works in this order.

1. **Gather.** Pictures come from wherever they are, across several folders
   and drives.
   - Pictures dropped on the window join whatever is on screen.
   - Ones Loom finds in the library folder go to the **Inbox**, which holds
     new arrivals not placed yet.
2. **Sequence.** The artist places pictures in **sequences** (usually one per year,
   such as "2026") and orders them by dragging. Sequences are listed newest
   first. **Unplaced** holds work taken off a sequence but kept.
3. **Write.** Each picture gets a **title**, a year and a material. The title
   is one line of story, at most 81 characters. Titles are the micro-blog
   side of the site.
4. **Feel it.** The grid works in pages of 90, as the site will. **Flip**
   shows one picture at a time, the way a visitor moves through.
5. **Consolidate.** Copies everything into one archival library folder:
   - masters with stable names;
   - web images made from them;
   - the text files beside them.

   Originals are never touched.
6. **Style.** The **Website** screen sets how pages look, with a live
   preview.
7. **Export.** Writes the site's pages. **Not built yet** (§7.1).
8. **Reels.** Slow videos made from a selection: each picture drifts and
   dissolves into the next. They're for Instagram reels and maybe a section
   of the site.

**Archives should outlive Loom.** A library should stay useful even
if the program is no longer available.

- plain text files that anyone can read and edit;
- masters with readable names;
- a `README.txt` that explains the folder;
- a site of plain HTML and CSS, with no JavaScript, that opens from disk;
- fonts carried inside each page, if the artist wants that.

The browser prototype also serves as the live demo. Each push to
`main` runs the checks and deploys the browser build through GitHub Pages.

## 2. How the artist wants Loom to feel

The artist wanted a small, responsive tool for arranging groups of pictures
with as little friction as possible. A title has room for 81 characters.
Master filenames stay stable. Web copies follow the sequence by number.
Consolidate creates a master copy and leaves the original in place.

For the November Reel editor the artist chose FFmpeg and asked for
general video controls without platform presets or safe-zone overlays.
The site design and choice of fonts were left open for later experiments.

- **Keep the work in view.**
  - No file syntax appears on screen.
  - Pictures carry wall labels: the title in italics, then year and
    material.
  - New pictures read "Untitled", not `IMG_0042`.
- **Plain words.**
  - Short, calm sentences in the UI and in reports to the artist.
  - Curly quotes around names (“2026 reel”) and "…" for work in progress.
  - Shortcut hints say "Cmd" or "Ctrl" in words, because the egui font has
    no ⌘ glyph.
- **Everything saves itself.** There's no Save button and no settings
  screen.
- **Nothing is ever lost** (§6.1).
- **Few options, each with a sensible default.**
- **Loom rests at 0% CPU when idle.** It repaints only on input or while work
  is running.
- **Unix-shaped.** Small tools, plain text, files rather than a database.
  `loom` and `loom-reel` work without the app.
- **The artist’s mockup** used a #121212 background, #181818 panels, #1f1f1f
  cards, a #E2612D accent and a 10px corner radius on each tile.
  The original file was `Loom_UI_Mockup.pdf`.
  - The PDF isn't in the repo. `loom-gui/src/theme.rs` holds the tokens and
    the shades derived from them.
  - The app is dark only. An earlier light "wall" was dropped for the
    mockup.

## 3. Working with the artist

- **Keep replies brief.** Explain what changed, what was tested and any
  limits. Include measurements and screenshots when useful. After a push,
  give the live link and say whether deployment finished.
- **Discuss large changes first.** Explain the options and their trade-offs
  in plain language. Give one recommendation for each decision and wait for
  the artist’s choice. Changes to the workspace layout, numbering and shared
  file handling need particular care.
- **Report the platforms actually tested.** In November that was Linux.
  Trackpad pinch, Cmd shortcuts, folder opening and `~/Library` paths
  still needed a check on macOS. A Mac download was discussed.
- **Keep the Git history easy to read.** Choose a short subject that the artist
  can understand. Explain the reasons and any useful measurements in the
  body. Follow [the current merge instructions](AGENTS.md).
- **Respect the artist’s files.** Ask before changing `README.md`,
  `CLAUDE.md`, `LICENSE` or `.gitignore`. The artist approved adding
  `loom-reel` as the fourth crate.

## 4. Architecture

### Crates

| Crate | Role | Dependencies |
|---|---|---|
| `loom-core` | File formats, sequencing, naming, layout, website settings, font reading, reel timing. No I/O and no threads; builds for native and `wasm32-unknown-unknown`. | none |
| `loom-gui` | The egui app, on the desktop and in the browser. | `eframe` 0.37 (glow), `image` 0.25, `loom-reel`; on the web, `web-sys` and `wasm-bindgen-futures` |
| `loom-cli` | The `loom` command: `check`, `list`, `fmt`, `init`. | `loom-core` |
| `loom-reel` | Makes reel videos and holds the fonts the app and the videos share. Also the `loom-reel` command. | `loom-core`, `epaint` 0.37, `image` 0.25 |

Each dependency is justified in a comment in its `Cargo.toml`, as CLAUDE.md
asks. There are no others: no serde, no file-dialog crate, no async runtime
and no colour-management crate.

### loom-core
- `manifest`: one picture per line (`filename | title | year | material`) and
  its escapes; `Entry`; `TITLE_LIMIT` = 81.
- `library`: sequences, Inbox and Unplaced in one file; a naming rule per
  sequence; moves (`move_to` for drags, `move_to_page`).
- `sequence`: reordering helpers; `PAGE_SIZE` = 90, `page_count`,
  `page_range`.
- `layout`: flowing rows and uniform grids, plus drop targets. It's pure
  geometry, meant for the exporter too.
- `naming`: naming rules for masters, plus slugs with accents folded.
- `consolidate`: decides the names of masters and web images. The copying
  happens in the app.
- `site`: website settings (`site.loom`). `Site::css()` gives CSS variables;
  `Site::font_head()` gives what a page's `<head>` needs for its font.
- `font`: reads font files with no dependencies: the kind, the family name,
  sanity checks, base64 and `data:` URLs.
- `reel`: the `.reel` format, and the timing and movement shared by the
  preview and the renderer.
- `storage`: the `Storage` trait (`read_text`, `write_text`, `read_bytes`)
  and `MemoryStorage`.

### loom-gui
- **`app/mod.rs`** holds `LoomApp`, the single state struct, and the frame
  loop. That includes saving, outside-change detection, the keyboard and file
  drops. It's about 2,000 lines.
- **The other files in `app/`** add one `impl LoomApp` block per area:
  - `grid`, `flip` and `details`;
  - `sidebar`, `topbar` and `overlays` (menus, the selection bar, dialogs,
    notices);
  - `website` and `reels`.

  The UI is immediate mode: each frame reads the state and draws it.
  `Screen` is Library, Website or Reels; `Mode` is Grid or Flip.
- **`images.rs` and `thumbs.rs`** handle pictures:
  - a registry of pictures, keyed by file name;
  - decoding away from the UI thread, with a disk cache;
  - lazy texture upload;
  - generation numbers on results.
- **`store.rs`** has `DiskStore` (a folder) and `BrowserStore`
  (localStorage, keys starting `loom/`). Both implement `loom_core::Storage`.
  It also has the file fingerprints and safe writes.
- **`consolidate.rs`** carries out Consolidate on the desktop, and the
  Renamer's file moves.
- **`recent.rs`** knows the last library, the default home for a new one,
  and the cache and config folders.
- **`theme.rs`, `widgets.rs` and `icons.rs`:**
  - the design tokens;
  - hand-drawn controls (pills, segmented switches, the page ring);
  - line icons on a 16×16 grid, so there's no icon font.

`#[cfg(target_arch = "wasm32")]` splits desktop from web, in over a hundred
places.

### Background work
- **Decoding (desktop).** Up to four workers share a queue (all cores but
  one). Large views jump the queue, and thumbnails that have left the screen
  are dropped from it.
- **Consolidate and making videos (desktop)** each run on their own thread.
  They report progress over a channel that the UI checks every frame.
- **Generation numbers.** Results carry one, and stale results are dropped
  after renames or a library switch. A picture never lands on the wrong tile.
- **Web.** There are no threads. Files are read asynchronously, and decoding
  runs between frames (`spawn_local`).

### On disk
A consolidated library folder:
```
library.loom            sequences, Inbox and Unplaced, a naming rule per sequence
site.loom               website settings
fonts/                  the site's own font file, if it has one
reels/NAME.reel         a reel; its videos are made beside it: NAME-4x5.mp4, NAME-9x16.mp4
masters/2026/…          exact copies of the originals, with stable names
masters/inbox/…  masters/unplaced/…
web/.loom-web           marker: Loom made this folder
web/2026/001.jpg        2048 px JPEG, quality 85, numbered in sequence order (001 = newest)
web/2026/thumbs/001.jpg 600 px
README.txt              explains the folder (it doesn't mention reels/ yet)
```
Before Consolidate, a library can point at pictures anywhere: pictures
outside its folder are stored by full path.

Outside the library:
- **The last library** is named in `last-library.txt`, in the config
  folder:
  - macOS: `~/Library/Application Support/Loom`
  - Windows: `%APPDATA%\Loom`
  - Linux: `~/.config/loom`
- **Thumbnails** go in `thumbnails/` in the cache folder. The oldest are
  cleared past 1 GB.
  - macOS: `~/Library/Caches/Loom`
  - Windows: `%LOCALAPPDATA%\Loom`
  - Linux: `~/.cache/loom`
- **A new library**, when no folder has been chosen, lives in
  `~/Pictures/Loom`.

In the browser, localStorage holds:
- `loom/library.loom`
- `loom/site.loom`
- `loom/fonts/…`, base64-encoded
- `loom/reels/NAME.reel`

The pictures themselves aren't kept. After a reload, tiles say "Drop to
show" until the pictures are dropped in again.

### CI and deploy
`.github/workflows/web.yml` runs three jobs:
- **test:** `cargo test --workspace`, then a `loom-core` build for wasm32;
- **build-web:** `trunk build --release --public-url ./` in `loom-gui`,
  using trunk 0.21.14 and `data-wasm-opt="z"` from `index.html`;
- **deploy:** GitHub Pages, from `main` only.

Pushes to other branches run the test and build jobs only.

## 5. The files Loom keeps

These files are the contract with the user. All are parsed by hand (no
serde, per CLAUDE.md). Every parser reports errors with line numbers and has
round-trip tests. They're meant to be read and edited by hand, and to
outlive Loom.

**`library.loom`**
```
# Loom library: sequences newest first, then the inbox and unplaced images.
# One image per line: filename | title | year | material

[sequence 2026]
@naming {sequence}/{title}
harbour-at-dawn.jpg | Harbour at dawn | 2026 | oil on linen

[inbox]
scan-0001.jpg | | |
```
- **Sections** are `[sequence NAME]`, `[inbox]` and `[unplaced]`.
  - Lines before the first section belong to the Inbox. So a plain manifest,
    with no sections, is also a valid library.
  - Line order is sequence order, newest first.
- **Escapes.** Inside a field, `|` is written `\|` and a backslash `\\`. A
  file name that starts with `#` is written `\#`, so it isn't read as a
  comment.
- **`@naming RULE`** sets a sequence's naming rule. It's left out when the
  rule is the default.
- **The format is strict.** Unknown sections and unknown `@` settings are
  errors, and comments are dropped when Loom saves. `site.loom` and reels
  keep lines they don't know; my review suggested `library.loom` should too
  (§7.3).
- **Older files still open.** The first version's `sequence.loom` is picked
  up.

**`site.loom`**: one `name: value` per line. Settings this version doesn't
know are kept as they are.

| Setting | Values |
|---|---|
| `title`, `tagline` | text |
| `background`, `text`, `accent` | `#rrggbb` or `#rgb` |
| `font` | `sans`, `serif` or `mono` (the built-in stack, and the stand-in for a font file or link) |
| `font-source` | `built-in`, `file` or `link` |
| `font-file` | a path such as `fonts/Fraunces.ttf` |
| `font-link` | an address |
| `font-name` | the family name pages ask for |
| `font-embed` | `yes` carries the font inside each page; `no` keeps it beside the pages |
| `font-size` | 12–24 |
| `columns` | 1–10 |
| `phone-columns` | 1–4 |
| `gap` | 0–64 |
| `radius` | 0–32 |
| `shape` | `4:5`, `1:1` or `original` |
| `width` | 640–2400, or `full` |
| `show-number`, `show-title`, `show-year`, `show-material` | `yes` or `no` |

**`reels/NAME.reel`**: settings, then one picture per line.

| Setting | Values |
|---|---|
| `seconds` | 1–30 |
| `dissolve` | 0–5 |
| `move` | `varied`, `zoom-in`, `zoom-out`, `pan` or `still` |
| `strength` | `subtle`, `medium` or `bold` |
| `loop` | `yes` or `no` |
| `fit` | `fill` or `whole` |
| `videos` | `4:5` and/or `9:16` |
| `width` | 360–3840 |
| `fps` | 12–60 |
| `captions` | `yes` or `no` |
| `background`, `text`, `font`, `font-file` | Loom fills these in from the website settings |

- Each picture line is `file | seconds | move | title | details`.
- Paths are relative to the reel file, such as `../masters/2026/x.jpg`.
- The title and details columns hold each picture's caption. Loom fills them
  from the library and the website settings, so `loom-reel` can make the
  videos from the file alone.
- An empty seconds or move means the reel's own.
- Per-picture seconds and moves work in the file and the renderer, but the
  app has no controls for them.
- Unknown settings are kept.

## 6. Decisions, and why

### 6.1 Never lose anything
An archival tool must never lose a line. These rules came out of a
data-safety audit on 9 Nov (`f514242`), and reels got the same care in
`7170da5`. Don't break them.

1. **Originals outside the library are only ever read.** Nothing is moved,
   renamed, changed or deleted.
2. **Consolidate and the Renamer never overwrite a file.**
   - New files are created with `create_new`, and when a name is taken a
     free one is used instead.
   - Renames go in two phases, so names can swap.
   - A failed rename puts the file back under a free name.
3. **Text files are written safely:** to a temp file, flushed with
   `sync_all`, renamed into place, then the folder is flushed.
4. **Loom fingerprints what it last read or wrote:** `library.loom`,
   `site.loom` and the open reel.
   - **When it checks:** before saving, and when the window gets focus back.
   - **Changed outside only:** the file's version wins.
   - **Changed on both sides:** for the library and site, Loom asks "Use the
     file" or "Keep Loom's" and keeps the other beside it as `.outside` or
     `.unsaved`. A reel keeps the outside version as `.reel.outside`.
5. **A file Loom can't read is never saved over.**
   - An empty `library.loom` is an error, not an empty library.
   - A broken `site.loom` shows a banner on the Website screen and is read
     again once it's fixed.
6. **Quitting saves.** Anything that can't be written where it belongs is
   kept beside it as `.unsaved`. Opening another library stops if there are
   changes that couldn't be saved.
7. **Loom only writes into a `web/` folder it made,** marked by a
   `.loom-web` file inside it. Otherwise Consolidate stops before doing
   anything.
8. **Videos are written to `.NAME.making` and renamed when they're done.**
   Stop kills ffmpeg and removes the partial file.
9. **The thumbnail cache never lives inside the library.**
10. **Decode results carry a generation number** (§4).

### 6.2 Names: stable masters, numbered web images
- **On 9 November the artist chose stable master names.** Web images are
  just numbers.
- **Master rules can't use `{number}` or `{page}`.** The Renamer refuses
  them, so reordering never renames a master.
  - The pieces are `{sequence} {title} {year} {material} {original}`.
  - The default is `{sequence}/{title}`, giving
    `masters/2026/harbour-at-dawn.jpg`.
  - Untitled works keep their original names. Inbox and Unplaced use
    `inbox/{original}` and `unplaced/{original}`.
  - Rules from the first day used `{number}`. They still open, and the
    Renamer explains why to change them.
- **Running Rename again changes nothing** unless a title, year or rule
  changed. Twins named `-2` keep their names.
- **Web images are pure order,** `web/{sequence}/NNN.jpg` plus
  `thumbs/NNN.jpg`, rebuilt on every Consolidate. They count from the newest
  (001), and the numbers widen past 999.
- **Promised for the exporter:**
  - titles reach the site as captions and `alt` text, so bare numbers lose
    nothing;
  - pages link images with a version stamp, so browsers never show a stale
    picture after a reorder.
- **Still open:** should the default master rule file works by sequence
  (`{sequence}/{title}`) or by the year the work was made (`{year}/{title}`)?
  The question was still open on 9 November. Consolidate originally filed
  masters by year; the Renamer's default changed that to sequence.

### 6.3 Pages of 90, newest first
- `PAGE_SIZE` is 90 and the order is newest first, both from the brief.
- **New work goes to the front.** Pictures dropped or moved onto a page land
  first on that page. That was my reading of the mockup ("please correct
  me"), and the artist didn't correct it.
- **Still open:** on day one I asked whether "newest first" means sorted by
  year, or most recently added first, like a diary. There was no explicit
  answer. Order is manual today.
- The page card shows "84 / 90 · slots left".

### 6.4 Titles: 81 characters
- Titles started at 280 characters. The artist chose 81.
- Older titles that are longer are kept and shown as "N over", never cut.
- File names use roughly the first 60 characters of a title.

### 6.5 Dependencies and builds
- **eframe uses glow (OpenGL), not wgpu,** which is much smaller. Default
  features are trimmed: no accessibility support, no state persistence and
  no system fonts.
- **`image` decodes JPEG, PNG, WebP and TIFF only:** what a camera, scanner
  or editor makes. HEIC isn't read. My review suggested setting the phone to
  "Most Compatible" or converting with `sips`, rather than adding a decoder.
- **Liberation Serif (SIL OFL) is bundled** so the serif setting can be
  previewed: egui has no serif. It's about 394 KB, around 5% of the browser
  download. It lives in `loom-reel/assets/fonts` so the app and the videos
  share it.
- **`epaint` lays out reel captions.** It was already built for the app, so
  no new font crate was needed, and captions match the preview exactly.
- **ffmpeg is an external program, not a library.** There's no mature
  pure-Rust H.264 encoder.
  - Rust draws every frame. That gives smooth sub-pixel motion and
    dissolves with no dark dip; ffmpeg's own zoom filter jitters.
  - Without ffmpeg, `loom-reel` writes numbered PNG frames instead.
- **Optimisation.** Release builds use `opt-level = 2`. In dev builds,
  dependencies use `opt-level = 2` (image decoding is painfully slow
  unoptimised), but the workspace crates aren't optimised. Judge speed in
  `--release`.
- **Tried and rejected:**
  - link-time optimisation: an 8% smaller browser download, but slower
    builds and deploys;
  - a two-step image resize: no faster, and one pixel off in height.
- **JPEG only, so far.** AVIF needs a large encoder dependency, and JPEG XL
  has no good pure-Rust encoder. The brief asks for AVIF and JPEG (§7.1).
- **No file or folder picker.** It would need another crate. Consolidate's
  destination is typed, and a library is opened by dropping its folder on
  the window or with `loom-gui <folder>`. Loom reopens the last library on
  launch.

### 6.6 Speed (the "nimble pass", 9 Nov)
Measured with 24-megapixel JPEGs (half of them sideways phone photos), a
release build, on 4 cores:

| | Before | After |
|---|---|---|
| First screen of thumbnails | 4.5 s | 1.5 s, then 0.5 s on later opens |
| Jump from page 1 to page 3 | 11.7 s | 1.3 s |
| Memory after six pages of 90 | 728 MB and climbing | levels off near 490 MB |
| Consolidate, 12 photos | 13.3 s | 3.4 s |
| Idle | 0% CPU | 0% CPU |

How:
- **Thumbnails are cached on disk.** The key is a hash of path, size,
  modification time and a version. They're saved as JPEG, or PNG when
  there's transparency.
- **Decoding runs in parallel.**
- **Pictures are turned upright after scaling, not before.**
- **Off-screen work is cancelled.**
- **Only about three pages of thumbnails stay in memory** (`THUMB_KEEP` =
  270).
- **Web images are made on several threads.**
- **The grid reads captions from the page** instead of searching the
  library on every frame.

### 6.7 Fonts and the site's type
- **Three sources:**
  - **Built in:** Sans (the system font), Serif (Georgia) or Mono (Menlo or
    Consolas), so nothing needs to load.
  - **File:** dropped anywhere on Loom, then copied into `fonts/`. The family
    name is read from the file. By default the font is carried inside every
    page as a `data:` URL; otherwise it's kept once in `fonts/`.
  - **Link:** for example Google Fonts. The family name fills itself in. It's
    the one choice that isn't archival.
- **Each source keeps a built-in stand-in** in case the font can't load.
- **The preview draws TrueType and OpenType files only.** WOFF, WOFF2 and
  links use the stand-in, and the card says so.
- **Some files are refused, with a reason:**
  - `.ttc` collections;
  - damaged files;
  - fonts without outlines, such as colour-emoji fonts.
- **Tests check that the font code never writes a `<script>` tag.**
- **The reader was checked against the 160 fonts on the test machine.**
- **Pictures stay as files beside the pages,** not inside them: that would
  make each page tens of MB. So the archive is one self-contained folder
  that opens offline, not one file.
- **Licences.** A font used on a website must allow it. OFL fonts do; many
  commercial fonts need a web licence.

### 6.8 Reels
- **The work is split three ways:**
  - Loom describes a reel and previews it;
  - `loom-reel` makes the videos;
  - the timing and movement are worked out once, in `loom_core::reel`, so
    the preview can't disagree with the video.
- **Timing.** A picture's seconds include its dissolve into the next. So 6
  pictures at 5 s with 1.5 s dissolves loop in 6 × (5 − 1.5) = 21 s.
- **Looping.** A looping video starts and ends on the same frame.
- **Varied movement** goes by shape: a tall picture in a wide frame pans up
  or down, a wide one in a tall frame pans sideways, and anything else
  zooms.
- **Pixels.** Dissolves are blended in linear light, and pictures are
  sampled bilinearly with sub-pixel accuracy.
- **Captions** appear only in the 9:16 video.
  - Which fields show (title, year, material), the font and the colours all
    come from the website settings.
  - Captions take turns during a dissolve: the old one fades out in the
    first half and the new one fades in during the second. Overlapping
    captions were unreadable.
- **The 9:16 layout:** the 4:5 picture sits a little smaller and higher,
  with the caption under it.
  - This was shaped by where Instagram's own overlays fall, roughly the
    bottom 300–670 px and the right edge.
  - It's kept generic, with no platform names in the app or the code.
  - Those overlay figures come from third-party guides, so the first real
    upload is the test. The position is fixed in code for now, and I'd
    offered to move it up or down.
- **Output:**
  - H.264, yuv420p, tagged bt709, crf 18, 30 fps, with `+faststart`;
  - 1080 or 2160 px wide;
  - a 21 s video took about 45 s to make at 1080, and 2160 takes about four
    times as long.
- **No sound.** Music gets added wherever the video is posted.
- **Shapes.** I offered 4:5, 9:16, 1:1 and 16:9. The artist chose 4:5 and 9:16.
- **Desktop only.** Videos are made only in the desktop app. The browser
  plays and keeps reels.

### 6.9 Interaction details
- **Selection:**
  - click selects one;
  - Shift-click selects a range;
  - Cmd/Ctrl-click adds or removes one.
- **Marquee:** drag on the background. A plain drag replaces the selection,
  Shift adds and Cmd/Ctrl removes. It can start in the margins around the
  grid, so tiles at the edge are easy to catch.
- **Paint:** Shift-drag from an unselected tile, or any drag in Select mode,
  selects everything passed over. Cmd/Ctrl-drag unselects. Fast strokes are
  sampled so nothing is skipped, and both marquee and paint scroll at the
  edges.
- **Moving:**
  - Dragging a selected tile moves the whole selection, shown as a tilted
    stack with a count.
  - Dragging an unselected tile moves only that one, as in the mockup.
  - Dropping on a sequence in the sidebar moves the pictures there.
- **Zoom in the grid:** pinch, or Cmd/Ctrl + wheel. The plain wheel
  scrolls. Cmd/Ctrl with + and − also work, and F goes back to five across.
- **Zoom in Flip:** any vertical scroll zooms. Drag pans, double-click jumps
  in or out, and F fits. A sharper 4096 px view loads past 160%. egui's own
  keyboard zoom is turned off.
- **Remove:** takes a picture off a sequence into Unplaced. Removing it from
  Unplaced makes Loom forget it, but the file is never touched.
- **Keyboard:** Esc, Cmd/Ctrl+A, Cmd/Ctrl + and −, F, arrows in Flip, and
  Space for play or pause on the Reels screen (unless a control has the
  keyboard).

## 7. Discussed but never built

### 7.1 The exporter
This is the biggest piece of unfinished work, and it's the reason Loom
exists. Today the sidebar's "Export page" button only says "Export isn't
built yet. It comes in a later step."

**What's ready for it:**
- `Site::css()`: CSS variables `--site-background`, `--site-text`,
  `--site-accent`, `--site-font`, `--site-font-size`, `--site-columns`,
  `--site-phone-columns`, `--site-gap`, `--site-radius`, `--site-width` and
  `--site-tile-aspect`.
- `Site::font_head(FontFile::Inside(bytes) | FontFile::Beside(path))` and
  `font::data_url`.
- `layout` (the geometry), `PAGE_SIZE`, `page_count` and `page_range`.
- The web images and thumbnails that Consolidate makes.
- **The Website preview is the visual spec** (`paint_page` in
  `app/website.rs`):
  - the title and tagline at the top;
  - the grid, with its columns (fewer on phones), gap, corner radius and
    tile shape;
  - captions with a zero-padded number, the title, and the year · material,
    each as the settings choose;
  - a footer reading "Page 1 of N", with "Older →" in the accent colour;
  - previewed at 1440 px wide with 40 px margins, or 390 px with 16 px on a
    phone.

**What was said or promised:**
- The artist requested a site built with plain HTML and CSS alone.
- **From the brief:** AVIF and JPEG (maybe JPEG XL), at thumbnail and full
  size, 90 per page, newest first.
- **Archival:**
  - relative links, so the site works from disk or any host;
  - fonts can be carried inside each page;
  - pictures stay beside the pages.
- **Titles** become captions and `alt` text.
- **Images are linked with a version stamp,** because numbers shift when
  pictures are reordered.
- **Proposed in my review, not yet agreed:**
  - a `loom export <library> <folder>` command;
  - the same input always gives the same output;
  - pictures that haven't changed aren't re-encoded;
  - uploads stay with rsync or git;
  - the app's Export button calls the same code;
  - a page per picture, so each has a permanent link;
  - a static RSS feed;
  - JPEG first, adding AVIF only if file sizes call for it.

  Sharing Consolidate and export between the app and `loom` needs a small
  shared crate for desktop file work, because the command can't depend on
  the app. That changes CLAUDE.md's layout again, so it's the artist's call.

**Settle these with the artist first:**
1. **Numbering** (§7.2).
2. **The site’s layout.** The original preview was a proposal. Confirm the
   design with the artist before relying on it.
3. **Formats:** JPEG only, or the brief's AVIF and JPEG (and maybe JPEG XL).
4. **Publishing:** the page addresses, where the export goes, and how it's
   uploaded.
5. **"Export page":** one page at a time, or the whole site.
6. **Reels on the site.** A plain `<video autoplay muted loop playsinline>`
   needs no JavaScript, and it should go still for visitors who ask for
   reduced motion.
7. **CLAUDE.md:** whether to add "the site is plain HTML and CSS, no
   JavaScript" as a rule. I offered on 9 Nov and the artist didn't reply.

### 7.2 Stable numbering (the artist's decision, pending)
From the 9 Nov review:
- **The problem.** Page 1 is the newest 90 pictures, and web files count
  from the newest (001). Adding one picture shifts every picture across
  pages and renames every web file. The whole site changes, everything
  uploads again, and links break.
- **The proposal.** Number from the oldest and fill pages from the oldest,
  while still showing newest first. That matches the page card's "slots
  left":
  - adding work only touches the newest page and one file;
  - older pages freeze, so their addresses never change;
  - rsync uploads only what's new.
- **Fixed-width numbers too.** Today, at 1,000 pictures, 001 becomes 0001
  and every file is renamed.

I said "This changes how pages work, so it's your call." There has been no
answer yet.

### 7.3 Other review suggestions (9 Nov)
The artist approved only the bug fixes. The review suggested this order.
1. the fixes (done);
2. Undo and keyboard;
3. the numbering decision;
4. `loom export`;
5. folder rescan;
6. colour profiles.

Everything below is still open.

**More intuitive:**
- **Undo and Redo (Cmd/Ctrl+Z).** The biggest missing piece for arranging
  without fear. The library is small, so snapshots are cheap.
- **Grid keyboard:**
  - arrows move through the grid;
  - Enter opens Flip;
  - Backspace sends to Unplaced;
  - `?` shows the shortcuts.
- **Writing titles in Flip:** type under the picture, and Enter saves and
  moves to the next. Also set the year or material for many pictures at
  once.
- **Remember the view** (titles, numbers, shape, size) between sessions.
- **Library menu and right-click:**
  - recent libraries in the library menu;
  - right-click a picture for "Show in Finder" or "Open in editor".
- **Hide "Export page"** until it works.

**The command line:**
- `loom list` as tab-separated output;
- `loom add` reading paths from stdin.

**The folder:**
- rescan when Loom gets focus back, so new files appear in the Inbox;
- keep unknown lines and comments in `library.loom`.

**Picture quality:**
- **Colour.** Thumbnails ignore embedded colour profiles, so Display P3 and
  Adobe RGB pictures look duller in Loom than they will on the site. One
  pure-Rust colour crate would fix it. Web images already keep their
  profile.
- **Year from EXIF.** Read the capture year when a picture is added.

**Housekeeping:**
- **Strip debug symbols** from release builds: 18.6 MB down to 13.5 MB.
- **Keep the browser build as a demo,** and stop adding browser-only
  features.
- **Maybe drop Select mode.** It overlaps with Shift/Cmd-click and the
  marquee.
- **Split `app/mod.rs`** when Undo lands.

**Deliberately left out:**
- tags or a search database;
- cloud upload or sync;
- image editing;
- plugins and accounts;
- a settings screen;
- JavaScript on the site.

History is git's or Time Machine's job.

### 7.4 Other offers and ideas not taken up
- **More website settings:**
  - an About page or intro text;
  - caption size and position;
  - what happens on hover.
- **Inter for Loom's own lettering,** to match the mockup more closely.
- **A `.zip` archive of a library.** The artist first asked for "a single file
  repository". Loom makes one folder, which is easier to open, back up and
  sync.
- **A folder picker.**
- **A downloadable desktop build for Mac.**
- **A different key for paint selection.** Today it's Shift, or Select
  mode.
- **Reels:**
  - 1:1 and 16:9 shapes;
  - music, or a single audio file;
  - a focus point per picture;
  - a reels section on the website;
  - controls for per-picture seconds and moves;
  - the 9:16 caption sitting higher or lower, which was the last open
    question in the conversation.

## 8. Known limitations
- **No exporter** (§7.1). There's also no undo or redo.
- **No file dialogs.** Libraries open by dropping a folder, with
  `loom-gui <folder>`, or by reopening the last one.
- **The browser build is limited:**
  - pictures aren't kept between visits;
  - no Consolidate, renaming files or making videos;
  - fonts are kept in localStorage, which is small;
  - decoding runs on the main thread, so a big drop can stutter.
- **Never run on macOS or Windows** (§3).
- **Thumbnails aren't colour-managed.** HEIC isn't read.
- **Web image numbers shift** when pictures are added or reordered (§7.2).
- **Comments in `library.loom` are lost** on save, and unknown lines are
  errors.
- **WOFF, WOFF2 and linked fonts** aren't drawn in Loom's previews or
  videos; a stand-in is used.
- **Reels:**
  - silent;
  - the 9:16 caption position is fixed;
  - renaming a reel doesn't rename videos already made, in case they're
    posted;
  - Consolidate brings reels along but not their videos, which can be
    remade;
  - per-picture settings can only be changed by hand.
- **Consolidate's `README.txt` doesn't mention `reels/`.**
- **Accessibility is off** (eframe's accesskit feature isn't enabled).
- **`app/mod.rs` is large**, about 2,000 lines.

## 9. Outstanding work
A suggested order. Check priorities with the artist before starting.

1. **Settle the exporter's open questions** (§7.1, §7.2), then build it. It's
   the purpose of the tool.
2. **Undo and Redo, and grid keyboard navigation.**
3. **A way for the artist to run the desktop app on their Mac,** either build
   instructions or a release build from CI, and a check of the Mac-specific
   behaviour (§3).
4. **Small fixes:**
   - a working "Export page" button, or a hidden one;
   - `reels/` in `README.txt`;
   - stripped release binaries.
5. **The rest of §7.3 and §7.4,** as the artist chooses.

## 10. Checks and testing
- **Before every push:** `cargo test --workspace` (CLAUDE.md).
  - There are 110 tests: 78 in core, 28 in the app and 4 in loom-reel.
  - `loom-cli` has none.
  - The loom-reel test makes a real MP4 when ffmpeg is installed.
- **Kept clean by convention:**
  - `cargo clippy --workspace --all-targets` and
    `cargo clippy --workspace --target wasm32-unknown-unknown`, with no
    warnings;
  - `cargo fmt --all --check`.
- **Builds:**
  - CI runs `cargo build -p loom-core --target wasm32-unknown-unknown`;
  - `loom-reel` also builds for wasm32, with its rendering and command
    switched off there;
  - for the browser build locally, run `trunk serve` in `loom-gui`.
- **How features were checked.** The helper scripts were scratch files, so
  they're not in the repo.
  - **The desktop app** ran under Xvfb (`Xvfb :99 -screen 0 1400x880x24`).
    It was driven with xdotool and screenshotted with ImageMagick.
    - egui sliders respond only to drags, so an instant click doesn't
      register. Use mousedown, wait about 0.12 s, then mouseup.
    - Run `xdotool windowfocus --sync` before sending keys.
  - **Save on quit:** close the window with WM_DELETE_WINDOW a fraction of
    a second after an edit.
  - **Outside changes:** give another window focus (such as an xterm), edit
    the file, then focus Loom again.
  - **Stopping Loom:** use `pkill -x loom-gui`. `pkill -f` matched the test
    shell itself.
  - **The browser build** ran in Playwright with Chromium against a local
    build. Headless WebGL needed
    `--use-gl=angle --use-angle=swiftshader --enable-unsafe-swiftshader`.
    - Ctrl+A doesn't reach the canvas, so select with a click and a
      Shift-click.
    - Read `loom/…` keys from localStorage to check what was saved.
  - **Videos:** check them with ffprobe (codec, size, frame count, colour
    tags), and compare frames extracted with ffmpeg against the preview.
  - **Speed:** 24-megapixel JPEGs, half of them sideways phone photos, in a
    release build.
- **The test library** (a copy of a "Gallery Library" with test pictures)
  was a scratch folder and is gone. The automated tests make their own files
  in temp folders.

## 11. Gotchas
- **egui 0.37 changed its API:**
  - `Id::unique` replaces `Id::new`;
  - `ui.scope_id()` replaces `ui.id()`;
  - panels are `egui::Panel::left`, `right` and `top`;
  - scroll offsets come from `clamped_offset()`.
- **The ⌘ glyph is missing from egui's font.** Shortcut hints say "Cmd +"
  or "Ctrl +" depending on the OS.
- **Buttons don't take keyboard focus when clicked.** Check
  `ctx.memory(|m| m.focused())` before treating Space as play/pause.
- **A clipped painter hides strokes at a frame's edge.** The 9:16 frame is
  drawn with the unclipped `ui.painter()`.
- **Browsers report the mouse wheel in pixels,** like trackpads. That's why
  any vertical scroll zooms in Flip.
- **On wasm32 there are no threads.** Anything that spawns one must be
  behind `cfg`.
- **Two things never made it into the repo:** the mockup PDF and the
  session's test pictures. Ask the artist for the mockup if you need it.

## 12. History

| Date | Commit | What |
|---|---|---|
| 8 Nov | `e1809ae` | Workspace, manifest format, a first grid, web deploy |
| 8 Nov | `6c5ec6c` | "Make Loom about the work": wall labels, nothing technical on screen, page preview |
| 8 Nov | `c00aadf` | The mockup: dark tokens, sequences sidebar, 4:5 grid, Flip |
| 8 Nov | `781ac7d` | Pinch and wheel zoom with F to reset; Consolidate |
| 9 Nov | `ad022ea` | Flip: scrolling zooms in browsers too |
| 9 Nov | `62e2796` | Selection gestures, group moves, story titles, the Renamer |
| 9 Nov | `bf49c1a` | 81-character titles; stable master names, numbered web images |
| 9 Nov | `893baa5` | Website settings with a live preview |
| 9 Nov | `e0d0567` | Preview scroll bar kept clear of the rounded corners |
| 9 Nov | `86bde99` | Website fonts (built in, file, link); marquee from the margins |
| 9 Nov | `8fa02bc` | The nimble pass |
| 9 Nov | `f514242` | Data-safety fixes from the review |
| 10 Nov | `273d9d0` | Reels |
| 10 Nov | `7170da5` | Reels never write over changes made outside Loom |

The November discussion ended with a question about the vertical placement
of the picture and caption in the 9:16 Reel layout.
