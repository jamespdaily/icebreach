"""Trains the network in crates/play/src/guess.rs to tell what a facedown card is.

    python tools/train_guess.py games/guess crates/play/nets/guess.bin --test games/guess-unseen

Several folders to learn from can be given, with a comma between them. Needs
numpy and torch.
"""

import argparse
import json
import pathlib

import numpy as np
import torch
from torch import nn


class Riddles:
    """For each facedown card every card it could be, one after another."""

    def __init__(self, folders):
        answers, cards = [], []
        for number, folder in enumerate(folders.split(",")):
            some = np.fromfile(pathlib.Path(folder) / "answers.bin", dtype="<u4").reshape(-1, 3)
            some = some.astype("i8")
            some[:, 0] += number << 32
            answers.append(some)
            floats = np.fromfile(pathlib.Path(folder) / "riddles.bin", dtype="<f4")
            cards.append(floats.reshape(some[:, 2].sum(), -1))
        answers, cards = np.concatenate(answers), torch.from_numpy(np.concatenate(cards))
        self.game, self.was, self.size = torch.from_numpy(answers).unbind(1)
        self.starts = self.size.cumsum(0) - self.size
        self.copies, self.numbers = cards[:, 0], cards[:, 1:]

    def batch(self, which):
        """The numbers in rows of the same length, and which are really there."""
        size = self.size[which]
        at = torch.arange(int(size.max()))
        there = at[None] < size[:, None]
        cards = (self.starts[which][:, None] + at[None]).where(there, 0)
        return self.numbers[cards], self.copies[cards].log().where(there, -1e9), self.was[which]


def surprise(net, riddles, which):
    """How surprised it is by what the cards were, and how often its best guess
    is right. Then the same for dealing them evenly."""
    lost, right, even, lucky = 0.0, 0.0, 0.0, 0.0
    with torch.no_grad():
        for some in which.split(4096):
            numbers, copies, was = riddles.batch(some)
            for scores, evenly in [(net(numbers)[..., 0] + copies, False), (copies, True)]:
                chance = scores.log_softmax(1).gather(1, was[:, None])[:, 0]
                if evenly:
                    even -= chance.sum().item()
                    lucky += chance.exp().sum().item()
                else:
                    lost -= chance.sum().item()
                    right += chance.exp().sum().item()
    return [number / len(which) for number in (lost, right, even, lucky)]


def main():
    arguments = argparse.ArgumentParser()
    arguments.add_argument("games")
    arguments.add_argument("to", type=pathlib.Path)
    arguments.add_argument("--test")
    arguments.add_argument("--rounds", type=float, default=8)
    arguments.add_argument("--hidden", default="32,16")
    options = arguments.parse_args()
    torch.manual_seed(1)
    riddles = Riddles(options.games)
    sizes = [riddles.numbers.shape[1], *map(int, options.hidden.split(",")), 1]
    layers = [nn.Linear(a, b) for a, b in zip(sizes, sizes[1:])]
    between = [part for layer in layers[:-1] for part in (layer, nn.ReLU())]
    net = nn.Sequential(*between, layers[-1])
    learn = torch.nonzero(riddles.game % 20 != 0)[:, 0]
    check = torch.nonzero(riddles.game % 20 == 0)[:, 0]
    steps = int(options.rounds * len(learn) / 512)
    adam = torch.optim.AdamW(net.parameters(), lr=3e-3, weight_decay=1e-3)
    pace = torch.optim.lr_scheduler.OneCycleLR(adam, 3e-3, steps, pct_start=0.1)
    print(f"{len(learn)} facedown cards to learn from, {steps} steps", flush=True)
    for step in range(1, steps + 1):
        numbers, copies, was = riddles.batch(learn[torch.randint(len(learn), (512,))])
        loss = nn.functional.cross_entropy(net(numbers)[..., 0] + copies, was)
        adam.zero_grad()
        loss.backward()
        adam.step()
        pace.step()
        if step % max(1, steps // 5) == 0:
            print(f"{step:6}", *(f"{n:.3f}" for n in surprise(net, riddles, check)), flush=True)
    options.to.parent.mkdir(parents=True, exist_ok=True)
    with open(options.to, "wb") as out:
        out.write(json.dumps(sizes).encode() + b"\n")
        for layer in layers:
            for part in (layer.weight.T, layer.bias):
                out.write(part.detach().contiguous().numpy().astype("<f4").tobytes())
    if options.test:
        test = Riddles(options.test)
        lost, right, even, lucky = surprise(net, test, torch.arange(len(test.was)))
        print(f"With decks it never saw: surprise {lost:.3f} and {even:.3f} for dealing evenly")
        print(f"The chance it gives the right card: {right:.1%}, and {lucky:.1%} evenly")


if __name__ == "__main__":
    main()
