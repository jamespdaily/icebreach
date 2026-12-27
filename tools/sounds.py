#!/usr/bin/env python3
"""Makes every sound in the game out of nothing but arithmetic.

    python3 tools/sounds.py [NAME...]

Needs NumPy, and ffmpeg to pack them. With names, only those are made. A sound is a
function here with the name of its file, and always comes out the same.
"""

import subprocess
import sys
import zlib
from pathlib import Path

import numpy as np

OUT = Path(__file__).parent.parent / "crates/desktop/assets/sounds"
RATE = 48000
SOUNDS = {}
dice = np.random.default_rng(0)


def sound(peak):
    """What this makes is a sound of the game, this loud at its loudest."""

    def add(make):
        SOUNDS[make.__name__] = (make, peak)
        return make

    return add


# --- What sounds are made of. Times are in seconds and pitches in Hz.


def span(long):
    return np.arange(int(long * RATE)) / RATE


def swell(t, attack, decay):
    return np.clip(t / max(attack, 1e-4), 0, 1) * np.exp(-np.maximum(t - attack, 0) / decay)


def phase(pitch):
    """How far round a tone is whose pitch changes."""
    return 2 * np.pi * np.cumsum(pitch) / RATE


def band(f, middle, wide):
    """Lets through what is within about this many octaves."""
    return np.exp(-((np.log2(np.maximum(f, 1) / middle) / wide) ** 2))


def low_pass(edge):
    return lambda t, f: 1 / (1 + (f / edge(t)) ** 4) * (1 + 1.2 * band(f, edge(t), 0.25))


def filtered(x, gain):
    """`gain` says how much of each pitch is left at each moment."""
    size, hop = 1024, 256
    window = np.hanning(size + 1)[:-1]
    x = np.concatenate([np.zeros(size), x, np.zeros(size)])
    y, f = np.zeros_like(x), np.fft.rfftfreq(size, 1 / RATE)
    for i in range(0, len(x) - size, hop):
        heard = np.fft.rfft(x[i : i + size] * window) * gain(max(0, (i - size / 2) / RATE), f)
        y[i : i + size] += np.fft.irfft(heard) * window
    return y[size:-size] / 1.5


def noise(long, gain):
    return filtered(dice.standard_normal(int(long * RATE)), gain)


def ring(t, pitch, ratios, decays, amounts):
    """Something struck."""
    parts = zip(ratios, decays, amounts)
    turn = lambda: dice.uniform(0, 2 * np.pi)
    return sum(a * np.sin(2 * np.pi * pitch * r * t + turn()) * np.exp(-t / d) for r, d, a in parts)


def saw(t, pitch, bright):
    turn = 2 * np.pi * pitch * t if np.isscalar(pitch) else phase(pitch)
    return sum(np.sin(k * turn) / k * np.exp(-k / bright) for k in range(1, 40))


def drive(x, much):
    return np.tanh(much * x) / np.tanh(much)


def stereo(x, side=0.0):
    if x.ndim == 2:
        return x
    angle = (side + 1) * np.pi / 4
    return np.stack([x * np.cos(angle), x * np.sin(angle)]) * 1.2


def mix(long, *parts):
    """Each part is when it begins, how loud it is and the sound itself."""
    y = np.zeros((2, int(long * RATE)))
    for at, loud, x in parts:
        x, i = stereo(x), int(at * RATE)
        n = min(x.shape[1], y.shape[1] - i)
        y[:, i : i + n] += loud * x[:, :n]
    return y


def room(x, long, wet, dark=5000):
    """In a room that takes this long to go quiet."""
    n = int(long * 2.2 * RATE)
    t, f, size = np.arange(n) / RATE, np.fft.rfftfreq(n, 1 / RATE), x.shape[1] + n
    out = np.zeros((2, size))
    for side in range(2):
        echo = dice.standard_normal(n) * np.exp(-t * 3 / long) * np.clip(t / 0.006, 0, 1)
        echo = np.fft.irfft(np.fft.rfft(echo) / (1 + (f / dark) ** 2) * (f > 150), n)
        echo /= np.sqrt((echo**2).sum())
        out[side] = np.fft.irfft(np.fft.rfft(x[side], size) * np.fft.rfft(echo, size), size) * wet
        out[side, : x.shape[1]] += x[side]
    return out


def cut(x, long):
    return x[..., : int(long * RATE)]


# --- What is broken about them.


def fade(x, begin=0.002, end=0.004):
    x = x.copy()
    first, last = (min(int(s * RATE), x.shape[-1]) for s in (begin, end))
    x[..., :first] *= np.linspace(0, 1, first)
    x[..., -last:] *= np.linspace(1, 0, last)
    return x


def crush(x, hold, bits):
    """As a poor machine would keep it."""
    held = x[..., np.arange(x.shape[-1]) // hold * hold]
    return np.round(held * 2.0**bits) / 2.0**bits


def stutter(x, at, catches):
    """Catches at one place, again and again for these numbers of ms."""
    i = int(at * RATE)
    again = [fade(x[..., i : i + int(ms * RATE / 1000)], 0.001, 0.002) for ms in catches]
    return np.concatenate([x[..., :i], *again, x[..., i:]], axis=-1)


def tape_stop(x, at, long):
    """Slows down to nothing from there."""
    i, n, m = int(at * RATE), x.shape[-1], int(long * RATE)
    place = i + np.cumsum((1 - np.arange(m) / m) ** 1.3)
    place = place[place < n - 1]
    slow = [np.interp(place, np.arange(n), side) for side in np.atleast_2d(x)]
    slow = slow[0] if x.ndim == 1 else np.stack(slow)
    return fade(np.concatenate([x[..., :i], slow], axis=-1), 0.0005, 0.05)


def chatter(long, step, low, high, on=0.75):
    """Data: another pitch at every step, with some of them missing."""
    n, k = int(long * RATE), int(step * RATE)
    count = n // k + 1
    pitch = np.exp(dice.uniform(np.log(low), np.log(high), count)).repeat(k)[:n]
    there = (dice.uniform(0, 1, count) < on).astype(float).repeat(k)[:n]
    turn = phase(pitch)
    tone = np.sin(turn + 1.6 * np.sin(turn * 2.01))
    return fade(tone * np.convolve(there, np.ones(48) / 48, "same"))


def static(long, middle, wide, decay):
    return crush(noise(long, lambda t, f: band(f, middle, wide) * np.exp(-t / decay)), 6, 4)


# --- What several sounds share.


def kick():
    t = span(0.35)
    return drive(np.sin(phase(45 + 190 * np.exp(-t / 0.022))) * np.exp(-t / 0.13), 2.2)


def slam():
    t = span(1.6)
    return drive(np.sin(phase(42 + 120 * np.exp(-t / 0.03))) * np.exp(-t / 0.22), 2)


def growl(long, pitch, edge):
    t = span(long)
    x = sum(saw(t, pitch * (1 + off), 30) for off in (-0.009, 0, 0.011)) / 3
    return drive(filtered(x + 0.7 * np.sin(2 * np.pi * pitch * t), low_pass(edge)), 2.2)


def voice(long, pitch, vowels):
    """Something like a voice in a machine."""
    t = span(long)
    mouth = lambda at: vowels[min(int(at / long * len(vowels)), len(vowels) - 1)]
    shape = lambda at, f: sum(band(f, part, 0.16) for part in mouth(at))
    return filtered(saw(t, pitch * (1 + 0.004 * np.sin(35 * t)), 40), shape)


def chord(pitches, long, bright, attack, decay):
    t = span(long)
    side = lambda way: sum(
        saw(t, p * (1 + 0.004 * way * (i % 2 * 2 - 1)), bright) + saw(t, p * 0.9976, bright)
        for i, p in enumerate(pitches)
    )
    return np.stack([side(-1), side(1)]) * swell(t, attack, decay) / len(pitches)


def shatter(pieces, low, high, spread):
    y = np.zeros((2, int(1.1 * RATE)))
    for _ in range(pieces):
        at = dice.exponential(spread)
        if at > 0.8:
            continue
        decays = np.array([0.05, 0.03, 0.02]) * dice.uniform(0.4, 1.6)
        piece = ring(span(0.25), dice.uniform(low, high), [1, 1.59, 2.71], decays, [1, 0.5, 0.3])
        piece = stereo(piece * dice.uniform(0.2, 1) * np.exp(-at / 0.3), dice.uniform(-0.8, 0.8))
        y += mix(1.1, (at, 1 / 3, piece))
    return y


def burst():
    return noise(0.15, lambda t, f: band(f, 5000, 1.3) * np.exp(-t / 0.025))


def rush(long):
    """Air drawn in."""
    return np.flip(noise(long, lambda t, f: band(f, 3000, 1.5) * np.exp(-t / 0.14)))


def slide():
    return noise(0.2, lambda t, f: band(f, 2200 + 9000 * t, 0.9) * swell(t, 0.05, 0.045))


def bell(pitch, decay):
    decays = np.array([1, 0.6, 0.35, 0.15]) * decay
    return ring(span(1.6), pitch, [1, 2, 2.99, 4.1], decays, [1, 0.4, 0.2, 0.08])


def tick(pitch):
    return ring(
        span(0.3), pitch, [1, 1.504, 2.41, 3.9], [0.09, 0.06, 0.035, 0.02], [0.5, 0.35, 0.25, 0.12]
    )


# --- Heard all the time: short and quiet.


@sound(0.35)
def draw():
    tap = noise(0.05, lambda t, f: band(f, 900, 1.1) * np.exp(-t / 0.008))
    return room(mix(0.25, (0, 1, slide()), (0.10, 0.5, tap)), 0.25, 0.12)


@sound(0.42)
def play():
    tap = noise(0.06, lambda t, f: band(f, 1400, 1.2) * np.exp(-t / 0.008))
    t = span(0.14)
    up = np.sin(phase(500 + 700 * np.clip(t / 0.06, 0, 1))) * swell(t, 0.01, 0.035)
    return room(mix(0.4, (0, 0.8, cut(slide(), 0.09)), (0.08, 0.9, tap), (0.09, 0.4, up)), 0.4, 0.2)


@sound(0.50)
def install():
    t = span(0.35)
    thud = np.sin(phase(70 + 110 * np.exp(-t / 0.018))) * swell(t, 0.002, 0.07)
    click = noise(0.06, lambda t, f: band(f, 3000, 1.2) * np.exp(-t / 0.006))
    lock = ring(span(0.4), 620, [1, 2.76, 5.4], [0.09, 0.05, 0.03], [0.5, 0.3, 0.2])
    parts = (0, 0.9, thud), (0, 0.7, click), (0.07, 0.35, lock), (0.07, 0.5, click)
    return room(mix(0.6, *parts), 0.5, 0.22)


@sound(0.32)
def credit():
    return room(mix(0.4, (0, 1, tick(1760)), (0.055, 0.8, tick(2349))), 0.4, 0.18)


@sound(0.36)
def advance():
    t = span(0.3)
    up = np.sin(phase(220 * 2 ** np.clip(t / 0.12, 0, 1))) * swell(t, 0.02, 0.09)
    return room(mix(0.4, (0, 0.8, up), (0.11, 0.6, tick(880))), 0.5, 0.2)


@sound(0.45)
def trash():
    crumple = noise(0.22, lambda t, f: band(f, 2600 * np.exp(-t * 6), 1.2) * np.exp(-t / 0.05))
    rough = 0.5 + 0.5 * dice.uniform(0, 1, 60).repeat(176)[: len(crumple)]
    return room(mix(0.4, (0, 1, crush(crumple * rough, 5, 5)), (0.02, 0.5, cut(kick(), 0.15))), 0.3, 0.12)


@sound(0.55)
def rez():
    """Anything but ice."""
    t = span(0.5)
    hum = drive(saw(t, 110 * 2 ** np.clip(t / 0.16, 0, 1), 8) * swell(t, 0.05, 0.16), 1.5)
    return room(mix(0.7, (0, 0.6, hum), (0, 0.25, chatter(0.09, 0.012, 500, 3000)), (0.16, 0.4, bell(440, 0.2))), 0.6, 0.2)


@sound(0.58)
def turn():
    x = chord([220, 329.6, 493.9], 1.3, 12, 0.006, 0.4)
    t = span(0.8)
    low = np.sin(phase(48 + 30 * np.exp(-t / 0.06))) * np.exp(-t / 0.5)
    skips = (0, 0.5, fade(crush(cut(x, 0.05), 6, 6))), (0.075, 0.6, fade(crush(cut(x, 0.05), 4, 7)))
    return room(mix(1.7, *skips, (0.15, 0.95, x), (0.15, 0.35, bell(987.8, 0.35)), (0.15, 0.45, low)), 1.1, 0.24)


# --- Runs.


@sound(0.85)
def run():
    long = 1.35
    t = span(long)
    bass = growl(long, 55, lambda t: 180 + 2600 * min(t, 1) ** 2.5)
    # It is cut into pieces that get shorter.
    gate = np.floor(t / (0.115 * (1 - 0.55 * np.clip(t / 1.2, 0, 1)))) % 2 == 0
    gate = np.convolve(gate.astype(float), np.ones(96) / 96, "same")
    air = noise(1.05, lambda t, f: band(f, 250 * 2 ** (t / 1.1 * 4.2), 0.8) * min(t / 1.05, 1) ** 2)
    away = tape_stop(growl(0.8, 41.2, lambda t: 1600 * np.exp(-t / 0.25) + 120), 0.05, 0.7)
    parts = (
        (0, 0.75, bass * (0.35 + 0.65 * gate)),
        (0, 0.5, air),
        (0.55, 0.2, chatter(0.5, 0.03, 500, 4000, 0.6)),
        (1.05, 0.6, static(0.05, 3000, 1.4, 0.02)),
        (1.14, 1.3, kick()),
        (1.14, 0.9, away),
    )
    return room(mix(2.1, *parts), 1.1, 0.2)


@sound(0.85)
def rez_ice():
    metal = ring(
        span(1.6),
        92,
        [1, 1.41, 2.3, 3.1, 4.2, 5.9, 7.7],
        [0.6, 0.5, 0.4, 0.3, 0.2, 0.15, 0.1],
        [0.8, 0.6, 0.5, 0.45, 0.3, 0.25, 0.2],
    )
    metal = cut(drive(drive(metal, 1.5), 2.5), 1.1)
    bass = growl(0.9, 46.25, lambda t: 2400 * np.exp(-t / 0.16) + 150) * np.exp(-span(0.9) / 0.35)
    parts = (
        (0, 0.45, static(0.05, 1800, 1.5, 0.03)),
        (0.09, 0.4, static(0.04, 3200, 1.5, 0.03)),
        (0.15, 0.45, chatter(0.13, 0.013, 250, 3500)),
        (0.30, 0.45, static(0.06, 900, 1.8, 0.05)),
        (0.38, 1.1, kick()),
        (0.38, 0.75, stutter(metal, 0.05, [45, 45, 30, 30, 18, 18])),
        (0.38, 0.6, bass),
    )
    return room(mix(2, *parts), 1.2, 0.22)


@sound(0.6)
def encounter():
    """Ice that was rezzed before."""
    t = span(0.5)
    low = drive(saw(t, 69.3, 9) * swell(t, 0.004, 0.14), 2)
    skips = (0, 0.5, fade(cut(low, 0.05))), (0.07, 0.5, fade(cut(low, 0.05)))
    return room(mix(0.8, *skips, (0.14, 0.9, low), (0.02, 0.3, chatter(0.12, 0.014, 400, 2600)), (0.14, 0.4, static(0.05, 1500, 1.4, 0.03))), 0.7, 0.2)


@sound(0.6)
def broken():
    t = span(0.4)
    zap = drive(saw(t, 60 + 1400 * np.exp(-t / 0.035), 25) * np.exp(-t / 0.1), 3)
    pieces = crush(cut(shatter(26, 2200, 7500, 0.05), 0.5), 4, 6)
    zap = stutter(crush(zap, 6, 5), 0.02, [28, 20, 14, 9, 6])
    return room(mix(0.9, (0, 0.8, burst()), (0, 0.6, zap), (0.09, 0.45, pieces)), 0.45, 0.16)


@sound(0.75)
def fires():
    alarm = drive(growl(0.55, 69.3, lambda t: 3000 * np.exp(-t / 0.2) + 200), 2)
    warning = fade(cut(alarm, 0.07))
    parts = (
        (0, 0.55, static(0.04, 2500, 1.3, 0.03)),
        (0.05, 0.55, warning),
        (0.15, 0.55, warning),
        (0.25, 1.2, kick()),
        (0.25, 0.9, tape_stop(alarm, 0.1, 0.45)),
        (0.25, 0.4, burst()),
    )
    return room(mix(1.5, *parts), 0.7, 0.18)


@sound(0.4)
def passed():
    air = noise(0.45, lambda t, f: band(f, 700 + 5000 * t, 0.8) * swell(t, 0.12, 0.09))
    return room(mix(0.6, (0, 1, air), (0.10, 0.25, chatter(0.08, 0.016, 900, 4000, 0.6))), 0.6, 0.2)


@sound(0.6)
def breach():
    """The run gets into the server."""
    x = drive(chord([110, 164.8, 246.9], 0.9, 12, 0.01, 0.3), 1.6)
    skips = (0, 0.4, fade(crush(cut(x, 0.05), 5, 6))), (0.07, 0.5, fade(crush(cut(x, 0.05), 3, 7)))
    return room(mix(1.2, *skips, (0.14, 0.8, x), (0.14, 0.9, kick()), (0.16, 0.2, chatter(0.2, 0.02, 1200, 5000, 0.6))), 0.9, 0.22)


@sound(0.38)
def access():
    t = span(0.2)
    look = np.sin(phase(1100 + 900 * np.clip(t / 0.05, 0, 1))) * swell(t, 0.004, 0.04)
    return room(mix(0.3, (0, 0.5, cut(slide(), 0.12)), (0.05, 0.6, look), (0.05, 0.25, chatter(0.05, 0.01, 1500, 5000))), 0.4, 0.18)


@sound(0.55)
def jack_out():
    x = growl(0.7, 110, lambda t: 2400)
    return room(mix(0.9, (0, 0.8, tape_stop(x, 0.06, 0.45)), (0, 0.4, chatter(0.07, 0.01, 800, 5000)), (0.42, 0.7, static(0.04, 1600, 1.5, 0.012))), 0.5, 0.16)


# --- Damage and tags.


@sound(0.85)
def net_damage():
    """A feedback scream that catches and breaks up, straight into the head."""
    t = span(0.5)
    scream = np.sin(phase(2600 * np.exp(-t / 0.22) + 240) + 2.5 * np.sin(phase(3700 * np.exp(-t / 0.3) + 90)))
    scream = crush(drive(scream * np.exp(-t / 0.2), 2), 7, 4)
    head = voice(0.34, 131, [(900, 1500, 2700), (650, 1100, 2500), (350, 800, 2300)])
    parts = (
        (0, 0.5, static(0.05, 5200, 1.2, 0.03)),
        (0.02, 1.1, kick()),
        (0.02, 0.5, stutter(scream, 0.03, [40, 32, 24, 18, 12, 9, 7])),
        (0.10, 0.45, chatter(0.32, 0.011, 700, 7000, 0.65)),
        (0.24, 0.5, crush(stutter(head, 0.06, [50, 35, 22]), 5, 5)),
        (0.42, 0.45, static(0.09, 2200, 1.5, 0.04)),
    )
    return room(mix(1.2, *parts), 0.6, 0.18)


@sound(0.9)
def meat_damage():
    crack = noise(0.2, lambda t, f: band(f, 1700, 1.8) * np.exp(-t / 0.02))
    body = noise(0.35, lambda t, f: band(f, 220, 1.2) * np.exp(-t / 0.07))
    return room(mix(0.9, (0, 1.1, crack), (0, 1.2, slam()), (0.01, 0.9, body), (0.13, 0.4, body)), 0.9, 0.2, 3000)


@sound(0.9)
def core_damage():
    """The same scream, and then the mind behind it goes out."""
    x = growl(1.4, 73.4, lambda t: 2600 * np.exp(-t / 0.5) + 150)
    beat = lambda at, loud: (at, loud, kick())
    parts = (
        (0, 0.8, net_damage()),
        (0.30, 0.8, tape_stop(x, 0.25, 1.0)),
        beat(0.30, 1.0),
        beat(1.25, 0.9),
        beat(1.45, 0.6),
    )
    return room(mix(2.1, *parts), 1.3, 0.2)


@sound(0.6)
def tag():
    """Something has locked on."""
    t = span(0.09)
    ping = drive(np.sin(2 * np.pi * 1245 * t) + 0.5 * np.sin(2 * np.pi * 1864 * t), 1.5) * swell(t, 0.002, 0.05)
    parts = [(at, loud, crush(ping, 4, 5)) for at, loud in ((0, 0.5), (0.13, 0.6), (0.22, 0.7), (0.28, 0.8))]
    return room(mix(0.8, *parts, (0.33, 0.6, cut(kick(), 0.2)), (0.33, 0.4, static(0.05, 2400, 1.3, 0.02))), 0.6, 0.2)


# --- The big moments.


@sound(0.9)
def steal():
    first = drive(chord([55, 82.4, 110, 164.8], 1.8, 16, 0.004, 0.5), 2.5)
    second = drive(chord([73.4, 110, 146.8, 220], 1.5, 18, 0.004, 0.55), 2.5)
    parts = (
        (0, 0.45, rush(0.5)),
        (0.48, 1.1, slam()),
        (0.48, 0.75, first),
        (0.80, 0.75, second),
        (0.48, 0.4, shatter(40, 2000, 7000, 0.12)),
    )
    return room(mix(2.4, *parts), 1.3, 0.24)


@sound(0.92)
def score():
    """The Corp's agenda, for a Runner who could not stop it."""
    x = drive(chord([73.4, 110, 174.6, 207.7], 1.8, 14, 0.004, 0.8), 2)
    bass = growl(1.8, 36.7, lambda t: 900 * np.exp(-t / 0.5) + 110) * np.exp(-span(1.8) / 0.8)
    parts = (
        (0, 1.1, kick()),
        (0, 0.8, fade(cut(x, 0.4), 0.002, 0.02)),
        (0.44, 0.4, static(0.1, 1200, 1.6, 0.05)),
        (0.55, 1.3, kick()),
        (0.55, 0.95, tape_stop(x, 0.75, 0.9)),
        (0.55, 0.8, bass),
        (0.62, 0.3, voice(0.7, 73.4, [(600, 1000, 2400), (400, 800, 2300)])),
    )
    return room(mix(3.2, *parts), 1.7, 0.26)


@sound(0.92)
def own_score():
    """The same for the Corp that scored it."""
    first = drive(chord([110, 164.8, 220, 329.6], 0.9, 18, 0.004, 0.6), 2)
    second = drive(chord([146.8, 220, 293.7, 440], 1.9, 20, 0.004, 0.75), 2)
    skip = fade(crush(cut(first, 0.06), 5, 6))
    bass = growl(1.6, 36.7, lambda t: 1800 * np.exp(-t / 0.4) + 140) * np.exp(-span(1.6) / 0.7)
    parts = (
        (0, 0.4, cut(rush(0.5), 0.38)),
        (0.38, 0.55, skip),
        (0.46, 0.55, skip),
        (0.54, 1.2, kick()),
        (0.54, 0.75, cut(first, 0.42)),
        (0.86, 0.35, chatter(0.12, 0.012, 800, 6000)),
        (1.0, 1.2, kick()),
        (1.0, 0.85, stutter(second, 0.09, [60, 60, 40, 40, 25, 25, 15, 15])),
        (1.0, 0.7, bass),
        (1.0, 0.3, shatter(30, 2500, 7500, 0.15)),
    )
    return room(mix(3, *parts), 1.4, 0.24)


@sound(0.92)
def win():
    steps = [[146.8, 220, 293.7], [174.6, 261.6, 349.2], [220, 329.6, 440, 659.3]]
    parts = [(0, 0.4, cut(rush(0.5), 0.3))]
    for i, (at, pitches) in enumerate(zip((0.3, 0.75, 1.2), steps)):
        last = i == 2
        x = drive(chord(pitches, 3.0 if last else 0.4, 18, 0.005, 1.2 if last else 0.3), 1.8)
        x = stutter(x, 0.08, [50, 50, 32, 32, 20, 20]) if last else fade(x, 0.002, 0.02)
        parts += [(at, 1.2, kick()), (at, 0.8, x)]
    parts += [(1.2, 0.3, shatter(40, 2500, 7500, 0.2)), (1.35, 0.35, bell(1318.5, 0.7))]
    return room(mix(4.2, *parts), 1.8, 0.28)


@sound(0.9)
def lose():
    x = drive(chord([110, 130.8, 164.8, 207.7], 3.0, 14, 0.005, 1.6), 2)
    parts = (
        (0, 1.2, kick()),
        (0, 0.9, tape_stop(stutter(x, 0.12, [70, 70, 45, 45]), 0.8, 2.0)),
        (0.5, 0.25, chatter(0.5, 0.03, 200, 2000, 0.5)),
        (2.2, 0.35, static(0.2, 800, 1.6, 0.09)),
        (2.4, 1.0, slam()),
    )
    return room(mix(3.6, *parts), 2.0, 0.26)


# --- Behind it all. These are heard at once, so they share a beat and a bass, and
# each ends as it begins so that it can go round.

ROUND = 16
BEAT = 60 / 90
BEATS = round(ROUND / BEAT)
BASS = 36.7, 36.7, 43.7, 32.7, 36.7, 55


def around(*parts):
    """Like `mix`, but what is left over at the end is heard at the beginning."""
    y = np.zeros((2, ROUND * RATE))
    for at, loud, x in parts:
        x = stereo(x) * loud
        y[:, (int(at * RATE) + np.arange(x.shape[1])) % y.shape[1]] += x
    return y


def whole(pitch):
    """The nearest pitch that fits into a round."""
    return round(pitch * ROUND) / ROUND


@sound(0.17)
def city():
    """A hum with a slow beat far off, and the odd fault."""
    t = span(ROUND)
    tones = (55, 0.4, 0, 1), (55.4, 0.3, 1, 2), (82.4, 0.25, 2, 1), (110, 0.22, 3, 3)
    tones += (164.8, 0.12, 4, 2), (220, 0.08, 5, 3)
    wave = lambda side: sum(
        loud
        * np.sin(2 * np.pi * whole(pitch) * t + turn + side * 0.8)
        * (1 + 0.35 * np.sin(2 * np.pi * slow / ROUND * t + turn))
        for pitch, loud, turn, slow in tones
    )
    hum = np.stack([wave(0), wave(1)])
    f = np.fft.rfftfreq(len(t), 1 / RATE)
    shape = band(f, 400, 1.4) * 0.8 + band(f, 2600, 0.8) * 0.12
    air = [np.fft.irfft(np.fft.rfft(dice.standard_normal(len(t))) * shape) for _ in range(2)]
    air = np.stack(air) * (1 + 0.5 * np.sin(4 * np.pi / ROUND * t))
    hum = hum / np.abs(hum).max() + air / np.abs(air).max() * 0.4

    far = fade(filtered(kick(), low_pass(lambda t: 220)), 0.008, 0.03)
    parts = []
    for k in range(BEATS):
        if k % 4 == 0 or k % 8 == 5:
            parts.append((k * BEAT + (BEAT / 2 if k % 8 == 5 else 0), 0.55, far))
        edge = lambda t: 230 + 140 * np.sin(k * 0.8) + 60 * np.sin(9 * t)
        parts.append((k * BEAT, 0.30, fade(growl(BEAT * 0.95, BASS[k // 4], edge), 0.04, 0.05)))
    for at, side in ((3.1, -0.7), (7.75, 0.6), (12.4, -0.3), (14.2, 0.8)):
        parts.append((at, 0.10, stereo(chatter(0.16, 0.02, 600, 3500, 0.6), side)))
        parts.append((at + 0.18, 0.07, stereo(static(0.08, 3500, 1, 0.03), -side)))
    return hum / np.abs(hum).max() * 0.55 + around(*parts)


@sound(0.16)
def city_run():
    """What a run adds: the bass runs, and the beat comes near."""
    near = fade(filtered(kick(), low_pass(lambda t: 900)), 0.004, 0.03)
    parts = []
    for k in range(BEATS * 4):
        at, note = k * BEAT / 4, 2 * BASS[k // 16]
        if k % 4 == 0:
            parts.append((at, 0.6, near))
        # The fourth of each beat jumps up.
        note *= 2 if k % 4 == 3 else 1
        bright = 500 + 350 * np.sin(k * np.pi / 8) + (300 if k % 4 == 0 else 0)
        x = growl(BEAT / 4 * 0.8, note, lambda t: bright * np.exp(-t / 0.07) + 160)
        parts.append((at, 0.5, stereo(fade(x, 0.004, 0.03), 0.35 * (-1) ** k)))
    return around(*parts)


@sound(0.10)
def city_deep():
    """What the last of the ice adds: ticks, and a whine that gets nowhere."""
    t = span(ROUND)
    tones = (587.3, 0.5), (622.3, 0.4), (1174.7, 0.2), (1244.5, 0.15)
    tremble = 0.6 + 0.4 * np.sin(2 * np.pi * whole(6) * t)
    wave = lambda side: sum(a * np.sin(2 * np.pi * whole(p) * t + side * p) for p, a in tones)
    whine = np.stack([wave(0), wave(1)]) * tremble
    # It leans in over every four beats.
    whine *= 0.35 + 0.65 * (t / (4 * BEAT) % 1) ** 2
    whine = np.stack([filtered(side, low_pass(lambda t: 2400)) for side in whine])
    parts = []
    for k in range(BEATS * 4):
        loud = (0.25, 0.5, 0.9, 0.5)[k % 4] * dice.uniform(0.7, 1)
        tick = static(0.05, 6500, 0.8, 0.012)
        parts.append((k * BEAT / 4, loud, stereo(tick, dice.uniform(-0.6, 0.6))))
        if k % 16 == 14:
            parts.append((k * BEAT / 4, 0.4, chatter(BEAT / 2, BEAT / 24, 900, 5000, 0.8)))
    return whine / np.abs(whine).max() * 0.5 + around(*parts)


def finished(x, peak):
    x = x - x.mean(axis=1, keepdims=True)
    x = x / np.abs(x).max() * peak
    end = np.nonzero(np.abs(x).max(axis=0) > peak * 0.002)[0][-1] + 1
    return x if end == x.shape[1] else fade(x[:, :end], 0, 0.02)


def pack(name, x):
    samples = (np.clip(x, -1, 1).T * 32767).astype("<i2").tobytes()
    raw = ["-f", "s16le", "-ar", str(RATE), "-ac", "2", "-i", "-"]
    ogg = ["-c:a", "libvorbis", "-q:a", "4", "-fflags", "+bitexact", "-flags:a", "+bitexact"]
    file = str(OUT / f"{name}.ogg")
    subprocess.run(["ffmpeg", "-v", "error", "-y", *raw, *ogg, file], input=samples, check=True)


OUT.mkdir(exist_ok=True)
for name in sys.argv[1:] or SOUNDS:
    make, peak = SOUNDS[name]
    dice = np.random.default_rng(zlib.crc32(name.encode()))
    x = finished(make(), peak)
    pack(name, x)
    print(f"{name:12} {x.shape[1] / RATE:5.2f} s")
