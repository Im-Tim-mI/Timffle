//! Timffle: the CPU half of `readback.wgsl`, shared by the browser readback
//! (`webgpu_readback.rs`) and its native bit-identity test
//! (`tests/readback.rs`): which byte groups each pass puts into which canvas
//! columns, and how the opaque RGBA canvas pixels are turned back into the
//! texture's raw bytes.

/// Bytes of a texel one canvas pixel can carry (the R, G and B channels).
pub const BYTES_PER_COLUMN: u32 = 3;

/// Uniforms of `readback.wgsl`.
#[repr(C)]
#[derive(Copy, Clone, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Params {
    pub origin: [i32; 2],
    pub columns: u32,
    pub first_group: u32,
    pub float_texels: u32,
    pub _padding: [u32; 3],
}

/// How a texture format's texels are turned into bytes by `readback.wgsl`:
/// `(bytes per texel, float texels)` for the formats the player reads back
/// (bitmaps, PixelBender targets).
pub fn texel_kind(format: wgpu::TextureFormat) -> Option<(u32, bool)> {
    use wgpu::TextureFormat::{R32Float, Rg32Float, Rgba8Unorm, Rgba32Float};
    let bytes_per_texel = format.block_copy_size(None)?;
    match format {
        Rgba8Unorm => Some((bytes_per_texel, false)),
        R32Float | Rg32Float | Rgba32Float => Some((bytes_per_texel, true)),
        _ => None,
    }
}

/// One render pass of a readback: `columns` canvas pixels per texel, the
/// first of them showing byte group `first_group`.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Pass {
    pub first_group: u32,
    pub columns: u32,
}

/// Splits the `bytes_per_texel.div_ceil(3)` byte groups of a texel over as few
/// passes as the device allows: normally one pass on a canvas `groups` times
/// as wide as the region; a region wider than `max_width / groups` texels
/// falls back to fewer columns per pass (down to one, the old layout).
pub fn passes(bytes_per_texel: u32, width: u32, max_width: u32) -> Vec<Pass> {
    let groups = bytes_per_texel.div_ceil(BYTES_PER_COLUMN);
    let columns = groups.min((max_width / width.max(1)).max(1));
    (0..groups)
        .step_by(columns as usize)
        .map(|first_group| Pass {
            first_group,
            columns: columns.min(groups - first_group),
        })
        .collect()
}

/// Copies the bytes one pass produced into `out` (`bytes_per_texel` per texel,
/// row-major, no padding). `canvas` holds the opaque RGBA pixels of the pass
/// canvas, `width * pass.columns` per row.
pub fn gather(out: &mut [u8], canvas: &[u8], bytes_per_texel: u32, pass: Pass) {
    let bytes_per_texel = bytes_per_texel as usize;
    let columns = pass.columns as usize;
    let texel_count = out.len() / bytes_per_texel;
    debug_assert!(canvas.len() >= texel_count * columns * 4);
    for texel in 0..texel_count {
        for column in 0..columns {
            let first_byte = (pass.first_group as usize + column) * BYTES_PER_COLUMN as usize;
            let bytes = (bytes_per_texel - first_byte).min(BYTES_PER_COLUMN as usize);
            let src = (texel * columns + column) * 4;
            let dst = texel * bytes_per_texel + first_byte;
            out[dst..dst + bytes].copy_from_slice(&canvas[src..src + bytes]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_pass_when_the_canvas_fits() {
        assert_eq!(
            passes(4, 100, 8192),
            vec![Pass {
                first_group: 0,
                columns: 2
            }]
        );
        assert_eq!(
            passes(16, 100, 8192),
            vec![Pass {
                first_group: 0,
                columns: 6
            }]
        );
        // The widest region that still fits one pass: 4096 * 2 = 8192.
        assert_eq!(
            passes(4, 4096, 8192),
            vec![Pass {
                first_group: 0,
                columns: 2
            }]
        );
    }

    #[test]
    fn wide_regions_fall_back_to_more_passes() {
        // 8191 texels * 2 columns would exceed an 8192-wide canvas.
        assert_eq!(
            passes(4, 8191, 8192),
            vec![
                Pass {
                    first_group: 0,
                    columns: 1
                },
                Pass {
                    first_group: 1,
                    columns: 1
                },
            ]
        );
        // 16 bytes = 6 groups, 2 per pass.
        assert_eq!(
            passes(16, 4000, 8192),
            vec![
                Pass {
                    first_group: 0,
                    columns: 2
                },
                Pass {
                    first_group: 2,
                    columns: 2
                },
                Pass {
                    first_group: 4,
                    columns: 2
                },
            ]
        );
        assert_eq!(passes(4, 0, 8192).len(), 1);
    }

    #[test]
    fn gather_reassembles_every_byte_once() {
        // Two texels of 4 bytes, read in one two-column pass.
        let canvas = [
            1, 2, 3, 255, 4, 0, 0, 255, // texel 0: RGB column, alpha column
            5, 6, 7, 255, 8, 0, 0, 255, // texel 1
        ];
        let mut out = [0u8; 8];
        gather(
            &mut out,
            &canvas,
            4,
            Pass {
                first_group: 0,
                columns: 2,
            },
        );
        assert_eq!(out, [1, 2, 3, 4, 5, 6, 7, 8]);

        // The same bytes in two single-column passes.
        let mut out = [0u8; 8];
        gather(
            &mut out,
            &[1, 2, 3, 255, 5, 6, 7, 255],
            4,
            Pass {
                first_group: 0,
                columns: 1,
            },
        );
        gather(
            &mut out,
            &[4, 0, 0, 255, 8, 0, 0, 255],
            4,
            Pass {
                first_group: 1,
                columns: 1,
            },
        );
        assert_eq!(out, [1, 2, 3, 4, 5, 6, 7, 8]);
    }
}
