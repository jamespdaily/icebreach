// An agenda changing hands: the table goes dark, light bursts out from behind the
// card, and the points it was worth light up beside it.
import bevy_ui_render::ui_vertex_output::UiVertexOutput;

struct Burst {
    // The three colours of whoever got it. New points light up in the last.
    first: vec4<f32>,
    second: vec4<f32>,
    third: vec4<f32>,
    // Where the middle of the card is and how wide it is, for a screen of 1920 by
    // 1080 measured from its middle. Then how badly the picture is torn, up to 1.
    card: vec4<f32>,
    // How many seconds ago it began, how much of it is left while it ends, how far
    // the band is open, and how many pixels there are to one of that screen.
    time: vec4<f32>,
    // The points they had, those they have now, and those they need.
    points: vec3<f32>,
}

@group(1) @binding(0) var<uniform> burst: Burst;
@group(1) @binding(1) var picture: texture_2d<f32>;
@group(1) @binding(2) var pictured: sampler;

const TALL: f32 = 1.4;
const TURN: f32 = 6.2831853;
// How many shards fit around the card.
const SHARDS: f32 = 64.0;
// When everything hits, and how long after that the shards are gone.
const HIT: f32 = 0.08;
const GONE: f32 = 1.7;
// Where the burst comes from, which is where the card is held.
const MIDDLE: vec2<f32> = vec2(0.0, -40.0);
// Half the band's height.
const BAND: f32 = 125.0;
// The middle of the first point, how far apart they are, and how large.
const FIRST: vec2<f32> = vec2(305.0, -68.0);
const APART: f32 = 58.0;
const REACH: f32 = 27.0;

fn random(seed: vec2<f32>) -> f32 {
    let p = fract(seed * vec2(0.1031, 0.1130) + 0.071);
    let q = p + dot(p, p.yx + 33.33);
    return fract((q.x + q.y) * q.x * 7.13);
}

// Puts a colour over what is there already.
fn over(under: vec4<f32>, colour: vec3<f32>, alpha: f32) -> vec4<f32> {
    let a = clamp(alpha, 0.0, 1.0);
    return under * (1.0 - a) + vec4(colour * a, a);
}

fn shards(under: vec4<f32>, p: vec2<f32>, since: f32) -> vec4<f32> {
    let out = (p - MIDDLE) / vec2(1.15, 1.0);
    let away = length(out);
    let around = (atan2(out.y, out.x) / TURN + 0.5) * SHARDS;
    let shot = 1.0 - exp(-since * 7.0);
    let fading = 1.0 - smoothstep(0.9, GONE, since);
    var all = under;
    for (var k = -1; k <= 1; k++) {
        let at = floor(around) + f32(k);
        let number = (at + SHARDS) % SHARDS;
        if random(vec2(number, 1.0)) < 0.28 {
            continue;
        }
        let size = random(vec2(number, 2.0));
        let near = 210.0 + 170.0 * random(vec2(number, 3.0)) + 70.0 * since;
        let far = near + (160.0 + 700.0 * random(vec2(number, 4.0))) * shot;
        let along = (away - near) / (far - near);
        if along < 0.0 || along > 1.0 {
            continue;
        }
        let middle = at + 0.5 + 0.7 * (random(vec2(number, 5.0)) - 0.5);
        let half = (0.05 + 0.3 * size * size) * (1.0 - along);
        let inside = (half - abs(around - middle)) / SHARDS * TURN * away;
        let which = random(vec2(number, 6.0));
        var colour = burst.first.rgb;
        if which > 0.8 {
            colour = burst.third.rgb;
        } else if which > 0.52 {
            colour = burst.second.rgb;
        }
        let strength = (0.4 + 0.5 * random(vec2(number, 7.0))) * fading;
        all = over(all, colour, clamp(inside + 0.5, 0.0, 1.0) * strength);
    }
    return all;
}

fn points(under: vec4<f32>, p: vec2<f32>, after: f32) -> vec4<f32> {
    let number = round((p.x - FIRST.x) / APART);
    var all = under;
    for (var k = -1.0; k <= 1.0; k += 1.0) {
        let at = number + k;
        if at < 0.0 || at >= burst.points.z {
            continue;
        }
        let q = abs(p - FIRST - vec2(at * APART, 0.0));
        let outside = max(q.x, q.x * 0.5 + q.y * 0.8660254) - REACH * 0.8660254;
        let old = at < burst.points.x;
        // New ones light up one after another.
        let lit = after - 0.5 - 0.16 * (at - burst.points.x);
        let new_one = !old && at < burst.points.y && lit > 0.0;
        let grown = select(0.0, 11.0 * exp(-lit * 8.0), new_one);
        let inside = clamp(0.5 - outside + grown, 0.0, 1.0);
        if new_one {
            let glow = exp(-max(outside - grown, 0.0) / 11.0) * (0.55 + exp(-lit * 5.0));
            all = over(all, mix(burst.first.rgb, burst.third.rgb, 0.4), glow * 0.8);
            all = over(all, burst.third.rgb, inside);
        } else if old {
            all = over(all, burst.first.rgb, inside);
        } else {
            let edge = clamp(0.5 - outside, 0.0, 1.0) - clamp(-2.0 - outside, 0.0, 1.0);
            all = over(all, vec3(0.45, 0.52, 0.68), edge * 0.75);
        }
    }
    return all;
}

// How far aside this row of the picture has slipped, as a part of its width.
fn torn(down: f32, after: f32) -> f32 {
    let tick = floor(after * 15.0);
    let row = floor(down * 13.0 + random(vec2(tick, 8.0)));
    let line = floor(down * 47.0);
    var slip = 0.0;
    if random(vec2(row, tick + 20.0)) < 0.42 * burst.card.w {
        slip += random(vec2(row, tick + 50.0)) - 0.5;
    }
    if random(vec2(line, tick + 80.0)) < 0.22 * burst.card.w {
        slip += 0.8 * (random(vec2(line, tick + 110.0)) - 0.5);
    }
    return slip * 0.36 * burst.card.w;
}

fn card(under: vec4<f32>, p: vec2<f32>, after: f32, scale: f32) -> vec4<f32> {
    let wide = burst.card.z;
    let size = vec2(wide, wide * TALL);
    let q = p - burst.card.xy;
    let round = wide * 0.045;
    let corner = abs(q) - size * 0.5 + round;
    let outside = length(max(corner, vec2(0.0))) + min(max(corner.x, corner.y), 0.0) - round;
    let here = smoothstep(0.0, 0.06, after);
    let small = wide / 430.0;

    var all = under;
    let near = exp(-max(outside, 0.0) / (13.0 * small));
    let further = exp(-max(outside, 0.0) / (62.0 * small));
    all = over(all, burst.first.rgb, (0.55 * near + 0.6 * further) * here);
    all = over(all, burst.third.rgb, clamp(3.0 * small + 0.5 - outside, 0.0, 1.0) * here);

    let on = q / size + 0.5;
    if on.y < 0.0 || on.y > 1.0 {
        return all;
    }
    let slip = torn(on.y, after);
    if slip == 0.0 && outside > 0.5 {
        return all;
    }
    let step = 1.0 / (wide * scale);
    let shown = vec2(on.x - slip, on.y);
    var inside = clamp(0.5 - outside, 0.0, 1.0);
    if slip != 0.0 {
        // Whatever is left behind, and what is flung further out.
        all = over(all, burst.second.rgb, inside * here);
        let flung = on.x - slip * 1.45;
        if flung > 0.0 && flung < 1.0 {
            all = over(all, burst.first.rgb, 0.85 * here);
        }
        inside = select(0.0, 1.0, shown.x > 0.0 && shown.x < 1.0);
    }
    // Somewhat sharper than is usual at this size, for the small print.
    let across = vec2(step * 0.7, 0.0);
    let down = vec2(0.0, step * 0.7 / TALL);
    let print = textureSampleGrad(picture, pictured, shown, across, down).rgb;
    return over(all, print, inside * here);
}

@fragment
fn fragment(in: UiVertexOutput) -> @location(0) vec4<f32> {
    let scale = max(burst.time.w, 0.01);
    let p = (in.uv - 0.5) * in.size / scale;
    let after = burst.time.x;
    let left = burst.time.y;
    let open = burst.time.z;

    // The table goes dark, most of all around its edges.
    let edges = smoothstep(200.0, 1100.0, length(p));
    let dark = smoothstep(0.0, 0.14, after) * left * mix(0.80, 0.95, edges);
    var all = over(vec4(0.0), burst.first.rgb * 0.018 + vec3(0.003, 0.002, 0.012), dark);

    let since = after - HIT;
    if since > 0.0 {
        let around = length((p - MIDDLE) / vec2(1.15, 1.0));
        let ring = abs(around - 1500.0 * (1.0 - exp(-since * 3.4)));
        let wave = exp(-ring / 34.0) * 0.6 * exp(-since * 3.2);
        all = over(all, burst.first.rgb, (wave + 0.2 * exp(-since * 12.0)) * left);
        if since < GONE {
            all = mix(all, shards(all, p, since), left);
        }
    }

    let y = abs(p.y - MIDDLE.y) - BAND * open;
    let ends = clamp((960.0 - abs(p.x)) / 420.0, 0.0, 1.0);
    if open > 0.0 {
        let within = clamp(0.5 - y, 0.0, 1.0);
        all = over(all, vec3(0.003, 0.003, 0.012), within * ends * 0.985);
        all = over(all, burst.first.rgb, clamp(2.0 - abs(y), 0.0, 1.0) * ends);
        all = mix(all, points(all, p, after), smoothstep(0.7, 1.0, open));
    }
    all = card(all, p, after, scale);
    return vec4(all.rgb / max(all.a, 0.0001), all.a);
}
