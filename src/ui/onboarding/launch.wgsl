// SPDX-License-Identifier: GPL-3.0-only

fn direction(angle: f32) -> vec2f {
    return vec2f(cos(angle), sin(angle));
}

fn light(p: vec2f, center: vec2f, spread: vec2f) -> f32 {
    let d = (p - center) / spread;
    return exp(-dot(d, d));
}

@fragment
fn fs_main(input: RuneShaderIn) -> @location(0) vec4f {
    let frame = rune_param(0u);
    let uv = input.uv;
    let p = (uv - 0.5) * vec2f(640.0, 400.0);
    let wind = clamp((frame - 52.0) / 176.0, 0.0, 1.0);
    let energy = wind * wind;
    let squeeze = smoothstep(195.0, 234.0, frame);
    let burst = smoothstep(238.0, 264.0, frame);
    let zoom = mix(1.0 + 0.20 * energy, 0.062, squeeze) + vec2f(5.7, 3.65) * burst;
    let radius = 82.0 * smoothstep(12.0, 76.0, frame);
    let q = p / zoom;
    let r = length(q);
    let axis = q / max(1.0, r);
    let spin = radians(0.83 * frame - 168.0 + 164.0 * wind * energy);
    let a = spin - energy * min(2.0, r / 92.0);
    let second = dot(axis, direction(a + 0.22));
    let third = dot(axis, direction(a + 0.70));
    let lobes = 7.0 * dot(axis, direction(a)) + 3.4 * (2.0 * second * second - 1.0)
              + 5.6 * third * (4.0 * third * third - 3.0);
    let shape = lobes * smoothstep(0.0, 55.0, r) * (1.0 - squeeze);
    let edge = r - radius - shape;
    let density = 1.0 / (1.0 + exp(0.059 * edge));

    let orbit = radians(2.3 * (frame - 83.0) + 465.0 * wind * energy)
                - energy * min(r * 0.014, 2.0);
    let reach = 61.0 * smoothstep(59.0, 88.0, frame);
    let key = light(q, reach * direction(orbit), vec2f(31.0));
    let fill = light(q, 64.0 * direction(orbit + 2.35 - 0.008 * (frame - 83.0)), vec2f(33.0));
    let turn = smoothstep(43.0, 70.0, frame);
    let violet = vec3f(94.0, 93.0, 251.0) / 255.0;
    let blue = vec3f(118.0, 180.0, 251.0) / 255.0;
    let ice = vec3f(187.0, 217.0, 252.0) / 255.0;
    let tilt = dot(q, vec2f(0.42, 0.91));
    let tide = 16.0 - 34.0 * smoothstep(120.0, 175.0, frame)
               + 58.0 * smoothstep(178.0, 206.0, frame) - 45.0 * smoothstep(213.0, 265.0, frame);
    let base = mix(violet, blue, turn * smoothstep(-54.0, 54.0, tide - tilt));
    let lift = (key + 0.7 * fill) * smoothstep(47.0, 69.0, frame);
    let charged = mix(base, mix(ice, vec3f(1.0), 0.55 * energy), lift);
    let focus = squeeze * (1.0 - smoothstep(239.0, 257.0, frame));
    let core = light(q, vec2f(0.0), vec2f(68.0)) * focus;
    let glow = mix(charged, mix(ice, vec3f(1.0), 0.65), core);
    let halo = light(p, vec2f(0.0), 94.0 * zoom + 42.0) * energy * 0.42;
    let coverage = density + (1.0 - density) * halo;
    let orb = mix(violet, glow, density / max(0.0001, coverage));

    let drift = smoothstep(261.0, 472.0, frame);
    let dawn = light(uv, vec2f(0.1 - 0.22 * drift, 0.14 + 0.92 * drift), vec2f(0.34, 0.58));
    let dusk = light(uv, vec2f(0.91, 1.1 - 0.8 * drift), vec2f(0.44, 0.42));
    let indigo = mix(vec3f(0.19, 0.23, 0.64), vec3f(0.07, 0.10, 0.28), drift);
    let sky = mix(mix(indigo, blue, dawn), violet, dusk);
    let panel = smoothstep(242.0, 262.0, frame);
    let color = mix(orb, sky, smoothstep(244.0, 274.0, frame));
    let grain = fract(52.982 * fract(dot(input.pos.xy, vec2f(0.06711, 0.00584)))) - 0.5;
    let result = rune_from_srgb(vec4f(color + 0.023 * grain, mix(coverage, 1.0, panel)));
    return mix(result, rune_sample(uv), smoothstep(450.0, 600.0, frame));
}
