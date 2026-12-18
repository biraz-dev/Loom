//! Opt-in API adapter for one previously inspected export. This process
//! never stores an access token, runs a daemon or logs in to Instagram.
//! https://docs.trypost.it/api-reference/guides/posting
//! https://docs.trypost.it/api-reference/guides/media-uploads
use super::{Dict, Json, Queue, Release, Result, array, prop, string};
use chrono::Utc;
use std::{
    collections::VecDeque,
    env,
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};
use zip::ZipArchive;

fn object<const N: usize>(fields: [(&str, Json); N]) -> Json {
    Json::Object(
        fields
            .into_iter()
            .map(|(k, v)| (k.to_string(), v))
            .collect(),
    )
}

fn variable(k: &str) -> Result<String> {
    env::var(k)
        .ok()
        .filter(|s| !s.is_empty())
        .ok_or_else(|| format!("Set {k} first."))
}

fn valid_id(s: &str) -> bool {
    (1..=100).contains(&s.len())
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
}

/// Only a single host with an optional port. No userinfo, query, fragments,
/// globs, path or remote cleartext URLs. Never follow an API redirect.
fn origin(s: &str) -> Result<String> {
    let url = s.trim_end_matches('/');
    let Some((scheme, authority)) = url.split_once("://") else {
        return Err("Check TRYPOST_URL.".into());
    };
    let (host, port) = authority.split_once(':').unwrap_or((authority, "443"));
    if host.is_empty()
        || !host
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'.' || c == b'-')
        || port.parse::<u16>().unwrap_or(0) == 0
        || !(scheme == "https" || scheme == "http" && matches!(host, "localhost" | "127.0.0.1"))
    {
        return Err("TRYPOST_URL must be an HTTPS origin or a local TryPost server.".into());
    }
    Ok(url.into())
}

fn check_account(result: &Json, id: &str, handle: &str) -> Result<()> {
    let channel = array(result, "data")?
        .iter()
        .find(|entry| string(entry, "id").ok() == Some(id))
        .ok_or("Account ID missing from the TryPost workspace.")?;
    if !matches!(
        string(channel, "platform")?,
        "instagram" | "instagram-facebook"
    ) || string(channel, "status")? != "connected"
        || !string(channel, "username")?
            .trim_start_matches('@')
            .eq_ignore_ascii_case(handle)
    {
        return Err(format!(
            "Expected a connected Instagram channel for @{handle}. No uploads sent."
        ));
    }
    Ok(())
}

struct Session {
    url: String,
    token: String,
    work: PathBuf,
    budget: Budget,
}

// https://docs.trypost.it/api-reference/introduction
// A nine-work set needs 100 calls (one account check, 90 photos, nine posts).
// Count responses, conservatively, so even a slow upload occupies a slot
// for a full minute after it arrives. Other clients share the same budget.
#[derive(Default)]
struct Budget(VecDeque<Instant>);

impl Budget {
    const CALLS: usize = 60;
    const WINDOW: Duration = Duration::from_secs(60);

    fn used(&mut self, now: Instant) {
        if self.0.len() == Self::CALLS {
            self.0.pop_front();
        }
        self.0.push_back(now);
    }

    fn delay(&self, now: Instant) -> Duration {
        if self.0.len() < Self::CALLS {
            return Duration::ZERO;
        }
        Self::WINDOW.saturating_sub(now.duration_since(self.0[0]))
    }

    fn wait(&self, release: &Release, retry: Duration) -> Result<()> {
        let delay = retry.max(self.delay(Instant::now()));
        let left = (release.at.to_utc() - Utc::now())
            .to_std()
            .unwrap_or_default();
        if delay >= left {
            return Err(format!(
                "Release {} cannot be scheduled before its planned time. Check earlier releases in TryPost.",
                release.id
            ));
        }
        if !delay.is_zero() {
            if delay >= Duration::from_secs(1) || !retry.is_zero() {
                eprintln!(
                    "TryPost request limit. Waiting {}s before continuing release {}.",
                    delay.as_secs_f64().ceil() as u64,
                    release.id
                );
            }
            std::thread::sleep(delay);
            if release.at <= Utc::now() {
                return Err(format!("Release {} is now in the past.", release.id));
            }
        }
        Ok(())
    }
}

// Only retry TryPost's explicit rate-limit refusal, with an unambiguous
// wait in seconds. A timeout or a server error might follow a successful
// scheduling request, so those always stop the transfer.
fn retry_after(status: &str, header: &str, body: &str, retries: usize) -> Option<Duration> {
    if status != "429" || retries >= 2 {
        return None;
    }
    let err: Json = body.parse().ok()?;
    if string(&err, "name").ok()? != "rate_limit_exceeded" {
        return None;
    }
    let seconds: u64 = header.trim().parse().ok()?;
    (seconds <= 120).then(|| Duration::from_secs(seconds.max(1)))
}

impl Drop for Session {
    fn drop(&mut self) {
        // This directory is private and was created by this invocation.
        for key in ["media.mp4", "media.mov", "media.jpg", "post.json"] {
            let _ = fs::remove_file(self.work.join(key));
        }
        let _ = fs::remove_dir(&self.work);
    }
}

fn io_error(e: std::io::Error) -> String {
    e.to_string()
}

fn private_dir(p: &Path, recursive: bool) -> Result<()> {
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.recursive(recursive).create(p).map_err(io_error)
}

impl Session {
    fn open() -> Result<Self> {
        let url = origin(&variable("TRYPOST_URL")?)?;
        let token = variable("TRYPOST_API_KEY")?;
        if !token.bytes().all(|c| c.is_ascii_graphic()) {
            return Err("Check TRYPOST_API_KEY.".into());
        }
        let work = env::temp_dir().join(format!(
            "loom-ig-{}-{}",
            std::process::id(),
            Utc::now().timestamp_micros()
        ));
        private_dir(&work, false)?;
        Ok(Self {
            url,
            token,
            work,
            budget: Budget::default(),
        })
    }

    fn request(&mut self, release: &Release, endpoint: &str, args: &[&str]) -> Result<Json> {
        let mut retries = 0;
        let mut retry = Duration::ZERO;
        loop {
            self.budget.wait(release, retry)?;
            let text = self.request_once(endpoint, args)?;
            self.budget.used(Instant::now());
            let (body, info) = text.rsplit_once('\n').ok_or("Missing TryPost status.")?;
            let (status, header) = info.split_once(' ').ok_or("Missing TryPost status.")?;
            if matches!(status, "200" | "201") {
                return body
                    .parse()
                    .map_err(|_| "TryPost did not return JSON.".into());
            }
            if let Some(delay) = retry_after(status, header, body, retries) {
                retry = delay;
                retries += 1;
                continue;
            }
            if status == "429" {
                return Err("TryPost is still rate limiting this workspace. Review the queue in TryPost before resuming.".into());
            }
            return Err(format!(
                "TryPost returned HTTP {status} for {endpoint}. Check the account, times and media in TryPost."
            ));
        }
    }

    fn request_once(&self, endpoint: &str, args: &[&str]) -> Result<String> {
        let mut child = Command::new("curl")
            .env_remove("TRYPOST_API_KEY")
            .current_dir(&self.work)
            .args([
                "-q",
                "--silent",
                "--globoff",
                "--connect-timeout",
                "15",
                "--max-time",
                "900",
                "--max-filesize",
                "8388608",
                "--header",
                "@-",
                "--header",
                "Accept: application/json",
                "--write-out",
                "\n%{http_code} %header{retry-after}",
            ])
            .args(args)
            .arg(format!("{}/api/{endpoint}", self.url))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .map_err(|e| format!("Cannot start curl. {e}"))?;
        let written = writeln!(
            child.stdin.take().unwrap(),
            "Authorization: Bearer {}",
            self.token
        );
        let out = child.wait_with_output().map_err(io_error)?;
        if written.is_err() || !out.status.success() {
            return Err(format!(
                "TryPost request to {endpoint} did not complete. Check your connection."
            ));
        }
        String::from_utf8(out.stdout).map_err(|_| "Unexpected TryPost response.".into())
    }

    fn upload(
        &mut self,
        release: &Release,
        zip: &mut ZipArchive<File>,
        name: &str,
    ) -> Result<String> {
        // Use fixed local names. The archive path is never a curl argument.
        let file = if name.ends_with(".mp4") {
            "media.mp4"
        } else if name.ends_with(".mov") {
            "media.mov"
        } else {
            "media.jpg"
        };
        let path = self.work.join(file);
        {
            let mut local = File::create_new(&path).map_err(io_error)?;
            let mut source = zip.by_name(name).map_err(|e| e.to_string())?;
            std::io::copy(&mut source, &mut local).map_err(io_error)?;
        }
        let response = self.request(release, "uploads", &["--form", &format!("media=@{file}")]);
        fs::remove_file(path).map_err(io_error)?;
        let token = string(&response?, "upload_token")?.to_string();
        if token.is_empty() {
            return Err("Missing upload token.".into());
        }
        Ok(token)
    }

    fn create(&mut self, release: &Release, payload: &Json) -> Result<String> {
        let path = self.work.join("post.json");
        {
            let mut file = File::create_new(&path).map_err(io_error)?;
            payload.format_to(&mut file).map_err(io_error)?;
        }
        let response = self.request(
            release,
            "posts",
            &[
                "--header",
                "Content-Type: application/json",
                "--data-binary",
                "@post.json",
            ],
        );
        fs::remove_file(path).map_err(io_error)?;
        let response = response?;
        let post = prop(&response, "data").unwrap_or(&response);
        let id = string(post, "id")?;
        if !valid_id(id) || string(post, "status")? != "scheduled" {
            return Err("TryPost did not confirm a scheduled post.".into());
        }
        Ok(id.to_string())
    }
}

fn payload(release: &Release, id: &str, tokens: Vec<String>, cover: Option<String>) -> Json {
    let mut media: Vec<Json> = tokens
        .into_iter()
        .map(|t| object([("upload_token", t.into())]))
        .collect();
    let mut meta = Dict::from([("is_ai_generated".to_owned(), release.label.into())]);
    if release.kind == "instagram_reel" {
        meta.insert("share_to_feed".into(), release.share_to_feed.into());
    }
    if let Some(cover) = cover {
        media[0].get_mut::<Dict>().unwrap().insert(
            "meta".into(),
            object([
                ("cover", object([("upload_token", cover.into())])),
                ("cover_source", "image".to_string().into()),
            ]),
        );
    }
    object([
        ("social_account_id", id.to_string().into()),
        ("content_type", release.kind.clone().into()),
        ("content", release.content.clone().into()),
        ("media", media.into()),
        ("meta", meta.into()),
        ("status", "scheduled".to_string().into()),
        ("scheduled_at", release.at.to_rfc3339().into()),
    ])
}

/// Each post has its own durable receipt, keyed by channel, stable Loom ID
/// and media checksums. If a response is lost, leave the pending marker
/// intact. Retrying must never blindly repeat a possibly successful POST.
fn record(
    path: &Path,
    release: &Release,
    create: impl FnOnce() -> Result<String>,
) -> Result<String> {
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|e| format!("Unable to reserve {}. {e}", path.display()))?;
    writeln!(file, "{} {}", release.id, release.at.to_rfc3339()).map_err(io_error)?;
    file.sync_all().map_err(io_error)?;
    let confirmed = create().map_err(|e| {
        format!(
            "{e} Check TryPost before retrying. Pending receipt at {}.",
            path.display()
        )
    })?;
    writeln!(file, "scheduled {confirmed}").map_err(io_error)?;
    file.sync_all().map_err(io_error)?;
    Ok(confirmed)
}

fn receipt(path: &Path) -> Result<Option<String>> {
    match File::open(path) {
        Ok(file) => {
            let mut s = String::new();
            file.take(1024).read_to_string(&mut s).map_err(io_error)?;
            let Some(id) = s
                .lines()
                .nth(1)
                .and_then(|line| line.strip_prefix("scheduled "))
                .filter(|s| valid_id(s))
            else {
                return Err(format!(
                    "Earlier scheduling attempt unconfirmed. Check TryPost and {} before retrying.",
                    path.display()
                ));
            };
            Ok(Some(id.into()))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.to_string()),
    }
}

pub(super) fn send(queue: &Queue, archive: &mut ZipArchive<File>) -> Result<()> {
    let id = variable("TRYPOST_ACCOUNT_ID")?;
    if !valid_id(&id) {
        return Err("Check TRYPOST_ACCOUNT_ID.".into());
    }
    let state = env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| env::home_dir().map(|p| p.join(".local/state")))
        .ok_or("Could not find the state folder.")?;
    let folder = state.join("loom/instagram").join(&id);
    let mut remaining = Vec::new();
    for r in &queue.releases {
        let path = folder.join(format!("{}-{}.receipt", r.id, r.fingerprint));
        if let Some(post) = receipt(&path)? {
            println!("Skipping {}. TryPost already confirmed {post}.", r.id);
        } else if r.at <= Utc::now() {
            return Err(format!("Release {} is in the past. No posts sent.", r.id));
        } else {
            remaining.push((r, path))
        }
    }
    if remaining.is_empty() {
        return Ok(());
    }
    let mut api = Session::open()?;
    let channels = api.request(remaining[0].0, "social-accounts", &[])?;
    check_account(&channels, &id, &queue.username)?;
    private_dir(&folder, true)?;
    for (release, path) in remaining {
        let tokens = release
            .files
            .iter()
            .map(|name| api.upload(release, archive, name))
            .collect::<Result<Vec<_>>>()?;
        let cover = release
            .cover
            .as_ref()
            .map(|file| api.upload(release, archive, file))
            .transpose()?;
        let request = payload(release, &id, tokens, cover);
        // A pause before the first attempt should not leave a pending receipt.
        api.budget.wait(release, Duration::ZERO)?;
        let post = record(&path, release, || api.create(release, &request))?;
        println!("Scheduled {} as {post}.", release.id);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn example() -> Release {
        Release {
            id: 9,
            at: DateTime::parse_from_rfc3339("2035-01-11T17:30:00-05:00").unwrap(),
            kind: "instagram_reel".into(),
            content: "#a #b #c #d #e".into(),
            label: true,
            share_to_feed: true,
            files: vec!["media/0001.mp4".into()],
            cover: Some("media/0001-cover.jpg".into()),
            fingerprint: "abc".into(),
        }
    }
    use chrono::DateTime;
    #[test]
    fn a_full_exhibition_respects_every_rolling_minute() {
        let mut budget = Budget::default();
        let start = Instant::now();
        let mut now = start;
        let mut calls = Vec::new();
        // The account lookup, nine ten-slide carousels and a Reel with a cover.
        for i in 0..(1 + 9 * 11 + 3) {
            let delay = budget.delay(now);
            if i < 60 {
                assert_eq!(delay, Duration::ZERO);
            } else {
                assert!(now + delay >= calls[i - 60] + Duration::from_secs(60));
            }
            now += delay;
            calls.push(now);
            now += Duration::from_millis(12);
            budget.used(now);
        }
        assert!(now.duration_since(start) < Duration::from_secs(62));
        assert_eq!(budget.delay(now + Duration::from_secs(60)), Duration::ZERO);
    }

    #[test]
    fn only_a_known_rate_limit_refusal_can_repeat_a_request() {
        let body = r#"{"name":"rate_limit_exceeded","message":"Please retry later."}"#;
        assert_eq!(
            retry_after("429", "30", body, 0),
            Some(Duration::from_secs(30))
        );
        assert_eq!(
            retry_after("429", "0", body, 1),
            Some(Duration::from_secs(1))
        );
        assert_eq!(retry_after("429", "30", body, 2), None);
        for status in ["200", "401", "403", "409", "422", "500", "503"] {
            assert_eq!(retry_after(status, "3", body, 0), None);
        }
        for invalid in ["", "3.2", "invalid", "-5", "121", "9999999999999999999999"] {
            assert_eq!(retry_after("429", invalid, body, 0), None);
        }
        for invalid in ["", "<html>", "{}", r#"{"name":"other"}"#] {
            assert_eq!(retry_after("429", "30", invalid, 0), None);
        }
    }

    #[test]
    fn stop_before_a_request_limit_would_make_a_post_late() {
        let mut release = example();
        release.at = (Utc::now() + chrono::Duration::seconds(15)).fixed_offset();
        let mut budget = Budget::default();
        assert!(budget.wait(&release, Duration::ZERO).is_ok());
        assert!(budget.wait(&release, Duration::from_secs(30)).is_err());
        for _ in 0..60 {
            budget.used(Instant::now());
        }
        assert!(budget.wait(&release, Duration::ZERO).is_err());
        release.at = (Utc::now() - chrono::Duration::seconds(1)).fixed_offset();
        assert!(Budget::default().wait(&release, Duration::ZERO).is_err());
    }

    #[test]
    fn only_send_to_an_expected_origin() {
        for s in [
            "http://localhost:8000",
            "http://127.0.0.1:80",
            "https://my.example.org/",
        ] {
            assert!(origin(s).is_ok())
        }
        for s in [
            "http://example.org",
            "http://127.0.0.1.attacker",
            "https://example.org/a",
            "https://user@example.org",
            "https://example.org?x",
            "https://example.org:bad",
            "https://{a,b}.org",
        ] {
            assert!(origin(s).is_err())
        }
    }
    #[test]
    fn check_the_destination_before_uploading() {
        let account:Json=r#"{"data":[{"id":"abc","platform":"instagram-facebook","username":"@Art_1","status":"connected"}]}"#.parse().unwrap();
        assert!(check_account(&account, "abc", "art_1").is_ok());
        assert!(check_account(&account, "other", "art_1").is_err());
        assert!(check_account(&account, "abc", "art_2").is_err());
        for value in ["token_expired", "disconnected"] {
            let mut result = account.clone();
            result["data"][0]["status"] = value.to_string().into();
            assert!(check_account(&result, "abc", "art_1").is_err());
        }
        let mut result = account;
        result["data"][0]["platform"] = "other".to_string().into();
        assert!(check_account(&result, "abc", "art_1").is_err());
    }

    #[test]
    fn reel_cover_and_disclosure_match_api_schema() {
        let release = example();
        let obj = payload(
            &release,
            "abc",
            vec!["movie".into()],
            Some("picture".into()),
        );
        assert_eq!(string(&obj, "status").unwrap(), "scheduled");
        assert_eq!(string(&obj, "content").unwrap(), "#a #b #c #d #e");
        assert_eq!(string(&obj["media"][0], "upload_token").unwrap(), "movie");
        assert_eq!(
            string(&obj["media"][0]["meta"]["cover"], "upload_token").unwrap(),
            "picture"
        );
        assert_eq!(obj["meta"]["is_ai_generated"], Json::Boolean(true));
        assert_eq!(obj["meta"]["share_to_feed"], Json::Boolean(true));
        let mut slide = release;
        slide.share_to_feed = false;
        let reel_only = payload(&slide, "abc", vec!["film".into()], Some("cover".into()));
        assert_eq!(reel_only["meta"]["share_to_feed"], Json::Boolean(false));
        slide.kind = "instagram_feed".into();
        let slides = payload(&slide, "abc", vec!["first".into(), "last".into()], None);
        assert_eq!(array(&slides, "media").unwrap().len(), 2);
        assert_eq!(string(&slides["media"][1], "upload_token").unwrap(), "last");
        assert!(prop(&slides["media"][1], "meta").is_err());
        assert!(prop(&slides["meta"], "share_to_feed").is_err());
    }

    #[test]
    fn independent_reel_keeps_both_the_dot_lines_and_reels_only_setting() {
        let mut release = example();
        release.cover = None;
        release.share_to_feed = false;
        release.content =
            loom_core::instagram::caption("art process 3dprinting dream sculpture").unwrap();
        let req = payload(&release, "abc", vec!["movie".into()], None);
        let doc: Json = req.format().unwrap().parse().unwrap();
        assert_eq!(
            string(&doc, "content").unwrap(),
            ".\n.\n.\n.\n.\n#art #process #3dprinting #dream #sculpture"
        );
        assert_eq!(doc["meta"]["share_to_feed"], Json::Boolean(false));
        assert!(prop(&doc["media"][0], "meta").is_err());
    }

    #[test]
    fn uncertain_responses_and_retries_never_send_twice() {
        let tmp = env::temp_dir().join(format!(
            "loom-ig-test-{}-{}",
            std::process::id(),
            Utc::now().timestamp_micros()
        ));
        private_dir(&tmp, false).unwrap();
        for complete in [false, true] {
            let file = tmp.join(complete.to_string());
            let release = example();
            assert_eq!(receipt(&file).unwrap(), None);
            let res = record(&file, &release, || {
                if complete {
                    Ok("saved".into())
                } else {
                    Err("Lost connection".into())
                }
            });
            assert_eq!(res.is_ok(), complete);
            assert!(record(&file, &release, || panic!("would re-post")).is_err());
            if complete {
                assert_eq!(receipt(&file).unwrap().as_deref(), Some("saved"))
            } else {
                assert!(receipt(&file).is_err())
            }
            fs::remove_file(file).unwrap();
        }
        fs::remove_dir(tmp).unwrap();
    }
}
