// The net between the two sides: threads of light that never stop moving. What
// happens in the game goes through it as a wave.
import bevy_pbr::render::forward_io::VertexOutput;
import bevy_pbr::render::mesh_view_bindings::globals;

struct Net {
    runner: vec4<f32>,
    corp: vec4<f32>,
    // How awake the Runner and the Corp are, and how dark a run makes it.
    power: vec4<f32>,
    // The colour of the last wave, and how many seconds ago it began.
    wave: vec4<f32>,
    // Where it began.
    origin: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> net: Net;

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let x = in.world_position.x;
    // Above the net, towards the Corp.
    let y = (0.5 - in.uv.y) * 1.6;
    let time = globals.time;
    let ahead = abs(x - net.origin.x) - net.wave.w * 9.0;
    let wave = exp(-ahead * ahead * 1.6) * exp(-net.wave.w * 1.4);

    var light = vec3(0.0);
    for (var i = 0; i < 18; i++) {
        let n = f32(i);
        let one = fract(n * 0.6180);
        let two = fract(n * 0.7549);
        let swell = 0.45 + 0.55 * abs(sin(x * 0.28 + n + time * 0.10));
        let bend = sin(x * (0.25 + 0.55 * one) + n * 2.1 + time * (0.25 + 0.5 * two))
            + 0.4 * sin(x * (1.1 + 0.9 * two) - n + time * (0.5 + 0.4 * one));
        let off = y - (two - 0.5) * 0.10 - bend * swell * (0.04 + 0.13 * one) * (1.0 + 2.2 * wave);
        let thin = 0.0045 + 0.004 * two;
        let line = thin * thin / (off * off + thin * thin);
        let side = select(net.runner.rgb, net.corp.rgb, one > 0.5);
        // Brighter bits run along each thread, both ways.
        let way = select(-1.0, 1.0, two > 0.5);
        let bit = pow(0.5 + 0.5 * sin(x * (1.5 + one) + way * time * (1.6 + 2.0 * one) + n * 5.0), 18.0);
        light += mix(side, vec3(1.0), 0.45) * line * (0.30 + 1.3 * bit);
    }
    let awake = 0.55 + 0.45 * max(net.power.x, net.power.y);
    let core = exp(-abs(y) * 9.0) * 0.45 + exp(-abs(y) * 60.0) * 0.5;
    let side = mix(net.runner.rgb, net.corp.rgb, smoothstep(-0.12, 0.12, y));
    light += mix(side, vec3(1.0, 0.96, 0.86), exp(-abs(y) * 22.0)) * core;
    light *= awake * (1.0 - 0.45 * net.power.z);
    light += net.wave.rgb * wave * exp(-abs(y) * 7.0) * 1.3;
    let edge = 1.0 - smoothstep(0.6, 0.8, abs(y));
    // No alpha: it only adds light to what is under it.
    return vec4(light * edge, 0.0);
}
