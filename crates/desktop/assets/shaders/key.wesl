// A key that comes to a point at both ends, or is cut another way, lit from above.
import bevy_ui_render::ui_vertex_output::UiVertexOutput;

struct Face {
    top: vec4<f32>,
    bottom: vec4<f32>,
    edge: vec4<f32>,
    // How strongly it glows, how much of its node's height is the key, and how
    // much its upper half shines. Then how it is cut: 0 to a point at both ends,
    // 1 straight at its left and slanting at its right, -1 the other way round,
    // and 2 straight at both.
    shape: vec4<f32>,
}

@group(1) @binding(0) var<uniform> face: Face;

// How far each end slopes in over half the key's height.
const SLOPE: f32 = 0.72;

@fragment
fn fragment(in: UiVertexOutput) -> @location(0) vec4<f32> {
    let half = in.size * 0.5;
    let p = (in.uv - 0.5) * in.size;
    let q = abs(p);
    let tall = half.y * face.shape.y;
    let spare = half.y - tall;
    let wide = half.x - spare;
    var ends = (q.x + q.y * SLOPE - wide) / length(vec2(1.0, SLOPE));
    let cut = face.shape.w;
    if cut > 1.5 {
        ends = q.x - wide;
    } else if cut != 0.0 {
        let along = p.x * cut;
        let slant = (along + (p.y + tall) * SLOPE - wide) / length(vec2(1.0, SLOPE));
        ends = max(slant, -along - wide);
    }
    let outside = max(ends, q.y - tall);
    let thick = max(tall * 0.065, 1.0);

    let inside = clamp(0.5 - outside, 0.0, 1.0);
    let middle = clamp(0.5 - outside - thick, 0.0, 1.0);
    let down = clamp(p.y / tall * 0.5 + 0.5, 0.0, 1.0);
    let sheen = (1.0 - smoothstep(-0.26, -0.2, p.y / tall)) * middle * face.shape.z;
    let body = mix(face.top, face.bottom, down);
    let key = mix(face.edge, vec4(body.rgb + sheen, body.a), middle);

    let away = clamp(1.0 - outside / spare, 0.0, 1.0);
    let glow = away * away * face.shape.x;
    return vec4(mix(face.top.rgb, key.rgb, inside), mix(glow, key.a, inside));
}
