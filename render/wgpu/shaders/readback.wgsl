/// Timffle: synchronous GPU -> CPU readback on the browser's WebGPU backend.
///
/// WebGPU has no synchronous buffer mapping on the main thread, but an
/// `OffscreenCanvas` can be snapshotted synchronously
/// (`transferToImageBitmap` + 2D `getImageData`). That path only gives
/// 8-bit RGB with alpha forced to 1, so the texture's raw bytes are written
/// three per canvas pixel into the RGB channels of an opaque canvas. One
/// texel spans `columns` adjacent canvas pixels: canvas pixel `x` shows texel
/// `x / columns`, and its column `c = x % columns` carries bytes
/// `3 (first_group + c)`, `+ 1`, `+ 2` of that texel. An 8-bit texel fits in
/// two columns (RGB, then alpha), a 32-bit float texel (IEEE-754 bits,
/// little-endian) in up to six, so a region normally needs a single pass on a
/// canvas `columns` times as wide; `first_group` only moves when a region is
/// too wide for the device and is read in several passes. The CPU side
/// reassembles the bytes.

struct Params {
    /// Top-left texel of the region being read.
    origin: vec2<i32>,
    /// Canvas pixels per texel in this pass.
    columns: u32,
    /// Byte group (of three) written by the first column.
    first_group: u32,
    /// 0: 8-bit unorm texels (bytes = round(channel * 255));
    /// 1: 32-bit float texels (bytes = the IEEE-754 bits, little-endian).
    float_texels: u32,
};

@group(0) @binding(0) var source: texture_2d<f32>;
@group(0) @binding(1) var<uniform> params: Params;

struct VertexOutput {
    @builtin(position) position: vec4<f32>,
};

@vertex
fn main_vertex(@builtin(vertex_index) index: u32) -> VertexOutput {
    // One triangle covering the whole canvas.
    let x = f32(i32(index & 1u) * 4 - 1);
    let y = f32(i32(index >> 1u) * 4 - 1);
    return VertexOutput(vec4<f32>(x, y, 0.0, 1.0));
}

fn texel_byte(texel: vec4<f32>, index: u32) -> u32 {
    if params.float_texels == 1u {
        let bits = bitcast<u32>(texel[index / 4u]);
        return (bits >> ((index % 4u) * 8u)) & 0xffu;
    }
    if index > 3u {
        return 0u;
    }
    return u32(round(clamp(texel[index], 0.0, 1.0) * 255.0));
}

@fragment
fn main_fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let pixel = vec2<u32>(in.position.xy);
    let texel_pos = vec2<i32>(i32(pixel.x / params.columns), i32(pixel.y)) + params.origin;
    let texel = textureLoad(source, texel_pos, 0);
    let first = (params.first_group + pixel.x % params.columns) * 3u;
    return vec4<f32>(
        f32(texel_byte(texel, min(first, 15u))) / 255.0,
        f32(texel_byte(texel, min(first + 1u, 15u))) / 255.0,
        f32(texel_byte(texel, min(first + 2u, 15u))) / 255.0,
        1.0,
    );
}
