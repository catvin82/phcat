//! States and countries built from real geopolitical borders.
//!
//! Parses `geojson/countries.geojson` (Natural Earth admin-0 boundaries) and
//! assigns each land ring (from `worldmap::land_data`) to the country whose
//! polygon contains it. Each country becomes one State with its real border
//! rings — no Voronoi approximation. Produces stable IDs + colors + a
//! per-pixel state map for fast overlay rendering and click-picking.

use std::collections::HashMap;
use std::path::Path;

use serde::Serialize;
use crate::worldmap::{land_data, TEX_H, TEX_W};

/// A state. With admin-0 data, one state == one country.
#[derive(Debug, Clone, Serialize)]
pub struct State {
    pub id: String,                     // "state_<slug>"
    pub display: String,                // human-readable name
    pub country_id: String,             // "country_<slug>" (== state id here)
    pub iso_a2: String,                 // ISO 3166-1 alpha-2
    pub iso_a3: String,                 // ISO 3166-1 alpha-3
    pub color: [f32; 3],                // RGB in 0..1
    pub land_ring_indices: Vec<usize>,  // indices into land_data()
    pub centroid_lon: f32,
    pub centroid_lat: f32,
}

/// A country (== state in admin-0 data).
#[derive(Debug, Clone, Serialize)]
pub struct Country {
    pub id: String,
    pub display: String,
    pub iso_a2: String,
    pub iso_a3: String,
    pub color: [f32; 3],
    pub centroid_lon: f32,
    pub centroid_lat: f32,
}

/// Container for all states and countries.
#[derive(Debug, Clone, Serialize)]
pub struct States {
    pub states: HashMap<String, State>,
    pub countries: HashMap<String, Country>,
    /// Per-pixel state assignment at reduced resolution.
    /// u32::MAX = ocean / unassigned. Index = py * map_w + px.
    pub state_map: Vec<u32>,
    pub map_w: usize,
    pub map_h: usize,
    /// Lookup: state index (into this list) -> state id.
    pub state_list: Vec<String>,
}

/// Slugify: lowercase, non-alphanumeric -> `_`, collapse, trim.
fn slugify(s: &str) -> String {
    let mut out = String::new();
    let mut last_us = false;
    for c in s.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
            last_us = false;
        } else if !last_us {
            out.push('_');
            last_us = true;
        }
    }
    out.trim_matches('_').to_string()
}

/// HSV (h 0..360, s/v 0..1) -> RGB.
fn hsv_to_rgb(h: f32, s: f32, v: f32) -> [f32; 3] {
    let c = v * s;
    let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
    let m = v - c;
    let (r, g, b) = if h < 60.0 {
        (c, x, 0.0)
    } else if h < 120.0 {
        (x, c, 0.0)
    } else if h < 180.0 {
        (0.0, c, x)
    } else if h < 240.0 {
        (0.0, x, c)
    } else if h < 300.0 {
        (x, 0.0, c)
    } else {
        (c, 0.0, x)
    };
    [r + m, g + m, b + m]
}

/// One country's polygon set from countries.geojson.
struct CountryPoly {
    name: String,
    iso_a2: String,
    iso_a3: String,
    /// Outer rings (lon, lat). Holes ignored for assignment.
    rings: Vec<Vec<(f32, f32)>>,
    /// Bounding box (min_lon, min_lat, max_lon, max_lat).
    bbox: (f32, f32, f32, f32),
    centroid: (f32, f32),
}

/// Load country polygons from geojson/countries.geojson.
fn load_country_polys() -> Vec<CountryPoly> {
    let manifest_dir = std::env::var("CARGO_MANIFEST_DIR").unwrap_or_else(|_| ".".into());
    let path = Path::new(&manifest_dir)
        .join("../geojson/countries.geojson")
        .canonicalize()
        .unwrap_or_else(|_| Path::new(&manifest_dir).join("../geojson/countries.geojson"));
    let contents = std::fs::read_to_string(&path)
        .unwrap_or_else(|_| panic!("failed to read {}", path.display()));
    let gj: serde_json::Value = serde_json::from_str(&contents).expect("invalid countries geojson");

    let mut out = Vec::new();
    let feats = gj["features"].as_array().expect("features array");
    for f in feats {
        let props = &f["properties"];
        let name = props["name"].as_str().unwrap_or("").to_string();
        let iso_a2 = props["ISO3166-1-Alpha-2"].as_str().unwrap_or("").to_string();
        let iso_a3 = props["ISO3166-1-Alpha-3"].as_str().unwrap_or("").to_string();
        let geom = &f["geometry"];
        let polys = geom["coordinates"].as_array().expect("multipolygon coords");

        let mut rings: Vec<Vec<(f32, f32)>> = Vec::new();
        let mut min_lon = f32::MAX;
        let mut min_lat = f32::MAX;
        let mut max_lon = f32::MIN;
        let mut max_lat = f32::MIN;
        let mut sum_lon = 0.0f64;
        let mut sum_lat = 0.0f64;
        let mut n = 0u64;

        for poly in polys {
            let poly_rings = poly.as_array().expect("polygon rings");
            // First ring is outer; rest are holes (skipped for fill/assignment).
            if let Some(outer) = poly_rings.first() {
                let pts = outer.as_array().expect("outer ring");
                let mut ring: Vec<(f32, f32)> = Vec::with_capacity(pts.len());
                for p in pts {
                    let lon = p[0].as_f64().unwrap_or(0.0) as f32;
                    let lat = p[1].as_f64().unwrap_or(0.0) as f32;
                    ring.push((lon, lat));
                    if lon < min_lon { min_lon = lon; }
                    if lon > max_lon { max_lon = lon; }
                    if lat < min_lat { min_lat = lat; }
                    if lat > max_lat { max_lat = lat; }
                    sum_lon += lon as f64;
                    sum_lat += lat as f64;
                    n += 1;
                }
                rings.push(ring);
            }
        }
        if rings.is_empty() {
            continue;
        }
        let centroid = if n > 0 {
            ((sum_lon / n as f64) as f32, (sum_lat / n as f64) as f32)
        } else {
            ((min_lon + max_lon) * 0.5, (min_lat + max_lat) * 0.5)
        };
        out.push(CountryPoly {
            name,
            iso_a2,
            iso_a3,
            rings,
            bbox: (min_lon, min_lat, max_lon, max_lat),
            centroid,
        });
    }
    out
}

/// Ray-casting point-in-polygon test.
fn point_in_ring(lon: f32, lat: f32, ring: &[(f32, f32)]) -> bool {
    let mut inside = false;
    let n = ring.len();
    if n < 3 {
        return false;
    }
    let mut j = n - 1;
    for i in 0..n {
        let (xi, yi) = ring[i];
        let (xj, yj) = ring[j];
        if ((yi > lat) != (yj > lat))
            && (lon < (xj - xi) * (lat - yi) / (yj - yi) + xi)
        {
            inside = !inside;
        }
        j = i;
    }
    inside
}

/// Build the full States structure from real country borders.
pub fn build_states() -> States {
    let polys = load_country_polys();

    // Map each country to a stable index + color (golden-angle hue).
    const GOLDEN_ANGLE: f32 = 137.508;
    let mut states: HashMap<String, State> = HashMap::new();
    let mut countries: HashMap<String, Country> = HashMap::new();
    let mut state_list: Vec<String> = Vec::new();

    // Precompute each country's state id + color.
    let mut poly_meta: Vec<(String, String, String, [f32; 3], (f32, f32))> = Vec::new();
    for (idx, p) in polys.iter().enumerate() {
        let slug = slugify(&p.name);
        let id = format!("state_{}", slug);
        let country_id = format!("country_{}", slug);
        let hue = (idx as f32 * GOLDEN_ANGLE) % 360.0;
        let color = hsv_to_rgb(hue, 0.55, 0.85);
        poly_meta.push((id.clone(), country_id.clone(), p.name.clone(), color, p.centroid));
        state_list.push(id.clone());
        states.insert(
            id.clone(),
            State {
                id: id.clone(),
                display: p.name.clone(),
                country_id: country_id.clone(),
                iso_a2: p.iso_a2.clone(),
                iso_a3: p.iso_a3.clone(),
                color,
                land_ring_indices: Vec::new(),
                centroid_lon: p.centroid.0,
                centroid_lat: p.centroid.1,
            },
        );
        countries.insert(
            country_id.clone(),
            Country {
                id: country_id.clone(),
                display: p.name.clone(),
                iso_a2: p.iso_a2.clone(),
                iso_a3: p.iso_a3.clone(),
                color,
                centroid_lon: p.centroid.0,
                centroid_lat: p.centroid.1,
            },
        );
    }

    // Assign each land ring to the country whose polygon contains it.
    // Grid-bucket country bboxes for speed: 64x64 grid over the world.
    let grid_n = 64usize;
    let cell_w = 360.0 / grid_n as f32;
    let cell_h = 180.0 / grid_n as f32;
    let mut grid: Vec<Vec<usize>> = vec![Vec::new(); grid_n * grid_n];
    for (pi, p) in polys.iter().enumerate() {
        let (min_lon, min_lat, max_lon, max_lat) = p.bbox;
        let gx0 = (((min_lon + 180.0) / cell_w) as usize).min(grid_n - 1);
        let gx1 = (((max_lon + 180.0) / cell_w) as usize).min(grid_n - 1);
        let gy0 = (((90.0 - max_lat) / cell_h) as usize).min(grid_n - 1);
        let gy1 = (((90.0 - min_lat) / cell_h) as usize).min(grid_n - 1);
        for gy in gy0..=gy1 {
            for gx in gx0..=gx1 {
                grid[gy * grid_n + gx].push(pi);
            }
        }
    }

    let land = land_data();
    for (ring_idx, ring) in land.iter().enumerate() {
        if ring.len() < 3 {
            continue;
        }
        // Test the first vertex (rings are small enough that any vertex works;
        // for huge rings the first vertex is on the border, so use centroid).
        let cnt = ring.len() as f32;
        let clon = ring.iter().map(|(lo, _)| *lo).sum::<f32>() / cnt;
        let clat = ring.iter().map(|(_, la)| *la).sum::<f32>() / cnt;

        let gx = (((clon + 180.0) / cell_w) as usize).min(grid_n - 1);
        let gy = (((90.0 - clat) / cell_h) as usize).min(grid_n - 1);

        let mut assigned: Option<usize> = None;
        for &pi in &grid[gy * grid_n + gx] {
            let p = &polys[pi];
            let (min_lon, min_lat, max_lon, max_lat) = p.bbox;
            if clon < min_lon || clon > max_lon || clat < min_lat || clat > max_lat {
                continue;
            }
            // Check outer rings; inside any => inside country.
            let inside = p.rings.iter().any(|r| point_in_ring(clon, clat, r));
            if inside {
                assigned = Some(pi);
                break;
            }
        }
        // Fallback: if no polygon contains the centroid (e.g. tiny island
        // whose centroid falls just offshore), assign to nearest country by
        // centroid distance.
        if assigned.is_none() {
            let mut best = f32::MAX;
            for (pi, p) in polys.iter().enumerate() {
                let dx = clon - p.centroid.0;
                let dy = clat - p.centroid.1;
                let d2 = dx * dx + dy * dy;
                if d2 < best {
                    best = d2;
                    assigned = Some(pi);
                }
            }
        }
        if let Some(pi) = assigned {
            let (sid, _, _, _, _) = &poly_meta[pi];
            if let Some(st) = states.get_mut(sid) {
                st.land_ring_indices.push(ring_idx);
            }
        }
    }

    // Build per-pixel state map at 1/4 resolution for overlay + picking.
    let map_scale = 4usize;
    let map_w = TEX_W as usize / map_scale;
    let map_h = TEX_H as usize / map_scale;
    let mut state_map = vec![u32::MAX; map_w * map_h];

    // Rasterize each country's rings into the map with its state index.
    // state index = position in state_list.
    let state_index: HashMap<&str, u32> = state_list
        .iter()
        .enumerate()
        .map(|(i, s)| (s.as_str(), i as u32))
        .collect();

    for (pi, p) in polys.iter().enumerate() {
        let (sid, _, _, _, _) = &poly_meta[pi];
        let si = state_index[sid.as_str()];
        for ring in &p.rings {
            let pts: Vec<(f32, f32)> = ring
                .iter()
                .map(|(lon, lat)| {
                    let x = (lon + 180.0) / 360.0 * map_w as f32;
                    let y = (90.0 - lat) / 180.0 * map_h as f32;
                    (x, y)
                })
                .collect();
            scanline_fill_map(&mut state_map, map_w, map_h, &pts, si);
        }
    }

    States {
        states,
        countries,
        state_map,
        map_w,
        map_h,
        state_list,
    }
}

/// Scanline-fill a state index into the map (overwrite).
fn scanline_fill_map(map: &mut [u32], w: usize, h: usize, pts: &[(f32, f32)], si: u32) {
    let min_y = pts.iter().map(|p| p.1).fold(f32::MAX, f32::min).floor() as i32;
    let max_y = pts.iter().map(|p| p.1).fold(f32::MIN, f32::max).ceil() as i32;
    for y in min_y..=max_y {
        if y < 0 || y >= h as i32 {
            continue;
        }
        let mut xs: Vec<i32> = Vec::new();
        let n = pts.len();
        for i in 0..n {
            let a = pts[i];
            let b = pts[(i + 1) % n];
            if (a.1 <= y as f32 && b.1 > y as f32) || (b.1 <= y as f32 && a.1 > y as f32) {
                let t = (y as f32 - a.1) / (b.1 - a.1);
                xs.push((a.0 + t * (b.0 - a.0)) as i32);
            }
        }
        xs.sort_unstable();
        let mut i = 0;
        while i + 1 < xs.len() {
            let x0 = xs[i].max(0) as usize;
            let x1 = (xs[i + 1] as usize).min(w - 1);
            for x in x0..=x1 {
                map[y as usize * w + x] = si;
            }
            i += 2;
        }
    }
}

/// Resource wrapper for Bevy.
#[derive(bevy::prelude::Resource, Clone)]
pub struct StateRes(pub States);

impl Default for StateRes {
    fn default() -> Self {
        Self(build_states())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn slugify_basic() {
        assert_eq!(slugify("West Afghanistan"), "west_afghanistan");
        assert_eq!(slugify("New York"), "new_york");
        assert_eq!(slugify("  spaces  "), "spaces");
    }

    #[test]
    fn country_count_in_range() {
        let s = build_states();
        // 258 features in countries.geojson; allow a little slack.
        assert!(
            s.countries.len() >= 150 && s.countries.len() <= 300,
            "country count {} not in [150, 300]",
            s.countries.len()
        );
    }

    #[test]
    fn state_count_matches_countries() {
        let s = build_states();
        assert_eq!(
            s.states.len(),
            s.countries.len(),
            "admin-0 data: states should equal countries"
        );
    }

    #[test]
    fn state_id_format() {
        let s = build_states();
        let re = regex::Regex::new(r"^state_[a-z0-9_]+$").unwrap();
        for id in s.states.keys() {
            assert!(re.is_match(id), "bad state id: {}", id);
        }
        assert_eq!(s.states.len(), s.states.keys().collect::<HashSet<_>>().len());
    }

    #[test]
    fn every_land_ring_assigned() {
        let s = build_states();
        let land = land_data();
        let land_rings: usize = land.iter().filter(|r| r.len() >= 3).count();
        let assigned: usize = s.states.values().map(|st| st.land_ring_indices.len()).sum();
        assert_eq!(
            assigned, land_rings,
            "assigned {} of {} land rings",
            assigned, land_rings
        );
    }

    #[test]
    fn afro_eurasia_has_many_states() {
        // Real borders: the Europe/Africa/Asia band must have many states.
        let s = build_states();
        let mut distinct = HashSet::new();
        for py in 0..s.map_h {
            let lat = 90.0 - (py as f32 + 0.5) / s.map_h as f32 * 180.0;
            if !(0.0..=60.0).contains(&lat) {
                continue;
            }
            for px in 0..s.map_w {
                let lon = (px as f32 + 0.5) / s.map_w as f32 * 360.0 - 180.0;
                if !(-20.0..=60.0).contains(&lon) {
                    continue;
                }
                let v = s.state_map[py * s.map_w + px];
                if v != u32::MAX {
                    distinct.insert(v);
                }
            }
        }
        assert!(
            distinct.len() > 20,
            "Afro-Eurasia band only has {} distinct states",
            distinct.len()
        );
    }

    #[test]
    fn known_countries_present() {
        let s = build_states();
        // Spot-check a few major countries exist by display name.
        let names: HashSet<&str> = s.countries.values().map(|c| c.display.as_str()).collect();
        for want in &["China", "India", "Brazil", "Egypt", "France"] {
            assert!(names.contains(want), "missing country: {}", want);
        }
    }

    #[test]
    fn iso_codes_present() {
        let s = build_states();
        // Most countries should have ISO codes.
        let with_a2 = s.countries.values().filter(|c| !c.iso_a2.is_empty()).count();
        assert!(
            with_a2 > s.countries.len() * 9 / 10,
            "only {}/{} countries have ISO A2",
            with_a2,
            s.countries.len()
        );
    }
}