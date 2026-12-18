# Loom

Personal image-sequencing tool for an artist's visual diary.
Shared as-is; no support promised.

## Rules
- Pure Rust, minimal dependencies. Justify every new crate.
- No serde. The manifest is a simple line-based text format.
- Workspace: loom-core (library), loom-gui (egui), loom-cli, loom-reel (reel videos).
- loom-core must compile for native AND wasm32. No direct
  filesystem or std::thread use in core; use traits that the
  web and desktop front ends implement.
- Never decode full-size images in the UI path. Use cached
  thumbnails and lazy texture upload.
- Desktop is the long-term target; the browser build is a
  prototype for UI behavior.

## Checks
- `cargo test` must pass before every push.
- Keep the web build deploying on every push to main.
