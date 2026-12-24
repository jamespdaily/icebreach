# icebreach

A single-player card game with full rules enforcement. You play the Runner
against a Corp that thinks ahead. In early development.

- `crates/engine`: the rules engine. No graphics, no input, no clock.
- `crates/play`: a game as a player sees it, with the Corp that thinks
  ahead, the network it judges games with (`nets/corp.bin`) and the planner that works out ways past a piece of ice. To see how often the Corp
  beats a practice Runner over many games, run
  `cargo run --release -p icebreach-play --example scoreboard -- 1000`.
- `crates/desktop`: the game on the desktop, built on Bevy. Run it with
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
- `tools/train.py`: trains the network that judges games, see below.
- `docs/rules`: the rules model, and what each System Gateway card needs from the engine.

Run the checks with `cargo test`, `cargo clippy --all-targets` and `cargo fmt --check`.

## Training the network

`crates/play/src/net.rs` is a small neural network that says how likely the Corp
is to win a game. Two commands make a new one, the same on Windows:

```
cargo run --release -p icebreach-play --example games -- simple 170000 games/simple
python tools/train.py games/simple games/net.bin
```

The first plays the games, on every core. The second learns from them, on the
graphics card if there is one, and needs `pip install numpy torch` (for an
Nvidia card on Windows, pytorch.org gives the right line). The top of each file
says what else it can do, such as testing with decks it never saw. The `versus`
example has the result play against the hand-written score.

To learn from decks people published on NetrunnerDB, which agreed to this, fetch
them once, sort them, and name the file after any command that plays:

```
python tools/fetch_decks.py games/published
python tools/pick_decks.py games/published games/simple/cards.json games/decks.json
cargo run --release -p icebreach-play --example games -- simple 170000 games/real games/decks.json
```

This is an unofficial, non-commercial fan project. `CREDITS.md` lists the
artists whose work it uses and the terms that apply.
