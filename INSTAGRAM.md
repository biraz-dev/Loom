# Planning an Instagram profile in Loom

Open **Instagram** beside **Website**. The profile shows the result of all your planned releases. Change a cover, a crop or a whole work and the grid, carousel viewer and next export reflect that change immediately. Loom keeps your website sequence and originals intact. It works locally without reading or changing your Instagram account.

**Posts** and **Reels** switch the profile and its controls together. The third icon, **Tagged**, shows an empty preview for posts from other accounts. On a narrow screen scroll below the profile for the controls. Both `#instagram` and `#marquee` open the same planner in the browser.

## Nine works, nine designs

You can mix [JPEG, JPEG XL, WebP, AVIF, PNG and TIFF originals](README.md#photographs) in the same set. Loom prepares JPEG copies for Instagram photos, marquee tiles and Reel covers. Transparent areas become white. Changing the website format leaves the Instagram queue and your masters alone.

1. In **Posts**, drop nine photographs together in reading order, from the top left to the bottom right. To use pictures already in the library, select **Choose from Loom**, click them in that order and choose **Use nine works**. You can also drop a selection onto Instagram in the sidebar.
2. The nine posts appear immediately. Each carousel holds one complete work and one detail from each of the nine photographs. Select any design thumbnail to fill the whole grid. The tiny grid at the start of the strip restores the nine complete works. The complete work stays first or second in each carousel. Once published, every slide is visible to viewers.
3. With a design on the front, set its zoom and drag directly on the grid. That crop belongs to the design and spans all nine tiles. **Replace design** changes that image throughout the carousels. **Choose another design** appears while there is room within [TryPost’s ten-slide limit](https://docs.trypost.it/platforms/instagram). The **+** on a planned set opens the design picker. Larger carousels require manual posting.
4. Open a tile to see the slides. Click the left or right side to move through them. **Change work** or dropping one photograph while the tile is open replaces its individual work. Adjust its crop in the same panel. **Back to grid** returns to the whole composition.
5. **Show posting order** overlays the numbers for a newest-first grid. The first release goes in the bottom right. Keep the nine together and check the number of visible posts or pins above them. A partial row can split the composition.

| Position | Left | Center | Right |
| --- | --- | --- | --- |
| Top row | 09 | 08 | 07 |
| Middle row | 06 | 05 | 04 |
| Bottom row | 03 | 02 | 01 |

**Starting from one image** also works. Drop one photograph in empty Posts or choose it in Loom and select **Cut into 9 tiles**. A crop of at least 3240 × 4320 pixels gives the best detail. Loom renders one image and cuts it into nine 1080 × 1440 JPEGs. To turn those tiles into carousels, open individual tiles and choose works, or drop nine photographs together on the grid. You can also start with ten files, the master followed by nine works.

### Exporting and refreshing a portfolio

- For manual posting, **Save 9 photos (.zip)** exports the selected design alone. **Save 9 carousels (.zip)** includes all the slides in nine numbered folders. Both downloads contain images only. For the caption, use **Timing → Copy caption**. The scheduling alternative is **Prepare queue**. Use a single publishing route for each release.
- After confirming the whole set has gone up, select **Mark nine posted**. All nine leave the local queue together. **Undo** is available until your next edit. If only some are live, reconcile the remaining releases with the scheduler before handing over another ZIP.
- On a posted set, selecting a thumbnail changes the local arrangement using slides already included. Nothing returns to the queue. To match the preview, check the [carousel editing options](https://help.instagram.com/269314186824048) on your account. Where reordering is available, move the chosen detail to the front in each of the nine carousels, keeping the complete work second. To restore the nine individual works, put each complete work first.
- For a new body of work, choose **New exhibition** on a posted set. The earlier set stays in the profile and outside the queue.

## Reels as you finish them

Open **Reels** and drop a finished MP4 or MOV. You can drop several videos together, or use **Choose videos** on Linux and in the browser. Each video is its own release. Reconnecting a video with the same filename keeps a single copy in the plan.

- A video alone needs no cover image. Loom tries to show a frame using the browser’s decoder or desktop FFmpeg. The final cover is chosen by the publishing service. Drop one picture with one film to supply a custom cover, or open a planned Reel and use **Choose cover**. **Use video frame** clears the custom image.
- New plans have **Keep new Reels off the Posts grid** enabled. Saved plans retain their preference. You can change **Reels tab only** on a single Reel. With that option selected, Loom sends `meta.share_to_feed=false` to [TryPost](https://docs.trypost.it/platforms/instagram). Check placement on your account before relying on it. A Reel can still be public.
- Drag a planned Reel to adjust the order. Open it and select **Play Reel** to see the movie. Desktop uses your regular player. The browser needs the movie file and a supported codec.
- For a Reel made in Loom, enable 9:16 under **Videos** and send it to Instagram in Loom. The first picture supplies a cover. Render the MP4 on desktop before export. In a browser, reconnect the finished movie with the matching filename.

## Timing and caption

In **Timing**, enter five distinct themes, with or without the leading `#`. Loom previews the exact caption for every scheduled post and Reel. **Copy caption** uses the same text. The five periods each occupy their own line. Here is an example.

```text
.
.
.
.
.
#art #process #3dprinting #dream #sculpture
```

Loom uses plain line breaks. Only the five tags belong in the field. Open a tile and select **more** to expand the caption in the simulation. [The extra lines can move the hashtags below the initial preview](https://sproutsocial.com/insights/instagram-hacks/). Display varies across Instagram views and anyone who expands the caption can read the tags.

Choose a start date and a local time for each weekday you want to use. Each slot holds one release. Choose times from your audience data if available. Loom has no analytics connection. Open each planned release to check **Disclose AI-generated media**. It sets TryPost’s `meta.is_ai_generated` flag. See [Instagram’s disclosure instructions](https://help.instagram.com/761121959519495) for the material you are using.

## Profile and Story Highlights

In **Profile**, set the username, display name, bio, website, count labels and avatar. Of these fields, only the username goes to the scheduler.

- Create circles with **Add circle** or **Use display name**. Select a circle to change its letter, optional title, image or position. Use **Choose photo** to select its cover from Loom. Leave titles blank to show just the letters.
- Drop the four numbered JPEGs from the companion editor together and confirm **Use 4 covers** in Profile. These covers stay out of the queue. Give new editions distinct filenames so they can be reconnected independently.
- [Story Highlights](https://help.instagram.com/813938898787367/?cms_platform=iphone-app) sit above the grid. They use no grid pins. To mirror them in Instagram, create them from Stories and use [Edit Highlight](https://help.instagram.com/369113370200735/?cms_platform=iphone-app) to change their covers. Check the sequence after editing.
- For a single posted item outside the marquee, open it to **Pin** or **Unpin** it locally. **Remove from plan** only changes Loom. **Undo** remains available until the next edit.

## Where the data lives

- Desktop saves `instagram.loom` next to `library.loom` in your library. Loom checks for edits made elsewhere before saving. The plan may contain local paths and is meant to stay private.
- Browser builds save text in the browser for the same address. Dropped file handles are temporary. Select the same originals on reopening to restore previews and exports. Use unique filenames. The browser identifies files by name. Clear site data only if you are willing to lose the saved plan.
- The sample profile, pin study, Highlight study and nine-work exhibition use separate per-tab stores at `?example=1#instagram`, `?marquee=1#marquee`, `?highlights=1#marquee` and `?nine=1#marquee`. They are separate from the main plan. A URL ending in `#instagram` opens the Instagram tab. The downloadable demonstration supplies the example data. The repository has no personal profile built in.
- **Prepare queue** creates a ZIP in the desktop library's `instagram-queue` folder or starts a local browser download. Only planned releases are included. The ZIP contains `queue.json` and numbered files in `media/`. Photos are 1080 × 1440 JPEGs and optional Reel covers are 1080 × 1920 JPEGs. The movie is copied as supplied, including any sound or metadata. Check the original for privacy and rights before exporting.
- Loom reads plan versions 1 through 4. Version 3 stores the slide order and individual design crops. Version 4 permits a video without a separate cover picture. Queue format 3 includes the five dot lines and optional Reel covers. The CLI still accepts versions 1 and 2 with their original single-line hashtags. Standalone JPEG packs contain no scheduling data. Loom packs each movie in small chunks. The browser can still run out of storage when downloading a large queue. If that happens, try a smaller batch or export on desktop. TryPost and Instagram perform the final duration, codec and media checks.

## Preview the handoff

Build from the repository root with `cargo build --release --locked`. The following example reads and checks a local package without connecting to any service.

```sh
./target/release/loom instagram /path/to/queue.zip
```

The command reports the account, the complete caption, each timestamp with its UTC offset and the ordered media. It validates the manifest, media signatures, ZIP checksums, dates, names and grouping. A dry run reports expired dates. A live handoff stops on an expired unsent release. Exporting again creates a fresh snapshot.

## Optional handoff to TryPost

**Loom plans locally → the command line hands over one ZIP → TryPost publishes.** Saving in Loom, exporting a ZIP and previewing it are all offline actions. Only the separate `--trypost` command requests real scheduled posts. It reads the ZIP locally and sends the prepared media, caption, settings and exact dates to the configured TryPost service. It does not upload the ZIP, original library or image conversions. A supplied movie goes through as-is.

1. In TryPost, [connect a professional Instagram account](https://docs.trypost.it/platforms/instagram). For a Creator or Business account, the Instagram login option works without a linked Facebook Page. Only TryPost needs authorization from Instagram. Check [Instagram's terms](https://help.instagram.com/581066165581870/) before connecting. Keep Instagram passwords, cookies and Meta access tokens out of Loom.
2. Choose where TryPost runs. [Cloud](https://docs.trypost.it/knowledge-base/settings/plans-and-billing) manages the platform app and needs an active plan or trial for API access. [Self-hosting](https://docs.trypost.it/self-hosting/configuration) needs a running scheduler and platform credentials on the TryPost server. Either way, the computer running Loom can go offline after TryPost confirms the schedule, provided the scheduler keeps running elsewhere.
3. Set the username in **Profile** to match the connected channel. In **Timing**, choose a start date, local posting times and five hashtags. In **Prepare queue**, review the order and choose **Export queue (.zip)**. Preview the saved ZIP with the offline command above. Scheduling uses the exported times including UTC offsets, so there is no need to set up the same posting slots in TryPost.

The command follows TryPost's [posting guide](https://docs.trypost.it/api-reference/guides/posting) and [media upload guide](https://docs.trypost.it/api-reference/guides/media-uploads). It uses the local `curl` executable. Supply these settings to the command alone through a trusted launcher or secret manager.

| Variable | Value |
| --- | --- |
| `TRYPOST_URL` | `https://app.trypost.it` for Cloud or your own TryPost HTTPS origin without a path or `/api`. HTTP is limited to localhost or 127.0.0.1 for local use. |
| `TRYPOST_API_KEY` | A [workspace admin key](https://docs.trypost.it/api-reference/introduction) from TryPost **Settings → API**. Keep it out of chat, browser code, the repository, the plan and the ZIP. |
| `TRYPOST_ACCOUNT_ID` | The channel ID from TryPost’s `GET /api/social-accounts` for the matching Instagram handle. This is a TryPost ID. |

After reviewing the exact ZIP, the separate **live** command is `./target/release/loom instagram /path/to/queue.zip --trypost`. It checks the connected platform, account ID and username before sending files. It uploads media and asks TryPost to schedule each release. The server handles posting at the specified dates. Loom is a one-shot client. It sets no background tasks.

TryPost [allows 60 requests per minute per workspace](https://docs.trypost.it/api-reference/introduction). Nine ten-slide carousels take 100 calls including the account check. Allow time for the uploads and a pause. Loom paces requests and can retry a clear rate-limit refusal twice when TryPost supplies a short wait in seconds. Reading the wait header uses [curl 7.84 or newer](https://curl.se/docs/manpage.html#-w). A timeout, ambiguous response or missed release time stops the transfer. Check the TryPost calendar for the dates and order before considering a batch complete.

### Interrupted transfers

On the same computer, a receipt under `$XDG_STATE_HOME/loom/instagram` (default `~/.local/state/loom/instagram`) records each confirmed post using the account, Loom post ID and media checksums. For an unchanged export, retries skip confirmed entries. An uncertain request leaves a pending receipt that blocks blind retries. Check the scheduler before resolving it. If the post already exists, manage it there and remove it from the local planned queue. If you confirm it was never created, move the pending receipt aside before retrying.

Changing a crop, media file, machine, or plan can produce different receipts. A handoff is a snapshot. Changing or removing a post in Loom does not update or cancel a scheduled post in TryPost. Before replacing work already handed over, reconcile it in the scheduler.

## Verification

Use `cargo test --locked --workspace` for the library, schedule, export, rendering and command-line checks. For the browser build use `cargo build --release --locked --target wasm32-unknown-unknown -p loom-gui`. The queue handoff was exercised against a local test endpoint with sample media. Live account publishing and Telegram are separate integrations.
