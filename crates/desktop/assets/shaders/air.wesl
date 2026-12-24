// What drifts in front of a place: traffic over the Corp's city, embers over
// the Runner's.
import bevy_pbr::render::forward_io::VertexOutput;
import bevy_pbr::render::mesh_view_bindings::globals;

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> colour: vec4<f32>;
// Which kind it is: 0 for traffic, 1 for embers.
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var<uniform> kind: vec4<f32>;

fn hash(p: vec2<f32>) -> f32 {
    var q = fract(vec3(p.xyx) * 0.1031);
    q += dot(q, q.yzx + 33.33);
    return fract((q.x + q.y) * q.z);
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

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let p = vec2(in.world_position.x, -in.world_position.z);
    let light = select(traffic(p, globals.time), embers(p, globals.time), kind.x > 0.5);
    return vec4(colour.rgb * colour.w * light, 0.0);
}
