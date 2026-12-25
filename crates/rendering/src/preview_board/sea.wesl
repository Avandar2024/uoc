import package::colorgrade::lut::colorgrade;
import bevy_pbr::render::{
    mesh_view_bindings::globals,
    forward_io::{VertexOutput, FragmentOutput},
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
};

@group(constants::MATERIAL_BIND_GROUP) @binding(100)
var first_normal: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(101)
var wave_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(102)
var second_normal: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(103)
var<uniform> first_flow: vec4<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(104)
var<uniform> second_flow: vec4<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(105)
var<uniform> water_level: f32;

// Fade subpixel detail before it turns into specular shimmer at map scale.
fn wave_slope(map_tex: texture_2d<f32>, pos: vec2<f32>, flow: vec4<f32>) -> vec2<f32> {
    let uv = pos * flow.z + globals.time * flow.xy;
    let weight = 1.0 - smoothstep(0.006, 0.055, length(fwidth(uv)));
    return (textureSample(map_tex, wave_sampler, uv).rg * 2.0 - 1.0) * weight;
}

@fragment
fn fragment(vertex: VertexOutput, @builtin(front_facing) front: bool) -> FragmentOutput {
    var surface = pbr_input_from_standard_material(vertex, front);
    let pos = surface.world_position.xz;
    let a = wave_slope(first_normal, pos, first_flow);
    let b = wave_slope(second_normal, pos, second_flow);
    let slope = a * 0.44 + b * 0.31;
    // Vertical sides of the relief keep their dark vertex colors.
    let top = smoothstep(0.25, 0.8, surface.world_normal.y);
    let normal = normalize(surface.N + vec3<f32>(slope.x, 0.0, slope.y) * top);
    surface.N = normal;

    // Estimate depth from this fragment alone. Never sample an adjacent hex.
    let depth = clamp(1.0 - surface.world_position.y / water_level, 0.0, 1.0);
    let shallows = 1.0 - smoothstep(0.0, 0.95, depth);
    let crest = sin(19.0 * depth + 2.0 * globals.time + dot(a - b, vec2<f32>(2.0, 3.0)));
    let foam = (1.0 - smoothstep(0.02, 0.40, depth)) * smoothstep(0.08, 0.94, crest);
    let grazing = pow(1.0 - clamp(dot(normal, surface.V), 0.0, 1.0), 5.0);
    let base = surface.material.base_color;
    var tint = mix(base.rgb, vec3<f32>(0.065, 0.31, 0.32), shallows);
    tint = mix(tint, vec3<f32>(0.44, 0.61, 0.71), grazing * 0.62);
    tint = mix(tint, vec3<f32>(0.73, 0.84, 0.84), foam * 0.66);
    surface.material.base_color = vec4<f32>(mix(base.rgb, tint, top), base.a);
    surface.material.perceptual_roughness = mix(0.92, 0.28 + 0.38 * foam, top);

    var result: FragmentOutput;
    result.color = colorgrade(main_pass_post_lighting_processing(surface, apply_pbr_lighting(surface)));
    return result;
}
