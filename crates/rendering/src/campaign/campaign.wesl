// Rectangle UVs come from the Bevy mesh2d vertex stage.
@group(constants::MATERIAL_BIND_GROUP) @binding(0) var paper: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var linear_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var current: texture_2d_array<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(3) var previous: texture_2d_array<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(4) var<uniform> plane_from_clip: mat4x4<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(5) var<uniform> crop: vec4<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(6) var<uniform> order: vec4<u32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(7) var<uniform> old_order: vec4<u32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(8) var<uniform> controls: vec4<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(9) var<uniform> border: vec4<f32>;

fn project_map(uv: vec2<f32>) -> vec2<f32> {
    let p = plane_from_clip * vec4<f32>(uv * 2.0 - vec2<f32>(1.0), 1.0, 0.0);
    return p.xy / p.z * vec2<f32>(0.5, -0.5) + vec2<f32>(0.5);
}

fn on_paper(p: vec2<f32>) -> bool {
    return all(p >= border.xy) && all(p <= vec2<f32>(1.0) - border.xy);
}

fn ink(id: u32) -> vec3<f32> {
    switch id {
        case 1u: { return vec3<f32>(0.055, 0.24, 0.44); }
        case 2u: { return vec3<f32>(0.135, 0.12, 0.095); }
        case 3u: { return vec3<f32>(0.52, 0.065, 0.045); }
        default: { return vec3<f32>(0.28, 0.32, 0.18); }
    }
}

fn hatch(pixel: vec2<f32>, id: u32) -> f32 {
    let dir = select(-1.0, 1.0, (id & 1u) == 1u);
    let t = (pixel.x + dir * pixel.y) / 13.0;
    let d = abs(fract(t) - 0.5);
    return 1.0 - smoothstep(0.015, 0.15, d);
}

@fragment
fn fragment(@location(2) uv: vec2<f32>, @builtin(position) pixel: vec4<f32>) -> @location(0) vec4<f32> {
    let base = textureSample(paper, linear_sampler, uv);
    let local = project_map(uv);
    let coord = local * crop.zw + crop.xy;
    let span = length(fwidth(coord) * vec2<f32>(textureDimensions(current, 0)));
    let width = clamp(span * 0.72, 0.38, 5.0);
    if !on_paper(local) || any(coord < vec2<f32>(0.0)) || any(coord > vec2<f32>(1.0)) {
        return base;
    }
    let mouse = project_map(controls.xy);
    var hover = 0u;
    if on_paper(mouse) && all(controls.xy >= vec2<f32>(0.0)) && all(controls.xy <= vec2<f32>(1.0)) {
        let pos = mouse * crop.zw + crop.xy;
        for (var i = 0; i < 4; i++) {
            if order[i] != 0u && textureSampleLevel(current, linear_sampler, pos, i, 0.0).r > 0.5 {
                hover = order[i];
            }
        }
    }
    let t = smoothstep(0.0, 1.0, controls.z);
    var color = base.rgb;
    for (var i = 0; i < 4; i++) {
        let id = order[i];
        if id == 0u { continue; }
        let layer = textureSampleLevel(current, linear_sampler, coord, i, 0.0).rg;
        var coverage = layer.r;
        var distance_px = (layer.g * 255.0 - 128.0) / 8.0;
        var gain = 0.0;
        if t < 1.0 {
            var prior = vec2<f32>(0.0);
            for (var j = 0; j < 4; j++) {
                if old_order[j] == id {
                    prior = textureSampleLevel(previous, linear_sampler, coord, j, 0.0).rg;
                    break;
                }
            }
            let old_d = (prior.g * 255.0 - 128.0) / 8.0;
            distance_px = mix(old_d, distance_px, t);
            let moving = smoothstep(-width, width, distance_px);
            let pulse = 4.0 * t * (1.0 - t);
            coverage = mix(mix(prior.r, layer.r, t), moving, pulse * abs(layer.r - prior.r));
            gain = max(layer.r - prior.r, 0.0) * pulse;
        }
        let selected = select(0.0, 1.0, hover == id);
        let edge = 1.0 - smoothstep(width * 0.34, width * (1.28 + selected * 0.54), abs(distance_px));
        let stripe = hatch(pixel.xy, id) * controls.w;
        let pigment = ink(id);
        color = mix(color, pigment, coverage * (0.16 + 0.24 * stripe + 0.09 * selected));
        color = mix(color, vec3<f32>(0.97, 0.63, 0.20), 0.23 * gain);
        color = mix(color, mix(pigment, vec3<f32>(0.94, 0.67, 0.25), selected), 0.83 * edge);
    }
    return vec4<f32>(color, base.a);
}
