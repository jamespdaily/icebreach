// What several of the others need.

const TURN: f32 = 6.2831853;
// How tall a card is for its width.
const TALL: f32 = 1.4;
// How far below the middle of a screen of 1920 by 1080 the band is that lies
// behind the words over the table, and half its height.
const MIDDLE: f32 = -40.0;
const BAND: f32 = 125.0;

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

// How far this is outside of the rounded edge of a card this wide.
fn beyond_card(p: vec2<f32>, wide: f32) -> f32 {
    return beyond_box(p, vec2(wide, wide * TALL), wide * 0.045);
}

// The same for anything of this size with corners this round.
fn beyond_box(p: vec2<f32>, size: vec2<f32>, round: f32) -> f32 {
    let corner = abs(p) - size * 0.5 + round;
    return length(max(corner, vec2(0.0))) + min(max(corner.x, corner.y), 0.0) - round;
}

// How far this is outside of a hexagon that stands on its point and reaches this
// far to each.
fn beyond_hexagon(p: vec2<f32>, reach: f32) -> f32 {
    let q = abs(p);
    return max(q.x, q.x * 0.5 + q.y * 0.8660254) - reach * 0.8660254;
}

// The band behind the words, as far as it is open.
fn band(under: vec4<f32>, p: vec2<f32>, open: f32, dark: vec4<f32>, edge: vec3<f32>) -> vec4<f32> {
    if open <= 0.0 {
        return under;
    }
    let y = abs(p.y - MIDDLE) - BAND * open;
    let ends = clamp((960.0 - abs(p.x)) / 420.0, 0.0, 1.0);
    let within = over(under, dark.rgb, clamp(0.5 - y, 0.0, 1.0) * ends * dark.a);
    return over(within, edge, clamp(2.0 - abs(y), 0.0, 1.0) * ends);
}
