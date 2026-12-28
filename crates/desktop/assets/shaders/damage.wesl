// What is around the cards that damage trashes: the table goes dark, and what
// hits the Runner comes down on it.
import bevy_ui_render::ui_vertex_output::UiVertexOutput;
import package::shaders::common::{over, random};

struct Hit {
    first: vec4<f32>,
    second: vec4<f32>,
    third: vec4<f32>,
    // How far from the middle of a screen of 1920 by 1080 the cards are, how far
    // they reach to each side, and what kind of damage it is.
    cards: vec4<f32>,
    // How many seconds ago it began, how much of it is left while it ends, how far
    // the band is open, and how many pixels there are to one of that screen.
    time: vec4<f32>,
    // The middle of the Runner's picture and how far it reaches. Core damage
    // leaves it to be seen.
    portrait: vec4<f32>,
}

@group(1) @binding(0) var<uniform> hit: Hit;

const TURN: f32 = 6.2831853;
// When it lands.
const LANDS: f32 = 0.12;
// How high the band is, and half its height.
const MIDDLE: f32 = -40.0;
const BAND: f32 = 125.0;

// How far this is from a bolt of lightning between two points, one above the other.
fn bolt(p: vec2<f32>, top: vec2<f32>, bottom: vec2<f32>, number: f32, tick: f32) -> f32 {
    let along = (p.y - top.y) / (bottom.y - top.y);
    if along < 0.0 || along > 1.0 {
        return 1e5;
    }
    let bend = floor(along * 11.0);
    let one = random(vec2(bend + number * 17.0, tick));
    let two = random(vec2(bend + 1.0 + number * 17.0, tick));
    let aside = mix(one, two, fract(along * 11.0)) - 0.5;
    let loose = sqrt(4.0 * along * (1.0 - along));
    return abs(p.x - mix(top.x, bottom.x, along) - aside * loose * 190.0) * 0.7;
}

fn net(under: vec4<f32>, p: vec2<f32>, after: f32) -> vec4<f32> {
    var all = under;
    let tick = floor(after * 13.0);
    // The whole picture slips and flickers.
    let row = floor(p.y / 23.0);
    let bad = exp(-after * 1.6);
    if random(vec2(row, tick + 31.0)) < 0.34 * bad {
        let colour = select(hit.first.rgb, hit.second.rgb, random(vec2(row, tick)) > 0.6);
        all = over(all, colour, 0.22 * random(vec2(row, tick + 77.0)));
    }
    let fading = 1.0 - smoothstep(0.75, 1.15, after);
    for (var k = 0; k < 7; k++) {
        let number = f32(k);
        let now = tick + number * 5.0;
        if random(vec2(number, now)) > 0.68 {
            continue;
        }
        let here = hit.cards.x + (random(vec2(number, 3.0)) - 0.5) * 1.7 * hit.cards.y;
        let far = hit.cards.x + (random(vec2(number, 4.0)) - 0.5) * 1100.0;
        var away = 0.0;
        if k % 2 == 0 {
            away = bolt(p, vec2(far * 0.6, -540.0), vec2(here, -190.0), number, now);
        } else {
            away = bolt(p, vec2(here, 110.0), vec2(far, 540.0), number, now);
        }
        let colour = select(hit.first.rgb, hit.second.rgb, k % 3 == 1);
        all = over(all, colour, (exp(-away / 26.0) * 0.4 + exp(-away / 5.0)) * fading);
        all = over(all, vec3(1.0), clamp(2.4 - away, 0.0, 1.0) * fading);
    }
    return over(all, vec3(0.0), 0.16 * step(0.5, fract(p.y / 5.0)));
}

fn meat(under: vec4<f32>, p: vec2<f32>, since: f32) -> vec4<f32> {
    if since < 0.0 {
        return under;
    }
    let out = p - vec2(hit.cards.x, MIDDLE);
    let away = length(out);
    let turned = atan2(out.y, out.x) / TURN + 0.5;
    // A flash that is gone at once, and leaves everything around it hot.
    var all = over(under, vec3(1.0, 0.85, 0.6), exp(-away / 260.0) * exp(-since * 13.0));
    let shot = 1.0 - exp(-since * 9.0);

    // Sparks, and bits of what broke.
    let around = turned * 72.0;
    for (var k = -1; k <= 1; k++) {
        let at = floor(around) + f32(k);
        let number = (at + 72.0) % 72.0;
        let near = 150.0 + 190.0 * random(vec2(number, 3.0)) + 60.0 * since;
        let far = near + (120.0 + 800.0 * random(vec2(number, 4.0))) * shot;
        let along = (away - near) / (far - near);
        let aside = abs(around - at - 0.5) / 72.0 * TURN * away;
        if along > 0.0 && along < 1.0 && random(vec2(number, 1.0)) > 0.3 {
            let wide = 9.0 * random(vec2(number, 2.0)) * (1.0 - along) + 0.5;
            let colour = select(hit.first.rgb, hit.second.rgb, random(vec2(number, 6.0)) > 0.6);
            all = over(all, colour, clamp(wide - aside, 0.0, 1.0) * 0.7 * exp(-since * 1.3));
        }
        let bit = 170.0 + 900.0 * random(vec2(number, 8.0)) * shot + 50.0 * since;
        let spun = abs(away - bit) + aside * (0.8 + random(vec2(number, 9.0)));
        let size = 3.0 + 11.0 * random(vec2(number, 10.0));
        let colour = mix(hit.third.rgb, hit.second.rgb, step(0.55, random(vec2(number, 11.0))));
        all = over(all, colour, clamp(size - spun, 0.0, 1.0));
    }

    // Cracks run out over everything.
    let split = turned * 16.0;
    for (var k = -1; k <= 1; k++) {
        let at = floor(split) + f32(k);
        let number = (at + 16.0) % 16.0;
        let part = away / 105.0;
        let one = random(vec2(number, floor(part) + 40.0));
        let two = random(vec2(number, floor(part) + 41.0));
        let bent = (mix(one, two, fract(part)) - 0.5) * 80.0 * smoothstep(0.0, 260.0, away);
        let start = at + 0.5 + 0.5 * (random(vec2(number, 12.0)) - 0.5);
        let aside = abs((split - start) / 16.0 * TURN * away + bent);
        let reach = (420.0 + 900.0 * random(vec2(number, 13.0))) * shot;
        let there = clamp((reach - away) / 60.0, 0.0, 1.0);
        all = over(all, vec3(0.0), clamp(4.0 - aside, 0.0, 1.0) * 0.55 * there);
        all = over(all, vec3(1.0, 0.9, 0.78), clamp(1.5 - aside, 0.0, 1.0) * 0.8 * there);
    }
    return all;
}

fn core(under: vec4<f32>, p: vec2<f32>, after: f32) -> vec4<f32> {
    var all = under;
    // Two beats of a heart, and then no more.
    for (var k = 0; k < 2; k++) {
        let since = after - LANDS - 0.38 * f32(k);
        if since > 0.0 {
            let away = length(p - vec2(hit.cards.x, MIDDLE));
            let ring = abs(away - 1300.0 * (1.0 - exp(-since * 2.2)));
            all = over(all, hit.first.rgb, exp(-ring / 40.0) * 0.5 * exp(-since * 3.4));
        }
    }
    let q = abs(p - hit.portrait.xy);
    let reach = hit.portrait.z;
    let outside = max(q.x, q.x * 0.5 + q.y * 0.8660254) - reach * 0.8660254;
    let open = smoothstep(0.0, 0.2, after);
    all = mix(all, over(vec4(0.0), hit.first.rgb, 0.16), clamp(0.5 - outside, 0.0, 1.0) * open);
    let glow = exp(-abs(outside) / 16.0) * 0.55 + clamp(3.5 - abs(outside), 0.0, 1.0);
    return over(all, hit.first.rgb, glow * open);
}

@fragment
fn fragment(in: UiVertexOutput) -> @location(0) vec4<f32> {
    let scale = max(hit.time.w, 0.01);
    let p = (in.uv - 0.5) * in.size / scale;
    let after = hit.time.x;
    let left = hit.time.y;
    let open = hit.time.z;
    let kind = hit.cards.z;

    let edges = smoothstep(200.0, 1100.0, length(p));
    let darkest = select(mix(0.86, 0.96, edges), mix(0.94, 0.985, edges), kind > 1.5);
    let dark = smoothstep(0.0, 0.1, after) * darkest;
    var all = over(vec4(0.0), hit.first.rgb * 0.03 + vec3(0.003, 0.002, 0.010), dark);

    if kind > 0.5 && kind < 1.5 && after > LANDS {
        let away = length(p - vec2(hit.cards.x, MIDDLE));
        let hot = 0.16 + 0.8 * exp(-(after - LANDS) * 5.0);
        all = over(all, hit.first.rgb, exp(-away / 380.0) * hot);
    }

    // The band behind the words lies under all but the darkness.
    let y = abs(p.y - MIDDLE) - BAND * open;
    let ends = clamp((960.0 - abs(p.x)) / 420.0, 0.0, 1.0);
    if open > 0.0 {
        let within = clamp(0.5 - y, 0.0, 1.0);
        all = over(all, hit.first.rgb * 0.012 + vec3(0.002), within * ends * 0.96);
        all = over(all, hit.first.rgb, clamp(2.0 - abs(y), 0.0, 1.0) * ends);
    }
    if kind < 0.5 {
        all = net(all, p, after);
    } else if kind < 1.5 {
        all = meat(all, p, after - LANDS);
    } else {
        all = core(all, p, after);
    }
    return vec4(all.rgb / max(all.a, 0.0001), all.a * left);
}
