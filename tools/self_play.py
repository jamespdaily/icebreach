"""Lets the network in crates/play/src/advice.rs learn from winning and losing.

    python tools/self_play.py START.pt decks.json games/self-play --rounds 100

Every round it plays some thousands of games with `examples/advice.rs`, half of
them against itself and the others against older versions of itself and the
scripted players. What went better than it looked it does more, and what went
worse it does less, a small step at a time (proximal policy optimisation). What
it likes keeps being a little spread out, so that it goes on trying things and
nobody can count on what it does.

How good a game looks is told by the network in crates/play/src/net.rs, which goes
on learning now and then from how these players' games end.

Every few rounds a version is kept in the folder, which is also who it plays
against later. Build the example with `--release` first. Needs numpy and torch.
"""

import argparse
import pathlib
import random
import shutil
import subprocess
import sys
import time

import torch
from torch import nn

from train import carry_on, keep
from train_advice import Net, Questions, log_shares

EXAMPLES = pathlib.Path(__file__).parent.parent / "target/release/examples"


def play(options, number, games, player):
    """Plays a round's games and reads what happened in them."""
    folder = options.folder / "round"
    shutil.rmtree(folder, ignore_errors=True)
    subprocess.run(
        [EXAMPLES / "advice", player[0], str(games), folder, options.decks]
        + [str(options.kept), f"from={number * options.games}", *player[1:]],
        check=True,
        stdout=subprocess.DEVNULL,
    )
    return Questions(folder)


def teach_judge(options, number, player):
    """Has the network that tells how good a game looks learn from whole games."""
    folder = options.folder / "judging"
    shutil.rmtree(folder, ignore_errors=True)
    subprocess.run(
        [EXAMPLES / "games", "advised", str(options.judged), folder, options.decks]
        + [player, f"from={number * options.judged}"],
        check=True,
        stdout=subprocess.DEVNULL,
    )
    judge = options.folder / "judge.bin"
    told = subprocess.run(
        [sys.executable, pathlib.Path(__file__).parent / "train.py", folder, judge]
        + ["--start", judge.with_suffix(".pt"), "--rounds", "1", "--rate", "5e-4"],
        check=True,
        capture_output=True,
        text=True,
    )
    print("     the judge:", told.stdout.splitlines()[-1].strip(), flush=True)


def learn(net, adam, questions, options):
    """Changes the network a little. Tells how sure it is of its choices, and how
    far it moved."""
    parts = [
        questions.batch(which)
        for which in torch.randperm(questions.count).split(options.batch)
        if len(which) > options.batch // 2
    ]
    with torch.no_grad():
        before = [log_shares(net(batch), batch)[batch.chosen] for batch in parts]
    gained = torch.cat([batch.gained for batch in parts])
    middle, spread = gained.mean(), gained.std()
    unsure, moved = 0.0, 0.0
    for time_through in range(options.times):
        for at in torch.randperm(len(parts)).tolist():
            batch = parts[at]
            shares = log_shares(net(batch), batch)
            worth = (batch.gained - middle) / spread
            change = shares[batch.chosen] - before[at]
            ratio = change.exp()
            held = ratio.clamp(1 - options.step, 1 + options.step)
            better = torch.minimum(ratio * worth, held * worth).mean()
            spread_out = -(shares.exp() * shares).sum() / batch.size
            loss = -better - options.curiosity * spread_out
            adam.zero_grad()
            loss.backward()
            nn.utils.clip_grad_norm_(net.parameters(), 0.5)
            adam.step()
            if time_through == options.times - 1:
                unsure += spread_out.item() / len(parts)
                moved += (ratio - 1 - change).mean().item() / len(parts)
    return unsure, moved


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("start", help="the network to begin with, ending in .pt")
    parser.add_argument("decks")
    parser.add_argument("folder", type=pathlib.Path)
    parser.add_argument("--rounds", type=int, default=100)
    parser.add_argument("--first", type=int, default=1, help="the number of the first round")
    parser.add_argument("--games", type=int, default=3000)
    parser.add_argument("--kept", type=int, default=60, help="decisions of each game")
    parser.add_argument("--batch", type=int, default=2048)
    parser.add_argument("--times", type=int, default=2, help="how often it goes over a round")
    parser.add_argument("--rate", type=float, default=3e-4)
    parser.add_argument("--step", type=float, default=0.2)
    parser.add_argument("--curiosity", type=float, default=0.01)
    parser.add_argument("--judge", help="the network that tells how good a game looks, a .pt")
    parser.add_argument("--judged", type=int, default=20000, help="games it learns from each time")
    parser.add_argument("--judge-every", type=int, default=20)
    parser.add_argument("--keep-every", type=int, default=10)
    parser.add_argument("--opponents", type=int, default=4, help="older versions in a round")
    options = parser.parse_args()
    options.folder.mkdir(parents=True, exist_ok=True)
    now = options.folder / "now.bin"
    # Any game tells what the network looks like.
    about = play(options, 0, 1, ["simple"])
    net = Net(about.described, about.layout)
    carry_on(net, options.start)
    net.eval()
    adam = torch.optim.Adam(net.parameters(), lr=options.rate, eps=1e-5)
    pace = options.folder / "adam.pt"
    judge = options.folder / "judge.bin"
    resumed = options.first > 1
    if resumed and pace.exists():
        before = torch.load(pace)
        # What it remembers is about those cards and words, in that order.
        if (before["cards"], before["words"]) == (net.ids, net.shared):
            adam.load_state_dict(before["adam"])
            for group in adam.param_groups:
                group["lr"] = options.rate
    net.write(now, about.described)
    # The judge has learned from the rounds before.
    if options.judge and not (resumed and judge.with_suffix(".pt").exists()):
        shutil.copy(options.judge, judge.with_suffix(".pt"))
    for number in range(options.first, options.first + options.rounds):
        began = time.time()
        if options.judge and (number - options.first) % options.judge_every == 0:
            teach_judge(options, number, now)
            began = time.time()
        kept = sorted(options.folder.glob("kept-*.bin"))
        # The newest is the most like it, and the others are any.
        older = kept[-1:] + random.sample(kept[:-1], min(len(kept[:-1]), options.opponents - 1))
        player = ["learning", now, *older] + [f"judge={judge}"] * bool(options.judge)
        questions = play(options, number, options.games, player)
        played = time.time() - began
        unsure, moved = learn(net, adam, questions, options)
        net.write(now, questions.described)
        keep(net, now.with_suffix(".pt"))
        torch.save({"adam": adam.state_dict(), "cards": net.ids, "words": net.shared}, pace)
        print(
            f"{number:4} {questions.count} questions, {played:.0f} s playing and"
            f" {time.time() - began - played:.0f} s learning,"
            f" unsure {unsure:.3f}, moved {moved:.4f}",
            flush=True,
        )
        if number % options.keep_every == 0:
            for file in [now, now.with_suffix(".pt")]:
                shutil.copy(file, options.folder / f"kept-{number:04}{file.suffix}")


if __name__ == "__main__":
    main()
