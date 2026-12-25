import bevy_render::color_operations::{linear_rgb_to_srgb, srgb_to_linear_rgb};

@group(constants::MATERIAL_BIND_GROUP) @binding(110)
var grade_table: texture_3d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(111)
var grade_sampler: sampler;

fn colorgrade(color: vec4<f32>) -> vec4<f32> {
    let extent = vec3<f32>(textureDimensions(grade_table, 0));
    // Bevy binds a one-texel fallback for a missing optional table.
    if extent.x < 2.0 { return color; }
    let bounded = clamp(color.rgb, vec3<f32>(0.0), vec3<f32>(1.0));
    let code = linear_rgb_to_srgb(bounded);
    // Half-texel inset on each axis, including the shorter blue axis.
    let uvw = (code * (extent - vec3<f32>(1.0)) + vec3<f32>(0.5)) / extent;
    let mapped = textureSampleLevel(grade_table, grade_sampler, uvw, 0.0).rgb;
    // Preserve HDR energy outside the table and the incoming coverage.
    return vec4<f32>(srgb_to_linear_rgb(mapped) + (color.rgb - bounded), color.a);
}
