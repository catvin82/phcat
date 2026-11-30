//! Rasterized world map: land GeoJSON is drawn once into an RGBA image
//! (equirectangular projection) and uploaded as a texture. Rendering is then
//! a single textured sprite — extremely fast, no per-frame tessellation.
//!
//! Pan/zoom moves/scales the sprite transform.

use bevy::prelude::*;
use std::sync::OnceLock;

const LAND_JSON: &str = include_str!("../assets/land.json");

/// Equirectangular world texture: 4096×2048 (lon -180..180, lat 90..-90).
/// 32MB — sharp enough for country-level detail, 4× lighter than 8K.
pub const TEX_W: u32 = 4096;
pub const TEX_H: u32 = 2048;

type Ring = Vec<(f32, f32)>;

static LAND: OnceLock<Vec<Ring>> = OnceLock::new();
static LAND_IMAGE: OnceLock<Image> = OnceLock::new();

/// Get the land rings (public for states module).
pub fn land_data() -> &'static Vec<Ring> {
    LAND.get_or_init(|| serde_json::from_str(LAND_JSON).unwrap_or_default())
}

/// Rasterize land rings into an RGBA image (equirectangular).
fn build_land_image() -> Image {
    let land = land_data();
    let mut img = Image::new(
        bevy::render::render_resource::Extent3d {
            width: TEX_W,
            height: TEX_H,
            depth_or_array_layers: 1,
        },
        bevy::render::render_resource::TextureDimension::D2,
        vec![0u8; (TEX_W * TEX_H * 4) as usize],
        bevy::render::render_resource::TextureFormat::Rgba8UnormSrgb,
        bevy::asset::RenderAssetUsages::default(),
    );

    let land_color = [46u8, 62, 84, 255];
    let ocean = [12u8, 22, 38, 255];

    // Fill ocean.
    let data = img.data.as_mut().unwrap();
    for px in data.chunks_exact_mut(4) {
        px.copy_from_slice(&ocean);
    }

    // Rasterize each ring via scanline fill.
    for ring in land {
        if ring.len() < 3 {
            continue;
        }
        // Convert lon/lat to pixel coords.
        let pts: Vec<(f32, f32)> = ring
            .iter()
            .map(|(lon, lat)| {
                let x = (lon + 180.0) / 360.0 * TEX_W as f32;
                let y = (90.0 - lat) / 180.0 * TEX_H as f32;
                (x, y)
            })
            .collect();
        scanline_fill(img.data.as_mut().unwrap(), &pts, land_color);
    }

    // Draw graticule (lat/lon grid lines every 30 degrees).
    let grid_color = [30u8, 44, 62, 255];
    let data = img.data.as_mut().unwrap();
    for lon in (-180..=179).step_by(30) {
        let x = ((lon + 180) as f32 / 360.0 * TEX_W as f32) as usize;
        let x = x.min(TEX_W as usize - 1);
        for y in 0..TEX_H as usize {
            let off = (y * TEX_W as usize + x) * 4;
            data[off..off + 4].copy_from_slice(&grid_color);
        }
    }
    for lat in (-90..=89).step_by(30) {
        let y = ((90 - lat) as f32 / 180.0 * TEX_H as f32) as usize;
        let y = y.min(TEX_H as usize - 1);
        for x in 0..TEX_W as usize {
            let off = (y * TEX_W as usize + x) * 4;
            data[off..off + 4].copy_from_slice(&grid_color);
        }
    }

    img
}

/// Scanline polygon fill (even-odd rule).
fn scanline_fill(data: &mut [u8], pts: &[(f32, f32)], color: [u8; 4]) {
    let min_y = pts.iter().map(|p| p.1).fold(f32::MAX, f32::min).floor() as i32;
    let max_y = pts.iter().map(|p| p.1).fold(f32::MIN, f32::max).ceil() as i32;
    let h = TEX_H as i32;
    let w = TEX_W as i32;

    for y in min_y..=max_y {
        if y < 0 || y >= h {
            continue;
        }
        // Find x intersections of edges with this scanline.
        let mut xs: Vec<i32> = Vec::new();
        let n = pts.len();
        for i in 0..n {
            let a = pts[i];
            let b = pts[(i + 1) % n];
            if (a.1 <= y as f32 && b.1 > y as f32) || (b.1 <= y as f32 && a.1 > y as f32) {
                let t = (y as f32 - a.1) / (b.1 - a.1);
                let x = a.0 + t * (b.0 - a.0);
                xs.push(x as i32);
            }
        }
        xs.sort_unstable();
        // Fill pairs.
        let mut i = 0;
        while i + 1 < xs.len() {
            let x0 = xs[i].max(0);
            let x1 = xs[i + 1].min(w - 1);
            if x1 >= x0 {
                let row = (y as usize) * (TEX_W as usize) * 4;
                for x in x0..=x1 {
                    let off = row + (x as usize) * 4;
                    data[off..off + 4].copy_from_slice(&color);
                }
            }
            i += 2;
        }
    }
}

pub fn land_image() -> &'static Image {
    LAND_IMAGE.get_or_init(build_land_image)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn land_image_is_fully_opaque() {
        let img = land_image();
        let data = img.data.as_ref().unwrap();
        // Every pixel must have alpha 255.
        for px in data.chunks_exact(4) {
            assert_eq!(px[3], 255);
        }
    }

    #[test]
    fn land_image_has_ocean_and_land_pixels() {
        let img = land_image();
        let data = img.data.as_ref().unwrap();
        let mut ocean = 0;
        let mut land = 0;
        for px in data.chunks_exact(4) {
            // Ocean is (12,22,38) or grid (30,44,62)
            if px[0] == 12 || (px[0] == 30 && px[1] == 44) {
                ocean += 1;
            } else if px[0] == 46 {
                land += 1;
            }
        }
        assert!(ocean > 1000, "expected ocean pixels");
        assert!(land > 1000, "expected land pixels");
    }
}