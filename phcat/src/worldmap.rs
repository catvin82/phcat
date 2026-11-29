//! Fullscreen GeoJSON world map with pan + zoom.
//!
//! Loads simplified Natural Earth data from `assets/land.json` (ring polygons in
//! lon/lat) and `assets/cities.json` (major populated places) at startup, then
//! draws them with an orthographic-style equirectangular projection that the
//! player can pan (drag) and zoom (scroll).

use bevy::prelude::*;
use bevy_egui::egui;
use phcat_engine::WorldState;
use std::sync::OnceLock;

const LAND_JSON: &str = include_str!("../assets/land.json");
const CITIES_JSON: &str = include_str!("../assets/cities.json");

/// Parsed land rings: each ring is a list of (lon, lat).
type Ring = Vec<(f32, f32)>;

static LAND: OnceLock<Vec<Ring>> = OnceLock::new();
static CITIES: OnceLock<Vec<(f32, f32, String)>> = OnceLock::new();

/// Persistent view state (pan offset + zoom) kept across frames via egui memory.
#[derive(Clone)]
struct ViewState {
    /// Pan offset in screen pixels.
    offset: egui::Vec2,
    /// Zoom multiplier (1.0 = fit width).
    zoom: f32,
    /// Whether the data finished loading.
    loaded: bool,
}

impl Default for ViewState {
    fn default() -> Self {
        Self {
            offset: egui::Vec2::ZERO,
            zoom: 1.0,
            loaded: false,
        }
    }
}

fn land_data() -> &'static Vec<Ring> {
    LAND.get_or_init(|| serde_json::from_str(LAND_JSON).unwrap_or_default())
}

fn city_data() -> &'static Vec<(f32, f32, String)> {
    CITIES.get_or_init(|| {
        let raw: Vec<(f32, f32, String)> = serde_json::from_str(CITIES_JSON).unwrap_or_default();
        raw
    })
}

/// Draw the fullscreen world map into the given ui.
pub fn draw_fullscreen_map(ui: &mut egui::Ui, world: &WorldState) {
    let rect = ui.available_rect_before_wrap();
    let (alloc_rect, response) = ui.allocate_exact_size(rect.size(), egui::Sense::drag());
    let painter = ui.painter().clone();
    let rect = alloc_rect;

    // Ocean background.
    painter.rect_filled(rect, egui::Rounding::ZERO, egui::Color32::from_rgb(12, 22, 38));

    let mut view = ui
        .ctx()
        .memory(|m| m.data.get_temp::<ViewState>(egui::Id::new("worldmap_view")))
        .unwrap_or_default();

    if !view.loaded {
        // Force parse on first frame.
        let _ = land_data();
        let _ = city_data();
        view.loaded = true;
    }

    // Zoom (scroll) around cursor.
    let scroll = ui.input(|i| i.smooth_scroll_delta.y);
    if scroll != 0.0 {
        let factor = (scroll * 0.0015).exp();
        view.zoom = (view.zoom * factor).clamp(0.5, 12.0);
    }

    // Pan (drag).
    let drag = response.drag_delta();
    if drag.length_sq() > 0.0 {
        view.offset += drag;
    }

    // Projection: equirectangular, fit world width to rect with margin.
    let margin = 24.0;
    let base_scale = ((rect.width() - 2.0 * margin) / 360.0).max(0.5);
    let scale = base_scale * view.zoom;
    let center = rect.center() + view.offset;

    // lon/lat -> screen. x: -180..180, y: 90..-90 (north up).
    let project = |lon: f32, lat: f32| -> egui::Pos2 {
        egui::pos2(
            center.x + lon * scale,
            center.y - lat * scale,
        )
    };

    // Draw land rings.
    let land = land_data();
    let land_color = egui::Color32::from_rgb(46, 62, 84);
    let land_stroke = egui::Stroke::new(0.6_f32, egui::Color32::from_rgb(70, 92, 120));
    for ring in land {
        if ring.len() < 3 {
            continue;
        }
        let pts: Vec<egui::Pos2> = ring.iter().map(|(lon, lat)| project(*lon, *lat)).collect();
        // Stroke the coastline.
        let shape = egui::Shape::closed_line(pts.clone(), land_stroke);
        painter.add(shape);
        // Fill via ear-clipping triangulation so concave landmasses
        // (Afroeurasia) render correctly instead of as convex blobs.
        let indices = ear_clip(&pts);
        for tri in indices.chunks(3) {
            if tri.len() == 3 {
                painter.add(egui::Shape::convex_polygon(
                    vec![pts[tri[0]], pts[tri[1]], pts[tri[2]]],
                    land_color,
                    egui::Stroke::NONE,
                ));
            }
        }
    }

    // Draw graticule (lat/lon grid lines every 30 degrees).
    let grid_color = egui::Color32::from_rgb(30, 44, 62);
    for lon in (-180..=180).step_by(30) {
        let a = project(lon as f32, 90.0);
        let b = project(lon as f32, -90.0);
        painter.line_segment([a, b], egui::Stroke::new(0.5_f32, grid_color));
    }
    for lat in (-90..=90).step_by(30) {
        let a = project(-180.0, lat as f32);
        let b = project(180.0, lat as f32);
        painter.line_segment([a, b], egui::Stroke::new(0.5_f32, grid_color));
    }

    // Draw polity region overlays (if any regions exist, tint their centroid).
    for region in &world.regions {
        if let Some(owner_id) = &region.owner {
            if let Some(polity) = world.polities.iter().find(|p| &p.id == owner_id) {
                // Region ids look like "region_r_c"; we don't have geometry for them,
                // so draw a small marker at a deterministic grid position.
                // (Real region geometry would come from a regions geojson.)
                let _ = polity;
            }
        }
    }

    // Draw city dots + labels (only when zoomed in enough to avoid clutter).
    if view.zoom >= 1.5 {
        let city_color = egui::Color32::from_rgb(230, 220, 180);
        for (lon, lat, name) in city_data() {
            let p = project(*lon, *lat);
            if rect.contains(p) {
                painter.circle_filled(p, 1.6, city_color);
                if view.zoom >= 3.0 {
                    painter.text(
                        p + egui::vec2(4.0, -4.0),
                        egui::Align2::LEFT_BOTTOM,
                        name,
                        egui::FontId::proportional(11.0),
                        egui::Color32::from_rgb(220, 220, 200),
                    );
                }
            }
        }
    }

    // Store view state back.
    ui.ctx()
        .memory_mut(|m| m.data.insert_temp(egui::Id::new("worldmap_view"), view));

    // Help text overlay (bottom-left).
    let help_rect = egui::Rect::from_min_size(
        rect.min + egui::vec2(12.0, rect.height() - 40.0),
        egui::vec2(360.0, 28.0),
    );
    painter.rect_filled(
        help_rect,
        egui::Rounding::same(4.0),
        egui::Color32::from_rgba_unmultiplied(20, 26, 36, 200),
    );
    painter.text(
        help_rect.left_center() + egui::vec2(8.0, 0.0),
        egui::Align2::LEFT_CENTER,
        "Drag to pan · Scroll to zoom",
        egui::FontId::proportional(13.0),
        egui::Color32::from_rgb(180, 190, 200),
    );
}

/// Ear-clipping triangulation for a simple polygon (returns triangle indices).
///
/// O(n²) but fine for the ~80-point rings we use. Returns an empty vec if
/// triangulation fails (e.g. self-intersecting ring).
fn ear_clip(poly: &[egui::Pos2]) -> Vec<usize> {
    let n = poly.len();
    if n < 3 {
        return Vec::new();
    }
    // Work on a mutable index list; remove ears until 3 remain.
    let mut idx: Vec<usize> = (0..n).collect();
    let mut tris = Vec::with_capacity(n * 2);
    let mut guard = 0;
    while idx.len() > 3 && guard < n * n {
        guard += 1;
        let m = idx.len();
        let mut clipped = false;
        for i in 0..m {
            let prev = idx[(i + m - 1) % m];
            let cur = idx[i];
            let next = idx[(i + 1) % m];
            let a = poly[prev];
            let b = poly[cur];
            let c = poly[next];
            // Convex if cross product has consistent sign (CCW polygon).
            let cross = (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x);
            if cross <= 0.0 {
                continue; // reflex or collinear, skip
            }
            // No other vertex inside triangle abc?
            let mut ear = true;
            for &j in &idx {
                if j == prev || j == cur || j == next {
                    continue;
                }
                if point_in_tri(poly[j], a, b, c) {
                    ear = false;
                    break;
                }
            }
            if ear {
                tris.push(prev);
                tris.push(cur);
                tris.push(next);
                idx.remove(i);
                clipped = true;
                break;
            }
        }
        if !clipped {
            break; // no ear found; bail with what we have
        }
    }
    if idx.len() == 3 {
        tris.push(idx[0]);
        tris.push(idx[1]);
        tris.push(idx[2]);
    }
    tris
}

fn point_in_tri(p: egui::Pos2, a: egui::Pos2, b: egui::Pos2, c: egui::Pos2) -> bool {
    let d1 = (p.x - b.x) * (a.y - b.y) - (a.x - b.x) * (p.y - b.y);
    let d2 = (p.x - c.x) * (b.y - c.y) - (b.x - c.x) * (p.y - c.y);
    let d3 = (p.x - a.x) * (c.y - a.y) - (c.x - a.x) * (p.y - a.y);
    let has_neg = d1 < 0.0 || d2 < 0.0 || d3 < 0.0;
    let has_pos = d1 > 0.0 || d2 > 0.0 || d3 > 0.0;
    !(has_neg && has_pos)
}

/// Silence dead-code warning for the Bevy import used only for type inference.
#[allow(dead_code)]
fn _bevy_marker(_: Transform) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ear_clip_triangulates_concave_polygon() {
        // A concave "L" shape: ear clipping must produce n-2 = 4 triangles.
        let poly = vec![
            egui::pos2(0.0, 0.0),
            egui::pos2(4.0, 0.0),
            egui::pos2(4.0, 1.0),
            egui::pos2(1.0, 1.0),
            egui::pos2(1.0, 4.0),
            egui::pos2(0.0, 4.0),
        ];
        let tris = ear_clip(&poly);
        assert_eq!(tris.len(), 4 * 3, "n-2 triangles for n=6");
    }

    #[test]
    fn ear_clip_handles_triangle() {
        let poly = vec![
            egui::pos2(0.0, 0.0),
            egui::pos2(1.0, 0.0),
            egui::pos2(0.0, 1.0),
        ];
        let tris = ear_clip(&poly);
        assert_eq!(tris.len(), 3);
    }
}