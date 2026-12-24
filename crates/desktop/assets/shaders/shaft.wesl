// The light that holds a server up out of the net. A run climbs it in the
// Runner's colour.
import bevy_pbr::render::forward_io::VertexOutput;
import bevy_pbr::render::mesh_view_bindings::globals;

struct Shaft {
    // The Corp's colour, and how bright it is.
    rest: vec4<f32>,
    // The Runner's, and how far up the run has got, from 0 to 1.
    run: vec4<f32>,
    // The colour of its edges, if it can be picked, and how bright they are.
    edge: vec4<f32>,
    // How narrow it is at the net, and a number of its own.
    shape: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> shaft: Shaft;

fn hash(p: vec2<f32>) -> f32 {
    var q = fract(vec3(p.xyx) * 0.1031);
    q += dot(q, q.yzx + 33.33);
    return fract((q.x + q.y) * q.z);
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    // At its edges, this can be a little outside of the picture.
    let down = saturate(in.uv.y);
    let wide = mix(0.96, shaft.shape.x, down);
    let across = (in.uv.x * 2.0 - 1.0) / wide;
    let time = globals.time;
    let inside = 1.0 - smoothstep(0.97, 1.0, abs(across));
    // It melts into the net below and into nothing above.
    let ends = (1.0 - smoothstep(0.95, 1.0, down)) * smoothstep(0.0, 0.05, down);

    let up = 1.0 - down;
    let climbed = shaft.run.w;
    let hot = (1.0 - smoothstep(climbed - 0.05, climbed, up)) * step(0.001, climbed);
    // White-hot where it comes out of the net.
    let heat = mix(shaft.run.rgb * 1.1, vec3(1.0, 0.72, 0.42), pow(down, 3.0) * 0.8);
    let colour = mix(shaft.rest.rgb * shaft.rest.w, heat, hot);

    let fill = 0.05 + 0.30 * pow(down, 1.6);
    var light = colour * mix(fill, 0.22 + 0.85 * pow(down, 2.2), hot) * inside;
    // Data rises through it, and races while a run is on.
    let lane = floor((across * 0.5 + 0.5) * 22.0);
    let own = hash(vec2(lane, shaft.shape.y));
    let speed = (0.05 + 0.13 * own) * (1.0 + 5.0 * hot);
    let along = fract(down * (0.7 + own) + time * speed + own * 9.0);
    let beside = abs(fract((across * 0.5 + 0.5) * 22.0) - 0.5);
    let streak = smoothstep(0.90, 0.905, along) * (1.0 - smoothstep(0.905, 1.0, along))
        * (1.0 - smoothstep(0.06, 0.16, beside));
    light += mix(colour, vec3(dot(colour, vec3(0.4))), 0.5) * streak * inside * (0.8 + 1.6 * hot);

    let rim = (abs(across) - 0.985) / 0.012;
    let line = exp(-rim * rim);
    light += (colour * (0.25 + 0.75 * down) + shaft.edge.rgb * shaft.edge.w) * line;
    light += shaft.edge.rgb * shaft.edge.w * 0.10 * inside * (0.3 + 0.7 * down);
    return vec4(light * ends, 0.0);
}
