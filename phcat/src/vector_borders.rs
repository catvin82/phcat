//! Vector border overlay: renders state/country borders as GPU line
//! segments (LineList) on top of the raster fill. Stays crisp at any zoom
//! because the lines are geometry, not texture pixels.
//!
//! Two sources of borders:
//! 1. Coastline / land-ring outlines (from land.json) — crisp at any zoom.
//! 2. Internal state borders — extracted from the per-pixel state map via
//!    marching squares, so state boundaries are also vector-crisp.

use bevy::render::mesh::{Mesh, PrimitiveTopology};
use bevy::render::render_asset::RenderAssetUsages;

use crate::states::StateRes;
use crate::worldmap::{land_data, TEX_H, TEX_W};

/// Build a mesh of all borders (land outlines + internal state borders).
pub fn build_border_mesh(states: &StateRes) -> Mesh {
    let s = &states.0;
    let land = land_data();

    // Count coastline segments.
    let mut total_segs = 0usize;
    for ring in land {
        if ring.len() < 3 { continue; }
        total_segs += ring.len();
    }
    // Estimate internal state border segments: at most 2 per map pixel
    // (right + down edges). Upper bound; Vec grows if needed.
    total_segs += s.map_w * s.map_h;

    let mut vertices: Vec<[f32; 3]> = Vec::with_capacity(total_segs * 2);
    let mut colors: Vec<[f32; 4]> = Vec::with_capacity(total_segs * 2);

    // --- 1. Coastline / land-ring outlines ---
    let mut ring_color: Vec<[f32; 3]> = vec![[0.5, 0.5, 0.5]; land.len()];
    for st in s.states.values() {
        for &ri in &st.land_ring_indices {
            if ri < ring_color.len() {
                ring_color[ri] = st.color;
            }
        }
    }
    for (ring_idx, ring) in land.iter().enumerate() {
        if ring.len() < 3 { continue; }
        let [r, g, b] = ring_color[ring_idx];
        let col = [r, g, b, 0.6];
        let n = ring.len();
        for i in 0..n {
            let (lon0, lat0) = ring[i];
            let (lon1, lat1) = ring[(i + 1) % n];
            let x0 = lon0 * (TEX_W as f32 / 360.0);
            let y0 = lat0 * (TEX_H as f32 / 180.0);
            let x1 = lon1 * (TEX_W as f32 / 360.0);
            let y1 = lat1 * (TEX_H as f32 / 180.0);
            vertices.push([x0, y0, 0.0]);
            vertices.push([x1, y1, 0.0]);
            colors.push(col);
            colors.push(col);
        }
    }

    // --- 2. Internal state borders (marching squares on state map) ---
    // For each map pixel, compare to right and down neighbor. If different
    // state, emit a line segment along that edge. Color = the pixel's state.
    let map_w = s.map_w;
    let map_h = s.map_h;
    let tex_per_map = TEX_W as f32 / map_w as f32;
    let tex_per_map_y = TEX_H as f32 / map_h as f32;

    // Precompute state colors by index.
    let mut state_rgb: Vec<[u8; 3]> = vec![[128, 128, 128]; s.state_list.len()];
    for (i, sid) in s.state_list.iter().enumerate() {
        if let Some(st) = s.states.get(sid) {
            state_rgb[i] = [
                (st.color[0] * 255.0) as u8,
                (st.color[1] * 255.0) as u8,
                (st.color[2] * 255.0) as u8,
            ];
        }
    }

    for my in 0..map_h {
        for mx in 0..map_w {
            let si = s.state_map[my * map_w + mx];
            if si == u32::MAX { continue; }
            let [r, g, b] = state_rgb[si as usize];
            let col = [r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, 0.5];

            // Right edge.
            let right = if mx + 1 < map_w { s.state_map[my * map_w + mx + 1] } else { u32::MAX };
            if right != si {
                // Vertical line at east edge of this pixel.
                let x = (mx as f32 + 1.0) * tex_per_map;
                let y0 = my as f32 * tex_per_map_y;
                let y1 = (my as f32 + 1.0) * tex_per_map_y;
                // Convert texture px -> world.
                let wx = x - TEX_W as f32 / 2.0;
                let wy0 = TEX_H as f32 / 2.0 - y0;
                let wy1 = TEX_H as f32 / 2.0 - y1;
                vertices.push([wx, wy0, 0.0]);
                vertices.push([wx, wy1, 0.0]);
                colors.push(col);
                colors.push(col);
            }

            // Down edge.
            let down = if my + 1 < map_h { s.state_map[(my + 1) * map_w + mx] } else { u32::MAX };
            if down != si {
                let y = (my as f32 + 1.0) * tex_per_map_y;
                let x0 = mx as f32 * tex_per_map;
                let x1 = (mx as f32 + 1.0) * tex_per_map;
                let wy = TEX_H as f32 / 2.0 - y;
                let wx0 = x0 - TEX_W as f32 / 2.0;
                let wx1 = x1 - TEX_W as f32 / 2.0;
                vertices.push([wx0, wy, 0.0]);
                vertices.push([wx1, wy, 0.0]);
                colors.push(col);
                colors.push(col);
            }
        }
    }

    let mut mesh = Mesh::new(PrimitiveTopology::LineList, RenderAssetUsages::default());
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, vertices);
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
    mesh
}

/// Build a vector fill mesh: one colored quad per state-map pixel block.
/// Rendered as TriangleList at z=1.5 (above raster land, below borders).
/// This replaces the low-quality raster overlay when zoomed.
pub fn build_fill_mesh(states: &StateRes) -> Mesh {
    let s = &states.0;
    let map_w = s.map_w;
    let map_h = s.map_h;
    let scale = TEX_W as f32 / map_w as f32;
    let scale_y = TEX_H as f32 / map_h as f32;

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

    // Count land pixels for capacity.
    let land_count = s.state_map.iter().filter(|&&v| v != u32::MAX).count();
    let mut vertices: Vec<[f32; 3]> = Vec::with_capacity(land_count * 6);
    let mut colors: Vec<[f32; 4]> = Vec::with_capacity(land_count * 6);

    for my in 0..map_h {
        for mx in 0..map_w {
            let si = s.state_map[my * map_w + mx];
            if si == u32::MAX { continue; }
            let [r, g, b] = state_rgb[si as usize];
            let col = [r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, 0.45];

            // Quad corners in texture space.
            let x0 = mx as f32 * scale;
            let y0 = my as f32 * scale_y;
            let x1 = x0 + scale;
            let y1 = y0 + scale_y;
            // Texture -> world (centered sprite).
            let wx0 = x0 - TEX_W as f32 / 2.0;
            let wy0 = TEX_H as f32 / 2.0 - y0;
            let wx1 = x1 - TEX_W as f32 / 2.0;
            let wy1 = TEX_H as f32 / 2.0 - y1;
            // Two triangles: (0,0)-(1,0)-(1,1) and (0,0)-(1,1)-(0,1).
            vertices.push([wx0, wy0, 0.0]);
            vertices.push([wx1, wy0, 0.0]);
            vertices.push([wx1, wy1, 0.0]);
            vertices.push([wx0, wy0, 0.0]);
            vertices.push([wx1, wy1, 0.0]);
            vertices.push([wx0, wy1, 0.0]);
            for _ in 0..6 { colors.push(col); }
        }
    }

    let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default());
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, vertices);
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
    mesh
}