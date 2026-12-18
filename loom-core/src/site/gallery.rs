//! Public pages contain only web copies and the selected lightbox fields.
//! Keep pagination and caption formatting shared with the Website preview.
use super::{Favicon, FontFile, Shape, Site, html_attr};
use crate::{
    Entry, Library, PAGE_SIZE,
    consolidate::{WebImage, web_images, web_number},
};
use std::fmt::Write as _;

// Use the same media condition for phone layout and for selecting the
// full-size file instead of stretching a 600 px thumbnail to screen height.
const PHONE_MEDIA: &str =
    "(max-width: 700px), (max-width: 960px) and (max-height: 500px) and (pointer: coarse)";

pub struct Page<'a> {
    pub sequence: &'a str,
    pub entries: &'a [Entry],
    pub start: usize,
    pub total: usize,
}

pub fn pages(lib: &Library) -> Vec<Page<'_>> {
    lib.sequences
        .iter()
        .flat_map(|s| {
            s.entries
                .chunks(PAGE_SIZE)
                .enumerate()
                .map(|(i, entries)| Page {
                    sequence: &s.name,
                    entries,
                    start: i * PAGE_SIZE,
                    total: s.entries.len(),
                })
        })
        .collect()
}

#[derive(Default)]
pub struct Gallery {
    pub images: Vec<WebImage>,
    pub documents: Vec<(String, String)>,
    pub favicon: Option<Favicon>,
}

/// Snapshot the public text and order before encoding begins. The final
/// orientation and pixel dimensions only become known during encoding.
pub struct GalleryPlan {
    images: Vec<WebImage>,
    header: String,
    opening: String,
    pages: Vec<Vec<Caption>>,
    favicon: Option<Favicon>,
}

pub struct Caption {
    pub title: String,
    pub info: String,
}

impl Site {
    /// Never use a private folder or original filename as public copy.
    pub fn heading(&self) -> &str {
        if self.title.trim().is_empty() {
            "Visual diary"
        } else {
            self.title.trim()
        }
    }

    pub fn caption(&self, entry: &Entry, number: usize, count: usize) -> Caption {
        let mut info = Vec::new();
        if self.show_number {
            info.push(web_number(number, count));
        }
        if self.show_year
            && let Some(year) = entry.year
        {
            info.push(year.to_string());
        }
        if self.show_material && !entry.material.trim().is_empty() {
            info.push(entry.material.trim().to_owned());
        }
        Caption {
            title: if self.show_title {
                entry.title.trim().to_owned()
            } else {
                String::new()
            },
            info: info.join(" · "),
        }
    }

    /// Build with the same numbered paths as the images-only export, including
    /// the disambiguated names of sequences which share a filename slug.
    pub fn gallery(&self, lib: &Library, font: Option<FontFile<'_>>) -> Gallery {
        self.gallery_plan(lib, font).finish(&[])
    }

    pub fn gallery_plan(&self, lib: &Library, font: Option<FontFile<'_>>) -> GalleryPlan {
        let heading = html_attr(self.heading());
        let tagline = if self.tagline.trim().is_empty() {
            String::new()
        } else {
            format!("<p>{}</p>", html_attr(self.tagline.trim()))
        };
        let style = self.css();
        let font = self.font_head(font);
        let icon = if self.favicon.is_some() {
            "<link rel=\"icon\" type=\"image/png\" sizes=\"64x64\" href=\"favicon.png\">\n"
        } else {
            ""
        };
        let phone = if self.phone_crop {
            "phone-crop"
        } else {
            "phone-feed"
        };
        let gallery_css = include_str!("gallery.css").replace("/* phone */", PHONE_MEDIA);
        let layout = if self.shape == Shape::Original {
            "flow"
        } else {
            "grid"
        };
        let header = format!(
            r#"<!doctype html>
<html lang="en" class="{phone}">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta http-equiv="Content-Security-Policy" content="script-src 'none'; object-src 'none'; base-uri 'none'">
<title>{heading}</title>
{icon}{font}<style>
{style}{gallery_css}
</style>
</head>
<body>
<main>
"#
        );
        let opening = format!(
            r#"<div class="gallery {layout}">
<div class="opening">
<header><h1>{heading}</h1>{tagline}</header>
"#
        );
        let pages = pages(lib)
            .into_iter()
            .map(|page| {
                page.entries
                    .iter()
                    .enumerate()
                    .map(|(i, entry)| self.caption(entry, page.start + i + 1, page.total))
                    .collect()
            })
            .collect();
        GalleryPlan {
            images: web_images(lib, self.web_format),
            header,
            opening,
            pages,
            favicon: self.favicon.clone(),
        }
    }
}

impl GalleryPlan {
    pub fn images_only(images: Vec<WebImage>) -> Self {
        Self {
            images,
            header: String::new(),
            opening: String::new(),
            pages: Vec::new(),
            favicon: None,
        }
    }

    pub fn images(&self) -> &[WebImage] {
        &self.images
    }

    /// One document holds the CSS and all the linked sections. Artwork IDs
    /// are unique across the document, but visible numbers restart for each
    /// sequence. Older browsers can follow the links down a continuous page.
    /// Supply the dimensions of the full web copies in export order.
    pub fn finish(self, sizes: &[(u32, u32)]) -> Gallery {
        let Self {
            images,
            header: mut html,
            opening,
            pages,
            favicon,
        } = self;
        let mut files = images.iter().enumerate();
        let mut sizes = sizes.iter().copied();
        let mut documents = Vec::new();
        for (index, captions) in pages.iter().enumerate() {
            let n = index + 1;
            writeln!(
                html,
                r#"<section id="page-{n}" class="page" aria-label="Page {n}">"#
            )
            .unwrap();
            html.push_str(&opening);
            for (i, caption) in captions.iter().enumerate() {
                let (pos, image) = files.next().expect("one numbered image per sequence entry");
                caption.write_work(&mut html, image, pos + 1, sizes.next());
                if i == 0 {
                    // Only the optional full-screen crop groups the header
                    // and first picture into a single scroll stop.
                    html.push_str("</div>\n");
                }
            }
            html.push_str("</div>\n");
            if pages.len() > 1 {
                html.push_str("<nav aria-label=\"Gallery pages\">");
                if index > 0 {
                    write!(html, "<a rel=\"prev\" href=\"#page-{index}\">← Newer</a>").unwrap();
                }
                write!(html, "<span>Page {n} of {}</span>", pages.len()).unwrap();
                if n < pages.len() {
                    write!(html, "<a rel=\"next\" href=\"#page-{}\">Older →</a>", n + 1).unwrap();
                }
                html.push_str("</nav>\n");
            }
            html.push_str("</section>\n");
        }
        if !pages.is_empty() {
            html.push_str("</main>\n</body>\n</html>\n");
            documents.push(("index.html".to_owned(), html));
        }
        Gallery {
            images,
            documents,
            favicon,
        }
    }
}

impl Caption {
    fn write_work(&self, html: &mut String, image: &WebImage, n: usize, size: Option<(u32, u32)>) {
        let title = html_attr(&self.title);
        let name = if title.is_empty() {
            format!("Artwork {n}")
        } else {
            title.clone()
        };
        // One thumbnail. The native popover buttons replace fragment links
        // when supported, so Escape works without changing browser history.
        writeln!(html, r##"<div class="work" id="tile-{n}">
{}
<a class="open fallback" href="#work-{n}" aria-label="View {name}"></a>
<button class="open" type="button" popovertarget="work-{n}" aria-haspopup="dialog" aria-label="View {name}"></button>
<div class="lightbox" id="work-{n}" popover="auto" role="dialog" aria-label="{name}">
<a class="close fallback" href="#tile-{n}" aria-label="Close"></a>
<button class="close" type="button" popovertarget="work-{n}" popovertargetaction="hide" autofocus aria-label="Close"></button>
<figure>
{}"##, picture(&image.thumb, "", "thumb", Some(&image.full), size), picture(&image.full, &name, "full", None, None)).unwrap();
        if !title.is_empty() || !self.info.is_empty() {
            html.push_str("<figcaption>");
            if !title.is_empty() {
                write!(html, "<strong>{title}</strong>").unwrap();
            }
            if !self.info.is_empty() {
                write!(html, "<span>{}</span>", html_attr(&self.info)).unwrap();
            }
            html.push_str("</figcaption>\n");
        }
        html.push_str("</figure>\n</div>\n</div>\n");
    }
}

/// The website ZIP also supplies WebP for browsers without JPEG XL support.
fn picture(
    path: &str,
    alt: &str,
    class: &str,
    phone: Option<&str>,
    size: Option<(u32, u32)>,
) -> String {
    let mut sources = String::new();
    if let Some(full) = phone {
        let media = format!(r#"media="{PHONE_MEDIA}""#);
        if let Some(stem) = full.strip_suffix(".jxl") {
            write!(sources, r#"<source {media} type="image/jxl" srcset="{full}"><source {media} srcset="{stem}.webp">"#).unwrap();
        } else {
            write!(sources, r#"<source {media} srcset="{full}">"#).unwrap();
        }
    }
    let src = if let Some(stem) = path.strip_suffix(".jxl") {
        write!(sources, r#"<source type="image/jxl" srcset="{path}">"#).unwrap();
        format!("{stem}.webp")
    } else {
        path.to_owned()
    };
    let dimensions = match size {
        Some((w, h)) if w > 0 && h > 0 => format!(r#" width="{w}" height="{h}""#),
        _ => String::new(),
    };
    let img = format!(
        r#"<img class="{class}" src="{src}" alt="{alt}"{dimensions} loading="lazy" decoding="async">"#
    );
    if sources.is_empty() {
        img
    } else {
        format!("<picture>{sources}{img}</picture>")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{photo::WebFormat, site::FontSource};

    fn portfolio() -> Library {
        Library::parse(
            "[sequence Studies]\nmasters/hidden-original.tif | Rain & \"Dust\" | 2024 | Bronze <cast>\n\
            plain.png | | |\n[inbox]\nsecret.jpg | Draft | | Clay\n[unplaced]\nextra.jpg | Archive | | Paper\n",
        ).unwrap()
    }

    #[test]
    fn gallery_shows_details_only_in_the_open_picture_and_omits_blank_fields() {
        let gallery = Site::default().gallery(&portfolio(), None);
        assert_eq!(gallery.images.len(), 2);
        assert_eq!(gallery.documents.len(), 1);
        let (name, page) = &gallery.documents[0];
        assert_eq!(name, "index.html");
        assert_eq!(page.matches("popover=\"auto\"").count(), 2);
        assert_eq!(page.matches("popovertargetaction=\"hide\"").count(), 2);
        assert_eq!(page.matches("<figcaption>").count(), 1);
        assert!(page.contains(r##"href="#work-1""##));
        assert!(page.contains(r##"href="#tile-1""##));
        assert!(page.contains(r#"src="web/studies/thumbs/001.jpg""#));
        assert!(page.contains(r#"src="web/studies/001.jpg""#));
        let (before, after) = page.split_once("popover=\"auto\"").unwrap();
        assert!(!before.contains("<figcaption>"));
        assert!(after.contains("<strong>Rain &amp; &quot;Dust&quot;</strong>"));
        assert!(after.contains("<span>2024 · Bronze &lt;cast&gt;</span>"));
        for forbidden in [
            "<script",
            "onclick=",
            "Untitled",
            "hidden-original",
            "Draft",
            "Archive",
            "secret.jpg",
            "<nav",
        ] {
            assert!(!page.contains(forbidden), "{forbidden}");
        }
    }

    #[test]
    fn phone_feed_uses_the_full_width_and_only_crops_and_snaps_on_request() {
        let mut site = Site::default();
        let page = &site.gallery(&portfolio(), None).documents[0].1;
        assert!(page.contains(r#"class="phone-feed""#));
        assert!(page.contains("--site-columns: 3;"));
        assert!(page.contains("--site-tablet-columns: 2;"));
        assert!(page.contains("@media (max-width: 1200px)"));
        assert!(page.contains("(max-width: 1366px) and (pointer: coarse)"));
        assert!(page.contains(".gallery .thumb { width: 100%; height: auto;"));
        assert!(page.contains("html.phone-crop { scroll-snap-type: y mandatory; }"));
        assert!(!page.contains("scroll-snap-type: y proximity"));
        assert!(!page.contains(".phone-fill"));
        assert!(page.contains(&format!("@media {PHONE_MEDIA} {{")));
        assert!(page.contains("scroll-snap-type: y mandatory"));
        assert!(page.contains("prefers-reduced-motion: no-preference"));
        assert!(page.contains("scroll-snap-align: end"));
        assert!(!page.contains("--site-gap") && !page.contains("--site-radius"));
        assert_eq!(page.matches(r#"<div class="opening">"#).count(), 1);
        assert_eq!(page.matches(r#"<source media="#).count(), 2);
        let first = page.find(r#"id="tile-1""#).unwrap();
        let second = page.find(r#"id="tile-2""#).unwrap();
        assert!(page[first..second].contains(&format!(
            r#"<source media="{PHONE_MEDIA}" srcset="web/studies/001.jpg">"#
        )));

        site.phone_crop = true;
        let cropped = &site.gallery(&portfolio(), None).documents[0].1;
        assert!(cropped.contains(r#"class="phone-crop""#));
        assert!(cropped.contains(".phone-crop .thumb {"));
        site.phone_crop = false;
        site.web_format = WebFormat::JpegXl;
        let page = &site.gallery(&portfolio(), None).documents[0].1;
        assert!(page.contains(r#"class="phone-feed""#));
        let (first, _) = page.split_once(r#"<img class="thumb""#).unwrap();
        let full = first.find(r#"srcset="web/studies/001.jxl""#).unwrap();
        let fallback = first.find(r#"srcset="web/studies/001.webp""#).unwrap();
        let thumb = first
            .find(r#"srcset="web/studies/thumbs/001.jxl""#)
            .unwrap();
        assert!(full < fallback && fallback < thumb);
        assert_eq!(
            first.matches(&format!(r#"media="{PHONE_MEDIA}""#)).count(),
            2
        );
        assert!(!page.contains("<script"));
    }

    #[test]
    fn old_settings_filter_the_lightbox_and_accessible_text_without_leaking_private_values() {
        let mut site =
            Site::parse("show-title: no\nshow-year: no\nshow-material: no\nshow-number: yes")
                .unwrap();
        let lib = portfolio();
        let html = &site.gallery(&lib, None).documents[0].1;
        assert!(html.contains("<figcaption><span>001</span></figcaption>"));
        assert!(html.contains("aria-label=\"View Artwork 1\""));
        for hidden in ["Rain", "2024", "Bronze", "masters/", "plain.png"] {
            assert!(!html.contains(hidden));
        }
        site.show_number = false;
        let html = &site.gallery(&lib, None).documents[0].1;
        assert!(!html.contains("<figcaption>"));
        assert_eq!(html.matches("class=\"lightbox\"").count(), 2);
    }

    #[test]
    fn all_gallery_inputs_are_text_even_at_the_boundary_between_css_and_html() {
        let mut lib = portfolio();
        let marker = "</style><script>document.title=1</script>";
        lib.sequences[0].entries[0].title = format!("\">{marker}");
        let site = Site {
            title: marker.into(),
            tagline: format!("</p>{marker}"),
            font_name: marker.into(),
            font_source: FontSource::Link,
            font_link: format!("https://example.org/{marker}.woff"),
            ..Default::default()
        };
        let page = &site.gallery(&lib, None).documents[0].1;
        assert!(!page.contains("<script"));
        assert!(page.contains("&lt;script&gt;"));
        assert!(page.contains("\\3c /style>"));
        assert_eq!(page.matches("</style>").count(), 2);
        assert_eq!(page.matches("</title>").count(), 1);
        let bad_link = Site {
            font_link: "javascript:alert(1)".into(),
            ..site
        };
        assert!(bad_link.font_head(None).is_empty());
    }

    #[test]
    fn feed_reserves_each_photos_own_size_across_pages_and_sequences() {
        let mut lib = Library::parse("[sequence Prints]\n[sequence Casts]\n").unwrap();
        lib.sequences[0].entries = (0..=PAGE_SIZE)
            .map(|i| Entry::new(format!("print-{i}.jpg")))
            .collect();
        lib.sequences[1].entries.push(Entry::new("cast.jpg"));
        let plan = Site::default().gallery_plan(&lib, None);
        let mut sizes = vec![(1536, 2048); PAGE_SIZE];
        sizes.extend([(2048, 780), (924, 924)]);
        assert_eq!(plan.images().len(), sizes.len());
        let gallery = plan.finish(&sizes);
        assert_eq!(gallery.documents.len(), 1);
        let pages: Vec<_> = gallery.documents[0].1.split("<section ").skip(1).collect();
        assert_eq!(pages.len(), 3);
        for (i, (w, h)) in [(1536, 2048), (2048, 780), (924, 924)]
            .into_iter()
            .enumerate()
        {
            let html = pages[i];
            let expected = if i == 0 { PAGE_SIZE } else { 1 };
            let dims = format!(r#"width="{w}" height="{h}""#);
            assert_eq!(html.matches(&dims).count(), expected);
            for image in html.split("<img ").skip(1) {
                let attrs = image.split_once('>').unwrap().0;
                assert_eq!(attrs.contains(&dims), attrs.contains(r#"class="thumb""#));
            }
        }
    }

    #[test]
    fn gallery_pagination_handles_sequence_boundaries_empty_lists_and_slug_collisions() {
        let mut lib = Library::parse("[sequence A-B]\n[sequence Empty]\n[sequence A B]\n").unwrap();
        assert!(pages(&lib).is_empty());
        lib.sequences[0].entries = (0..=PAGE_SIZE)
            .map(|i| Entry::new(format!("work{i}.jpg")))
            .collect();
        lib.sequences[2].entries.push(Entry::new("last.jpg"));
        let gallery = Site {
            show_number: true,
            web_format: WebFormat::JpegXl,
            ..Default::default()
        }
        .gallery(&lib, None);
        assert_eq!(gallery.documents.len(), 1);
        let (file, html) = &gallery.documents[0];
        assert_eq!(file, "index.html");
        assert_eq!(html.matches("<style>").count(), 1);
        assert!(!html.contains("<script"));
        let pages: Vec<_> = html.split("<section ").skip(1).collect();
        assert_eq!(pages.len(), 3);
        assert_eq!(pages[0].matches("class=\"work\"").count(), PAGE_SIZE);
        assert!(pages[0].contains("href=\"#page-2\""));
        assert!(pages[1].contains("href=\"#page-1\""));
        assert!(pages[1].contains("href=\"#page-3\""));
        assert!(pages[1].contains("<span>091</span>"));
        assert!(pages[2].contains("<span>001</span>"));
        assert!(!pages[0].contains("<a rel=\"prev\""));
        assert!(!pages[2].contains("<a rel=\"next\""));
        assert_ne!(gallery.images[0].full, gallery.images[PAGE_SIZE + 1].full);
        for (i, image) in gallery.images.iter().enumerate() {
            let p = pages[if i < PAGE_SIZE {
                0
            } else if i == PAGE_SIZE {
                1
            } else {
                2
            }];
            for kind in ["tile", "work"] {
                let id = format!("id=\"{kind}-{}\"", i + 1);
                assert_eq!(html.matches(&id).count(), 1);
                assert!(p.contains(&id));
            }
            for path in [&image.full, &image.thumb] {
                assert!(p.contains(path));
                assert!(p.contains(&path.replace(".jxl", ".webp")));
            }
        }
    }

    #[test]
    fn favicon_round_trips_without_a_file_and_only_emits_a_fixed_public_path() {
        let mut site = Site::default();
        assert!(!site.to_text().contains("favicon"));
        assert!(
            !site.gallery(&portfolio(), None).documents[0]
                .1
                .contains("favicon")
        );
        let pixels: Vec<_> = (0..64 * 64 * 4).map(|i| i as u8).collect();
        site.favicon = Favicon::from_rgba(pixels.clone());
        let saved = Site::parse(&site.to_text()).unwrap();
        assert_eq!(saved, site);
        let output = saved.gallery(&portfolio(), None);
        assert_eq!(output.favicon.unwrap().pixels(), pixels);
        assert_eq!(
            output.documents[0]
                .1
                .matches("href=\"favicon.png\"")
                .count(),
            1
        );
        for invalid in [
            "javascript:alert(1)",
            "../logo.png",
            "AA==",
            &"=".repeat(21848),
        ] {
            assert!(Site::parse(&format!("favicon-rgba: {invalid}")).is_err());
        }
    }
}
