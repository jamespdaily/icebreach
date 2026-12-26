"""Trains the network in crates/play/src/deck_guess.rs to tell what else is in a
deck, given its identity and some of its cards.

    python tools/train_decks.py games/decks.json crates/play/nets/decks.bin

The decks are those `tools/pick_decks.py` writes. Needs numpy and torch.
"""

import argparse
import json
import pathlib

import numpy as np
import torch
from torch import nn


def table(decks, numbers):
    """A row for each deck, with how many copies it has of each card."""
    rows = torch.zeros(len(decks), len(numbers))
    identities = torch.zeros(len(decks), dtype=torch.long)
    for at, deck in enumerate(decks):
        identities[at] = numbers[deck["identity"]]
        for card, copies in deck["cards"]:
            rows[at, numbers[card]] += copies
    return identities, rows


def hide(rows, share):
    """Each copy stays in sight with this chance."""
    return torch.binomial(rows, share[:, None].expand_as(rows))


class Net(nn.Module):
    """Adds up what it knows about each card in sight, and weighs every card."""

    def __init__(self, cards, width, hidden, dropout):
        super().__init__()
        self.seen = nn.Linear(cards, width)
        self.hidden = nn.Linear(width, hidden)
        self.next = nn.Linear(hidden, cards)
        self.dropout = nn.Dropout(dropout)

    def forward(self, seen):
        inner = self.dropout(torch.relu(self.seen(seen)))
        return self.next(self.dropout(torch.relu(self.hidden(inner))))


def with_identity(seen, identities):
    # An identity counts for as much as a full set of copies.
    return seen.scatter_add(1, identities[:, None], torch.full((len(seen), 1), 3.0))


def surprise(logits, rest):
    each = -(logits.log_softmax(1) * rest).sum(1) / rest.sum(1).clamp(min=1)
    return each[rest.sum(1) > 0].mean()


def main():
    arguments = argparse.ArgumentParser()
    arguments.add_argument("decks", type=pathlib.Path)
    arguments.add_argument("to", type=pathlib.Path)
    arguments.add_argument("--width", type=int, default=64)
    arguments.add_argument("--hidden", type=int, default=96)
    arguments.add_argument("--dropout", type=float, default=0.3)
    arguments.add_argument("--steps", type=int, default=6000)
    options = arguments.parse_args()
    torch.manual_seed(1)
    decks = json.loads(options.decks.read_text(encoding="utf-8"))
    every = decks["practice"] + decks["unseen"]
    names = {card for deck in every for card, _ in deck["cards"]}
    names = sorted(names | {deck["identity"] for deck in every})
    numbers = {card: number for number, card in enumerate(names)}
    identities, rows = table(decks["practice"], numbers)
    their_identities, their_rows = table(decks["unseen"], numbers)
    net = Net(len(names), options.width, options.hidden, options.dropout)
    adam = torch.optim.AdamW(net.parameters(), lr=3e-3, weight_decay=1e-2)
    pace = torch.optim.lr_scheduler.OneCycleLR(adam, 3e-3, options.steps, pct_start=0.1)

    # How often each card is played, whatever else there is, for comparison.
    played = (rows.sum(0) + 0.1).log()[None]

    def test(share):
        torch.manual_seed(2)
        seen = hide(their_rows, torch.full((len(their_rows),), share))
        rest = their_rows - seen
        net.eval()
        with torch.no_grad():
            logits = net(with_identity(seen, their_identities))
        net.train()
        # How many of the cards it finds likeliest, as many as are left, are there.
        found = 0
        for scores, left in zip(logits.masked_fill(seen >= 3, -1e9), rest):
            kinds = int((left > 0).sum())
            found += (left[scores.topk(kinds).indices] > 0).float().mean().item()
        return surprise(logits, rest).item(), surprise(played, rest).item(), found / len(rest)

    for step in range(1, options.steps + 1):
        some = torch.randint(len(rows), (256,))
        # Early in a game little has been seen, so that comes up more.
        seen = hide(rows[some], torch.rand(256) ** 1.5)
        loss = surprise(net(with_identity(seen, identities[some])), rows[some] - seen)
        adam.zero_grad()
        loss.backward()
        adam.step()
        pace.step()
        if step % max(1, options.steps // 4) == 0:
            print(f"{step:6} {loss.item():.3f}", flush=True)
    for share in (0.0, 0.1, 0.25, 0.5, 0.75):
        ours, usual, found = test(share)
        print(f"{share:4.0%} seen: surprise {ours:.3f}, {usual:.3f} without looking, {found:.0%} found")
    options.to.parent.mkdir(parents=True, exist_ok=True)
    with open(options.to, "wb") as out:
        heading = {"cards": names, "width": options.width, "hidden": options.hidden}
        out.write(json.dumps(heading).encode() + b"\n")
        for layer in (net.seen, net.hidden, net.next):
            for part in (layer.weight.T, layer.bias):
                out.write(part.detach().contiguous().numpy().astype("<f4").tobytes())


if __name__ == "__main__":
    main()
