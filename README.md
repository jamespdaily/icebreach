# icebreach

A single-player card game with full rules enforcement. You play the Runner
against a Corp that thinks ahead. In early development.

- `crates/engine`: the rules engine. No graphics, no input, no clock.
- `crates/play`: a game as a player sees it, with the Corp that thinks
  ahead and the planner that works out ways past a piece of ice. To see how often the Corp
  beats a practice Runner over many games, run
  `cargo run --release -p icebreach-play --example scoreboard -- 1000`.
- `crates/desktop`: the game on the desktop, in 3D, built on Bevy. Run it with
  `cargo run -p icebreach-desktop`. `crates/desktop/pack.sh` builds the Windows
  version into a zip. `src/check.rs` says how to make it play by itself and
  take pictures.
- `crates/web`: the same game wrapped for a web page.
- `crates/scenes`: bakes the places a run goes through into `web/scenes`.
- `web`: the web page. `skyline.js` draws the board, `stage.js` draws a run,
  `cardface.js` draws cards and `game.js` ties them to the engine. Build it with
  `web/build.sh`, then serve the folder with any web server. `?deal=7` always
  deals the same game.
- `crates/play/decks`: the decks, one plain text file each.
- `tools`: for adding cards. `card_data.py` fetches card data and texts,
  `card_art.py` cuts the art out of the print-and-play sheets, and
  `card_fronts.py` fetches the printed fronts for the desktop version.
- `docs/rules`: the rules model, and what each System Gateway card needs from the engine.

Run the checks with `cargo test`, `cargo clippy --all-targets` and `cargo fmt --check`.

This is an unofficial, non-commercial fan project. `CREDITS.md` lists the
artists whose work it uses and the terms that apply.
