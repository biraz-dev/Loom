# Building Loom

Biraz Dev publishes the [code under Apache 2.0](LICENSE) and the
[documentation under CC BY 4.0](LICENSES/CC-BY-4.0.txt). See [NOTICE](NOTICE)
for attribution and the bundled font’s separate licence.

Use a stable Rust toolchain with the `wasm32-unknown-unknown` target for the
browser. On x86-64 Linux, put NASM on the build path for the native AVIF
decoder. FFmpeg and ffprobe are used for desktop video work.

## Desktop

From the repository root, run the following commands to make a release
for sharing. Rust can include dependency paths in error locations even
when debug information is disabled. The first setting replaces the home
directory in those paths. The second removes the desktop symbol table.

```sh
RUSTFLAGS="--remap-path-prefix=$HOME=/build" CARGO_PROFILE_RELEASE_STRIP=symbols \
    cargo build --release --workspace --locked
```

The desktop application is `target/release/loom-gui`. Run it with a library
folder to open that library. The command-line programs alongside it are
`loom` and `loom-reel`.

## Browser

The Pages workflow uses Trunk 0.21.14. Run this from the repository root
to make the same browser app locally.

```sh
cd loom-gui
RUSTFLAGS="--remap-path-prefix=$HOME=/build" trunk build --release --public-url ./
```

Serve `loom-gui/dist/` from a local web server for a browser check. The
directory contains the application HTML, JavaScript and WebAssembly. A
gallery exported from inside Loom is a separate folder with the selected
artwork. Keep libraries, galleries, queue files and credentials outside
the application distribution.

Before sharing a build, check the actual output for local paths. On Linux
this command lists any matching files. An empty result means this home
directory was absent. Check other private paths separately if the toolchain
or dependencies live elsewhere.

```sh
# From the repository root
LC_ALL=C grep -aFl -- "$HOME/" target/release/loom target/release/loom-gui \
    target/release/loom-reel loom-gui/dist/*
```

## Checks before a push

```sh
cargo fmt --all --check
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo clippy --workspace --target wasm32-unknown-unknown -- -D warnings
cargo build -p loom-core --target wasm32-unknown-unknown
```

For a media check, use a disposable library. Export the same Reel on
desktop and in a browser, verify the movie bytes against the source, then
run `loom instagram path/to/queue.zip` for an offline preview. The preview
sends no posts. Check that a website ZIP contains only the selected sequence
and that a batch of converted files still occupies one tile per original.
