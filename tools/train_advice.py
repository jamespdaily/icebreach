"""Trains the network in crates/play/src/advice.rs to say which choice is best.

    python tools/train_advice.py games/advice crates/play/nets/advice.bin --test games/advice-unseen

It learns to choose what the scripted players did, which `examples/advice.rs`
wrote down. `tools/self_play.py` carries on from there. Needs numpy and torch.
"""

import argparse
import json
import math
import pathlib
import time

import numpy as np
import torch
from torch import nn

from train import Table, learner, rows, step_down, write_net

NONE = 0xFFFF
# A card, where it is, and how much of it is there.
CARD = np.dtype([("card", "<u2"), ("place", "<u2"), ("count", "<f4")])


def starts(counts):
    return counts.cumsum(0) - counts


class Questions:
    def __init__(self, folder):
        folder = pathlib.Path(folder)
        about = json.loads((folder / "cards.json").read_text())
        self.layout, self.described = about["layout"], about["cards"]
        table, _, servers, _, about_server, _, self.option_numbers = self.layout

        def read(name, kind):
            return np.fromfile(folder / f"{name}.bin", dtype=kind)

        asked = read("questions", "<u4").reshape(-1, 6)
        self.gained = torch.from_numpy(asked[:, 5].copy().view("<f4"))
        asked = torch.from_numpy(asked[:, :5].astype("i8"))
        self.game, self.cards, self.options, self.chosen, self.asked_by = asked.unbind(1)
        self.count = len(asked)
        # Kept on disk until needed, since they are most of it.
        self.numbers = np.memmap(folder / "numbers.bin", "<f4", "r").reshape(
            -1, table + servers * about_server
        )
        self.placed = np.memmap(folder / "cards.bin", CARD, "r")
        offers = np.memmap(folder / "options.bin", "<u4", "r")
        self.offers = offers.reshape(-1, 4 + self.option_numbers)
        self.card_starts, self.option_starts = starts(self.cards), starts(self.options)

    def batch(self, which):
        return Batch(self, which)


class Batch:
    def __init__(self, all, which):
        which = which.sort().values
        self.size = len(which)
        self.numbers = torch.from_numpy(all.numbers[which.numpy()].copy())
        self.row, at = rows(all.cards[which], all.card_starts[which])
        placed = all.placed[at.numpy()]
        self.card = torch.from_numpy(placed["card"].astype("i8"))
        self.place = torch.from_numpy(placed["place"].astype("i8"))
        self.amount = torch.from_numpy(placed["count"].copy())
        self.asked_by = all.asked_by[which]
        self.asks, at = rows(all.options[which], all.option_starts[which])
        offers = all.offers[at.numpy()]
        about = torch.from_numpy(offers[:, :4].astype("i8"))
        self.kind, self.about, self.on, self.server = about.unbind(1)
        self.offered = torch.from_numpy(offers[:, 4:].copy().view("<f4"))
        self.chosen = starts(all.options[which]) + all.chosen[which]
        self.gained = all.gained[which]


class Net(Table):
    def __init__(self, described, layout, width=32, server=48, hidden=(192, 64), option=64):
        super().__init__(described, layout, width, server)
        self.unknown = nn.Parameter(torch.randn(1, width) * 0.1)
        kinds, numbers = layout[5:]
        sizes = [self.added_up, *hidden]
        self.hidden = nn.ModuleList(nn.Linear(a, b) for a, b in zip(sizes, sizes[1:]))
        self.option = nn.Linear(hidden[-1] + kinds + 3 * width + server + numbers, option)
        self.last = nn.Linear(option, 1)
        self.forget = 0.1

    def every_card(self, some_new=False):
        return torch.cat([self.cards(some_new), self.unknown])

    def forward(self, batch):
        servers, kinds = self.layout[2], self.layout[5]
        cards = self.every_card(self.training)
        out, each = self.add_up(batch, cards)
        for layer in self.hidden:
            out = torch.dropout(torch.relu(layer(out)), self.forget, self.training)
        # Nothing where there is no card or server.
        cards = torch.cat([cards, torch.zeros(1, self.width)])
        each = torch.cat([each, torch.zeros(batch.size, 1, each.shape[2])], 1)

        def card(number):
            return cards[torch.where(number == NONE, len(cards) - 1, number)]

        server = torch.where(batch.server == NONE, servers, batch.server)
        inner = self.option(
            torch.cat(
                [
                    out[batch.asks],
                    nn.functional.one_hot(batch.kind, kinds).float(),
                    card(batch.about),
                    card(batch.on),
                    card(batch.asked_by)[batch.asks],
                    each[batch.asks, server],
                    batch.offered,
                ],
                1,
            )
        )
        return self.last(torch.relu(inner))[:, 0]

    def write(self, file, described):
        """The way `Adviser::read` wants it."""
        heading = {
            "cards": [card for card, _ in described],
            "layout": self.layout,
            "width": self.width,
            "server": self.server.out_features,
            "hidden": [layer.out_features for layer in self.hidden],
            "option": self.option.out_features,
        }
        parts = [self.every_card()]
        for layer in [self.server, *self.hidden, self.option, self.last]:
            parts += [layer.weight.T, layer.bias]
        write_net(file, heading, parts)


def most(scores, batch):
    """The largest of each question."""
    none = torch.full((batch.size,), -torch.inf)
    return none.scatter_reduce(0, batch.asks, scores, "amax")


def log_shares(scores, batch):
    """The logarithm of each option's chance among those of its question."""
    top = most(scores, batch).detach()
    sums = torch.zeros(batch.size).index_add(0, batch.asks, (scores - top[batch.asks]).exp())
    return scores - (top + sums.log())[batch.asks]


def test(net, questions, which):
    """How surprised it is by what was chosen, and how often it would do the same."""
    net.eval()
    lost, same = 0.0, 0
    with torch.no_grad():
        for part in which.split(1024):
            batch = questions.batch(part)
            shares = log_shares(net(batch), batch)
            chosen = shares[batch.chosen]
            lost -= chosen.sum().item()
            same += (chosen == most(shares, batch)).sum().item()
    net.train()
    return lost / len(which), same / len(which)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("questions")
    parser.add_argument("to", type=pathlib.Path)
    parser.add_argument("--test", help="games with decks it does not learn from")
    parser.add_argument("--start", help="a network to carry on from, ending in .pt")
    parser.add_argument("--rounds", type=float, default=3)
    parser.add_argument("--rate", type=float, default=2e-3)
    parser.add_argument("--batch", type=int, default=512)
    options = parser.parse_args()
    torch.manual_seed(1)
    questions = Questions(options.questions)
    net = Net(questions.described, questions.layout)
    if options.start:
        net.load_state_dict(torch.load(options.start))
    kept = questions.game % 20 == 0
    every = torch.arange(questions.count)
    learn, check = every[~kept], every[kept]
    steps = math.ceil(options.rounds * len(learn) / options.batch)
    adam, pace = learner(net, options.rate, steps)
    print(f"{len(learn)} questions to learn from, {steps} steps", flush=True)
    began, order, at = time.time(), None, 0
    for step in range(1, steps + 1):
        if order is None or at >= len(order):
            order, at = learn[torch.randperm(len(learn))], 0
        batch = questions.batch(order[at : at + options.batch])
        at += options.batch
        loss = -log_shares(net(batch), batch)[batch.chosen].mean()
        step_down(net, loss, adam, pace)
        if step % max(1, steps // 6) == 0:
            lost, same = test(net, questions, check)
            print(
                f"{step:6} surprise {lost:.3f}, the same choice {same:.1%},"
                f" {time.time() - began:.0f} s",
                flush=True,
            )
    options.to.parent.mkdir(parents=True, exist_ok=True)
    net.write(options.to, questions.described)
    torch.save(net.state_dict(), options.to.with_suffix(".pt"))
    if options.test:
        unseen = Questions(options.test)
        lost, same = test(net, unseen, torch.arange(unseen.count))
        any_choice = (1 / unseen.options).mean().item()
        print(f"With decks it never saw: surprise {lost:.3f}, the same choice {same:.1%}")
        print(f"Choosing blindly is the same {any_choice:.1%}")


if __name__ == "__main__":
    main()
