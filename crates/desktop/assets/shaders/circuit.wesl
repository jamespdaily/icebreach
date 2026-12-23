// What the game does to the Runner's circuit board: power around installed
// cards, waves of light along the traces, burnt parts and searchlights.
import bevy_pbr::render::forward_io::VertexOutput;

struct Circuit {
    accent: vec4<f32>,
    searchlight: vec4<f32>,
    // Where the picture of the traces is cut from: its scale and offset.
    part: vec4<f32>,
    // Each installed card: where it is, and how much power it has.
    cards: array<vec4<f32>, 24>,
    // Each wave: where from, how far it has got, and how strong it is.
    waves: array<vec4<f32>, 8>,
    wave_colours: array<vec4<f32>, 8>,
    // Each burnt part: where, how large, and how much it still glows.
    burns: array<vec4<f32>, 8>,
    // Each searchlight: where it points, and how bright it is.
    beams: array<vec4<f32>, 4>,
    // The time, and how awake the board is: fully on the Runner's turn.
    time: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> circuit: Circuit;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var traces: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var traces_sampler: sampler;

fn hash(p: vec2<f32>) -> f32 {
    let q = fract(p * vec2(0.1031, 0.1130));
    let r = q + dot(q, q.yx + 33.33);
    return fract((r.x + r.y) * (r.x * 7.13 + r.y));
}

fn noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let s = f * f * (3.0 - 2.0 * f);
    let near = mix(hash(i), hash(i + vec2(1.0, 0.0)), s.x);
    let far = mix(hash(i + vec2(0.0, 1.0)), hash(i + vec2(1.0, 1.0)), s.x);
    return mix(near, far, s.y);
}

fn rough(p: vec2<f32>) -> f32 {
    return 0.55 * noise(p * 2.3) + 0.3 * noise(p * 5.9) + 0.15 * noise(p * 14.0);
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let here = vec2(in.world_position.x, -in.world_position.z);
    let time = circuit.time.x;
    // Only how bright the traces are comes from the picture. Their colour is
    // the Runner's own.
    let lit = textureSample(traces, traces_sampler, in.uv * circuit.part.xy + circuit.part.zw).rgb;
    let line = max(lit.r, max(lit.g, lit.b));
    let trace = circuit.accent.rgb * line;

    // Power spreads from every card, in little beats.
    var power = 0.0;
    for (var i = 0; i < 24; i++) {
        let card = circuit.cards[i];
        let away = distance(here, card.xy);
        let beat = 0.85 + 0.15 * sin(time * 2.2 - away * 5.0 + f32(i));
        power += card.z * beat * exp(-away * away * 0.42);
    }
    power = min(power, 1.4);
    var light = trace * (0.12 + power * 5.0) + circuit.accent.rgb * power * 0.012;

    // On the Runner's turn light keeps running out along the traces from the
    // dial, unevenly, as data does.
    let run = distance(here, vec2(5.0, -2.9)) + 1.3 * noise(here * 0.8);
    let pulse = pow(fract(run * 0.30 - time * 0.34), 7.0)
        + 0.6 * pow(fract(run * 0.47 - time * 0.21 + 0.4), 12.0);
    light += trace * circuit.time.y * (0.9 + 9.0 * pulse);
    light += circuit.accent.rgb * circuit.time.y * 0.012 * pulse;

    // Waves light the traces they pass over.
    for (var i = 0; i < 8; i++) {
        let wave = circuit.waves[i];
        let behind = wave.z - distance(here, wave.xy);
        let front = exp(-behind * behind * 14.0) + 0.35 * step(0.0, behind) * exp(-behind * 1.6);
        light += circuit.wave_colours[i].rgb * wave.w * front * (line * 9.0 + 0.02);
    }

    // Burnt parts are dead and black, with embers around the edge.
    var burnt = 0.0;
    var embers = 0.0;
    let edge = rough(here * 1.4 + 7.0);
    for (var i = 0; i < 8; i++) {
        let burn = circuit.burns[i];
        if burn.z <= 0.0 {
            continue;
        }
        let depth = burn.z * (0.45 + 1.1 * edge) - distance(here, burn.xy);
        burnt = max(burnt, smoothstep(0.0, 0.16, depth));
        let glowing = smoothstep(-0.02, 0.03, depth) * (1.0 - smoothstep(0.03, 0.10, depth));
        let flicker = 0.4 + 0.6 * noise(here * 9.0 + vec2(time * 0.7, -time * 0.5));
        embers += glowing * flicker * (0.35 + 6.0 * burn.w);
    }
    light *= 1.0 - burnt;
    light += vec3(1.0, 0.17, 0.02) * embers;

    // Searchlights, with a harder rim, as from a drone.
    for (var i = 0; i < 4; i++) {
        let beam = circuit.beams[i];
        // It comes in at a slant, so its pool of light is drawn out.
        let away = length((here - beam.xy) * vec2(0.82, 1.15));
        let pool = 1.0 - smoothstep(0.25, 0.78, away);
        let middle = exp(-away * away * 9.0);
        let grain = 0.55 + 0.9 * rough(here * 3.0);
        light += circuit.searchlight.rgb * beam.z
            * (pool * (0.05 * grain + line * 1.6) + middle * 0.11 * grain);
    }
    return vec4(light, burnt * 0.93);
}
