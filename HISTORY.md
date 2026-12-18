# How Loom was made

Loom began on 8 November 2026 as a way for an artist to arrange their
pictures into a visual diary. This public repository starts with a single
commit on 18 December 2026. The 21 commits before it are kept in a private
archive. This file tells their story so the reasoning behind Loom stays
with the code.

Commit numbers such as `e1809ae` refer to that private archive. They will
not open here. They match the table in [HANDOVER.md](HANDOVER.md), section 12.

## Who made it

AI coding assistants wrote Loom for the artist, and the artist made the
design decisions. Claude built the first version in November. Codex took
over in December. The assistants passed work to each other through the
Markdown files in this repository: [CLAUDE.md](CLAUDE.md) holds the rules,
[AGENTS.md](AGENTS.md) points to them, and [HANDOVER.md](HANDOVER.md)
records what the code alone doesn't show.

| When | What happened | Commits | By |
|---|---|---|---|
| 8 Nov | From a text file to a gallery wall | 4 | Claude |
| 9 Nov | A working tool: selection, naming, website, speed, safety | 8 | Claude |
| 10 Nov | Reels | 2 | Claude |
| 14 Dec | The handover | 1 | Claude |
| 17 Dec | The December update: Instagram, conversions, publishing | 6 | Codex |
| 18 Dec | Going public | 1 (this repository) | Codex |

Claude's commits added about 23,500 lines and Codex's about 19,900. Loom grew from 1,300 lines of Rust on its first commit to 16,800
by the end of November and 33,300 by mid-December. Its tests grew from 110 at
the end of November to 257.

## 1. 8 November: from a text file to a gallery wall

**The first commit** (`e1809ae`) set the foundations that still hold:
- a Rust workspace whose core library has no dependencies and also
  compiles for the browser;
- a library file anyone can read and edit by hand, one picture per line:
  `filename | title | year | material`;
- tests, a browser build and automatic deployment to GitHub Pages from
  day one.

**Fifteen minutes later came the first change of direction** (`6c5ec6c`,
"Make Loom about the work"). File names and file syntax left the screen.
Pictures kept their own shapes on a quiet wall, with wall labels like a
gallery's, and new pictures started as "Untitled". The sequence saved
itself. From then on, Loom spoke about artworks rather than files.

**The artist's mockup came next** (`c00aadf`). It set the dark palette
(background `#121212`, accent `#E2612D`), the 4:5 tiles, the sidebar of
sequences and the Flip view. Pictures now lived in named sequences, the
Inbox or Unplaced. Removing a picture moves it to Unplaced: Loom never
deletes anything from disk.

**Zoom and Consolidate closed the day** (`781ac7d`). Consolidate copies
every picture into one tidy library folder (`masters/`, `web/`, `thumbs/`).
The originals are only ever read.

## 2. 9 November: a working tool

- **Browsers report mouse wheels differently** (`ad022ea`). The fix was
  checked in a headless browser against a real web build.
- **Selection by hand** (`62e2796`): Shift and Cmd/Ctrl clicks, a marquee,
  "painting" across tiles, and moving a whole selection as one tilted
  stack. The same commit added story titles and the Renamer.
- **Rethought eleven minutes later** (`bf49c1a`). Titles became 81 characters,
  one line of story. A master file's name may no longer depend on its
  position, so reordering never renames a master. The website copies are
  simply numbered instead.
- **Website settings with a live preview** (`893baa5`, `e0d0567`,
  `86bde99`): colours, type and layout, kept in a plain text file
  (`site.loom`). To support fonts without new dependencies, Loom reads font
  files itself. That reader was checked against every font on the
  development machine.
- **The "nimble pass"** (`8fa02bc`) was measured before and after. The
  first screen of thumbnails dropped from 4.5 s to 1.5 s, then 0.5 s on
  every later visit. A jump to page 3 dropped from 11.7 s to 1.3 s. Memory
  levels off at about 490 MB instead of climbing past 728 MB. Link-time
  optimisation was tried and left out, because it slowed every build.
- **A data-safety review** (`f514242`) turned every reproduction into a
  test:
  - saves can no longer leave a half-written file;
  - an empty library file is reported instead of loaded and saved over;
  - edits made outside Loom are noticed, and Loom asks which version
    to keep;
  - a file name starting with `#` no longer vanishes;
  - a section name in Greek no longer crashes the app.

## 3. 10 November: Reels

Reels are slow videos of a selection, each picture drifting and
dissolving into the next (`273d9d0`). They brought a new crate,
`loom-reel`, which draws every frame and hands it to ffmpeg. It makes a
4:5 video and a 9:16 video with captions. Reels are plain text files too,
so they got the same never-overwrite care straight away (`7170da5`).
November ended on an open question: where the picture and its caption
should sit in the 9:16 layout.

## 4. 14 December: the handover

Loom rested for five weeks. Then Claude wrote `HANDOVER.md` (`2aa760c`,
943 lines) so another assistant could carry on. It covers:
- what Loom is for and how the artist wants it to feel;
- every decision and its reason;
- what was discussed but never built, with the exporter first;
- the known limits.

From here, Codex continued the work.

## 5. 17 December: the December update

Codex built this on a branch and merged it the same day (`f69bb78`). The
main commit (`4a05489`, 76 files) brought three things:
- **An Instagram planner:** a profile grid, a nine-cover marquee and a
  release queue, kept apart from the website's sequence;
- **Photo conversions:** JPEG XL, WebP, AVIF, HEIC, PNG, TIFF and OpenEXR
  copies beside untouched originals;
- **Website publishing:** a static gallery to preview and export.

Three follow-ups made Loom more careful and faster:
- `05a3d19` checks for outside edits before `loom fmt` rewrites a library;
- `9e5a70f` keeps large imports and group moves responsive;
- `e08ef06` streams Reel exports through a shared ZIP writer.

The last private commit (`61b3003`) removed the development machine's own
folder paths from the browser build. It was the first step towards
publishing.

## 6. 18 December: going public

The artist wanted Loom public, partly because GitHub Actions are free
for public repositories, but without their personal identity attached.
Codex did the work:
- The original repository became the private `Loom-archive`, with its
  full history kept and backed up.
- This repository starts fresh with one commit (`4cc230c`) under the
  project's pseudonymous identity, with personal details edited out of
  the documentation.
- The licence changed from MIT to Apache 2.0 for the code and
  CC BY 4.0 for the documentation (see [NOTICE](NOTICE)). The artist keeps
  the rights to their own photographs, films and writing.
- Claude then checked it separately, from a fresh, signed-out download,
  and found no personal details in the files, the commit or the font
  metadata.

## 7. Next: Kiln

The next chapter is under way: **Kiln**, a module that brings pictures
from the artist's own camera into Loom's Inbox. It will be recorded here
when it arrives.

## What runs through the whole story

- **Never lose anything.** Saves are atomic, outside edits are kept, and
  nothing is deleted from disk. Originals are only read.
- **Talk about the work, not the files.** The screen shows pictures,
  titles and sequences, never syntax.
- **Plain text a person can edit,** with no serde: `library.loom`,
  `site.loom` and reels can all be opened and changed by hand, and Loom
  respects those changes.
- **Few dependencies.** Every new crate must be justified. The core
  compiles for both desktop and browser.
- **Measure, then claim.** Speed work came with before-and-after numbers,
  and fixes came with tests.

## The commit record

Below is every commit message from the private archive, in order. Only
two kinds of edit were made: links to private working sessions were
removed, and the artist's name became "the artist". The author is shown
as the assistant who wrote the commit; the December commits were made
under the project's identity.

### 8 Nov 2026 · Start Loom: workspace, manifest format, egui sequencing grid, web deploy

`e1809ae` · Claude · a merge

- README, CLAUDE.md, MIT LICENSE, .gitignore.
- loom-core (no dependencies, native + wasm32): hand-parsed line-based
  manifest (filename | title | year | material) with escapes, line-numbered
  errors and round-trip tests; reorder helpers; a Storage trait for front
  ends plus an in-memory implementation.
- loom-cli: `loom check|list|fmt|init`.
- loom-gui (eframe/glow): drop images in, drag to reorder in a thumbnail
  grid, edit title/year/material, copy the manifest. Thumbnails are decoded
  once off the UI path and uploaded as textures only when visible.
- GitHub Actions: cargo test, wasm32 build of loom-core, trunk build of
  loom-gui, deploy to GitHub Pages on pushes to main.

### 8 Nov 2026 · Make Loom about the work: gallery wall, wall labels, page preview

`6c5ec6c` · Claude · 9 files, +1226 / -273 lines

- Images keep their own shape in flowing rows on a quiet neutral wall
  (light or dark), with a size slider. Layout and drop-position math live
  in loom-core/layout.rs, with tests.
- Wall labels under each work (title in italics, then year and material),
  shown always, on hover, or not at all. New images start "Untitled"
  instead of showing their filename.
- No file syntax on screen. Clicking a work opens a details card (large
  view, title, year, material, remove). The sequence saves itself: to
  sequence.loom beside the images on desktop, in browser storage on the
  web. An unreadable saved sequence is never overwritten.
- Preview: the sequence as site pages of 90, as arranged or newest first;
  clicking a work returns to it in Arrange.
- Plain language throughout. Thumbnails cached at 512px.
- Desktop: `loom-gui <folder>` opens a folder's saved sequence plus any
  new images in it.

### 8 Nov 2026 · Apply the Loom mockup: dark tokens, sequences sidebar, 4:5 grid, flip view

`c00aadf` · Claude · 23 files, +4169 / -1203 lines

Design tokens from the mockup: background #121212, panel #181818,
cards #1f1f1f, accent #E2612D, 10px tile radius (loom-gui/src/theme.rs).

Library model (loom-core/library.rs, tested): images live in named
sequences (newest first), the Inbox, or Unplaced. Saved as one line-based
file with [sequence NAME] / [inbox] / [unplaced] sections; a plain manifest
still reads as an inbox. Also a uniform-grid layout and page ranges.

Window, following the mockup:
- Sidebar: sequences with counts, Inbox and Unplaced, new sequence,
  rename/delete by right-click, a page card with progress ring and slots
  left, and an Export page button (export itself comes later).
- Top bar: back + title, "Page N · newest first" with page arrows,
  Grid / Flip, Select, and a ··· menu (show number / title / year,
  grid shape 4:5, 1:1 or original, zoom in/out).
- Grid: rounded 4:5 tiles cropped to fill, sequence numbers, accent
  selection with check, select mode, drag with a tilted lifted tile,
  dashed empty slot and accent drop line; drop onto a sidebar sequence to
  move it there.
- Floating bar: N selected · Details · Move to page · Remove (removing
  keeps images in Unplaced; nothing is ever deleted from disk).
- Flip: one image at a time, large (1600px view decoded in the
  background), arrow keys to turn.
- Details panel for title, year and material.

Desktop saves library.loom in the image folder (sequence.loom from the
first version is picked up). The CLI understands sections.

### 8 Nov 2026 · Add pinch/wheel zoom with F to reset, and Consolidate

`781ac7d` · Claude · 18 files, +2183 / -125 lines

Zoom
- Grid: pinch on a trackpad or Ctrl/Cmd + mouse wheel scales the tiles
  smoothly, keeping the picture under the pointer in place. The plain
  wheel still scrolls. Cmd/Ctrl + and -, and the ··· menu, step the size;
  F returns to five across. egui's whole-interface keyboard zoom is off.
- Flip: mouse wheel or pinch zooms at the pointer, drag or two-finger
  scroll to look around, double-click to jump in and out, F to fit. A
  sharper 4096 px close-up loads past 160%.
- Pictures now load the right way up (camera orientation), in thumbnails
  and web images alike. TIFF masters can be read.

Where images live (desktop)
- Images outside the library folder are remembered by their full path,
  so pictures from several places can be found again.
- A new library lives in Pictures/Loom; the last library reopens at
  launch; dropping a folder that has a library.loom opens it.

Consolidate (desktop, from the menu on the library's name)
- Copies every image into one library folder: masters/{year}/ with
  readable names from titles (accents folded, never overwriting), plus
  web/{sequence}/NNN-title.jpg at 2048 px and thumbs/ at 600 px in
  sequence order, with the original colour profile. Writes library.loom
  and a README, then Loom works from the new folder.
- Originals are only read: nothing is moved, renamed, changed or
  deleted. Copies keep their dates and are size-checked. Images that
  can't be found keep pointing to where they were.
- If the library is already consolidated, it brings outside images in
  and rebuilds the web images in place. Progress with Stop; stopping
  while copying leaves the current library in charge.
- Naming is planned in loom-core (consolidate.rs) with tests; the copying
  and image work are tested against real files.

### 9 Nov 2026 · Flip: scrolling zooms in the browser too; hide caption while zoomed

`ad022ea` · Claude · 1 files, +22 / -19 lines

Browsers report mouse wheels in pixels, like trackpads, so in the web
build a plain wheel in Flip didn't zoom. Now any vertical scroll over the
picture zooms (wheel or two fingers), on desktop and web alike; dragging
moves around a close-up. The caption under the picture is hidden while
zoomed in, so it never sits on top of a wide picture.

Checked in a local headless Chromium against a wasm build of this commit:
Ctrl+wheel scales the grid, F resets, and the wheel zooms in Flip.

### 9 Nov 2026 · Selection gestures, group moves, story titles, and the Renamer

`62e2796` · Claude · 13 files, +1539 / -289 lines

Selection
- Shift-click selects everything between the last click and this one;
  Cmd/Ctrl-click adds or removes one.
- Drag on the background draws a marquee: plain replaces, Shift adds,
  Cmd/Ctrl removes. The selection updates live.
- Paint: Shift-drag from an unselected tile (or any drag in Select mode)
  selects everything you pass over; Cmd/Ctrl-drag unselects. Fast strokes
  are sampled so nothing is skipped. Marquee and paint scroll at the edges.

Group moves
- Dragging a selected tile picks up the whole selection: a tilted stack
  with a count, dashed empty slots, and the drop line. Drop in the grid or
  on a sidebar sequence and they move together, in order, still selected.
  Dragging an unselected tile still moves just that one (as in the design).

Titles
- A title can be a line of story: up to 280 characters (TITLE_LIMIT in
  loom-core), with a counter; the field wraps and line breaks become
  spaces. Flip shows up to three centred lines; grid captions end in an
  ellipsis. File names use about the first 60 characters.

Naming rules and the Renamer
- loom-core/naming.rs: per-sequence rules built from {sequence} {number}
  {page} {title} {year} {material} {original}; slashes make folders;
  checked for unknown pieces, forbidden characters, ".." and rules that
  wouldn't tell images apart. Default {sequence}/{number}-{title}.
- Saved as an @naming line under each [sequence] in library.loom.
- Consolidate names masters and web images by the rules (Inbox and
  Unplaced keep their own names under inbox/ and unplaced/).
- Renamer window (sequence right-click or the menu's Files section):
  rule field, clickable pieces, live preview, and on desktop
  "Save & rename" for masters already in the library. Renaming moves
  files aside first so names can swap, never overwrites, never touches
  anything outside masters/, puts back what it can't rename, and tidies
  emptied folders. Thumbnails carry over without reloading.
- Shortcut hints read Cmd/Ctrl instead of a symbol missing from the font.

### 9 Nov 2026 · Titles to 81 characters; stable master names, numbered web images

`bf49c1a` · Claude · 7 files, +281 / -127 lines

Titles
- TITLE_LIMIT is 81: one line of story. The counter warns near the end;
  older, longer titles are kept as written and shown as "N over", never cut.

Naming
- Master names are stable: a naming rule can't use {number} or {page}, so
  reordering never renames a master. Rules use {sequence} {title} {year}
  {material} {original}; the default is {sequence}/{title}
  (masters/2026/harbour-at-dawn.jpg). Rules saved by the previous version
  still read, and the Renamer explains why to change them.
- Renaming keeps every name that already fits the rule (including "-2"
  twins), so running it again after reordering changes nothing; only a
  changed title, year or rule renames anything.
- Web images are simply numbered in sequence order, newest first:
  web/2026/001.jpg and web/2026/thumbs/001.jpg (wider numbers past 999),
  one folder per sequence, rebuilt each time.
- The Renamer previews each master name beside its web number.

### 9 Nov 2026 · Website settings: colours, type and layout for the site, with a live preview

`893baa5` · Claude · 13 files, +1433 / -18 lines

A new Website screen (sidebar → Site → Website) sets how the site's pages
will look before anything is exported:

- Site: title and tagline.
- Colours: Dark, Light, Paper and Stone starting points, then background,
  text and accent with a picker or a hex value.
- Type: sans, serif or mono, and the text size.
- Layout: columns on desktop and on phones, space between pictures,
  corner radius, tile shape (4:5, 1:1 or original), page width or full
  width.
- Under each picture: number, title, year, material.

The preview on the right draws a page of the current sequence with those
settings, as a desktop window or a phone.

Settings live in loom-core (site.rs) as a plain `name: value` text file,
site.loom, saved next to library.loom on desktop and in browser storage on
the web. Unknown lines are kept, so later settings and hand edits survive.
Site::css() turns them into CSS variables for the exporter to use later.

Liberation Serif (SIL OFL 1.1, assets/fonts) is bundled only so the preview
can show the serif setting; egui has no serif of its own.

### 9 Nov 2026 · Website preview: keep the scroll bar clear of the rounded corners

`e0d0567` · Claude · 1 files, +8 / -2 lines

The phone preview's scroll bar ran the full height of the screen and poked
out past its rounded corners into the bezel. It now sits a little inside
the edge, on the straight part only.

### 9 Nov 2026 · Website fonts: built in, a font file carried inside each page, or a link; marquee from the margins

`86bde99` · Claude · 10 files, +1720 / -53 lines

Fonts
- The Type card chooses where the site's type comes from:
  - Built in: Sans, Serif or Mono, fonts every visitor already has.
  - File: drop a .ttf, .otf, .woff or .woff2 anywhere on Loom. It is
    copied into the library's fonts/ folder (in the browser, into its
    storage), becomes the site's font, and the Website page opens. The
    family name is read from the file. "Carry it inside each page" puts the
    whole font in every page as a data: address, so page and font can never
    be separated (the card says how many KB that adds); off, it is kept once
    in fonts/ beside the pages.
  - Link: a font on another site, such as a Google Fonts address; the family
    name fills itself in. The card says pages will depend on that site.
  - Each source keeps a built-in stand-in, used if the font can't load.
- The preview draws with the font file itself (TrueType and OpenType; the
  WOFF wrappers use the stand-in, and the card says so).
- loom-core/font.rs reads font files without new dependencies: kind from
  the first bytes, the family name from the name table, a check that the
  file has what a renderer needs (egui stops on a file it can't read), and
  base64 for data: addresses. Checked against every font on this machine:
  all read with the right family name, and nothing accepted fails in the
  reader egui uses.
- Site gains font-source, font-file, font-link, font-name and font-embed
  in site.loom. Site::font_head writes what a page's <head> needs, as plain
  HTML and CSS: @font-face with the font inside the page or beside it, or a
  <link> for a stylesheet. No JavaScript.
- Consolidate carries the font file into the new library, and its README
  mentions site.loom and fonts/. Broken files and .ttc collections are
  turned away with a reason.

Selection
- A selection box can start in the margins around the grid (either side and
  the strip under the top bar), so tiles at the very edge are easy to
  catch; clicking there clears the selection like the background does. The
  box starts exactly where the button went down.

### 9 Nov 2026 · Nimble pass: thumbnails kept between sessions, decoded in parallel, and only what's on screen

`8fa02bc` · Claude · 6 files, +584 / -92 lines

Measured on 24-megapixel JPEGs (half of them phone photos stored sideways),
release build, 4 cores:

- Opening a library: first screen of thumbnails in 4.5 s before; now 1.5 s
  the first time and 0.5 s every time after.
- Jumping from page 1 to page 3: 11.7 s before page 3 filled in; now 1.3 s.
- Browsing six pages of 90: memory grew ~100 MB a page (728 MB and
  climbing); now it levels off at about 490 MB.
- Consolidate, 12 photos with web images: 13.3 s, now 3.4 s.
- Idle: already 0% CPU in every view; unchanged.

How:
- Thumbnails are kept in the system's cache folder (never in the library),
  named after the picture's path, size and modification time, so an edited
  picture gets a fresh one. JPEG, or PNG when see-through. The oldest are
  cleared past 1 GB.
- Up to four worker threads decode at once (all cores but one).
- Phone photos are turned the right way up after scaling down, not before:
  turning the full-size picture cost as much as decoding it. Same for
  Consolidate's web images, which also skip a full-size copy.
- Thumbnails that leave the screen before they're decoded leave the queue,
  so what you're looking at now comes first.
- Only the three most recently seen pages of thumbnails are held; the rest
  come back from the cache in milliseconds when shown again.
- Consolidate makes web images on several threads, still reporting progress
  and stopping when asked.
- The grid reads titles and years from the page instead of searching the
  whole library for each tile, every frame; opening a folder checks names
  against a set and only asks the system for real paths when needed.

Tried and left out: link-time optimisation (about 8% smaller download, but
slower builds on every push).

### 9 Nov 2026 · Fixes from the data-safety review: never lose a line, never overwrite

`f514242` · Claude · 11 files, +1062 / -175 lines

Saving
- Saves are flushed to the disk before they replace the old file, so a
  crash or power cut leaves the old file or the new one, never an empty or
  half-written one. `loom fmt` now writes the same safe way.
- An empty library.loom is reported, not loaded as an empty library and
  then saved over.
- Quitting saves what's left (no more losing an edit made in the last
  second). If something can't be written where it belongs, Loom keeps it
  beside it as library.loom.unsaved.
- Opening another library stops if this one has changes that couldn't be
  saved, instead of dropping them.

Changes made outside Loom (a text editor, `loom fmt`, a sync service,
another Loom)
- Loom remembers what library.loom and site.loom held when it last read or
  wrote them, and looks again before saving and when you come back to the
  window. With nothing unsaved in Loom, the file is read again. With
  changes on both sides, Loom asks which should stay ("Use the file" or
  "Keep Loom's") and keeps the other beside it (.unsaved / .outside).
- Website settings that can't be read are never written over, after
  Consolidate or a failed save included; the Website page says why, and
  the file is read again once fixed. Consolidate carries such a file along
  as it is.

The library file
- A file name starting with # is written as \# so it isn't read back as a
  comment (the image used to vanish on every reload).
- A section name in another script ([Ελλάδα]) is an error message, not a
  crash on launch.

Consolidate and the Renamer
- Into a new folder, masters already in the library now come along (the
  new library used to point at files that weren't there).
- A web/ folder Loom didn't make is never written into or cleared; Loom
  stops before doing anything and says so.
- The Renamer never gives a name still held by an image it couldn't move
  (a missing file) to another image, and a file put back after a failed
  rename never replaces another.
- Pictures follow renames all at once, so chains and swaps don't show one
  work's picture on another; decodes asked for under old names (or another
  library) are dropped instead of landing on the wrong picture.

Moving
- "Move to page" within a sequence lands on that page (it was one page
  early).

New tests cover each of these; the review's reproductions now pass.

### 10 Nov 2026 · Reels: slow videos of a selection, each picture drifting and dissolving

`273d9d0` · Claude · 23 files, +3708 / -79 lines

Select pictures, press Reel, tune a few options with a live preview, then
Make videos. Each reel is a small text file in the library's reels/
folder; its videos are made beside it.

- loom-core/reel: the reel file format (key: value settings, then one
  picture per line), and the timing and movement shared by the preview
  and the renderer: spans, loops, dissolves, zoom/pan by shape.
- loom-reel (new crate): draws every frame (sub-pixel movement, linear
  light dissolves, captions laid out by epaint) and hands them to ffmpeg
  for H.264 MP4, or writes numbered PNG frames when ffmpeg is missing.
  A 4:5 video with the picture filling the frame, and a 9:16 one with the
  picture framed and its caption under it. Also a CLI:
  loom-reel [--frames] FILE.reel. The serif font moved here so the app
  and the videos share it.
- Loom: a Reel button for the selection, a Reels section in the sidebar,
  a Reels screen (timing, movement, picture fit, videos and size) with a
  live preview that plays, scrubs, and pauses with space. Videos are made
  in the background with progress, Stop and Show in folder; stopping
  leaves nothing half-made. Captions, colours and type come from the
  website settings. Reels save as they change and on quit, follow their
  pictures through the Renamer and Consolidate, and ask before they're
  deleted. The browser build plays and keeps reels; videos are made on
  the desktop.

### 10 Nov 2026 · Reels never write over changes made outside Loom

`7170da5` · Claude · 3 files, +128 / -10 lines

A reel is a text file meant to be read and edited by hand too, so it
gets the same care as library.loom and site.loom:

- Loom remembers each open reel's file as it last read or wrote it.
  Coming back to the window, a reel changed elsewhere is read again,
  and reels added or removed by hand show up (or go) in the sidebar.
- If the file changed outside while Loom also has a change to save, the
  other version is kept beside it as NAME.reel.outside, and the reel
  says so. A file that can't be read as it is now is never saved over
  without being kept.
- A save that fails is tried again a few seconds later, not every frame.

### 14 Dec 2026 · Handover notes for whoever continues Loom

`2aa760c` · Claude · 2 files, +943 / -0 lines

- HANDOVER.md: what the repository doesn't show.
  - What Loom is for, from the artist's brief.
  - How the artist wants it to feel and to be worked with.
  - The architecture and the files Loom keeps.
  - The decisions behind the code, and the data-safety rules.
  - What was discussed but never built, the known limits and the open
    questions (the exporter first).
  - How things were checked.
- AGENTS.md: points coding agents other than Claude to CLAUDE.md's rules
  and to the handover.

### 17 Dec 2026 · Plan Instagram releases, convert photographs and publish a static gallery

`4a05489` · Codex · 76 files, +19057 / -1013 lines

- Bring the pending planner, TryPost handoff, image formats, website previews and folder export together on the latest handover.
- Keep original files and their linked copies separate from generated media.
- Include regression tests and instructions for local use.

### 17 Dec 2026 · Check the library for outside edits before formatting it

`05a3d19` · Codex · 2 files, +49 / -19 lines

- Parse the same text that passed the empty-file check and skip unchanged writes.
- Refuse to replace a newer edit while the formatted file is being prepared.
- Close both CLI files by scope so the WebAssembly workspace checks are clean.

### 17 Dec 2026 · Keep large picture imports, group moves and repeated titles responsive

`9e5a70f` · Codex · 6 files, +343 / -172 lines

- Insert each batch together and validate selections in one pass.
- Preserve existing labels, requested order and occupied names.
- Skip repeated numbering attempts and copying every converted file record on each grid frame.

### 17 Dec 2026 · Stream Reel exports and share the browser ZIP writer

`e08ef06` · Codex · 6 files, +366 / -125 lines

Pack desktop films in 64 KiB chunks. Read browser films in 1 MiB slices and store completed ZIP parts as blobs for queues, websites and converted photos. Reject partial and duplicate movies before an export becomes visible.

Exercise checksum repairs, truncated and growing files, duplicate cleanup and preservation of earlier exports.

### 17 Dec 2026 · Merge the Instagram planner, photo conversions, website publishing and performance fixes

`f69bb78` · Codex · a merge

### 17 Dec 2026 · Remove local home paths from the browser release and check before deployment

`61b3003` · Codex · 2 files, +71 / -1 lines

Document a desktop release with source paths remapped and symbols stripped. Keep the same relative URL for Pages.

