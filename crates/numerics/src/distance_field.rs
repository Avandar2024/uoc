//! Bounded 8-neighbour chamfer distance for display masks. Positive inside.
//! Preserve the source coverage separately, including subpixel islands.
use crate::error::FieldError;

pub fn coverage_distance(
    width: usize,
    height: usize,
    coverage: &[u8],
) -> Result<Vec<u8>, FieldError> {
    let n = coverage.len();
    if n == 0 || width.checked_mul(height) != Some(n) || n > isize::MAX as usize / 2 {
        return Err(FieldError::InvalidShape);
    }
    // Eighth-pixel units. A hard transition lies halfway between pixel centers.
    let mut d = vec![127u8; n];
    let relax = |d: &mut [u8], i: usize, j: usize, step: u8| {
        let next = if (coverage[i] >= 128) != (coverage[j] >= 128) {
            step.div_ceil(2)
        } else {
            d[j].saturating_add(step)
        };
        d[i] = d[i].min(next);
    };
    for y in 0..height {
        for x in 0..width {
            let i = y * width + x;
            let a = coverage[i];
            if a != 0 && a != 255 {
                d[i] = a.abs_diff(128) / 32;
            }
            if x > 0 {
                relax(&mut d, i, i - 1, 8);
            }
            if y > 0 {
                relax(&mut d, i, i - width, 8);
                if x > 0 {
                    relax(&mut d, i, i - width - 1, 11);
                }
                if x + 1 < width {
                    relax(&mut d, i, i - width + 1, 11);
                }
            }
        }
    }
    let mut rg = vec![0; n * 2];
    for y in (0..height).rev() {
        for x in (0..width).rev() {
            let i = y * width + x;
            if x + 1 < width {
                relax(&mut d, i, i + 1, 8);
            }
            if y + 1 < height {
                relax(&mut d, i, i + width, 8);
                if x > 0 {
                    relax(&mut d, i, i + width - 1, 11);
                }
                if x + 1 < width {
                    relax(&mut d, i, i + width + 1, 11);
                }
            }
            rg[i * 2] = coverage[i];
            rg[i * 2 + 1] = if coverage[i] >= 128 {
                128 + d[i]
            } else {
                128 - d[i]
            };
        }
    }
    Ok(rg)
}
