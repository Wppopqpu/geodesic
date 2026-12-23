// One separable Gaussian pass of the frosted-glass backdrop.
//
// The quad is a unit mesh scaled to the reduced blur target, so `in.uv` spans
// the whole canvas image. The material's step is one *target* texel in UV
// space; at quarter resolution that samples the full-size source four texels
// apart and widens the kernel with the downsampling.

import bevy_sprite_render::mesh2d::vertex_output::VertexOutput;

struct BlurSettings {
    // xy: UV offset of one tap. zw: unused.
    step: vec4<f32>,
}

@group(2) @binding(0) var<uniform> settings: BlurSettings;
@group(2) @binding(1) var source_texture: texture_2d<f32>;
@group(2) @binding(2) var source_sampler: sampler;

// Normalized 9-tap Gaussian, sigma ~= 2 taps.
const CENTER_WEIGHT: f32 = 0.227027;
const NEAR_WEIGHT: f32 = 0.1945946;
const MID_WEIGHT: f32 = 0.1216216;
const FAR_WEIGHT: f32 = 0.054054;
const EDGE_WEIGHT: f32 = 0.016216;

fn tap(uv: vec2<f32>, offset: vec2<f32>, weight: f32) -> vec4<f32> {
    return textureSample(source_texture, source_sampler, uv + offset) * weight;
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let step = settings.step.xy;
    var color = textureSample(source_texture, source_sampler, in.uv) * CENTER_WEIGHT;
    color += tap(in.uv, step, NEAR_WEIGHT);
    color += tap(in.uv, -step, NEAR_WEIGHT);
    color += tap(in.uv, step * 2.0, MID_WEIGHT);
    color += tap(in.uv, -step * 2.0, MID_WEIGHT);
    color += tap(in.uv, step * 3.0, FAR_WEIGHT);
    color += tap(in.uv, -step * 3.0, FAR_WEIGHT);
    color += tap(in.uv, step * 4.0, EDGE_WEIGHT);
    color += tap(in.uv, -step * 4.0, EDGE_WEIGHT);
    return color;
}
