// A line through evenly spaced points, with light under it, drawn from left to
// right.
import bevy_ui_render::ui_vertex_output::UiVertexOutput;

struct Line {
    colour: vec4<f32>,
    // How wide the line's own part of the node is, how high, how many points
    // there are, and how much of it is drawn. Sizes are before scaling.
    shape: vec4<f32>,
    // How much light there is under it.
    under: vec4<f32>,
    // Where every point is, from 0 at the bottom to 1.
    points: array<vec4<f32>, 16>,
}

@group(1) @binding(0) var<uniform> line: Line;

// Half of how thick it is.
const THICK: f32 = 3.0;
const GLOW: f32 = 15.0;

fn height(number: i32) -> f32 {
    return line.points[number / 4][number % 4];
}

@fragment
fn fragment(in: UiVertexOutput) -> @location(0) vec4<f32> {
    // The rest of the node is room for the glow.
    let own = line.shape.xy;
    let last = i32(line.shape.z) - 1;
    let apart = own.x / f32(last);
    // Everything here is in units before scaling, counted from the bottom left.
    let scale = in.size.y / (own.y + 2.0 * GLOW);
    let p = vec2(in.uv.x * in.size.x, (1.0 - in.uv.y) * in.size.y) / scale - GLOW;
    let drawn = own.x * line.shape.w;

    // How far it is to the nearest part that has been drawn.
    let here = i32(floor(p.x / apart));
    let reach = i32(ceil((GLOW + THICK) / apart));
    var away = 1000.0;
    var under = -1000.0;
    for (var i = max(here - reach, 0); i <= min(here + reach, last - 1); i++) {
        let a = vec2(f32(i) * apart, height(i) * own.y);
        var b = vec2(f32(i + 1) * apart, height(i + 1) * own.y);
        if a.x > drawn {
            break;
        }
        if b.x > drawn {
            b = mix(a, b, (drawn - a.x) / apart);
        }
        let along = clamp(dot(p - a, b - a) / max(dot(b - a, b - a), 0.0001), 0.0, 1.0);
        away = min(away, distance(p, a + (b - a) * along));
        if p.x >= a.x && p.x < b.x {
            under = mix(a.y, b.y, (p.x - a.x) / max(b.x - a.x, 0.0001));
        }
    }

    let stroke = clamp((THICK - away) * scale + 0.5, 0.0, 1.0);
    let near = clamp(1.0 - (away - THICK) / (GLOW - THICK), 0.0, 1.0);
    let glow = near * near * 0.4;
    let area = step(0.0, p.y) * step(p.y, under) * mix(0.10, 0.34, clamp(p.y / own.y, 0.0, 1.0)) * line.under.x;
    return vec4(line.colour.rgb, max(stroke, max(glow, area)));
}
