# Notes for coding agents

Loom's rules are in `CLAUDE.md`. The artist wrote them for everyone
working on Loom. Read them before changing anything.

Then read `HANDOVER.md`. It covers what the repository doesn't show:
- what Loom is for;
- how the artist wants it to feel;
- the reasons behind the code, and the rules that keep work from being lost;
- what's unbuilt or undecided.

Before every push:
- `cargo test --workspace` must pass.
- `cargo clippy --workspace --all-targets` and
  `cargo clippy --workspace --target wasm32-unknown-unknown` have been kept
  free of warnings, and `cargo fmt --all --check` clean.

Pushing to `main` deploys the browser build to GitHub Pages.
Merge pull requests locally with `git merge --no-ff` and push the result.
Use the project pseudonym and GitHub noreply address for commits.
Check both author and committer before pushing. See [BUILDING.md](BUILDING.md)
for release checks.

The artist wrote `README.md`, `CLAUDE.md`, `LICENSE` and `.gitignore`. Ask before
changing them.
