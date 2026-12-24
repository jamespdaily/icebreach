// What moves in the air of a place: lights over a city, embers, smoke, petals
// or rain. Light has no alpha, so it is only added.
import bevy_pbr::render::forward_io::VertexOutput;
import bevy_pbr::render::mesh_view_bindings::globals;

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> colour: vec4<f32>;
// Which weather it is: 0 for traffic, 1 for embers, 2 for embers and smoke, 3
// for petals, 4 for rain.
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var<uniform> kind: vec4<f32>;

fn hash(p: vec2<f32>) -> f32 {
    var q = fract(vec3(p.xyx) * 0.1031);
    q += dot(q, q.yzx + 33.33);
    return fract((q.x + q.y) * q.z);
}

fn noise(p: vec2<f32>) -> f32 {
    let cell = floor(p);
    let f = smoothstep(vec2(0.0), vec2(1.0), p - cell);
    let below = mix(hash(cell), hash(cell + vec2(1.0, 0.0)), f.x);
    let above = mix(hash(cell + vec2(0.0, 1.0)), hash(cell + vec2(1.0, 1.0)), f.x);
    return mix(below, above, f.y);
}

fn traffic(p: vec2<f32>, time: f32) -> f32 {
    var light = 0.0;
    for (var i = 0; i < 4; i++) {
        let n = f32(i);
        let way = select(-1.0, 1.0, i % 2 == 0);
        let route = 1.05 + n * 0.62 + p.x * (0.012 * way + 0.01 * n);
        let x = (p.x + way * time * (0.16 + 0.05 * n)) * 3.2;
        let car = floor(x);
        let there = step(0.80, hash(vec2(car, n * 17.0)));
        let off = vec2((fract(x) - 0.5) / 0.16, (p.y - route - 0.04 * hash(vec2(car, n))) / 0.009);
        light += there * exp(-dot(off, off));
    }
    return light;
}

fn embers(p: vec2<f32>, time: f32) -> f32 {
    var light = 0.0;
    for (var i = 0; i < 3; i++) {
        let n = f32(i);
        let size = 1.1 + 0.5 * n;
        let q = vec2(p.x + 0.25 * sin(time * 0.3 + p.y * 1.3 + n), p.y - time * (0.10 + 0.05 * n)) * size;
        let cell = floor(q);
        let own = hash(cell + n * 31.0);
        let spot = 0.2 + 0.6 * vec2(hash(cell + 3.0), hash(cell + 8.0));
        let off = (q - cell - spot) / (0.012 + 0.014 * own);
        let beat = 0.4 + 0.6 * sin(time * (1.0 + 3.0 * own) + own * 40.0);
        light += step(0.45, own) * max(beat, 0.0) * exp(-dot(off, off));
    }
    return light;
}

// How thick the smoke is that rises from `fire`.
fn plume(p: vec2<f32>, fire: vec2<f32>, time: f32) -> f32 {
    let up = (p.y - fire.y) / 1.75;
    if up < 0.0 || up > 1.0 {
        return 0.0;
    }
    let bend = 0.55 * up * up + 0.10 * up * sin(time * 0.5 + up * 5.0 + fire.x);
    let across = (p.x - fire.x - bend) / (0.07 + 0.26 * up);
    let rising = vec2(p.x * 3.4, p.y * 3.4 - time * 0.75);
    let torn = 0.65 * noise(rising) + 0.35 * noise(rising * 2.3 + 9.0);
    let body = 1.0 - smoothstep(0.25, 1.0, abs(across) + 0.9 * (torn - 0.45));
    return body * smoothstep(0.0, 0.10, up) * (1.0 - smoothstep(0.45, 1.0, up));
}

// Each petal turns over as it falls.
fn petals(p: vec2<f32>, time: f32) -> vec4<f32> {
    var out = vec4(0.0);
    for (var i = 0; i < 3; i++) {
        let n = f32(i);
        let size = 1.0 + 0.45 * n;
        let q = vec2(p.x + time * (0.16 + 0.04 * n) + 0.12 * sin(p.y * 2.0 + time * 0.6 + n), p.y + time * (0.13 + 0.05 * n)) * size + n * 7.3;
        let cell = floor(q);
        let own = hash(cell + n * 31.0);
        let spot = 0.25 + 0.5 * vec2(hash(cell + 3.0), hash(cell + 8.0));
        let turn = time * (0.5 + own) + own * 40.0;
        let away = q - cell - spot;
        let along = vec2(away.x * cos(turn) + away.y * sin(turn), away.y * cos(turn) - away.x * sin(turn));
        let open = 0.25 + 0.75 * abs(sin(time * (0.7 + own) + own * 20.0));
        let off = along / (vec2(0.056, 0.030 * open) * (0.7 + 0.6 * own));
        let there = step(0.55, own) * (1.0 - smoothstep(0.75, 1.0, length(off))) * 0.9;
        let tint = mix(vec3(0.75, 0.10, 0.16), vec3(1.0, 0.62, 0.55), hash(cell + 5.0));
        out = out * (1.0 - there) + vec4(tint * there, there);
    }
    return out;
}

fn rain(p: vec2<f32>, time: f32) -> f32 {
    var light = 0.0;
    for (var i = 0; i < 3; i++) {
        let n = f32(i);
        let lane = (p.x - p.y * 0.22) * (6.0 - n) + n * 0.37;
        let own = hash(vec2(floor(lane), n * 13.0));
        let fall = p.y * (0.55 + 0.1 * n) + time * (2.0 + 1.2 * own) + own * 20.0;
        let there = step(0.62, hash(vec2(floor(lane), floor(fall) + n * 50.0)));
        let drop = fract(fall);
        let streak = smoothstep(0.0, 0.03, drop) * (1.0 - smoothstep(0.03, 0.20, drop));
        let off = (fract(lane) - 0.5) / 0.035;
        light += there * streak * exp(-off * off) * (0.5 - 0.1 * n);
    }
    return light;
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let p = vec2(in.world_position.x, -in.world_position.z);
    let time = globals.time;
    let light = colour.rgb * colour.w;
    if kind.x > 3.5 {
        return vec4(vec3(0.55, 0.80, 1.0) * rain(p, time), 0.0);
    }
    if kind.x > 2.5 {
        return petals(p, time);
    }
    if kind.x > 0.5 {
        var out = vec4(light * embers(p, time), 0.0);
        if kind.x > 1.5 {
            // The fires painted in the slums, and the corner of the billboard.
            let thick = 0.55 * saturate(plume(p, vec2(-5.05, -2.15), time)
                + plume(p, vec2(0.72, -2.05), time)
                + 0.8 * plume(p, vec2(6.15, -2.15), time));
            out = vec4(out.rgb + vec3(0.09, 0.012, 0.12) * thick, thick);
        }
        return out;
    }
    return vec4(light * traffic(p, time), 0.0);
}
