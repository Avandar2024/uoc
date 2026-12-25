import package::colorgrade::lut::colorgrade;
import bevy_pbr::render::{
    forward_io::{VertexOutput, FragmentOutput},
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
};

@group(constants::MATERIAL_BIND_GROUP) @binding(100)
var soil_map: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(101)
var surface_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(102)
var ground_noise: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(103)
var<uniform> weather: vec4<f32>;

// The installed noise image has one level. Suppress fine contrast at distance.
fn terrain_variation(uv: vec2<f32>) -> f32 {
    let texel_span = length(fwidth(uv) * vec2<f32>(textureDimensions(ground_noise, 0)));
    let detail = 1.0 - smoothstep(1.0, 9.0, texel_span);
    let grain = textureSample(ground_noise, surface_sampler, uv).rgb;
    return (dot(grain, vec3<f32>(0.50, 0.32, 0.18)) - 0.5) * detail;
}

@fragment
fn fragment(vertex: VertexOutput, @builtin(front_facing) front: bool) -> FragmentOutput {
    var surface = pbr_input_from_standard_material(vertex, front);
    let base = surface.material.base_color;
    let uv = vertex.uv;
    let soil = textureSample(soil_map, surface_sampler, uv).rgb;
    let variation = terrain_variation(uv * weather.xy);
    let up = clamp(surface.world_normal.y, 0.0, 1.0);
    // Side walls have separate vertices. Preserve their dark cutaway colors.
    let top = smoothstep(0.05, 0.35, up);
    let slope = sqrt(max(0.0, 1.0 - up * up));
    let exposed = slope + variation * 0.32;

    var tint = base.rgb;
    var roughness = surface.material.perceptual_roughness;
    if weather.z > 0.5 {
        // Snow stays on level ground. Steeper faces expose the dry substrate.
        let bare = smoothstep(0.16, 0.74, exposed);
        let snow = base.rgb * (1.0 + 0.14 * variation);
        tint = mix(snow, soil, bare * 0.82);
        roughness = mix(0.97, 0.81, bare);
    } else {
        // Flat, wet patches retain broader color contrast and a tighter highlight.
        let wet = 1.0 - smoothstep(0.04, 0.42, exposed);
        tint = mix(soil, base.rgb, 0.56 + 0.44 * wet) * (1.0 - 0.10 * wet);
        roughness = mix(0.91, 0.46, wet);
    }
    surface.material.base_color = vec4<f32>(mix(base.rgb, tint, top), base.a);
    surface.material.perceptual_roughness = mix(surface.material.perceptual_roughness, roughness, top);
    var result: FragmentOutput;
    result.color = colorgrade(main_pass_post_lighting_processing(surface, apply_pbr_lighting(surface)));
    return result;
}
