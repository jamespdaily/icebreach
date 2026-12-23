// Light running through the etching in the Corp's glass on the Corp's turn.
import bevy_pbr::render::forward_io::VertexOutput;
import bevy_pbr::render::mesh_view_bindings::globals;

struct Etched {
    runner: vec4<f32>,
    corp: vec4<f32>,
    power: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> sides: Etched;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var etching: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var etching_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(3) var<uniform> part: vec4<f32>;

// A band of light with a long tail behind it, for a place in it from 0 to 1.
fn band(place: f32, tail: f32) -> f32 {
    return pow(place, tail) * (1.0 - smoothstep(0.95, 1.0, place));
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let here = vec2(in.world_position.x, -in.world_position.z);
    let time = globals.time;
    let etched = textureSample(etching, etching_sampler, in.uv * part.xy + part.zw).rgb;
    let line = max(etched.r, max(etched.g, etched.b));
    // Rings of light go out from the middle of the Corp's mark.
    let away = distance(here, vec2(1.9, 2.16));
    let ring = band(fract(away * 0.17 - time * 0.22), 9.0);
    // And a slower scan goes across the whole glass.
    let scan = band(fract(here.x * 0.075 + here.y * 0.03 - time * 0.11), 30.0);
    let light = line * (0.35 + 2.6 * ring + 2.0 * scan) + 0.010 * ring + 0.012 * scan;
    // No alpha: it only adds light to what is under it.
    return vec4(sides.corp.rgb * light * sides.power.y, 0.0);
}
