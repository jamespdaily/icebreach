"""Trains the network in crates/play/src/net.rs on games it wrote down.

    python tools/train.py games/simple games/net.bin --test games/simple-unseen

Needs numpy and torch, and uses the graphics card if there is one. Carry on from
a network trained before with `--start games/net.pt`, which is written next to
the other file.
"""

import argparse
import json
import math
import pathlib
import time

import numpy as np
import torch
from torch import nn

PLACED = np.dtype([("card", "<u2"), ("place", "u1"), ("pad", "u1"), ("count", "<f4")])
# Where the rules of thumb are among the numbers. See `Position::count_table`.
LOOKS = 9


class Games:
    """Every moment of some games, kept as few long lists."""

    def __init__(self, folder, device):
        folder = pathlib.Path(folder)
        about = json.loads((folder / "cards.json").read_text())
        self.layout, self.described = about["layout"], about["cards"]
        table, _, servers, _, by_server = self.layout
        width = table + servers * by_server

        def read(name, kind):
            return np.fromfile(folder / name, dtype=kind)

        games = read("games.bin", "<u4").reshape(-1, 2)
        moments = read("moments.bin", "<u4").reshape(-1, 2)
        numbers = read("numbers.bin", "<f4").reshape(-1, width)
        self.numbers = torch.from_numpy(numbers).to(device)
        self.game = torch.from_numpy(moments[:, 0].astype("i8")).to(device)
        self.won = torch.from_numpy(games[:, 0].astype("f4")).to(device)[self.game]
        self.cards = Bags(read("cards.bin", PLACED), moments[:, 1], device)
        self.decks = Bags(read("decks.bin", PLACED), games[:, 1], device)
        self.count = len(moments)
        self.device = device

    def batch(self, which):
        return Batch(self, which)


def rows(counts, starts):
    """For things kept one after another: whose each is, and where it is."""
    row = torch.repeat_interleave(torch.arange(len(counts), device=counts.device), counts)
    first = counts.cumsum(0) - counts
    return row, torch.arange(len(row), device=counts.device) - first[row] + starts[row]


class Bags:
    """Some number of cards for each thing."""

    def __init__(self, placed, counts, device):
        self.card = torch.from_numpy(placed["card"].astype("i4")).to(device)
        self.place = torch.from_numpy(placed["place"].astype("i4")).to(device)
        self.amount = torch.from_numpy(placed["count"].copy()).to(device)
        counts = torch.from_numpy(counts.astype("i8")).to(device)
        self.counts = counts
        self.starts = counts.cumsum(0) - counts

    def of(self, which):
        """The cards of all of these, and which of them each belongs to."""
        row, at = rows(self.counts[which], self.starts[which])
        return row, self.card[at].long(), self.place[at].long(), self.amount[at]


class Batch:
    def __init__(self, games, which):
        self.size = len(which)
        self.numbers = games.numbers[which]
        self.won = games.won[which]
        cards = games.cards.of(which)
        decks = games.decks.of(games.game[which])
        self.row, self.card, self.place, self.amount = map(torch.cat, zip(cards, decks))


class Table(nn.Module):
    """What the networks that look at a table have in common: numbers for each
    card, and how they are added up. `Table` in crates/play/src/net.rs does the
    same."""

    def __init__(self, described, layout, width, server):
        super().__init__()
        self.layout, self.width = layout, width
        self.ids = [card for card, _ in described]
        self.shared, words = count_words(described)
        self.register_buffer("words", words)
        self.describe = nn.Sequential(
            nn.Linear(self.words.shape[1], 128), nn.ReLU(), nn.Linear(128, width)
        )
        # What is special about a card that its words do not say.
        self.special = nn.Embedding(len(described), width)
        nn.init.zeros_(self.special.weight)
        table, places, _, by_server, about_server = layout[:5]
        self.server = nn.Linear(by_server * width + about_server, server)
        self.added_up = places * width + server + table

    def cards(self, some_new=False):
        special = self.special.weight
        if some_new:
            # Now and then a card is only known by its words, as a new one is.
            special = special * (torch.rand(len(special), 1, device=special.device) > 0.2)
        return self.describe(self.words) + special

    def add_up(self, batch, cards):
        """What the next layer goes by, and what each server comes to."""
        table, places, servers, by_server, about_server = self.layout[:5]
        every = places + servers * by_server
        flat = torch.zeros(batch.size * every, self.width, device=cards.device)
        flat = flat.index_add(
            0, batch.row * every + batch.place, cards[batch.card] * batch.amount[:, None]
        )
        flat = flat.view(batch.size, every, self.width)
        numbers = batch.numbers[:, :table]
        about = batch.numbers[:, table:].view(batch.size, servers, about_server)
        there = (about[:, :, :4].sum(2, keepdim=True) > 0).float()
        by_place = flat[:, places:].reshape(batch.size, servers, by_server * self.width)
        each = torch.relu(self.server(torch.cat([by_place, about], 2))) * there
        return torch.cat([flat[:, :places].flatten(1), each.sum(1), numbers], 1), each


class Net(Table):
    def __init__(self, described, layout, width=48, server=64, hidden=(256, 64)):
        super().__init__(described, layout, width, server)
        sizes = [self.added_up, *hidden, 1]
        self.hidden = nn.ModuleList(nn.Linear(a, b) for a, b in zip(sizes, sizes[1:]))
        self.forget = 0.0

    def forward(self, batch):
        out, _ = self.add_up(batch, self.cards(self.training))
        for layer in self.hidden[:-1]:
            out = torch.dropout(torch.relu(layer(out)), self.forget, self.training)
        return self.hidden[-1](out)[:, 0]

    def write(self, file, described):
        """The way `Net::read` wants it."""
        heading = {
            "cards": [card for card, _ in described],
            "layout": self.layout,
            "width": self.width,
            "server": self.server.out_features,
            "hidden": [layer.out_features for layer in self.hidden[:-1]],
        }
        parts = [self.cards()]
        for layer in [self.server, *self.hidden]:
            parts += [layer.weight.T, layer.bias]
        write_net(file, heading, parts)


def write_net(file, heading, parts):
    """A line that says what is in it, and then all the numbers."""
    with open(file, "wb") as out:
        out.write(json.dumps(heading).encode() + b"\n")
        for part in parts:
            out.write(part.detach().cpu().contiguous().numpy().astype("<f4").tobytes())


def keep(net, file):
    """Everything there is to carry on from, with which card and word is which."""
    # How often a card has each word is counted again, and would take most room.
    state = {name: numbers for name, numbers in net.state_dict().items() if name != "words"}
    torch.save({"state": state, "cards": net.ids, "words": net.shared}, file)


def carry_on(net, file, device="cpu"):
    """Goes on from what `keep` wrote, which may have been before there were some
    of the cards. Those begin with what their words say of them."""
    kept = torch.load(file, map_location=device)
    if "state" not in kept:
        # It is from before the cards were written down with it.
        net.load_state_dict(kept)
        return
    now, old = net.state_dict(), dict(kept["state"])
    weights = "describe.0.weight"
    for name, ours, theirs, turned in [
        ("special.weight", net.ids, kept["cards"], False),
        (weights, net.shared, kept["words"], True),
    ]:
        where = {it: at for at, it in enumerate(theirs)}
        rows = old[name].T if turned else old[name]
        new = torch.zeros(len(ours), rows.shape[1], device=rows.device)
        for at, it in enumerate(ours):
            if it in where:
                new[at] = rows[where[it]]
        old[name] = new.T if turned else new
    old["words"] = now["words"]
    net.load_state_dict(old)


def count_words(described):
    """The words that some cards share, and a row for each card with how often it
    has each."""
    cards = {}
    for _, words in described:
        for word in set(words):
            cards[word] = cards.get(word, 0) + 1
    shared = {word: at for at, word in enumerate(sorted(w for w, n in cards.items() if n >= 3))}
    counts = torch.zeros(len(described), len(shared))
    for row, (_, words) in enumerate(described):
        for word in words:
            if word in shared:
                counts[row, shared[word]] += 1
    counts = counts.log1p()
    return list(shared), counts / counts.norm(dim=1, keepdim=True) * 4


def learner(net, rate, steps):
    """What changes the network, and how fast at each step."""
    special = [net.special.weight]
    others = [p for name, p in net.named_parameters() if name != "special.weight"]
    adam = torch.optim.AdamW(
        [{"params": others, "weight_decay": 1e-2}, {"params": special, "weight_decay": 0.3}],
        lr=rate,
    )
    return adam, torch.optim.lr_scheduler.OneCycleLR(adam, rate, steps, pct_start=0.1)


def step_down(net, loss, adam, pace):
    adam.zero_grad()
    loss.backward()
    nn.utils.clip_grad_norm_(net.parameters(), 1.0)
    adam.step()
    pace.step()


def score(guess, won):
    """How surprised it was by who won, and how often it puts a game that was
    won above one that was not."""
    surprise = nn.functional.binary_cross_entropy_with_logits(guess, won).item()
    order = guess.argsort()
    rank = torch.empty(len(guess), dtype=torch.double, device=guess.device)
    rank[order] = torch.arange(1, len(guess) + 1, dtype=torch.double, device=guess.device)
    wins = won.sum().double()
    others = len(won) - wins
    above = (rank[won > 0.5].sum() - wins * (wins + 1) / 2) / (wins * others)
    return surprise, above.item()


def guesses(net, games, which):
    net.eval()
    with torch.no_grad():
        parts = [net(games.batch(part)) for part in which.split(8192)]
    net.train()
    return torch.cat(parts)


def rules_of_thumb(fit, test):
    """The hand-written score, made into as good a guess as it can be by a line
    and a curve fitted to other games."""

    def inputs(games):
        looks = games.numbers[:, LOOKS : LOOKS + 2].double()
        return torch.cat([looks, torch.ones_like(looks[:, :1])], 1)

    weights = torch.zeros(3, dtype=torch.double, device=fit.device, requires_grad=True)
    best = torch.optim.LBFGS([weights], max_iter=200, line_search_fn="strong_wolfe")

    def step():
        best.zero_grad()
        guess = inputs(fit) @ weights
        loss = nn.functional.binary_cross_entropy_with_logits(guess, fit.won.double())
        loss.backward()
        return loss

    best.step(step)
    return (inputs(test) @ weights).detach().float()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("games")
    parser.add_argument("to", type=pathlib.Path)
    parser.add_argument("--test", help="games with decks it does not learn from")
    parser.add_argument("--start", help="a network to carry on from")
    parser.add_argument("--rounds", type=float, default=3, help="times through the games")
    parser.add_argument("--rate", type=float, default=1.5e-3)
    parser.add_argument("--batch", type=int, default=1024)
    parser.add_argument("--forget", type=float, default=0.1)
    options = parser.parse_args()
    torch.manual_seed(1)
    device = "cuda" if torch.cuda.is_available() else "cpu"

    games = Games(options.games, device)
    # Whole games, or it would be asked about ones it has seen the end of.
    kept = games.game % 20 == 0
    every = torch.arange(games.count, device=device)
    learn, check = every[~kept], every[kept]
    net = Net(games.described, games.layout).to(device)
    if options.start:
        carry_on(net, options.start, device)
    net.forget = options.forget
    steps = math.ceil(options.rounds * len(learn) / options.batch)
    adam, pace = learner(net, options.rate, steps)
    print(f"{len(learn)} moments to learn from, {steps} steps, on {device}", flush=True)
    began, lost, order, at = time.time(), 0.0, None, 0
    every_so_often = max(1, steps // 10)
    for step in range(1, steps + 1):
        if order is None or at >= len(order):
            order, at = learn[torch.randperm(len(learn), device=device)], 0
        batch = games.batch(order[at : at + options.batch])
        at += options.batch
        loss = nn.functional.binary_cross_entropy_with_logits(net(batch), batch.won)
        step_down(net, loss, adam, pace)
        lost += loss.item()
        if step % every_so_often == 0:
            surprise, above = score(guesses(net, games, check), games.won[check])
            print(
                f"{step:6} learning {lost / every_so_often:.4f}, other games {surprise:.4f}"
                f" and {above:.1%}, {time.time() - began:.0f} s",
                flush=True,
            )
            lost = 0.0
    options.to.parent.mkdir(parents=True, exist_ok=True)
    net.write(options.to, games.described)
    keep(net, options.to.with_suffix(".pt"))
    if options.test:
        test = Games(options.test, device)
        guess = guesses(net, test, torch.arange(test.count, device=device))
        always = torch.full_like(test.won, math.log(games.won.mean() / (1 - games.won.mean())))
        print("With decks it never saw, how surprised and how often in the right order:")
        for name, guess in [
            ("the same guess always", always),
            ("the rules of thumb", rules_of_thumb(games, test)),
            ("the network", guess),
        ]:
            print("  {:22} {:.4f} {:.1%}".format(name, *score(guess, test.won)))


if __name__ == "__main__":
    main()
