// SPDX-License-Identifier: GPL-3.0-only

// An open sheet of light attached to the edge. Every contour follows the fingers.
@fragment
fn fs_main(in: RuneShaderIn) -> @location(0) vec4<f32> {
    let params = u_rune.params[0];
    let tension = min(params.x, 1.0);
    let x = 1.0 - in.uv.x;
    let y = in.uv.y * 2.0 - 1.0;
    let reach = 0.30 + 0.50 * tension;
    let t = y / reach;
    let falloff = exp(-3.8 * t * t);
    let bow = params.y * falloff;
    let distance = abs(x - bow);
    let ready = step(1.0, tension);
    let rim = exp(-distance * 85.0);
    let light = exp(-distance * 13.0);
    let wash = exp(-x * 4.8);
    let fade = exp(-2.8 * t * t) * (1.0 - smoothstep(0.75, 1.0, abs(y)));
    let intensity = tension * fade * (0.72 + 0.28 * ready);
    let tint = rune_linear_to_srgb(u_rune.params[1].rgb);
    let spectrum = mix(vec3<f32>(0.32, 0.86, 1.0), vec3<f32>(0.90, 0.44, 1.0),
        smoothstep(-0.38, 0.38, y + 0.35 * (x - bow)));
    let hue = mix(spectrum, tint, 0.42);
    let highlight = vec3<f32>(0.24 * light + 0.45 * rim + 0.19 * ready);
    let color = mix(hue * 0.74, hue + highlight, params.z);
    let alpha = intensity * (params.w * (wash + light) + rim * 0.65);
    return rune_from_srgb(vec4<f32>(color, alpha));
}
