//! Overlay rasterizer: draws country/state tints and borders into a second
//! RGBA texture layered above the land sprite. GPU alpha blending handles
//! compositing; no per-frame geometry.
//!
//! Colors come from the per-pixel state map built in `states.rs`, so a single
//! large landmass (Afro-Eurasia) shows many state colors instead of one.

use bevy::prelude::*;
use std::sync::OnceLock;

use crate::states::StateRes;
use crate::worldmap::{TEX_H, TEX_W};

static OVERLAY_IMAGE: OnceLock<Image> = OnceLock::new();
static REGION_OVERLAY_IMAGE: OnceLock<Image> = OnceLock::new();

/// Build the overlay image from the per-pixel state map.
fn build_overlay(states: &StateRes) -> Image {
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

    let s = &states.0;
    let map_w = s.map_w;
    let map_h = s.map_h;
    let scale = TEX_W as usize / map_w; // texture pixels per map pixel

    // Precompute RGB per state index.
    let mut state_rgb: Vec<[u8; 3]> = vec![[0, 0, 0]; s.state_list.len()];
    for (i, sid) in s.state_list.iter().enumerate() {
        if let Some(st) = s.states.get(sid) {
            state_rgb[i] = [
                (st.color[0] * 255.0) as u8,
                (st.color[1] * 255.0) as u8,
                (st.color[2] * 255.0) as u8,
            ];
        }
    }

    let data = img.data.as_mut().unwrap();

    // Fill each map pixel's block with the state tint.
    for my in 0..map_h {
        for mx in 0..map_w {
            let si = s.state_map[my * map_w + mx];
            if si == u32::MAX {
                continue;
            }
            let [r, g, b] = state_rgb[si as usize];
            // State tint alpha ~0.10 (26).
            let color = [r, g, b, 26u8];
            let x0 = mx * scale;
            let y0 = my * scale;
            for dy in 0..scale {
                let y = y0 + dy;
                let row = y * TEX_W as usize * 4;
                for dx in 0..scale {
                    let x = x0 + dx;
                    let off = row + x * 4;
                    blend_pixel(&mut data[off..off + 4], color);
                }
            }
        }
    }

    // Draw borders: where a map pixel's state differs from its right or
    // bottom neighbor, mark the boundary with a brighter line.
    for my in 0..map_h {
        for mx in 0..map_w {
            let si = s.state_map[my * map_w + mx];
            if si == u32::MAX {
                continue;
            }
            let right = if mx + 1 < map_w {
                s.state_map[my * map_w + mx + 1]
            } else {
                u32::MAX
            };
            let down = if my + 1 < map_h {
                s.state_map[(my + 1) * map_w + mx]
            } else {
                u32::MAX
            };
            let [r, g, b] = state_rgb[si as usize];
            let border = [r, g, b, 20u8]; // faint; vector mesh provides crisp borders
            if right != si {
                // Vertical border at east edge of this block.
                let x = (mx * scale + scale - 1).min(TEX_W as usize - 1);
                for dy in 0..scale {
                    let y = my * scale + dy;
                    let off = (y * TEX_W as usize + x) * 4;
                    blend_pixel(&mut data[off..off + 4], border);
                }
            }
            if down != si {
                let y = (my * scale + scale - 1).min(TEX_H as usize - 1);
                for dx in 0..scale {
                    let x = mx * scale + dx;
                    let off = (y * TEX_W as usize + x) * 4;
                    blend_pixel(&mut data[off..off + 4], border);
                }
            }
        }
    }

    img
}

/// Alpha-blend a single pixel (dst slice of len 4).
fn blend_pixel(dst: &mut [u8], src: [u8; 4]) {
    let sa = src[3] as u32;
    if sa == 0 {
        return;
    }
    let da = dst[3] as u32;
    let out_a = sa + da * (255 - sa) / 255;
    if out_a == 0 {
        dst[0] = 0;
        dst[1] = 0;
        dst[2] = 0;
        dst[3] = 0;
        return;
    }
    for c in 0..3 {
        let sc = src[c] as u32 * sa;
        let dc = dst[c] as u32 * da * (255 - sa) / 255;
        dst[c] = ((sc + dc) / out_a) as u8;
    }
    dst[3] = out_a as u8;
}

/// Get or build the overlay image. Requires `StateRes` to be inserted first.
pub fn overlay_image(states: &StateRes) -> &'static Image {
    OVERLAY_IMAGE.get_or_init(|| build_overlay(states))
}

/// Build a debug region overlay (brighter, higher alpha) for `--debug` runs.
fn build_region_overlay(states: &StateRes) -> Image {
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
    let s = &states.0;
    let map_w = s.rmap_w;
    let map_h = s.rmap_h;
    let scale = TEX_W as usize / map_w;
    let mut region_rgb: Vec<[u8; 3]> = vec![[0, 0, 0]; s.region_list.len()];
    for (i, rid) in s.region_list.iter().enumerate() {
        if let Some(r) = s.regions.get(rid) {
            region_rgb[i] = [
                (r.color[0] * 255.0) as u8,
                (r.color[1] * 255.0) as u8,
                (r.color[2] * 255.0) as u8,
            ];
        }
    }
    let data = img.data.as_mut().unwrap();
    // Regions are logical groupings of states — they have NO borders of their
    // own. We apply only a very faint tint (alpha ~10) so the grouping is
    // subtly visible in debug while the existing state borders (drawn by the
    // state overlay below) remain the only borders on screen.
    for my in 0..map_h {
        for mx in 0..map_w {
            let ri = s.region_map[my * map_w + mx];
            if ri == u32::MAX { continue; }
            let [r, g, b] = region_rgb[ri as usize];
            let color = [r, g, b, 10u8];
            let x0 = mx * scale;
            let y0 = my * scale;
            for dy in 0..scale {
                let y = y0 + dy;
                let row = y * TEX_W as usize * 4;
                for dx in 0..scale {
                    let x = x0 + dx;
                    let off = row + x * 4;
                    blend_pixel(&mut data[off..off + 4], color);
                }
            }
        }
    }
    img
}

/// Get or build the debug region overlay image.
pub fn region_overlay_image(states: &StateRes) -> &'static Image {
    REGION_OVERLAY_IMAGE.get_or_init(|| build_region_overlay(states))
}

/// Pick the state id at a texture pixel coordinate, if any.
pub fn pick_state(states: &StateRes, tex_x: u32, tex_y: u32) -> Option<String> {
    let s = &states.0;
    let mx = (tex_x as usize) / (TEX_W as usize / s.map_w);
    let my = (tex_y as usize) / (TEX_H as usize / s.map_h);
    if mx >= s.map_w || my >= s.map_h {
        return None;
    }
    let si = s.state_map[my * s.map_w + mx];
    if si == u32::MAX {
        None
    } else {
        s.state_list.get(si as usize).cloned()
    }
}

/// Pick the region id at a texture pixel coordinate, if any.
#[allow(dead_code)]
pub fn pick_region(states: &StateRes, tex_x: u32, tex_y: u32) -> Option<String> {
    let s = &states.0;
    let mx = (tex_x as usize) * s.rmap_w / TEX_W as usize;
    let my = (tex_y as usize) * s.rmap_h / TEX_H as usize;
    if mx >= s.rmap_w || my >= s.rmap_h {
        return None;
    }
    let ri = s.region_map[my * s.rmap_w + mx];
    if ri == u32::MAX {
        None
    } else {
        s.region_list.get(ri as usize).cloned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::states::StateRes;

    #[test]
    fn overlay_ocean_is_transparent() {
        let sr = StateRes::default();
        let img = overlay_image(&sr);
        // Top-left corner is ocean.
        assert_eq!(img.data.as_ref().unwrap()[3], 0, "ocean pixel not transparent");
    }

    #[test]
    fn overlay_has_tinted_land() {
        let sr = StateRes::default();
        let img = overlay_image(&sr);
        let non_transparent = img.data.as_ref().unwrap().chunks_exact(4).filter(|px| px[3] > 0).count();
        assert!(
            non_transparent > 500_000,
            "expected tinted land pixels, got {}",
            non_transparent
        );
    }

    #[test]
    fn pick_returns_ocean_as_none() {
        let sr = StateRes::default();
        // (0,0) texture pixel is ocean.
        assert!(pick_state(&sr, 0, 0).is_none());
    }
}