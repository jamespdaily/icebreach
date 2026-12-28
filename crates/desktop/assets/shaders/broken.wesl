// A card that damage trashes: it crumbles into pixels, breaks like glass, or
// burns out from its middle.
import bevy_ui_render::ui_vertex_output::UiVertexOutput;
import package::shaders::common::{TALL, TURN, beyond_card, over, random};

struct Broken {
    first: vec4<f32>,
    third: vec4<f32>,
    // How many seconds ago it began, how much of it is left while it ends, how wide
    // the card is, and how many pixels there are to one of a screen of 1920.
    time: vec4<f32>,
    // What kind of damage it is, a number of its own, and 1 to flash less.
    kind: vec4<f32>,
}

@group(1) @binding(0) var<uniform> broken: Broken;
@group(1) @binding(1) var picture: texture_2d<f32>;
@group(1) @binding(2) var pictured: sampler;

const LANDS: f32 = 0.12;
// How many pixels a card crumbles into from side to side, and from top to bottom.
const ACROSS: f32 = 20.0;
const DOWN: f32 = 28.0;
// How many pieces are in each of the two rings a card breaks into.
const PIECES: f32 = 9.0;

fn chance(number: f32, of_what: f32) -> f32 {
    return random(vec2(number + broken.kind.y * 41.0, of_what));
}

// What is printed there, from 0 to 1 each way. Somewhat sharper than is usual at
// this size, for the small print.
fn printed(on: vec2<f32>) -> vec3<f32> {
    let step = 0.7 / (broken.time.z * broken.time.w);
    let across = vec2(step, 0.0);
    let down = vec2(0.0, step / TALL);
    return textureSampleGrad(picture, pictured, on, across, down).rgb;
}

// How far this is outside of the card's rounded edge.
fn outside(p: vec2<f32>) -> f32 {
    return beyond_card(p, broken.time.z);
}

fn glow(under: vec4<f32>, p: vec2<f32>, strength: f32) -> vec4<f32> {
    let away = max(outside(p), 0.0) / broken.time.z;
    let shine = 0.5 * exp(-away * 34.0) + 0.45 * exp(-away * 8.0);
    return over(under, broken.first.rgb, shine * strength);
}

// When a pixel this far down the card comes loose. They do from the bottom up.
fn comes_loose(down: f32, pixel: vec2<f32>) -> f32 {
    return LANDS + (1.0 - down) * 0.95 + (random(pixel) - 0.5) * 0.2;
}

fn crumble(p: vec2<f32>, after: f32) -> vec4<f32> {
    let wide = broken.time.z;
    let on = p / vec2(wide, wide * TALL) + 0.5;
    var all = glow(vec4(0.0), p, 0.6 * (1.0 - smoothstep(LANDS, 0.8, after)));
    if on.x < -0.2 || on.x > 1.2 || on.y < 0.0 {
        return all;
    }
    let column = floor(on.x * ACROSS);
    let line = on.y * DOWN;
    let loose = comes_loose(on.y, vec2(column, floor(line)));
    if on.y < 1.0 && after < loose {
        // Still in place, but for rows of it that slip aside.
        let tick = floor(after * mix(15.0, 2.0, broken.kind.z));
        let row = floor(on.y * 24.0);
        var slip = 0.0;
        if chance(row, tick + 20.0) < 0.3 {
            slip = (chance(row, tick + 50.0) - 0.5) * 0.16;
        }
        let shown = on.x - slip;
        if slip != 0.0 && on.x > 0.0 && on.x < 1.0 {
            all = over(all, broken.first.rgb, 0.9);
        }
        if shown > 0.0 && shown < 1.0 {
            let inside = select(clamp(0.5 - outside(p), 0.0, 1.0), 1.0, slip != 0.0);
            all = over(all, printed(vec2(shown, on.y)), inside);
        }
        return all;
    }
    if column < 0.0 || column >= ACROSS {
        return all;
    }
    // Which pixel from further up may have fallen to here.
    for (var k = 0.0; k < 30.0; k += 1.0) {
        let row = floor(line) - k;
        if row < 0.0 {
            break;
        }
        if row >= DOWN {
            continue;
        }
        let up = (row + 0.5) / DOWN;
        let fell = after - comes_loose(up, vec2(column, row));
        if fell < 0.0 || fell > 0.5 {
            continue;
        }
        let speed = 0.5 + chance(column + row * ACROSS, 5.0);
        let far = (0.7 * fell + 2.4 * fell * fell) * speed * ACROSS;
        let half = 0.5 - 0.55 * fell;
        let from_middle = abs(vec2(on.x * ACROSS - column - 0.5, line - row - 0.5 - far));
        if max(from_middle.x, from_middle.y) < half {
            let lit = step(0.72, chance(column + row * ACROSS, 6.0));
            let print = printed(vec2((column + 0.5) / ACROSS, up));
            let colour = mix(print, broken.first.rgb, max(lit, fell * 1.4));
            all = over(all, colour, 1.0 - smoothstep(0.3, 0.5, fell));
            break;
        }
    }
    return all;
}

fn shatter(p: vec2<f32>, since: f32) -> vec4<f32> {
    let wide = broken.time.z;
    if since < 0.0 {
        let all = glow(vec4(0.0), p, 0.6);
        return over(all, printed(p / vec2(wide, wide * TALL) + 0.5), clamp(0.5 - outside(p), 0.0, 1.0));
    }
    let hit = wide * vec2(chance(1.0, 1.0) - 0.5, chance(2.0, 1.0) - 0.5) * 0.4;
    let ring = wide * 0.3;
    var all = vec4(0.0);
    let burst = 1.0 - exp(-since * 11.0);
    for (var k = 0.0; k < 2.0 * PIECES; k += 1.0) {
        let outer = k < PIECES;
        let number = k % PIECES;
        let start = (number + 0.55 * (chance(number, 3.0) - 0.5)) / PIECES * TURN;
        let next = (number + 1.0) % PIECES;
        var end = (next + 0.55 * (chance(next, 3.0) - 0.5)) / PIECES * TURN;
        if next == 0.0 {
            end += TURN;
        }
        let way = (start + end) * 0.5;
        let own = chance(k, 4.0);
        let flung = select(0.02 + 0.03 * own, 0.05 + 0.13 * own, outer) * burst
            + select(0.03, 0.07, outer) * since;
        let falls = wide * (0.25 + 0.5 * own) * since * since * 0.5;
        let moved = wide * flung * vec2(cos(way), sin(way)) + vec2(0.0, falls);
        let spin = (chance(k, 5.0) - 0.5) * (0.22 * burst + 0.5 * since * own);
        let middle = hit + ring * select(0.5, 1.5, outer) * vec2(cos(way), sin(way));
        let q = p - moved - middle;
        if !outer && length(q) > ring {
            continue;
        }
        let back = vec2(cos(spin) * q.x + sin(spin) * q.y, cos(spin) * q.y - sin(spin) * q.x) + middle;
        // Where that was before it broke, and whether it was part of this piece.
        let whence = back - hit;
        let far = length(whence);
        let across = min(select(ring - far, far - ring, outer), -outside(back));
        if across < -0.5 {
            continue;
        }
        let turned = (atan2(whence.y, whence.x) - start + 2.0 * TURN) % TURN;
        let sides = min(turned, end - start - turned) * far;
        let within = min(across, sides);
        if turned > end - start || within < -0.5 {
            continue;
        }
        let print = printed(back / vec2(wide, wide * TALL) + 0.5);
        let rim = 1.0 - smoothstep(1.0, 3.5, within);
        let bright = 1.0 + 0.5 * (own - 0.4) * burst;
        let colour = mix(print * bright, mix(broken.third.rgb, vec3(1.0), 0.3), rim * 0.9);
        all = over(all, colour, clamp(within + 0.5, 0.0, 1.0));
    }
    return all;
}

// Something between 0 and 1 that changes smoothly from place to place.
fn cloud(at: vec2<f32>) -> f32 {
    let cell = floor(at);
    let part = smoothstep(vec2(0.0), vec2(1.0), at - cell);
    let above = mix(random(cell + 40.0), random(cell + vec2(41.0, 40.0)), part.x);
    let below = mix(random(cell + vec2(40.0, 41.0)), random(cell + 41.0), part.x);
    return mix(above, below, part.y);
}

fn burn(p: vec2<f32>, after: f32) -> vec4<f32> {
    let wide = broken.time.z;
    let beat = exp(-abs(after - 0.16) * 9.0) + exp(-abs(after - 0.54) * 9.0);
    var all = glow(vec4(0.0), p, 1.0 + 0.8 * beat);
    all = over(all, broken.first.rgb, clamp(3.5 - outside(p), 0.0, 1.0));
    let grown = smoothstep(LANDS, 1.5, after);
    if outside(p) < 0.5 {
        // It eats its way out unevenly.
        let own = broken.kind.y * 9.0;
        let at = p / wide;
        let uneven = 0.30 * (cloud(at * 4.0 + own) - 0.5) + 0.12 * (cloud(at * 11.0 + own) - 0.5)
            + 0.05 * (cloud(at * 31.0 + own) - 0.5);
        let round = length((at - vec2(0.03, -0.06)) / vec2(1.0, 1.3));
        let away = wide * (round + uneven * smoothstep(0.0, 0.3, grown) - 0.40 * grown);
        let print = printed(p / vec2(wide, wide * TALL) + 0.5);
        let burnt = clamp(1.0 - away / (wide * 0.16), 0.0, 1.0) * step(0.01, grown);
        var colour = mix(print * vec3(0.95, 0.62, 0.66), broken.first.rgb * 0.12, burnt * 0.85);
        let ember = exp(-abs(away) / (wide * 0.012));
        if away < 0.0 {
            colour = vec3(0.012, 0.002, 0.006) + broken.first.rgb * 0.5 * exp(away / (wide * 0.05));
        }
        colour = mix(colour, mix(broken.first.rgb, broken.third.rgb, ember), ember * step(0.02, grown));
        all = over(all, colour, clamp(0.5 - outside(p), 0.0, 1.0));
    }
    // What is burnt drifts up.
    let lane = floor(p.x / 13.0);
    for (var k = 0.0; k < 3.0; k += 1.0) {
        let life = fract(chance(lane, 7.0 + k) + after * (0.5 + 0.4 * chance(lane, 11.0 + k)));
        let rise = wide * (0.5 - 1.5 * life);
        let sway = 4.0 * sin(life * 9.0 + lane);
        let spark = length(vec2(fract(p.x / 13.0) * 13.0 - 6.5 - sway * 0.6, p.y - rise));
        let there = grown * (1.0 - life) * step(chance(lane, 15.0 + k), 0.55) * step(abs(p.x), wide * 0.6);
        let size = 1.2 + 2.6 * chance(lane, 19.0 + k);
        all = over(all, mix(broken.first.rgb, broken.third.rgb, chance(lane, 23.0 + k)), clamp(size - spark, 0.0, 1.0) * there);
    }
    return all;
}

@fragment
fn fragment(in: UiVertexOutput) -> @location(0) vec4<f32> {
    let after = broken.time.x;
    let scale = max(broken.time.w, 0.01);
    // It comes up at the player, and is there at once.
    let thrown = 1.0 + 0.35 * pow(max(1.0 - after / LANDS, 0.0), 2.0);
    let p = (in.uv - 0.5) * in.size / scale / thrown;
    var all = vec4(0.0);
    if broken.kind.x < 0.5 {
        all = crumble(p, after);
    } else if broken.kind.x < 1.5 {
        all = shatter(p, after - LANDS);
    } else {
        all = burn(p, after);
    }
    let here = smoothstep(0.0, 0.05, after) * broken.time.y;
    return vec4(all.rgb / max(all.a, 0.0001), all.a * here);
}
