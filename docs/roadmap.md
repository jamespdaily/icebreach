# Roadmap

What is planned, in rough order. Two tracks take turns, so that there is
regularly something new to play. Anything marked *idea* has been talked about
and not agreed on.

## 1.0

The version that can be called complete: both sides are good to play from the
first lesson to the last card, nothing in it is half done, and everything later
is added on top. It is not a public release, which has conditions of its own
under "Fixed points".

In the game already: both sides, the nine current sets, the rules with undo and
"Why not?", three difficulty levels, seven lessons, the deck editor with its
helper and tests, published decks, saving, the log, the result, sound and the
shows for big moments.

Still to do, in this order:

1. **Crash reports and settings.** Built. A crash leaves a file that says what
   happened, with the game in it, and the next start offers to report it as an
   issue on GitHub, which the player sends. "Report a problem" in the settings
   does the same at any time. There are settings for the speed of the game, for
   less flashing and for full screen.
2. **Played through on Windows**, as both sides and at every difficulty, with what
   turns up put right.
3. **Balance pass** over the decks that come with the game, and Easy, Normal and
   Hard checked by how they feel to a person.
4. **Ante Up**, once its data is out, with the opponent trained again.
5. **Last pass**. Built: the version number, the credits in the game, every
   licence in the download, and a saved game from an older version that either
   goes on or says why it cannot. Until the rest is done the version is 0.9.0.
   Then it becomes 1.0.0, with only fixes from there on.

Not in 1.0: puzzles, which come first after it, then game review and advice. The
rest of "Features to come", signing in to NetrunnerDB, and versions for phones,
Macs and the web come later.

## The opponent

1. **A Corp that judges with the network.** In the game. On 509 deals with decks
   it never saw it won 62%, where the one before it won 54%.
2. **Learn from real decks**, for both sides. In the game. It learned from
   260,000 games with 3,418 published decks. Against the network before it, on
   the same deals with decks neither had seen, the Corp won 71% where it had won
   61%. Thinking longer, it was 68% to 63% over 240 deals, which could still be
   luck. As the Runner it is no better for certain.
3. **A Runner worth beating.** Measure the one that thinks ahead with the network
   and improve it. The player meets it once they can play the Corp. Against a
   Corp that thinks as hard, it wins about 1 game in 3 (83 of 239). Thinking 4
   times as hard, as it does at the table, it won 86 of 200, too few games to be
   sure that is better. Neither a safer grip nor learning from games where both
   sides think harder, nor looking a round further, clearly won it more. It
   loses to most of the Corp's decks, though some are much harder for it than
   others. What else was tried is under the balance pass below.
4. **Guessing hidden cards.** Built. Neither side knows the other's decklist any
   more: a network that learned from published decks fills in what was not seen.
   Another tells from how the Corp played a card what it might be. Against the
   players before, who knew the lists, over 300 deals with decks neither had
   seen, the Runner won 103 where it had won 91, and the Corp 198 where it had
   won 209. Either could be luck. A Runner that sees every facedown card won 54
   of 124 where the honest one won 41, so there is little more to gain here.
5. **Self-play, and bluffing with it.** Built: a network also suggests moves,
   and learned from 381 rounds of games against itself, its older versions and
   the scripted players. The network that judges games learned along with it. Over
   200 deals the new Runner won 60% against the old Corp, and the new Corp 65%
   against that Runner, where the old one won 40%.
   - The network alone hardly bluffs: in 1,000 games it advanced a trap twice or
     more about 60 times. The Corp that thinks ahead does: over 400 games it did
     so with 87 of its 220 traps, and 13% of the cards it advanced twice were
     traps, or 30% in the games where it had one in a remote.
   - Bluffing more wins nothing against a Runner like itself. Made to advance
     every trap twice, the network alone won 0.9 points more, give or take 1.6,
     over 2,474 games. Going out of its way to plant them cost it 2. A habit of
     advancing 3 traps in 4 hardly changed the Corp that thinks ahead, so it was
     left out.
   - More lessons for the two networks were tried afterwards, and none kept. A
     judge for each side that sees only what that side may see, and one taught
     what credits are worth, won no more over 600 deals. The network that
     suggests moves was taught, from 1,200 games, what the computer picks when
     it thinks hard, and then how much better each pick was: over 4,000 deals
     the best of five versions won 1.3 points more as the Corp, give or take
     1.7. It took in about 3% of what thinking hard adds.
6. **A small transformer.** Tried as the network that judges games, and left out.
   Both learned from the same 100,000 games. With decks neither had seen it told
   who would win as well as the simple one and no better: 82.3% in the right
   order against 82.2%, with a surprise of 0.4775 against 0.4773. It took 14
   times as long to train. A much larger one was not tried.
7. **Difficulty levels.** Built: Easy, Normal and Hard. All think ahead just as
   far and see no hidden cards; the weaker ones misjudge which choice is better.
   Only Hard leaves out the moves that the network that suggests moves thinks
   little of; the others use it just to play on the games they imagine.
   Against Hard, in 100 games on each side, Hard won 67 as the Corp and 33 as
   the Runner, Normal 58 and 19, Easy 34 and 13. How they feel to a person is
   open.
8. **Deck helper.** Built, in the deck editor. "Goes with" on a card of the deck
   shows what people often play with it, and what they rarely do though the rules
   of both cards fit. Beside the deck is how much money, card draw and so on it
   has next to published ones, and what it is short of can be clicked. How often
   cards are played was counted from 7,785 published decks
   (`nets/published.bin`); the decks themselves are not in the game. "Test it"
   has the computer play 200 quick games with the deck against ten others, says
   what gets in its way, and compares it once cards were changed. The computer
   thinks less than on Hard there: in one trial the same things stood out with
   full thinking, though that won 48 in 100 instead of 40, and the numbers
   against single decks were rough.
9. **Balance pass** over the decks that come with the game. Begun: over 3,813
   quick games, each Runner deck against each Corp deck, the Corp won 65%. What
   to change is still to be agreed on. `examples/balance.rs` plays them again.
   - Hiram, Tāo with chips and Ryō with dives could hardly get through barriers.
     With Cleaver they won 29%, 35% and 41% of 205 quick games, and 11%, 10% and
     16% before.
   - It is less the decks than how the Runner is played. Over 320 games with full
     thinking the Runner won 42% with much-liked published decks and 37% with
     those of the game. On agenda points alone it was even, 125 to 124, but the
     Runner was flatlined in 67 more.
   - By quick games from about 13,000 positions, a credit is worth about 1 win
     in 100, whether it is the 5th or the 10th. The network that judges games
     thinks those past the 6th worth less than half that to the Runner.
   - The Runner that thinks ahead looked only at what its advice suggested, which
     left out good runs. Looking at everything, it won 36% of 596 games instead
     of 31%, plus or minus 5, and was flatlined in 115 instead of 129. It takes
     about a third longer to think. It also no longer installs an icebreaker it
     has already.
   - The Corp does better looking only at what its advice suggests. Over 600
     deals with full thinking it won 60%, and 55% looking at everything, plus or
     minus 5, which also takes it about 70% longer. So the Runner now wins 40%.
   - Why the Runner loses more than the Corp is still open. What it is not:
     - Credits. Over 160 games it had about 4 at the start of a turn, won or lost.
       Over 400 deals, valuing credits or installed cards more, or running
       Archives less, changed how often it won by 2 points at most, plus or
       minus 3.
     - Single moves. Played on to the end, no other kind of move did better than
       what it chose, in 392 of its actions and 467 decisions during runs.
     - Surprise. From 2,081 of its actions it expected to be flatlined in 20% of
       games, and was in 14%.
     - The decks. Over 400 quick games each way it won 30% with those of the game
       on both sides and 32% with much-liked published ones.
     - What it falls back on when nothing looks clearly better. Over 480 deals it
       won 38% as it is and 39% when it took the network's advice instead, plus or
       minus 5. Always taking the best score won 33%.
     - What experienced players advise. It runs early, as they say to. It often
       draws after installing or taking a credit, but drawing first won no more
       from 372 such positions. A run on the last click is what they warn of, yet
       from 365 where it chose one, doing something else won 3 games fewer in 100.
       Nor should it go after the Corp's money more: from 457 positions with a
       faceup asset it could pay to trash, behind no ice, doing so at once won 3
       games fewer in 100 than what it chose. With Regolith Mining License it was
       2 fewer, and with Nico Campaign the same.
       All of that is against a computer Corp, which may punish less than people.
   - Two weak Corp decks were built again with cards that published ones rely on.
     On the same deals, Epiphany Analytica won 60% of 124 quick games instead of
     37%, and Editorial Division 65% of 186 instead of 51%. A Corp deck wins about
     65% on average.

The network is trained beforehand and comes with the game as a file. Players
need no graphics card or connection for it.

## The game

1. **Fix what turns up in play** on Windows. Open: whether ice should be bigger.
2. **Save and resume.** Built: a game goes on after Icebreach was closed.
3. **Design pass: from launch to a game.** Pictures first, then building. See
   below.
4. **Deck screen and editor.** Built, for decks of your own and those that come
   with the game, and those from NetrunnerDB.
5. **Playing as the Corp.** In the game. The Matchup screen switches sides, and
   the opponent is the Runner that thinks ahead. The game stops on the Runner's
   turn when there is something worth rezzing or using, and a setting makes it
   stop wherever anything could be used.
6. **Why not?** Built: trying something the rules do not allow says why, next
   to the card or the server.
7. **Sound, and bigger moments for steals and scores.** Built: sounds for what
   happens on the table, a hum behind it that tightens during a run, a
   show in the colours of whoever steals or scores an agenda, and one for each
   kind of damage, where core damage leaves a scar on the Runner and burns a
   place out of the grip. Idea: sounds that suit each faction.
8. **Boards for the other factions, a web version.** *Ideas.*

## Features to come

Agreed on, but not yet in an order. The network has to judge well before the
first four are any good.

- **Rivals.** Named Corps with a style of their own: one that rushes, one that
  sets traps, one that taxes. Each has decks that suit it and a network that
  learned to value its way of winning, and not just another portrait.
- **Puzzles.** A real position and a goal. See "Puzzles" below.
- **Game review.** Step back through a game and see the turns that decided it.
- **Advice.** Ask what the network would do and how much better it is. It only
  goes by what the player can see, and can be turned off.
- **Deck statistics.** How often each deck wins in the player's own games, and
  against what.
- **A run of games.** Start with a small deck, beat one rival after another and
  pick new cards in between. The biggest of these, so after the rest is solid.

## Puzzles

A draft, not built yet. It comes after 1.0.

- **The goal is to win this turn**, as either side: steal or score the last
  points, or flatline the Runner. Keeping the Runner out for a turn may follow.
- **Every card is shown.** The other side's hidden cards are drawn the way the
  player's own facedown cards are. A solution never needs luck: no draw, shuffle
  or random access may decide it.
- **The other side answers as well as it can.** A solution must win against every
  reply.
- **Not solved** comes up as soon as the turn can't be won any more. It names the
  choice that lost it, and the player can go back there, start over or see the
  answer. **Solved** gives the idea behind it in a line or two.
- **They come out of games between computer players.** A solver proves each one.
  The ones to look at are those where few first moves win and the computer player
  missed it. A person picks from those and writes the name and the text.
- **The list** works like the lessons: by side, with one to three marks for how
  hard it is and a tick once solved. A daily one is picked by date, offline.

A first try looked at 1,721 turns with enough points in reach. A rough solver
found a win in 160, none in 345, and gave up on 1,216. About a dozen of the wins
were real puzzles. The rest were plain, such as gaining credits and then running.

In order: a better solver, two puzzles played from start to end, the list with
about ten for each side, then the daily one.

## From launch to a game

All of it is in the game.

    Launch -> Home -+- Continue -> the saved game
                    +- Play     -> Matchup -> game -> Result -+- Rematch
                    +- Decks    -> library -> editor          +- Change decks
                    +- Settings                               +- Home

- **Home** is the table itself, with the last deck on it.
- **Matchup** always comes before a game, with the last decks picked. It shows both identities, the difficulty and one button to start.
  The Corp's deck can be a surprise.
  Your deck is listed there by kind of card, with a way to all the others.
- **Decks** are identity cards on a shelf: yours, built in, NetrunnerDB.
- **Editor**: the card pool on one side and the deck on the other, by dragging.
  What breaks a deck-building rule is said next to it, and an unfinished deck
  can be saved.
- **Result** says who won and how, with a rematch one click away. A line shows
  how likely the Runner was to win after every turn, by the network the Corp goes
  by, and which turn decided it. Another tab shows both players' credits, and
  which cards yours came from. A third has the whole log, with the cards that were
  hidden at the time, and the game can be saved to a file. Game review can begin
  from there.
- No pop-ups, going back loses nothing, and a new player can ignore decks.

To decide:

- How are decks sorted and searched when there are thousands?

## NetrunnerDB

Where it comes in:

| Where | What | When |
|---|---|---|
| Training | Real decks for the network to learn from | Before self-play |
| Deck shelf | Browse, search and keep published decks | Done |
| Deck shelf | Paste a list or a link, and copy a deck as text | Done |
| Deck shelf | Kept decks remember their author and their page | Done |
| Deck shelf | Likes, favourites and comments, sorted by likes, tournament decks | Done |
| Editor | "Decks like this": published decks with the same identity | Done |
| Account | Sign in, open your own decks and save to them | Waits for the site's answer, below |

What we know, from looking in December 2026:

- `api-preview.netrunnerdb.com/api/v3/public/decklists` had 13,982 decks. They
  name cards as we do, can be filtered by side and faction, sorted by date, and
  fetched 100 at a time. It is still called a preview, so it may change.
- Of 500 decks sampled from April to December 2026, 396 used only cards we have.
  Older ones will do worse.

- Reading published decks needs no account. Anything of a player's own does:
  `/api/v3/private` answers 401 and wants an OAuth2 token. The
  [older documentation](https://netrunnerdb.com/api/2.0/doc) has the game itself
  registered for that. The site's people first told us not to, as every player
  would then come under one account; each player has to give access to their own.
  Access to the private API is being requested now.
- Requested for that: a public client with PKCE, since a game that anyone can
  download keeps no secret, and the redirect URI
  `http://127.0.0.1:27182/netrunnerdb`, where the game itself listens while a
  player signs in. Older servers want that address exactly, so the port is fixed.
- Neither documentation names a limit on requests. The older one asks for proper
  HTTP caching, and the newer API sends an `ETag` to do that with.
- The site's `robots.txt` says no to training AI on it. The site's own people
  have said yes to us, so keep that email.
- Decks can also be searched by identity, and by cards they must or must not
  have, which suits finding decks like the one being built. Part of a name
  works too, and so does a whole author. There is no sorting by popularity.
- Only the older API, `netrunnerdb.com/api/2.0/public`, says how a deck is liked
  and whether it was in a tournament, for one deck or one day at a time. So the
  counts come with the game (`tools/fetch_likes.py`), which asks for the latest
  days itself, and then asks the newer API for the most liked decks by number.
- The newer API lacks whole weeks of decks, such as most of August to October
  2026 with the 2026 Worlds. The game takes those from the older one, but only
  under "Liked lately", "Most liked" and "Tournament decks", and not when
  something is typed, and any deck whose link is pasted.

How to go about it:

- Signing in is optional and happens on the site's own page in the browser. The
  game never sees the password, and keeps what it gets in the system's own safe
  place for such things.
- Save to an account only when the player presses the button for it.

- The site has agreed to training on its decks, to browsing them from inside
  the game, and to players signing in to their accounts.
- Fetch slowly, keep what was fetched, and never need the site in order to play.
- Show each deck's author and link to its page.
- Our own decks come with the game. We do not post them to the site; a player
  can copy one as text, or save it to their own account.

## Fixed points

- **January 21, 2027:** Ante Up is released. Load its cards once the data is
  out, and train again.
- **Before a public release:** have Null Signal Games confirm that their
  permission covers it, with whole card fronts, card backs and donations.
