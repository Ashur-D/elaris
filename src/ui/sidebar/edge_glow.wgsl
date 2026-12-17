// SPDX-License-Identifier: GPL-3.0-only

@fragment
fn fs_main(in: RuneShaderIn) -> @location(0) vec4<f32> {
    let gesture = u_rune.params[0];
    let style = u_rune.params[1];
    let size = u_rune.size;
    let pixel = in.uv * size;
    // Positive x goes into the sidebar on either side of the window.
    let side = gesture.w;
    let seam = select(size.x - gesture.x, gesture.x, side > 0.0);
    let x = (seam - pixel.x) * side;
    let y = pixel.y - (size.y + style.z) * 0.5;
    let reach = min(style.x, (size.y - style.z) * 0.45);
    let pull = gesture.y;
    let tension = min(1.0, pull / style.w);
    let pop = max(0.0, gesture.z) * tension;
    let radius = style.y * pop;
    if (x < -2.0 || x > pull + 5.0 * style.y || abs(y) > reach) {
        return rune_sample(in.uv);
    }

    // Pull the seam inward, relaxing the centre as the drop pinches off.
    let t = y / reach;
    let weight = pow(max(0.0, 1.0 - t * t), 4.0);
    let bow = pull * weight * (1.0 - 0.38 * pop);
    let d = x - bow;
    // Stretch only the first two points of page background. Leave text and controls intact.
    let page_x = max(d, -0.5 + (d + 0.5) * 1.5 / (bow + 1.5));
    let sidebar_x = x - bow * (1.0 - smoothstep(0.0, 3.5 * style.y, d));
    let sample_x = select(page_x, sidebar_x, d > 0.0);
    let uv = in.uv + vec2<f32>((x - sample_x) * side / size.x, 0.0);
    let base = rune_sample(uv);

    // Smooth union gives the drop a neck before it separates.
    let local = vec2<f32>(d - (0.35 + 1.95 * pop) * radius, y);
    // Draw the tail toward the seam as it stretches free.
    let tail = smoothstep(0.0, style.y, -local.x);
    let ball = length(vec2<f32>(local.x * (1.0 - 0.34 * tail), local.y * (1.0 + 0.55 * tail))) - radius;
    let neck = max(0.0, 1.0 - abs(d - ball) / style.y);
    let surface = min(d, ball) - 0.25 * style.y * neck * neck * pop;
    let accent = rune_linear_to_srgb(u_rune.params[2].rgb);
    let tint = mix(accent, vec3<f32>(0.85, 0.88, 1.0), 0.46);
    let rim = exp(-abs(surface) * 1.8);
    let halo = exp(-abs(surface) * 0.19);
    let body = (1.0 - smoothstep(-0.55, 0.55, surface)) * smoothstep(0.0, 2.0, d) * pop;
    let shine = 1.0 - smoothstep(-style.y, style.y, local.y);
    let light = (0.48 * rim + 0.17 * halo) * tension * weight;
    let color = mix(tint, vec3<f32>(1.0), 0.52 * rim + 0.33 * shine * body);
    let ink = rune_from_srgb(vec4<f32>(color, light + body * 0.84));
    return ink + base * (1.0 - ink.a);
}
