// A picture in a hexagon that stands on its point, like the identities on the
// table.
import bevy_ui_render::ui_vertex_output::UiVertexOutput;

struct Frame {
    colour: vec4<f32>,
    // How far it reaches in pixels before scaling, how thick its frame is as a
    // part of that, how strongly it glows, and how bright the picture is.
    shape: vec4<f32>,
}

@group(1) @binding(0) var<uniform> frame: Frame;
@group(1) @binding(1) var picture: texture_2d<f32>;
@group(1) @binding(2) var pictured: sampler;

@fragment
fn fragment(in: UiVertexOutput) -> @location(0) vec4<f32> {
    // Its node is twice as wide as the hexagon, to leave room for the glow.
    let reach = in.size.x * 0.25;
    let p = (in.uv - 0.5) * in.size;
    let q = abs(p);
    let outside = max(q.x, q.x * 0.5 + q.y * 0.8660254) - reach * 0.8660254;
    let thick = max(reach * frame.shape.y, 1.5);

    let inside = clamp(0.5 - outside, 0.0, 1.0);
    let middle = clamp(0.5 - outside - thick, 0.0, 1.0);
    let art = textureSample(picture, pictured, p / reach * 0.5 + 0.5).rgb * frame.shape.w;
    let shown = mix(frame.colour.rgb, art, middle);

    let away = clamp(1.0 - outside / (reach * 0.6), 0.0, 1.0);
    let glow = away * away * frame.shape.z;
    return vec4(mix(frame.colour.rgb, shown, inside), mix(glow, 1.0, inside));
}
