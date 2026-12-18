# Loom

A personal tool for sequencing an artist's images into a visual diary.
Pure Rust, minimal dependencies.

Shared as-is for anyone who wants to learn from it.
No support promised.

## Photographs

Drop photos into the library, open a folder on desktop or use **Import photos** in the browser. You can mix formats in a sequence, a photo Reel or a nine-work Instagram marquee. The desktop scanner, browser picker and `loom init` accept the same extensions, in any letter case.

### Convert and keep one picture in the viewer

Select one or more pictures in the grid and choose **Convert**. The same action is available in **Details** and **Flip**. **Export page** takes the pictures on the page you are viewing. Check one or more formats, leave **Original size** selected or choose **Fit within** to limit the long edge. Loom keeps proportions and never enlarges a smaller picture.

**Preview** measures the encoded files. **Back** changes the settings. **Cancel** discards the preview. Saving keeps the originals intact. The grid shows a small `+N` badge on each original. Double-click it and scroll to **Copies** for the file names, dimensions, bit depths and sizes. A photo keeps one place in the sequence, Reel picker, website and Instagram plan.

| Copy | Precision and compression |
| --- | --- |
| JPEG | 8-bit with adjustable quality. Transparent areas become white. |
| JPEG XL | Lossless sRGB with up to 16 bits per channel. |
| WebP | Lossless 8-bit, including transparency. |
| AVIF and HEIC | 8 or 10 bits. Adjustable quality or lossless at the output bit depth. |
| PNG and TIFF | Up to 16 bits. Lossless PNG or uncompressed TIFF. |
| OpenEXR | 32-bit floating-point linear RGB or RGBA. Use this to keep highlights above display white from EXR and Radiance originals. |

Loom keeps supported RGB profiles with JPEG, PNG, TIFF, WebP, HEIC and AVIF copies. JPEG XL uses sRGB and OpenEXR uses linear light. Camera metadata is off by default. If you opt in, Loom copies readable EXIF where supported and resets the orientation tag after turning the pixels upright. EXIF may contain locations or embedded previews. TIFF and OpenEXR copies omit EXIF. A lossless encoder preserves the prepared pixels at the chosen size, colour space and bit depth.

* **Desktop** stores finished files under `conversions/` inside the library. It reuses identical copies and protects files you have edited. Consolidating to a new folder brings the registered copies along.
* **Browser** downloads a single picture directly or a ZIP for multiple files. Processing stays on this device. The browser keeps the records when a download starts and cannot check whether you completed it. After reopening, select the originals again to reconnect the pictures.
* **Reimport** checks file size and SHA-256 against copies in this library. A renamed export stays linked. Different files called `study.jpg` and `study.png` remain separate. Keep `library.loom` with the originals. Its `#@loom-copy-v1` lines attach each conversion to the entry above it. Older versions may discard these lines when saving.

The eight copy formats can also be originals. Loom accepts `.tif`, `.tiff`, `.heic`, `.heif`, `.hif`, `.exr` and the website aliases below. Additional still-image readers cover Radiance HDR, BMP, GIF, ICO, TGA, Netpbm (PNM, PBM, PGM, PPM, PAM), QOI, farbfeld and DXT1/3/5 DDS. Animated or multi-image files, including `.heics`, `.heifs` and `.avifs`, open as one still. Layered files, camera RAW workflows and animation export are outside Convert’s scope.

### Website gallery

Use **Desktop** (1440 × 900), **Tablet** or **Phone** (390 × 844) above the preview. In **Tablet**, switch between **Portrait** (820 × 1180) and **Landscape** (1180 × 820). Both use your tablet columns. Rotating the preview leaves the saved design alone. Scroll inside the frame. **Expand preview** hides the side panels. **Show settings** or Escape brings them back. On a small screen use **Preview** and **Settings** to switch between the two.

Pictures meet edge to edge with square corners. Under **Layout**, set desktop and tablet columns independently. New sites start at three across on desktop and two on tablets. The **Original** shape keeps the pictures’ proportions and wraps them in rows. Existing designs keep their desktop count, even when an older file specifies gaps, rounded corners or multiple phone columns.

Phones default to **Layout → Phone → Photo feed**. Each photograph spans the screen at its original proportions, with the next photograph touching its lower edge. Scroll freely and tap any photo to see its details. Closing the lightbox keeps your place. Loom includes the web images’ dimensions so the page can reserve their space as they load.

Choose **Full screen** for a centred crop that advances one screen per swipe. The exported site skips scroll snapping for visitors who prefer reduced motion. Both layouts open the entire photograph on tap. Older designs open as a photo feed unless you explicitly enabled cropping.

The grid shows photographs alone. Click or tap a picture in **Website** to open it uncropped. Under **Lightbox**, choose **Title**, **Year**, **Material** and **Number**. Changes appear in the open picture. Empty fields leave no space, and unchecked details stay out of the exported HTML. Turn all four off for an image alone.

### Preview and publish a website

1. Under **Site → Favicon**, choose an image for the browser tab. Loom fits it inside a transparent 64 × 64 square and saves that small copy with the design. You can replace or remove it. The original stays out of the picture library.
2. Choose the **Publishing** image format. Click **Preview in browser** (or **HTML preview** on a narrow screen) to open the current gallery page in a new tab or window. The browser shows the actual HTML at the window’s width. Resize it to test the layout. Keep Loom open while viewing the preview. Click again for a fresh copy after edits.
3. Click **Publish to folder…** and pick a local destination. Loom creates `website/`, then `website-2/`, `website-3/` and so on for subsequent builds. Desktop opens the finished folder. In browsers without folder access, use **Publish as ZIP** and extract it first.
4. Open `index.html` to check the finished site. In your transfer app, open the directory that serves your domain. Drag the **contents** of the published folder there so that `index.html` is directly inside the web root. Keep the subfolders together. Publishing creates local files and leaves the live site alone.

On Linux, **Publishing → Connect to server** opens an SFTP or FTPS location in Files. Enter the host and optional port, for example `files.example.com:2222`, then click **Open in Files**. Sign in there and drag the published files across when ready. Loom stores no server address or password in the library. The browser version leaves the transfer to your own file manager or FTP app.

A site with a sequence called *Bronze studies* and a custom favicon looks like this.

```text
website/
├── index.html
├── favicon.png
└── web/
    └── bronze-studies/
        ├── 001.jpg
        ├── 002.jpg
        └── thumbs/
            ├── 001.jpg
            └── 002.jpg
```

One `index.html` contains the CSS, lightbox and all gallery pages. Each sequence starts a new section with up to 90 works per page. Links such as `#page-2` work with JavaScript off. Close the lightbox with **×**, a click outside, or **Escape**. Older browsers can follow the links down a continuous page and use **×** to return to the grid.

Built-in fonts and embedded files travel with the HTML. A separate local font goes in `fonts/`. A linked font needs access to its host. Browsers may restrict separate font files when opening the site from disk. Choose **Embed font in index.html** for a self-contained font.

**Website ZIP** saves the same files in an archive. **Images ZIP** includes just the numbered web copies and thumbnails. Both include only photos in sequences. Inbox, Unplaced, originals, local settings and unchecked details stay private. Sequence names become public folder names.

| Format | Accepted filenames | Website copies |
| --- | --- | --- |
| JPEG | `.jpg`, `.jpeg`, `.jpe`, `.jfif` | Default for existing libraries. Transparent areas become white. |
| JPEG XL | `.jxl`, `.jpgxl`, `.jpegxl` | Lossless encoding with transparency. The website also includes WebP copies for browsers without JPEG XL support. |
| WebP | `.webp` | Lossless encoding with transparency. |
| AVIF | `.avif` | Compact, lossy encoding with transparency. Allow more time to prepare these files. |

Web images are up to 2048 pixels on the long side, with thumbnails up to 600. Desktop saves ZIPs under `web-exports/` in the library. The browser downloads them locally. After a browser reload, select the originals again to reconnect the pictures.

On desktop, **Consolidate library** uses the same choice for the `web/` folder. The preference is stored in `site.loom`. You can change it at any time. Consolidation keeps byte-for-byte copies of the original files under `masters/`. Only the numbered website copies change format.

These are still-photo workflows. Loom applies orientation before presenting the picture. Previews and Reel frames use sRGB. Website exports are 8-bit copies. JPEG and WebP can carry the original RGB profile, while JPEG XL and AVIF use sRGB. Lossless encoding preserves the prepared pixels after resizing and colour conversion. Keep the original file for its full bit depth and metadata.

The browser uses native AVIF previews when available and falls back to Loom’s reader. Full-resolution conversion runs in a local worker using the built-in codecs. Desktop builds on x86-64 need NASM on the build path for the AV1 decoder and Rust 1.98 or newer. No external image converter is needed to open the photos.

## Saving and recovery

Loom saves while you work. When another window has edited the same file, **Keep Loom's** saves the other version alongside it with an `.outside` suffix. **Use the file** keeps your local edit as `.unsaved`. Reel autosaves preserve outside edits automatically. Different recovery copies get numbered suffixes such as `.outside.2`. If saving fails at exit, Loom tries to keep an `.unsaved` copy in the same folder. Check that folder before reopening a damaged library.

Keep original artwork outside the generated `web/` and PNG frame folders. Loom uses `.loom-web` and `.loom-frames` to check generated files before replacing them. On the first successful rebuild of an older website export, Loom keeps the earlier folder as `web-before-update` or a numbered variant. Move PNG folders without an index aside once before rendering to the same name.

## Instagram

[Plan a profile and prepare a release queue](INSTAGRAM.md) without changing the website sequence. Edit a three-column grid directly, switch all nine carousel covers together and drop finished videos into Reels. Timing adds five dot lines above your five hashtags. The simulation and ZIP exports stay local. A separate command can send a reviewed ZIP to TryPost.
