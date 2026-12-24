// One layer of the place behind the cards. It goes quiet on the other side's
// turn, and its lights flicker.
import bevy_pbr::render::forward_io::VertexOutput;
import bevy_pbr::render::mesh_view_bindings::globals;

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var picture: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var picture_sampler: sampler;
// How bright it is, how colourful, and how much its lights flicker.
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var<uniform> tone: vec4<f32>;

fn hash(p: vec2<f32>) -> f32 {
    var q = fract(vec3(p.xyx) * 0.1031);
    q += dot(q, q.yzx + 33.33);
    return fract((q.x + q.y) * q.z);
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let painted = textureSample(picture, picture_sampler, in.uv);
    var light = painted.rgb;
    // About a window at a time. Only what is brighter than its surroundings can
    // go out, so not the sky.
    let window = floor(in.uv * vec2(420.0, 90.0));
    let slow = sin(globals.time * (0.15 + 0.5 * hash(window)) + 60.0 * hash(window + 7.0));
    let around = textureSampleBias(picture, picture_sampler, in.uv, 2.5);
    let more = light - around.rgb / max(around.a, 0.05);
    let lit = smoothstep(0.10, 0.30, max(more.r, max(more.g, more.b)));
    light *= 1.0 - tone.z * lit * smoothstep(0.55, 0.9, slow);
    let grey = vec3(dot(light, vec3(0.2126, 0.7152, 0.0722)));
    return vec4(mix(grey, light, tone.y) * tone.x, painted.a);
}
