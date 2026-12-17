// SPDX-License-Identifier: GPL-3.0-only

// Coordinates are in ring radii. The extra margin lets light fall off into the sidebar.
@fragment
fn fs_main(in: RuneShaderIn) -> @location(0) vec4<f32> {
    let params = u_rune.params[0];
    let pull = params.x;
    let p = (in.uv * 2.0 - 1.0) * params.y;
    let r = length(p);
    let angle = atan2(p.x, -p.y);
    let phase = params.w * (pull * 3.8 + u_rune.time * 1.6);
    let arc = fract(angle / 6.2831853 + 1.0);
    let start = smoothstep(0.0, min(0.07, 1.0 - pull + 0.001), arc);
    let sweep = max(step(1.0, pull), start * (1.0 - smoothstep(pull, pull + 0.012, arc)));
    let ready = step(1.0, pull);

    // Two crossing wave fronts tighten toward the leading edge of the sweep.
    let twist = angle - phase + 2.4 * r;
    let wave = sin(3.0 * angle - phase) * 0.085 + sin(2.0 * twist) * 0.10;
    let d = abs(r - 0.88 - wave);
    let e = abs(r - 0.83 + wave + 0.12 * cos(twist));
    let strands = exp(-32.0 * d) + 0.7 * exp(-40.0 * e);
    let rim = exp(-24.0 * abs(r - 0.92));
    let halo = exp(-5.5 * d) + 0.6 * exp(-6.0 * e);
    let head = length(p - 0.92 * vec2<f32>(sin(pull * 6.2831853), -cos(pull * 6.2831853)));
    let spark = exp(-10.0 * head) * (1.0 - ready);
    let spiral = sin(2.0 * angle - phase + r * 10.0);
    let core = exp(-r * (9.0 - ready * (3.0 + 2.5 * spiral))) * (pull + ready);
    let strength = 0.16 + 0.84 * sweep;
    let light = (strands + rim * 0.6) * strength + 1.8 * spark + core;
    let opacity = light + halo * (0.12 + strength * 0.32) * mix(0.52, 1.0, params.z);
    let tint = rune_linear_to_srgb(u_rune.params[1].rgb);
    let prism = vec3<f32>(0.56) + 0.42 * cos(vec3<f32>(twist) + vec3<f32>(2.0, 0.0, 0.9));
    let hue = mix(prism, tint, 0.32);
    let daylight = vec3<f32>(hue.r * 0.86, hue.g * 0.67, 0.82 + 0.16 * hue.b);
    let color = mix(daylight, hue + vec3<f32>(light * 0.64), params.z);
    return rune_from_srgb(vec4<f32>(color, opacity * smoothstep(0.0, 0.25, pull)));
}
