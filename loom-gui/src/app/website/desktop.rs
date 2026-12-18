//! Desktop destinations never share a directory with the library's originals.
use super::export::{Contents, Outcome, Pages, picture_files};
use crate::{archive, thumbs, web_images};
use loom_core::photo::WebFormat;
use std::{
    fs,
    io::{self, Write},
    path::{Component, Path, PathBuf},
    process::Command,
};

pub(super) fn choose(folder: bool) -> Result<Option<PathBuf>, String> {
    #[cfg(not(any(target_os = "macos", windows)))]
    let output = {
        let mut cmd = Command::new("zenity");
        cmd.arg("--file-selection");
        if folder {
            cmd.args([
                "--directory",
                "--title=Where should Loom create the website folder?",
            ]);
        } else {
            cmd.args([
                "--title=Choose a favicon",
                "--file-filter=Images | *.png *.ico *.jpg *.jpeg *.webp *.avif *.jxl \
                 *.tif *.tiff *.gif *.bmp *.heic *.heif *.PNG *.ICO *.JPG *.JPEG *.WEBP *.AVIF *.JXL",
                "--file-filter=All files | *",
            ]);
        }
        cmd.output()
    };
    #[cfg(target_os="macos")]
    let output = Command::new("osascript").args(["-e", if folder {
        r#"POSIX path of (choose folder with prompt "Where should Loom create the website folder?")"#
    } else {
        r#"POSIX path of (choose file with prompt "Choose a favicon")"#
    }]).output();
    #[cfg(windows)]
    let output = {
        let pick = if folder {
            "$d=New-Object System.Windows.Forms.FolderBrowserDialog;if ($d.ShowDialog() -eq 'OK') {$d.SelectedPath}"
        } else {
            "$d=New-Object System.Windows.Forms.OpenFileDialog;if ($d.ShowDialog() -eq 'OK') {$d.FileName}"
        };
        Command::new("powershell").args(["-NoProfile", "-STA", "-Command",
            &format!("[Console]::OutputEncoding=[Text.Encoding]::UTF8;Add-Type -AssemblyName System.Windows.Forms;{pick}")]).output()
    };
    let output = output.map_err(|e| format!("Couldn’t open the file chooser. {e}"))?;
    if output.status.code() == Some(1) {
        return Ok(None);
    }
    if !output.status.success() {
        return Err("The file chooser couldn’t start.".into());
    }
    let text =
        std::str::from_utf8(&output.stdout).map_err(|_| "Choose a path with a UTF-8 name.")?;
    let name = text.trim_end_matches(['\n', '\r']);
    Ok((!name.is_empty()).then(|| PathBuf::from(name)))
}

pub(super) fn export(
    library: &Path,
    pages: Pages,
    contents: Contents,
    format: WebFormat,
    name: &str,
    progress: impl Fn(usize, usize) -> Result<(), String>,
) -> Result<Outcome, String> {
    type WriteFile<'a> = dyn FnMut(&str, &[u8]) -> Result<(), String> + 'a;
    let build = |write: &mut WriteFile<'_>| {
        let count = pages.plan.images().len();
        let mut sizes = Vec::with_capacity(count);
        for (i, item) in pages.plan.images().iter().enumerate() {
            progress(i + 1, count)?;
            let file = crate::consolidate::resolve(&item.image, library);
            let copies = fs::read(file)
                .map_err(|e| e.to_string())
                .and_then(|bytes| thumbs::decode(&bytes))
                .and_then(|picture| {
                    web_images::make_pairs(picture, format, contents != Contents::Images)
                })
                .map_err(|e| format!("{} · {e}", crate::app::display_name(&item.image)))?;
            sizes.push(copies.size);
            for (path, bytes) in picture_files(item, copies) {
                write(&path, &bytes)?;
            }
        }
        for (path, bytes) in pages.finish(&sizes)? {
            write(&path, &bytes)?;
        }
        Ok(())
    };
    match contents {
        Contents::Preview(page) => {
            let dir = staging().tempdir().map_err(|e| e.to_string())?;
            build(&mut |path, bytes| put(dir.path(), path, bytes))?;
            Ok(Outcome::Preview(dir, page))
        }
        Contents::Folder => {
            let Some(parent) = choose(true)? else {
                return Ok(Outcome::Notice("Publish cancelled.".into()));
            };
            publish(&parent, |dir| {
                build(&mut |path, bytes| put(dir, path, bytes))
            })
            .map(Outcome::Published)
        }
        Contents::Website | Contents::Images => {
            archive::save(&library.join("web-exports"), name, |zip| {
                build(&mut |path, bytes| archive::put(zip, path, bytes))
            })
            .map(|path| Outcome::Notice(format!("Saved {}.", path.display())))
        }
    }
}

fn staging() -> tempfile::Builder<'static, 'static> {
    let mut builder = tempfile::Builder::new();
    builder.prefix(".loom-website-");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        builder.permissions(fs::Permissions::from_mode(0o700));
    }
    builder
}

// The staging directory belongs to this job. Only generated relative paths
// are accepted. Even an accidental duplicate must fail instead of overwriting.
fn put(root: &Path, name: &str, bytes: &[u8]) -> Result<(), String> {
    if name.is_empty()
        || name.contains('\\')
        || !Path::new(name)
            .components()
            .all(|c| matches!(c, Component::Normal(_)))
    {
        return Err("Invalid website path.".into());
    }
    let path = root.join(name);
    let save = || -> io::Result<()> {
        fs::create_dir_all(path.parent().unwrap())?;
        let mut file = fs::File::create_new(&path)?;
        file.write_all(bytes)?;
        file.sync_all()
    };
    save().map_err(|e| format!("Couldn’t save {name}. {e}"))
}

// Prepare on the same filesystem. A failed image or write leaves the last
// successful site untouched and the temporary directory cleans itself up.
fn publish(
    parent: &Path,
    build: impl FnOnce(&Path) -> Result<(), String>,
) -> Result<PathBuf, String> {
    let dir = staging().tempdir_in(parent).map_err(|e| e.to_string())?;
    build(dir.path())?;
    for i in 1usize.. {
        let path = parent.join(if i == 1 {
            "website".to_owned()
        } else {
            format!("website-{i}")
        });
        match fs::symlink_metadata(&path) {
            Ok(_) => continue,
            Err(e) if e.kind() == io::ErrorKind::NotFound => (),
            Err(e) => return Err(e.to_string()),
        }
        fs::rename(dir.path(), &path)
            .map_err(|e| format!("Couldn’t finish the website folder. {e}"))?;
        let _ = dir.keep();
        return Ok(path);
    }
    unreachable!()
}

fn preview_url(dir: &Path, page: usize) -> Result<String, String> {
    use std::fmt::Write;
    let path = dir.join("index.html");
    let text = path
        .to_str()
        .ok_or("Couldn’t open the temporary path in a browser.")?;
    #[cfg(windows)]
    let text = text.replace('\\', "/");
    let mut url = if cfg!(windows) {
        String::from("file:///")
    } else {
        String::from("file://")
    };
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"/-._~:".contains(&byte) {
            url.push(byte as char);
        } else {
            write!(url, "%{byte:02X}").unwrap();
        }
    }
    if page > 0 {
        write!(url, "#page-{}", page + 1).unwrap();
    }
    Ok(url)
}

pub(super) fn open_preview(dir: &Path, page: usize) -> Result<String, String> {
    let url = preview_url(dir, page)?;
    let program = if cfg!(target_os = "macos") {
        "open"
    } else if cfg!(windows) {
        "explorer"
    } else {
        "xdg-open"
    };
    let mut child = Command::new(program).arg(url).spawn().map_err(|e| {
        format!(
            "Couldn't launch the browser. Open {}. {e}",
            dir.join("index.html").display()
        )
    })?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok("Local HTML preview opened in your browser.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn publish_never_reuses_a_folder_or_exposes_a_partial_site() {
        let parent = tempfile::tempdir().unwrap();
        let parent = parent.path();
        let first = publish(parent, |dir| put(dir, "index.html", b"first")).unwrap();
        let second = publish(parent, |dir| {
            put(dir, "web/studies/thumbs/001.jpg", b"example")?;
            put(dir, "index.html", b"second")
        })
        .unwrap();
        assert_eq!(first, parent.join("website"));
        assert_eq!(second, parent.join("website-2"));
        for path in ["../x.jpg", "/tmp/x.jpg", "x\\y", "web/a/../../x"] {
            assert!(publish(parent, |dir| put(dir, path, b"bad")).is_err());
        }
        assert!(
            publish(parent, |dir| {
                put(dir, "index.html", b"third")?;
                put(dir, "index.html", b"oops")
            })
            .is_err()
        );
        assert_eq!(fs::read_dir(parent).unwrap().count(), 2);
        assert_eq!(fs::read(first.join("index.html")).unwrap(), b"first");
        assert_eq!(fs::read(second.join("index.html")).unwrap(), b"second");
    }

    #[cfg(unix)]
    #[test]
    fn browser_opens_the_selected_section_even_with_spaces_and_hashes_in_the_path() {
        assert_eq!(
            preview_url(Path::new("/tmp/é #test"), 1).unwrap(),
            "file:///tmp/%C3%A9%20%23test/index.html#page-2"
        );
    }
}
