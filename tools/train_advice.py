"""Trains the network in crates/play/src/advice.rs to say which choice is best.

    python tools/train_advice.py games/advice crates/play/nets/advice.bin --test games/advice-unseen

It learns from what `examples/advice.rs` wrote: from scripted players, what they
chose, and from thinking ones, how well each choice went. Begin with the first
and carry on with the second with `--start`. Needs numpy and torch.
"""

import argparse
import json
import math
import pathlib
import time

import numpy as np
import torch
from torch import nn

from train import count_words

NONE = 0xFFFF
CARD = np.dtype([("card", "<u2"), ("place", "<u2"), ("count", "<f4")])


def starts(counts):
    return counts.cumsum(0) - counts


def rows(counts, starts):
    """For things kept one after another: whose each is, and where it is."""
    row = torch.repeat_interleave(torch.arange(len(counts)), counts)
    first = counts.cumsum(0) - counts
    return row, torch.arange(len(row)) - first[row] + starts[row]


class Questions:
    def __init__(self, folder):
        folder = pathlib.Path(folder)
        about = json.loads((folder / "cards.json").read_text())
        self.layout, self.described = about["layout"], about["cards"]
        table, _, servers, _, about_server, _, self.option_numbers = self.layout

        def read(name, kind):
            return np.fromfile(folder / f"{name}.bin", dtype=kind)

        asked = torch.from_numpy(read("questions", "<u4").reshape(-1, 5).astype("i8"))
        self.game, self.cards, self.options, self.chosen, self.asked_by = asked.unbind(1)
        self.count = len(asked)
        # Kept on disk until needed, since they are most of it.
        self.numbers = np.memmap(folder / "numbers.bin", "<f4", "r").reshape(
            -1, table + servers * about_server
        )
        self.placed = np.memmap(folder / "cards.bin", CARD, "r")
        offers = np.memmap(folder / "options.bin", "<u4", "r")
        self.offers = offers.reshape(-1, 4 + self.option_numbers + 2)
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
        floats = torch.from_numpy(offers[:, 4:-1].copy().view("<f4"))
        self.offered, self.went = floats[:, :-1], floats[:, -1]
        self.tried = torch.from_numpy(offers[:, -1].astype("f4"))
        self.first = starts(all.options[which])
        self.chosen = self.first + all.chosen[which]
        self.sizes = all.options[which]


class Net(nn.Module):
    def __init__(self, described, layout, width=32, server=48, hidden=(192, 64), option=64):
        super().__init__()
        self.layout, self.width = layout, width
        self.register_buffer("words", count_words(described))
        self.describe = nn.Sequential(
            nn.Linear(self.words.shape[1], 128), nn.ReLU(), nn.Linear(128, width)
        )
        self.special = nn.Embedding(len(described), width)
        nn.init.zeros_(self.special.weight)
        self.unknown = nn.Parameter(torch.randn(1, width) * 0.1)
        table, places, _, by_server, about_server, kinds, numbers = layout
        self.server = nn.Linear(by_server * width + about_server, server)
        sizes = [places * width + server + table, *hidden]
        self.hidden = nn.ModuleList(nn.Linear(a, b) for a, b in zip(sizes, sizes[1:]))
        self.option = nn.Linear(hidden[-1] + kinds + 3 * width + server + numbers, option)
        self.last = nn.Linear(option, 1)
        self.forget = 0.1

    def every_card(self, some_new):
        special = self.special.weight
        if some_new:
            # Now and then a card is only known by its words, as a new one is.
            special = special * (torch.rand(len(special), 1) > 0.2)
        return torch.cat([self.describe(self.words) + special, self.unknown])

    def forward(self, batch):
        table, places, servers, by_server, about_server, kinds, _ = self.layout
        cards = self.every_card(self.training)
        every = places + servers * by_server
        flat = torch.zeros(batch.size * every, self.width).index_add(
            0, batch.row * every + batch.place, cards[batch.card] * batch.amount[:, None]
        )
        flat = flat.view(batch.size, every, self.width)
        numbers = batch.numbers[:, :table]
        about = batch.numbers[:, table:].view(batch.size, servers, about_server)
        there = (about[:, :, :4].sum(2, keepdim=True) > 0).float()
        by_place = flat[:, places:].reshape(batch.size, servers, by_server * self.width)
        each = torch.relu(self.server(torch.cat([by_place, about], 2))) * there
        out = torch.cat([flat[:, :places].flatten(1), each.sum(1), numbers], 1)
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
        parts = [self.every_card(False)]
        for layer in [self.server, *self.hidden, self.option, self.last]:
            parts += [layer.weight.T, layer.bias]
        with open(file, "wb") as out:
            out.write(json.dumps(heading).encode() + b"\n")
            for part in parts:
                out.write(part.detach().contiguous().numpy().astype("<f4").tobytes())


def log_shares(scores, batch):
    """The logarithm of each option's chance among those of its question."""
    most = torch.full((batch.size,), -torch.inf).scatter_reduce(0, batch.asks, scores, "amax")
    most = most.detach()
    sums = torch.zeros(batch.size).index_add(0, batch.asks, (scores - most[batch.asks]).exp())
    return scores - (most + sums.log())[batch.asks]


def wanted(batch, sharpness):
    """How much each option ought to be chosen: more, the better it went. What
    was tried in few games counts as if it went a little less well."""
    if sharpness is None:
        return torch.zeros_like(batch.went).index_fill(0, batch.chosen, 1.0)
    sure = batch.went - 0.05 / batch.tried.clamp(min=1).sqrt()
    scores = torch.where(batch.tried > 0, sure * sharpness, -1e9)
    return log_shares(scores, batch).exp()


def test(net, questions, which, sharpness):
    net.eval()
    lost, same, missed, count = 0.0, 0, 0.0, 0
    with torch.no_grad():
        for part in which.split(1024):
            batch = questions.batch(part)
            shares = log_shares(net(batch), batch)
            lost -= (wanted(batch, sharpness) * shares).sum().item()
            best = torch.full((batch.size,), -torch.inf).scatter_reduce(
                0, batch.asks, shares, "amax"
            )
            is_best = shares == best[batch.asks]
            same += is_best[batch.chosen].sum().item()
            if sharpness is not None:
                went = torch.where(batch.tried > 0, batch.went, -torch.inf)
                top = torch.full((batch.size,), -torch.inf).scatter_reduce(
                    0, batch.asks, went, "amax"
                )
                got = torch.full((batch.size,), -torch.inf).scatter_reduce(
                    0, batch.asks[is_best], went[is_best], "amax"
                )
                known = got.isfinite()
                missed += (top - got)[known].sum().item()
            count += batch.size
    net.train()
    return lost / count, same / count, missed / count


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("questions")
    parser.add_argument("to", type=pathlib.Path)
    parser.add_argument("--test", help="games with decks it does not learn from")
    parser.add_argument("--start", help="a network to carry on from, ending in .pt")
    parser.add_argument("--rounds", type=float, default=3)
    parser.add_argument("--rate", type=float, default=2e-3)
    parser.add_argument("--batch", type=int, default=512)
    parser.add_argument(
        "--sharpness", type=float, help="learn how well choices went, and not what was chosen"
    )
    options = parser.parse_args()
    torch.manual_seed(1)
    questions = Questions(options.questions)
    net = Net(questions.described, questions.layout)
    if options.start:
        net.load_state_dict(torch.load(options.start))
    kept = questions.game % 20 == 0
    every = torch.arange(questions.count)
    learn, check = every[~kept], every[kept]
    special = [net.special.weight]
    others = [p for name, p in net.named_parameters() if name != "special.weight"]
    adam = torch.optim.AdamW(
        [{"params": others, "weight_decay": 1e-2}, {"params": special, "weight_decay": 0.3}],
        lr=options.rate,
    )
    steps = math.ceil(options.rounds * len(learn) / options.batch)
    pace = torch.optim.lr_scheduler.OneCycleLR(adam, options.rate, steps, pct_start=0.1)
    print(f"{len(learn)} questions to learn from, {steps} steps", flush=True)
    began, order, at = time.time(), None, 0
    for step in range(1, steps + 1):
        if order is None or at >= len(order):
            order, at = learn[torch.randperm(len(learn))], 0
        batch = questions.batch(order[at : at + options.batch])
        at += options.batch
        shares = log_shares(net(batch), batch)
        loss = -(wanted(batch, options.sharpness) * shares).sum() / batch.size
        adam.zero_grad()
        loss.backward()
        nn.utils.clip_grad_norm_(net.parameters(), 1.0)
        adam.step()
        pace.step()
        if step % max(1, steps // 6) == 0:
            lost, same, missed = test(net, questions, check, options.sharpness)
            print(
                f"{step:6} surprise {lost:.3f}, the same choice {same:.1%},"
                f" misses {missed:.4f}, {time.time() - began:.0f} s",
                flush=True,
            )
    options.to.parent.mkdir(parents=True, exist_ok=True)
    net.write(options.to, questions.described)
    torch.save(net.state_dict(), options.to.with_suffix(".pt"))
    if options.test:
        unseen = Questions(options.test)
        lost, same, missed = test(net, unseen, torch.arange(unseen.count), options.sharpness)
        any_choice = (1 / unseen.options).mean().item()
        print(f"With decks it never saw: surprise {lost:.3f}, the same choice {same:.1%}")
        print(f"It misses {missed:.4f}. Choosing blindly is the same {any_choice:.1%}")


if __name__ == "__main__":
    main()
