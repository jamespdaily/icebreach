# icebreach

A single-player card game with full rules enforcement. In early development.

- `crates/engine`: the rules engine. No graphics, no input, no clock. It plays
  complete games with the two System Gateway starter decks.
- `crates/web`: the engine wrapped for a web page, with one scenario to play and
  a scripted Corp.
- `crates/scenes`: bakes the places a run goes through into `web/scenes`.
- `web`: the run prototype, to find out how a run should feel. Build it with
  `web/build.sh`, then serve the folder with any web server.
- `docs/rules`: the rules model, and what each System Gateway card needs from the engine.

Run the checks with `cargo test`, `cargo clippy --all-targets` and `cargo fmt --check`.
