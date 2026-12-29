# railbaron: notes for agents

Historically grounded railway management game. Deterministic integer-only Rust engine
(`rail-core`, no_std) plus scenario data, AI and front ends. Licence MIT OR Apache-2.0, **clean room**:
never consult or copy any commercial railway game's code, data, art, names or numbers. Design comes
from railway history and engineering. Plan: `plan.md`. Decisions: `docs/decisions.md`. Unconfirmed facts are
tagged *(verify)* and listed in `docs/verify.md`; sources in `docs/sources.md`.

## Rules
- `rail-core`: no floats (CI greps for `f32`/`f64`), no `std`, no `HashMap` (use `BTreeMap`/`Vec`), no
  `unwrap`/`expect`/`panic` outside tests. Money and quantities use checked/saturating or `i128` maths.
- Layers: front ends (`rail-gui`, `rail-tui` -> `rail-app`) -> `rail-ai` / `rail-data` -> `rail-core`. Nothing points the other way.
- The world changes only through `Game::submit` (commands) and `Game::tick`. Humans and AI use the same path.
- Module doc comment on every file saying which rule or part of railway operations it models.
- Gate before each commit (do not pipe through `tail`):
  `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`,
  and `cargo build -p rail-core --target thumbv7em-none-eabi` (CI runs this one).
- cargo is not on PATH: `export PATH="$HOME/.rustup/toolchains/stable-aarch64-apple-darwin/bin:$HOME/.cargo/bin:$PATH"`.
  The sandbox has no network: only `rail-gui` has external dependencies (D27); build with `--offline`.
- Commit messages via `git commit -F file`. Owner authorised pushing to main after each milestone.
  Tags, releases and `cargo publish` need an explicit go-ahead each time.
- After each push check CI (`gh run list`, needs network access).
- Golden hashes (`crates/rail-cli/tests/golden.rs`) change only deliberately: set `UPDATE_GOLDEN=1`, review, commit.
- Save/replay formats carry a version; bump when a serialised struct changes.
- State (2026-12-29): M0 to M8 done, and an interim windowed front end (`docs/gui-plan.md`, D27). Open: balance (D18),
  verify list, rename of the project (title clash), M9 on.
