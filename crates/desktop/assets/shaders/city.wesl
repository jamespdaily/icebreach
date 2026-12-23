// The city at night, far below the table: blocks of lit windows, traffic in
// the streets between them, and haze that takes the colours of both sides.
import bevy_pbr::render::forward_io::VertexOutput;
import bevy_pbr::render::mesh_view_bindings::globals;

struct Sides {
    runner: vec4<f32>,
    corp: vec4<f32>,
    // How awake the Runner and the Corp are, and how dark a run makes it.
    power: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> sides: Sides;

fn hash(p: vec2<f32>) -> f32 {
    var q = fract(vec3(p.xyx) * 0.1031);
    q += dot(q, q.yzx + 33.33);
    return fract((q.x + q.y) * q.z);
}

fn noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let s = f * f * (3.0 - 2.0 * f);
    let near = mix(hash(i), hash(i + vec2(1.0, 0.0)), s.x);
    let far = mix(hash(i + vec2(0.0, 1.0)), hash(i + vec2(1.0, 1.0)), s.x);
    return mix(near, far, s.y);
}

fn haze(p: vec2<f32>) -> f32 {
    return 0.5 * noise(p) + 0.3 * noise(p * 2.1 + 5.0) + 0.2 * noise(p * 4.3 + 11.0);
}

// Cars along a street: how far along it, how far beside its middle.
fn cars(along: f32, beside: f32, street: f32, time: f32) -> vec3<f32> {
    var light = vec3(0.0);
    for (var way = -1.0; way < 2.0; way += 2.0) {
        let speed = 0.25 + 0.3 * hash(vec2(street, way));
        let x = (along + way * time * speed) * 5.0;
        let car = floor(x);
        if hash(vec2(car, street * 3.0 + way)) < 0.74 {
            continue;
        }
        // Each is a short streak.
        let off = vec2((fract(x) - 0.5) * 0.2 / 0.045, (beside - way * 0.03) / 0.02);
        let glow = exp(-dot(off, off));
        // White ahead of the cars that come, red behind those that go.
        light += glow * select(vec3(1.0, 0.10, 0.04), vec3(1.0, 0.80, 0.55), way > 0.0);
    }
    return light;
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let here = vec2(in.world_position.x, -in.world_position.z);
    let time = globals.time;
    // The streets do not run along the table's edges.
    let p = vec2(here.x * 0.94 - here.y * 0.34, here.x * 0.34 + here.y * 0.94) * 1.6;
    let block = floor(p);
    let inside = p - block;

    let wide = 0.10;
    let beside = min(inside, 1.0 - inside);
    let street = 1.0 - smoothstep(wide * 0.6, wide, min(beside.x, beside.y));

    // Windows, in rows, on roofs of different heights.
    let tall = hash(block + 3.0);
    let cell = floor(p * vec2(11.0, 8.0));
    let pane = abs(fract(p * vec2(11.0, 8.0)) - 0.5);
    let lit = step(0.80 - 0.18 * tall, hash(cell));
    let flicker = 0.75 + 0.25 * sin(time * (0.3 + hash(cell + 9.0)) + 40.0 * hash(cell + 2.0));
    let window = lit * flicker * (1.0 - smoothstep(0.16, 0.42, max(pane.x, pane.y)));
    let warm = mix(vec3(1.0, 0.62, 0.30), vec3(0.45, 0.70, 1.0), step(0.55, hash(block)));

    var light = warm * window * (1.0 - street) * (0.04 + 0.16 * tall * tall);
    light += vec3(0.9, 0.55, 0.30) * street * 0.012;
    let across = floor(p + 0.5);
    light += cars(p.x, p.y - across.y, across.y, time) * 0.5;
    light += cars(p.y, p.x - across.x, across.x + 50.0, time) * 0.5;

    // Haze drifts over it.
    let cloud = haze(here * 0.33 + vec2(time * 0.02, time * 0.012));
    light *= 1.0 - 0.8 * smoothstep(0.30, 0.66, cloud);

    // Each half lies in its side's light, brighter on that side's turn, and
    // most of all just beyond the edge of the table.
    let far = smoothstep(-1.2, 1.2, here.y);
    let runner = sides.runner.rgb * (0.10 + 0.90 * sides.power.x) * (1.0 - far);
    let corp = sides.corp.rgb * (0.10 + 0.90 * sides.power.y) * far;
    let edge = max(abs(here - vec2(0.0, 0.15)) - vec2(6.25, 4.2), vec2(0.0));
    let spill = exp(-length(edge) * 1.7);
    light += (runner + corp) * (0.010 + 0.06 * cloud * cloud + 0.14 * spill);
    light += vec3(0.0015, 0.002, 0.006);
    return vec4(light * (1.0 - 0.6 * sides.power.z), 1.0);
}
