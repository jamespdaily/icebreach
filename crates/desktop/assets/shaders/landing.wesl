// The light a card throws out from under it as it comes down: a flash around its
// edge, a wave in its shape, and sparks that fly ahead of that.
import bevy_pbr::render::forward_io::VertexOutput;
import package::shaders::common::{TURN, beyond_box, over, random};

struct Wave {
    colour: vec4<f32>,
    // How much of its time is over, how hard the card came down, how far it can get,
    // and a number of its own.
    shape: vec4<f32>,
    // How wide and how tall the card is.
    size: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> wave: Wave;

// How many sparks could fly.
const SPARKS: f32 = 46.0;

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let time = wave.shape.x;
    let force = wave.shape.y;
    let reach = wave.shape.z;
    // From the middle of the card.
    let p = (in.uv - 0.5) * (wave.size.xy + 2.0 * reach);
    let away = beyond_box(p, wave.size.xy, 0.045);
    let left = 1.0 - time;
    let hot = mix(wave.colour.rgb, vec3(1.0), 0.8);

    // The wave slows down as it gets weaker.
    let far = reach / 1.3 * (0.30 + 0.70 * force) * (1.0 - left * left * left);
    let thick = mix(0.22, 0.08, time);
    let behind = far - away;
    let front = 1.0 - smoothstep(0.0, 0.018, -behind);
    let ring = front * exp(-max(behind, 0.0) / thick) * sqrt(left);
    let fill = front * step(0.0, away) * 0.28 * left * left;
    var light = over(vec4(0.0), wave.colour.rgb, fill * force);
    light = over(light, mix(wave.colour.rgb, hot, left), ring * (0.55 + 0.45 * force));

    let flash = exp(-max(away, 0.0) * 9.0) * pow(left, 5.0);
    light = over(light, hot, flash * force);

    let turn = atan2(p.y, p.x) / TURN + 0.5;
    let cell = floor(turn * SPARKS);
    let own = random(vec2(cell, wave.shape.w * 7.0 + 3.0));
    let other = random(vec2(wave.shape.w * 5.0 + 1.0, cell + 0.5));
    let beside = abs(fract(turn * SPARKS) - 0.5);
    let head = far * (0.7 + 0.75 * own);
    let tail = 0.05 + 0.20 * other * left;
    let along = (head - away) / tail;
    let within = step(0.0, along) * step(along, 1.0) * step(0.0, away) * step(0.45, other);
    let spark = within * (1.0 - along) * (1.0 - smoothstep(0.10, 0.26, beside)) * left;
    light = over(light, hot, spark * force);
    return light;
}
