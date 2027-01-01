# icebreach

A single-player version of Netrunner with its rules enforced. Play the Runner or
the Corp against an opponent that thinks ahead.

> **This is a personal project for now.** It is one person's hobby, still being
> built, and not released. It is unofficial, free and non-commercial, and is not
> made or endorsed by Null Signal Games.

![The Runner drags the icebreaker Sang Kancil onto the table, runs a remote server, breaks all three subroutines of the ice Sleipnir and steals an agenda](docs/pictures/run.webp)

Everything here is recorded from the game itself.

| | |
|---|---|
| ![An Anarch's side of the table against Jinteki](docs/pictures/anarch.webp) | ![NBN's side of the table against a Criminal](docs/pictures/corp.webp) |
| Playing the Runner: an Anarch against Jinteki | Playing the Corp: NBN against a Criminal |
| ![A Shaper's side of the table against Haas-Bioroid](docs/pictures/shaper.webp) | ![Choosing the decks and the difficulty](docs/pictures/matchup.webp) |
| Every faction has a place of its own | Choosing both decks and the difficulty |
| ![The deck shelf](docs/pictures/decks.webp) | ![The result of a game, with how likely the player was to win after every turn](docs/pictures/result.webp) |
| The deck shelf | How a game went, and the turn that decided it |

What works today:

- Both sides, with three levels of difficulty. No account or connection needed.
- Seven short lessons for those who have never played.
- Cards are dragged to where they go, or clicked. Ice says what each of its
  subroutines costs to break.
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
- The credits, with every card under the name of its artist.
- Settings for the speed of the game, for less flashing, for sound and for full
  screen, and a way to report a crash or a problem.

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
- `tools/film.py`: makes a film like the one above out of what the game recorded,
  with the mouse drawn in.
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

To learn from decks people published on NetrunnerDB fetch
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

## Adding a set

1. Add a file in `crates/engine/src/cards` and its name to `sets!` in
   `cards/mod.rs`, and the printed texts with `tools/card_data.py`. The tests
   name every card that does nothing or is there twice.
2. Fetch the pictures with `card_fronts.py` and `card_art.py`.
3. The computer can play the cards at once. The networks take a card they never
   saw for an average one of its type, and the deck helper knows of no deck with
   it.
4. Once people have published decks with the set, fetch and pick them as above.
   `pick_decks.py` leaves the decks it picked before where they were.
5. Carry on from what the networks know, which is in `tools/nets`. They find
   their cards again by name, and begin with what the words of a new one say:

```
cargo run --release -p icebreach-play --example games -- simple 170000 games/new games/decks.json
python tools/train.py games/new games/corp.bin --start tools/nets/corp.pt
python tools/self_play.py tools/nets/advice.pt games/decks.json games/play --judge games/corp.pt
```

6. Copy the `.bin` files to `crates/play/nets` and the `.pt` files to
   `tools/nets`.

This is an unofficial, non-commercial fan project. `CREDITS.md` lists the
artists whose work it uses and the terms that apply.
