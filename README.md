# icebreach

A single-player version of Netrunner with its rules enforced. Play the Runner or
the Corp against an opponent that thinks ahead.

> **This is a personal project for now.** It is one person's hobby, still being
> built, and not released. It is unofficial, free and non-commercial, and is not
> made or endorsed by Null Signal Games.

![A run on a remote server: the Corp rezzes Pharos, the Runner breaks its subroutines and steals an agenda](docs/pictures/run.webp)

Everything here is recorded from the game itself.

| | |
|---|---|
| ![NBN's side of the table against a Criminal](docs/pictures/corp.webp) | ![A Shaper's side of the table against Haas-Bioroid](docs/pictures/shaper.webp) |
| Playing the Corp: NBN against a Criminal | Playing the Runner: a Shaper against Haas-Bioroid |
| ![Choosing the decks and the difficulty](docs/pictures/matchup.webp) | ![The deck shelf](docs/pictures/decks.webp) |
| Choosing both decks and the difficulty | The deck shelf |

What works today:

- Both sides, with three levels of difficulty. No account or connection needed.
- An engine that enforces the rules, and says why a card cannot be played.
- Undo, until something hidden is seen or something random happens.
- A deck editor that knows the deckbuilding rules, suggests cards that go
  together and says why, and shows what a deck is short of.
- Deck tests: the computer plays a deck against ten others and says what gets in
  its way.
- Published decks from [NetrunnerDB](https://netrunnerdb.com), to browse, keep
  and play, each with its author, its likes and a link to its page.
- A log of everything both players did, during a game and after it.
- Saving a game and picking it up again.

What may come next is in [`docs/roadmap.md`](docs/roadmap.md).

The cards and their art are by [Null Signal Games](https://nullsignal.games) and
its artists, who are named in [`CREDITS.md`](CREDITS.md).

## The code

- `crates/engine`: the rules engine. No graphics, no input, no clock.
- `crates/play`: a game as a player sees it, with an opponent that
  thinks ahead and the planner that works out ways past a piece of ice. One
  network judges games for it (`nets/corp.bin`), one suggests moves
  (`nets/advice.bin`), and two guess hidden cards (`nets/decks.bin` and
  `nets/guess.bin`). To see how often the Corp beats a practice Runner over
  many games, run
  `cargo run --release -p icebreach-play --example scoreboard -- 1000`.
- `crates/desktop`: the game on the desktop, built on Bevy. Run it with
  `cargo run -p icebreach-desktop`. `crates/desktop/pack.sh` builds the Windows
  version into a zip. `src/check.rs` says how to make it play by itself and
  take pictures.
- `crates/play/decks`: the decks, one plain text file each.
- `tools`: for adding cards. `card_data.py` fetches card data and texts,
  `card_art.py` cuts the art of ice out of the print-and-play sheets, and
  `card_fronts.py` fetches the printed fronts for the desktop version.
- `tools/train.py`: trains the network that judges games, see below.
- `tools/self_play.py`: has the network that suggests moves learn from playing
  itself. The top of the file says how.
- `tools/sounds.py`: makes every sound in the game.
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

The deck helper goes by counts from the same file of decks. Once there are decks
with new cards in them, count again:

```
cargo run --release -p icebreach-play --example published -- games/decks.json crates/play/nets/published.bin
```

The deck browser knows how decks are liked from a file that comes with the game,
and asks for the latest days itself. Now and then, bring the file up to date:

```
python tools/fetch_likes.py games/likes
```

This is an unofficial, non-commercial fan project. `CREDITS.md` lists the
artists whose work it uses and the terms that apply.
