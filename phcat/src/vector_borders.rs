//! Vector border overlay: renders state/country borders as GPU line
//! segments (LineList) on top of the raster fill. Stays crisp at any zoom
//! because the lines are geometry, not texture pixels.

use bevy::render::mesh::{Mesh, PrimitiveTopology};
use bevy::render::render_asset::RenderAssetUsages;

use crate::states::StateRes;
use crate::worldmap::{land_data, TEX_H, TEX_W};

/// Build a mesh of all land-ring outlines as line segments.
/// Each ring contributes (n) segments (closed loop). Colors come from the
/// state that owns each ring.
pub fn build_border_mesh(states: &StateRes) -> Mesh {
    let s = &states.0;
    let land = land_data();

    // Count total segments to size the vertex buffer.
    let mut total_segs = 0usize;
    for ring in land {
        if ring.len() < 3 { continue; }
        total_segs += ring.len(); // closed loop
    }

    let mut vertices: Vec<[f32; 3]> = Vec::with_capacity(total_segs * 2);
    let mut colors: Vec<[f32; 4]> = Vec::with_capacity(total_segs * 2);

    // Precompute state color lookup by ring index.
    // Build ring->state color map.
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
        let col = [r, g, b, 0.6]; // border alpha
        let n = ring.len();
        for i in 0..n {
            let (lon0, lat0) = ring[i];
            let (lon1, lat1) = ring[(i + 1) % n];
            // lon/lat -> world coords (sprite centered at origin, size TEX_W×TEX_H).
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

    let mut mesh = Mesh::new(
        PrimitiveTopology::LineList,
        RenderAssetUsages::default(),
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, vertices);
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
    mesh
}

/// Build a combined border mesh (land + country borders) for debug.
pub fn build_border_mesh_with_countries(states: &StateRes) -> Mesh {
    // For now, just land borders (state borders). Country borders are a
    // subset of state borders (the outer ring of each country's states).
    build_border_mesh(states)
}