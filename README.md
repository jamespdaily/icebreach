# icebreach

A single-player card game with full rules enforcement. You play the Runner
against a scripted Corp, with the two System Gateway starter decks. In early
development.

- `crates/engine`: the rules engine. No graphics, no input, no clock.
- `crates/web`: the engine wrapped for a web page, with the scripted Corp and
  the planner that works out ways past a piece of ice.
- `crates/scenes`: bakes the places a run goes through into `web/scenes`.
- `web`: the game itself. `skyline.js` draws the board, `stage.js` draws a run,
  `cardface.js` draws cards and `game.js` ties them to the engine. Build it with
  `web/build.sh`, then serve the folder with any web server. `?deal=7` always
  deals the same game.
- `docs/rules`: the rules model, and what each System Gateway card needs from the engine.

Run the checks with `cargo test`, `cargo clippy --all-targets` and `cargo fmt --check`.

This is an unofficial, non-commercial fan project. `CREDITS.md` lists the
artists whose work it uses and the terms that apply.
