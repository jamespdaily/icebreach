# Netrunner rules model, first draft

Covers the System Gateway set, for a free single-player game where the human plays the Runner first.

**Sources.** Null Signal Games Comprehensive Rules v26.03 (numbers in brackets are its rule numbers), the NetrunnerDB card data, and the 89 rulings NetrunnerDB lists for these cards. Everything here is in our own words. `cards.csv` maps each card to the primitives it needs; `mechanics.py` checks that table against the card data.

## 1. The core idea

The engine is a pure function: `state + decision -> new state + events`.

- It runs on its own until a player must choose, then stops and returns a **decision**: who chooses, and every legal option.
- The interface and the AI answer decisions the same way. Neither can make an illegal move, because illegal moves are never offered.
- **Undo** is free until hidden information is revealed or a random result happens. The engine marks those points in the event list.
- **Events** describe what happened, in order. Animation, sound and the game log are built from them.
- All randomness (shuffles, random accesses, damage) comes from one seeded generator inside the state. A seed plus the list of decisions replays a game exactly.

## 2. State

| Part | Holds |
|---|---|
| Players | Credits, clicks, tags, score, maximum hand size, memory limit |
| Zones | R&D, HQ, Archives, stack, grip, heap, both score areas, play area, set-aside, removed from game |
| Servers | HQ, R&D, Archives and any remotes. Each has a root and an ordered list of ice |
| Objects | One per card or counter in a zone, with faceup status, host, hosted counters and the turn it was installed |
| Lingering effects | Effects with a duration, and triggers waiting for later |
| History | What happened this turn and last turn: runs, servers attacked, accesses, agendas scored or stolen |
| Frame stack | What is being resolved now, nested inside what |
| Knowledge | What each player has legally seen |

Three details are easy to get wrong:

- **A card that changes zone becomes a new object [1.12.1].** "Once per turn" limits, counters and targets do not follow it. Objects need their own ids, separate from the physical card. Turning a card face up or down does not make a new object [1.12.5].
- **An emptied position survives while the Runner is in it [6.2.4].** The Runner's place in a run is a position, not a number counted from the server [6.2.6].
- **Agenda abilities belong to the Corp even after a steal [1.14.4a].** With Send a Message, the Corp chooses the ice to rez when the Runner steals it.

## 3. Turns

(P) paid abilities allowed, (R) Corp may rez non-ice cards, (S) Corp may score.

```mermaid
flowchart TD
  subgraph CT["Corp turn (5.6)"]
    C1[Gain 3 clicks] --> C2["Window (P)(R)(S)"] --> C3[Turn begins: triggers] --> C4[Mandatory draw]
    C4 --> C5["Window (P)(R)(S)"] --> C6{Clicks left?}
    C6 -- yes --> C7[Take an action] --> C5
    C6 -- no --> C8[Discard to hand size] --> C9["Window (P)(R)"] --> C10[Turn ends: triggers]
  end
  subgraph RT["Runner turn (5.7)"]
    R1[Gain 4 clicks] --> R2["Window (P)(R)"] --> R3[Turn begins: triggers] --> R4["Window (P)(R)"]
    R4 --> R5{Clicks left?}
    R5 -- yes --> R6[Take an action] --> R4
    R5 -- no --> R7[Discard to hand size] --> R8["Window (P)(R)"] --> R9[Turn ends: triggers]
  end
  C10 --> R1
  R9 --> C1
```

The Corp loses if it must draw from an empty R&D [1.7.2c]. Nico Campaign's turn-begins ability resolves before the mandatory draw, so the card it draws when it empties can be the last one.

## 4. Runs

```mermaid
flowchart TD
  I["1 Initiation: choose server, run begins, window (P)(R)"] --> Q{Ice at this position?}
  Q -- yes --> A["2 Approach ice: window (P)(R), and the Corp may rez this ice"]
  Q -- no --> M
  A -- rezzed --> E["3 Encounter: triggers, then window (P) to break subroutines"]
  A -- unrezzed --> M
  E --> S[Unbroken subroutines resolve in order]
  S --> M["4 Movement: pass the ice, window (P)"]
  M --> J{Jack out?}
  J -- yes --> X
  J -- no --> W["Move inward, window (P)(R)"]
  W -- more ice --> A
  W -- no more ice --> V[Approach the server: triggers]
  V --> G[5 Success: run is successful, then breach]
  G --> X[6 Run ends]
  S -. "stops the run" .-> X
  V -. "stops the run" .-> X
```

- The Corp's last chance to rez Manegarm Skunkworks is the window **after** the Runner declines to jack out [6.9.4e]. The Runner cannot jack out between that rez and its effect. The interface must make this moment clear.
- "End the run" jumps straight to the run-ends phase. It also stops any breach or access in progress [6.1.4a].
- "When the run ends" triggers fire after the run is completely over [6.8.5].

## 5. Breach and access

1. The breach begins. Extra-access effects apply now, then the limit is fixed for the whole breach [7.3.5].
2. Archives only: turn every card face up.
3. The Runner picks a candidate: a card in the root, a random card from HQ, or the next card down in R&D.
4. Access it: "when accessed" triggers, then **one** mid-access ability (usually paying to trash), then an agenda must be stolen [7.2].
5. Repeat until no candidates remain. The limit counts only cards from HQ or R&D, not cards in the root.

The Runner chooses the order, so root cards and hand or deck cards can be mixed. If a card moves during its own access, that access ends [7.1.7].

## 6. How any effect resolves

Everything goes through one loop:

```mermaid
flowchart LR
  T[Choose targets] --> N[Interrupt window] --> D[Carry out one instruction] --> K[Checkpoint]
  K -- triggers pending --> P[Reaction window] --> T2[Next instruction]
  K -- none --> T2
  T2 --> T
```

- Usually one sentence on a card is one instruction [9.11.3]. Paying a cost also causes a checkpoint [10.3.4].
- New triggers resolve fully before the interrupted effect continues [9.1.2a]. That is why the engine needs a stack of frames.
- In a reaction window the active player resolves theirs first, in any order. They can skip optional triggers but not mandatory ones [9.2.8].

**Checkpoint steps, in order [10.3.1]:** mark new triggers; expire old effects; check for 7 points; trash duplicate unique cards and consoles; fix illegal states such as too little memory; trash things whose host is gone; remove empty remotes and positions; let the Runner decide on cards newly added to a breached root; clean up discard piles.

**Windows [9.2]:**

| Window | Who acts | Ends when |
|---|---|---|
| Action | Active player, must act | One action is taken |
| Paid ability | Both, active player first | A player passes straight after the other passed |
| Reaction | Both, active player first | Each has passed once |
| Interrupt | Both, active player first | As for paid ability |
| Mid-access | Runner only | One ability, or a pass |

No System Gateway card has an interrupt that a player chooses to use. The step still has to exist, because "instead" effects (Verbal Plasticity) apply there. In Elevation, Maintenance Access and Shred look like the first real interrupts.

**Numbers.** For values, apply "set to", then increases, then decreases [9.12.1a]. For costs, apply increases, then decreases, and never go below 0 [1.16.2a].

**"Cannot" always beats "can" [1.2.2].**

## 7. Card definitions

Each card is data: a list of abilities, each with a trigger or cost, restrictions, and a list of instructions built from shared primitives. The set needs **75 primitives**, and no card in it appears to need one-off code.

| Stage | Cards | New primitives | Notes |
|---|---|---|---|
| 1. Starter decks | 34 | 51 | 30-card Runner deck, 34-card Corp deck, first to 6 points |
| 2. Booster cards | 11 | 10 | Adds tags, searching and virus counters |
| 3. Rest of the set | 32 | 14 | Half of these need nothing new |

Two thirds of the rules work is in the starter decks. Those decks contain no tags, no virus counters and no meat damage, so tag actions and purging can wait for stage 2.

**Build stage 1 in this order:**

1. Turns, credits, drawing, installing, and plain economy cards (Sure Gamble, Hedge Fund).
2. Rezzing, advancing, scoring and winning.
3. Runs with no ice: breach, access, steal, trash.
4. Ice, subroutines and icebreakers (Palisade, Whitespace, Cleaver, Unity, Carmen).
5. Damage and flatlining (Tithe, Diviner, Karunā, Urtica Cipher).
6. The awkward ones: Overclock, Tread Lightly, Jailbreak, Mayfly, Manegarm Skunkworks, Brân 1.0, Send a Message.

## 8. Decisions a player can face

This list is the contract between the engine, the interface and the AI.

| Decision | Example |
|---|---|
| Keep or mulligan | Start of game |
| Take an action | Main turn choice |
| Act or pass in a window | Rez, score, use an ability |
| Order or skip triggers | Two "turn begins" cards |
| Choose targets | Which card to trash |
| Choose an option | Ballista's subroutine |
| Pay or refuse | Manegarm Skunkworks |
| Split a payment | Credit pool or Overclock's credits |
| Install destination, and what to trash first | Server, host ice, memory |
| Choose a server to run | Any run |
| Jack out or continue | Movement phase |
| Choose what to access next | Breach |
| Trash, use an ability, or move on | Access |
| Discard | End of turn |

**Most windows offer nothing useful**, so the client passes automatically, with a setting to stop at chosen points. One trap: if the game pauses only when the Corp *could* act, the pause tells the Runner something. AI pauses must not depend on whether it had options.

## 9. Hidden information

The engine produces a separate view for each player, and the AI receives only its own side's.

- The Runner sees the number of cards in HQ, R&D and Archives, and where unrezzed cards are, but not what they are.
- Cards discarded from HQ go to Archives face down, even if the Runner had seen them [5.5.2a].
- Accessed cards stay visible for the rest of the breach [7.3.1a]. After that, players rely on memory. The interface can offer notes on cards already seen, since that is legally known.
- Installing an agenda, asset or upgrade in a remote must look identical to the Runner [8.5.3a]. Animation, sound and timing must not reveal the type.

## 10. First acceptance tests

Each becomes an automated test. "Ruling" means an official ruling on NetrunnerDB.

| # | Situation | Expected | Source |
|---|---|---|---|
| 1 | Runner has 2 cards and takes 2 net damage | Survives with 0 cards | 1.7.2b |
| 2 | Runner has 1 card and takes 2 net damage | Corp wins | 1.7.2b |
| 3 | Diviner trashes a card costing 0 | Run continues | Ruling |
| 4 | Whitespace, Runner has 9 credits, nothing broken | Loses 3, has 6, run ends | Ruling |
| 5 | Whitespace, Runner has 4 in pool and 5 on Overclock | Loses 3 from the pool, has 1, run ends | Ruling |
| 6 | Karunā's first subroutine resolves, Runner jacks out | Second subroutine never resolves | 6.1.4 |
| 7 | Mayfly breaks subroutines twice in one run | Trashed once, after the run ends | Ruling |
| 8 | Creative Commission played with the last click | Legal; gain 5, no click to lose | Ruling |
| 9 | Seamless Launch on a card installed this turn | Not a legal target | Card |
| 10 | Seamless Launch on Whitespace | Legal, though Whitespace can't be advanced | Ruling |
| 11 | Urtica Cipher accessed in a remote, no counters | 2 net damage | Ruling |
| 12 | Urtica Cipher accessed from R&D or HQ | No damage | Card |
| 13 | Runner trashes Nico Campaign | Corp does not draw | Ruling |
| 14 | Nico Campaign's last 3 credits are taken | It is trashed and the Corp draws, before the mandatory draw | 5.6.1 |
| 15 | Manegarm Skunkworks rezzed after the jack-out choice | It applies, and the Runner can't jack out first | Ruling |
| 16 | Brân 1.0 installs ice inward | Runner must approach it; the Corp pays to rez it | Ruling |
| 17 | Send a Message is stolen | The Corp may rez an ice for free | 1.14.4a |
| 18 | Jailbreak on R&D ended by ice | No draw and no extra access | Ruling |
| 19 | Jailbreak and Docklands Pass on HQ | 3 accesses from hand, plus everything in the root | 7.3.5 |
| 20 | Tread Lightly against Palisade | Rez costs 6 | 1.16.2a |
| 21 | Palisade on HQ, then on a remote | Strength 2, then 4 | Card |
| 22 | Unity boosts with 3 icebreakers installed | Only Unity gets +3, for that encounter only | Ruling |
| 23 | Verbal Plasticity: basic draw, basic draw, then VRcation | Draws 2, then 1, then 4 | Card |
| 24 | Overclock's run ends with credits left on it | Unused credits are lost | 1.13.13 |
| 25 | Corp must draw with R&D empty | Runner wins | 1.7.2c |

## 11. Open questions

1. **Tutorial threshold.** The learn-to-play guide uses 6 points for the starter decks. The draft makes this a game setting, with 7 as the default.
2. **Rules updates.** The rules change every few months. Proposal: record the rules version in every saved game and replay.

This draft has been checked against the rules text and card data. The engine has steps 1 and 2 of stage 1 so far. Of the 25 tests, numbers 8, 9, 10, 14, 23 and 25 now run as automated tests (10 uses Palisade in place of Whitespace). The rest need runs or damage.
