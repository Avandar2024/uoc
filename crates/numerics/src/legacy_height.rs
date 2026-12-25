//! Read trusted installed LOD0 caches only. See decompiled_cache.py::load_tile_heightmap
//! and decompiled_heightmap.py::fill_tile. Their two vertical flips cancel.
use ndarray::Array3;
use ndarray_npy::NpzReader;
use std::{collections::BTreeMap, fs::File, path::PathBuf};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum HeightError {
    #[error("invalid height tile configuration or coordinate")]
    Invalid,
    #[error("height tile unavailable: {0}")]
    Io(#[from] std::io::Error),
    #[error("height tile archive: {0}")]
    Archive(#[from] ndarray_npy::ReadNpzError),
}

pub struct HeightTiles {
    root: PathBuf,
    size: f64,
    scale: f64,
    pixels: usize,
    offset: usize,
    steps: usize,
    tiles: BTreeMap<(usize, usize), Vec<u16>>,
}

impl HeightTiles {
    pub fn new(
        root: PathBuf,
        size: f64,
        height: f64,
        pixels: usize,
        offset: usize,
        samples: usize,
    ) -> Result<Self, HeightError> {
        if !size.is_finite()
            || size <= 0.
            || !height.is_finite()
            || height <= 0.
            || pixels > 4096
            || samples < 2
            || offset.checked_add(samples).is_none_or(|n| n > pixels)
        {
            return Err(HeightError::Invalid);
        }
        Ok(Self {
            root,
            size,
            scale: height / 65535.,
            pixels,
            offset,
            steps: samples - 1,
            tiles: BTreeMap::new(),
        })
    }

    /// Bilinear display interpolation in the map's original XY plane.
    pub fn sample(&mut self, x: f64, y: f64) -> Result<f64, HeightError> {
        let [u, v] = [x / self.size, y / self.size];
        if ![u, v].into_iter().all(|a| (0.0..10000.).contains(&a)) {
            return Err(HeightError::Invalid);
        }
        let (i, j) = (u as usize, v as usize);
        let n = self.steps;
        let tile = match self.tiles.entry((i, j)) {
            std::collections::btree_map::Entry::Occupied(e) => e.into_mut(),
            std::collections::btree_map::Entry::Vacant(e) => {
                let file = File::open(self.root.join(format!("{i:04}_{j:04}.npz")))?;
                let a: Array3<u16> = NpzReader::new(file)?.by_name("heightmap_lod_0")?;
                if a.dim() != (self.pixels, self.pixels, 4) {
                    return Err(HeightError::Invalid);
                }
                let o = self.offset;
                let mut data = Vec::with_capacity((n + 1) * (n + 1));
                for row in o..=o + n {
                    for col in o..=o + n {
                        data.push(a[[row, col, 3]]);
                    }
                }
                e.insert(data)
            }
        };
        let (a, b) = (u.fract() * n as f64, v.fract() * n as f64);
        let (c, r) = ((a as usize).min(n - 1), (b as usize).min(n - 1));
        let (dx, dy) = (a - c as f64, b - r as f64);
        let row = |r: usize| {
            let k = r * (n + 1) + c;
            f64::from(tile[k]) * (1. - dx) + f64::from(tile[k + 1]) * dx
        };
        Ok((row(r) * (1. - dy) + row(r + 1) * dy) * self.scale)
    }
}

#[test]
fn bilinear_samples_keep_axes_and_scale() {
    let mut tiles = HeightTiles::new(PathBuf::new(), 12., 2., 4, 1, 2).unwrap();
    tiles.tiles.insert((1, 0), vec![0, 1000, 2000, 3000]);
    assert!((tiles.sample(15., 6.).unwrap() - 2500. / 65535.).abs() < 1e-9);
    assert!(tiles.sample(-1., 0.).is_err());
}
