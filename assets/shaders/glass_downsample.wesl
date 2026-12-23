// Box downsample of the canvas into the reduced frosted-glass target.
//
// One target texel spans BLUR_DIVISOR x BLUR_DIVISOR source texels. A bilinear
// tap one source texel off the centre averages one 2x2 block, so the four
// quadrant taps average the whole footprint with equal weight: every source
// texel contributes, and a one-pixel line cannot fall between samples.

import bevy_sprite_render::mesh2d::vertex_output::VertexOutput;

struct DownsampleSettings {
    // xy: UV offset from the target centre to one 2x2 source quadrant. zw: unused.
    quadrant: vec4<f32>,
}

@group(2) @binding(0) var<uniform> settings: DownsampleSettings;
@group(2) @binding(1) var source_texture: texture_2d<f32>;
@group(2) @binding(2) var source_sampler: sampler;

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let q = settings.quadrant.xy;
    var color = textureSample(source_texture, source_sampler, in.uv + vec2<f32>(q.x, q.y));
    color += textureSample(source_texture, source_sampler, in.uv + vec2<f32>(-q.x, q.y));
    color += textureSample(source_texture, source_sampler, in.uv + vec2<f32>(q.x, -q.y));
    color += textureSample(source_texture, source_sampler, in.uv + vec2<f32>(-q.x, -q.y));
    return color * 0.25;
}
