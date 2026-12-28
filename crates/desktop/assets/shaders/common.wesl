// What several of the others need.

fn random(seed: vec2<f32>) -> f32 {
    let p = fract(seed * vec2(0.1031, 0.1130) + 0.071);
    let q = p + dot(p, p.yx + 33.33);
    return fract((q.x + q.y) * q.x * 7.13);
}

// Puts a colour over what is there already.
fn over(under: vec4<f32>, colour: vec3<f32>, alpha: f32) -> vec4<f32> {
    let a = clamp(alpha, 0.0, 1.0);
    return under * (1.0 - a) + vec4(colour * a, a);
}
