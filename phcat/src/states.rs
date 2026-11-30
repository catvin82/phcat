//! States and countries built from real geopolitical borders + population centers.
//!
//! - Country borders come from `geojson/countries.geojson` (admin-0).
//! - Each country is subdivided into states using populated places
//!   (`geojson/ne_10m_populated_places.geojson`): places are grouped by
//!   ADM1NAME where available; otherwise a per-country Voronoi on the
//!   country's land rings assigns each ring to its nearest population center.
//! - Produces stable IDs, colors, and a per-pixel state map for overlay/picking.

use std::collections::HashMap;
use std::path::Path;

use serde::Serialize;
use crate::worldmap::{land_data, TEX_H, TEX_W};

/// A state (subdivision of a country).
#[derive(Debug, Clone, Serialize)]
pub struct State {
    pub id: String,                     // "state_<country_slug>_<sub_slug>"
    pub display: String,
    pub country_id: String,             // "country_<slug>"
    pub iso_a2: String,
    pub iso_a3: String,
    pub color: [f32; 3],
    pub land_ring_indices: Vec<usize>,
    pub centroid_lon: f32,
    pub centroid_lat: f32,
    pub population: u64,
    pub seed_name: String,
}

/// A country.
#[derive(Debug, Clone, Serialize)]
pub struct Country {
    pub id: String,
    pub display: String,
    pub iso_a2: String,
    pub iso_a3: String,
    pub color: [f32; 3],
    pub centroid_lon: f32,
    pub centroid_lat: f32,
    pub state_ids: Vec<String>,
}

/// A region: a mid-level grouping of states that the AI manages.
/// ~400 regions total; each contains several states.
#[derive(Debug, Clone, Serialize)]
pub struct Region {
    pub id: String,                 // "region_<n>"
    pub display: String,
    pub country_id: String,
    pub state_ids: Vec<String>,     // states in this region
    pub color: [f32; 3],
    pub centroid_lon: f32,
    pub centroid_lat: f32,
    pub population: u64,
}

/// Container.
#[derive(Debug, Clone, Serialize)]
pub struct States {
    pub states: HashMap<String, State>,
    pub countries: HashMap<String, Country>,
    pub regions: HashMap<String, Region>,
    /// region index -> region id (for the per-pixel region map).
    pub region_list: Vec<String>,
    /// Per-pixel region assignment (u32::MAX = ocean). Built at map resolution.
    pub region_map: Vec<u32>,
    pub rmap_w: usize,
    pub rmap_h: usize,
    pub state_map: Vec<u32>,
    pub map_w: usize,
    pub map_h: usize,
    pub state_list: Vec<String>,
}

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

/// A hand-picked palette of fills that stay distinguishable at small sizes.
///
/// Greedy graph coloring only guarantees *different* colors for neighbours, not
/// *pleasant* ones; feeding it a palette of evenly spaced hues (which is what
/// the old golden-angle code effectively did) produces muddy greens and
/// near-identical blues. These are spread across hue **and** lightness so
/// adjacent countries read as clearly different at a glance.
const COUNTRY_PALETTE: [[f32; 3]; 14] = [
    [0.86, 0.33, 0.36], // red
    [0.29, 0.55, 0.87], // blue
    [0.95, 0.68, 0.25], // amber
    [0.36, 0.72, 0.45], // green
    [0.72, 0.45, 0.85], // violet
    [0.90, 0.52, 0.28], // orange
    [0.35, 0.78, 0.78], // teal
    [0.82, 0.42, 0.62], // pink
    [0.60, 0.68, 0.30], // olive
    [0.45, 0.48, 0.62], // slate
    [0.78, 0.80, 0.42], // yellow-green
    [0.55, 0.40, 0.30], // brown
    [0.40, 0.62, 0.55], // sea green
    [0.68, 0.55, 0.72], // mauve
];

/// Spatial hash cell size, in degrees, for border detection.
///
/// Natural Earth 10m borders share identical vertices, so rounding to 0.01°
/// (~1 km) makes shared points land in the same cell without merging distinct
/// borders that merely pass close to each other.
const BORDER_CELL: f32 = 0.01;

/// Build a country adjacency graph from shared border vertices.
///
/// Two countries are neighbours when any of their ring vertices falls in the
/// same spatial-hash cell. This is what makes proper map coloring possible:
/// without an adjacency graph, "colour so neighbours differ" is not expressible.
fn build_adjacency(polys: &[CountryPoly]) -> Vec<Vec<usize>> {
    use std::collections::{HashMap, HashSet};

    let mut cells: HashMap<(i32, i32), Vec<usize>> = HashMap::new();
    for (idx, poly) in polys.iter().enumerate() {
        for ring in &poly.rings {
            for (lon, lat) in ring {
                let key = (
                    (lon / BORDER_CELL).round() as i32,
                    (lat / BORDER_CELL).round() as i32,
                );
                cells.entry(key).or_default().push(idx);
            }
        }
    }

    let mut adj: Vec<HashSet<usize>> = vec![HashSet::new(); polys.len()];
    for members in cells.values() {
        // A cell shared by k countries makes all k mutually adjacent.
        for i in 0..members.len() {
            for j in (i + 1)..members.len() {
                let (a, b) = (members[i], members[j]);
                if a != b {
                    adj[a].insert(b);
                    adj[b].insert(a);
                }
            }
        }
    }

    adj.into_iter()
        .map(|s| s.into_iter().collect())
        .collect()
}

/// Greedy (Welsh–Powell) graph coloring.
///
/// Countries are coloured highest-degree first, each taking the lowest-indexed
/// palette colour no neighbour already has. Returns a palette index per country.
///
/// This is a heuristic, not a minimum coloring: with 14 colours and a planar
/// graph the four-colour theorem guarantees a 4-colouring exists, but greedy
/// needs more. Fourteen is comfortably above what greedy needs in practice for
/// real borders, and the fallback below guarantees termination regardless.
fn greedy_color(adj: &[Vec<usize>], palette_len: usize) -> Vec<usize> {
    let mut order: Vec<usize> = (0..adj.len()).collect();
    // Highest degree first, ties broken by index for determinism.
    order.sort_by(|a, b| adj[*b].len().cmp(&adj[*a].len()).then(a.cmp(b)));

    let mut colors: Vec<Option<usize>> = vec![None; adj.len()];
    for node in order {
        let mut taken: Vec<bool> = vec![false; palette_len];
        for &nbr in &adj[node] {
            if let Some(c) = colors[nbr] {
                taken[c] = true;
            }
        }
        // Lowest free colour; if the palette is exhausted, reuse 0 rather than
        // panicking — a repeated colour on a rare high-degree node is better
        // than no map at all.
        let pick = taken.iter().position(|t| !t).unwrap_or(0);
        colors[node] = Some(pick);
    }
    colors.into_iter().map(|c| c.unwrap_or(0)).collect()
}

/// Hue in degrees for a palette entry, used to vary state fills.
fn palette_hue(rgb: [f32; 3]) -> f32 {
    let [r, g, b] = rgb;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let d = max - min;
    if d < 1e-6 {
        return 0.0;
    }
    let h = if max == r {
        60.0 * (((g - b) / d).rem_euclid(6.0))
    } else if max == g {
        60.0 * ((b - r) / d + 2.0)
    } else {
        60.0 * ((r - g) / d + 4.0)
    };
    h.rem_euclid(360.0)
}

/// Colour for one state inside a country.
///
/// The brief is that a country reads as **one** colour, with its states as
/// lighter and darker versions of it — so the hue is the country's, fixed, and
/// only lightness varies. A hue shift per state (what this did before) made a
/// single country look like several unrelated countries.
///
/// Lightness walks a fixed cycle so adjacent states differ in brightness, which
/// is the cue that survives at low zoom where hue is hard to judge. The spread
/// is deliberately wide (0.62–1.00) so neighbouring states are clearly
/// separable while still obviously belonging to the same country.
fn state_color(base_hue: f32, sub_idx: usize) -> [f32; 3] {
    const LIGHTNESS: [f32; 5] = [1.00, 0.74, 0.88, 0.66, 0.81];
    let value = LIGHTNESS[sub_idx % LIGHTNESS.len()];
    // Saturation drops slightly as it gets darker, or dark shades go muddy.
    let sat = if value < 0.8 { 0.40 } else { 0.52 };
    hsv_to_rgb(base_hue, sat, value)
}

fn hsv_to_rgb(h: f32, s: f32, v: f32) -> [f32; 3] {
    let c = v * s;
    let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
    let m = v - c;
    let (r, g, b) = if h < 60.0 { (c, x, 0.0) }
        else if h < 120.0 { (x, c, 0.0) }
        else if h < 180.0 { (0.0, c, x) }
        else if h < 240.0 { (0.0, x, c) }
        else if h < 300.0 { (x, 0.0, c) }
        else { (c, 0.0, x) };
    [r + m, g + m, b + m]
}

struct CountryPoly {
    name: String,
    iso_a2: String,
    iso_a3: String,
    rings: Vec<Vec<(f32, f32)>>,
    bbox: (f32, f32, f32, f32),
    centroid: (f32, f32),
}

fn load_country_polys() -> Vec<CountryPoly> {
    let manifest_dir = std::env::var("CARGO_MANIFEST_DIR").unwrap_or_else(|_| ".".into());
    let path = Path::new(&manifest_dir).join("../geojson/countries.geojson");
    let contents = std::fs::read_to_string(&path)
        .unwrap_or_else(|_| panic!("failed to read {}", path.display()));
    let gj: serde_json::Value = serde_json::from_str(&contents).expect("invalid countries geojson");
    let mut out = Vec::new();
    for f in gj["features"].as_array().expect("features") {
        let props = &f["properties"];
        let name = props["name"].as_str().unwrap_or("").to_string();
        let iso_a2 = props["ISO3166-1-Alpha-2"].as_str().unwrap_or("").to_string();
        let iso_a3 = props["ISO3166-1-Alpha-3"].as_str().unwrap_or("").to_string();
        let geom_type = f["geometry"]["type"].as_str().unwrap_or("");
        let polys = f["geometry"]["coordinates"].as_array().expect("coords");
        let mut rings: Vec<Vec<(f32, f32)>> = Vec::new();
        let (mut min_lon, mut min_lat, mut max_lon, mut max_lat) =
            (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        let (mut sum_lon, mut sum_lat, mut n) = (0.0f64, 0.0f64, 0u64);
        // Helper closure to process one outer ring (array of [lon,lat]).
        let process_ring = |outer: &serde_json::Value,
                                rings: &mut Vec<Vec<(f32, f32)>>,
                                min_lon: &mut f32,
                                min_lat: &mut f32,
                                max_lon: &mut f32,
                                max_lat: &mut f32,
                                sum_lon: &mut f64,
                                sum_lat: &mut f64,
                                n: &mut u64| {
            let mut ring = Vec::with_capacity(outer.as_array().map(|a| a.len()).unwrap_or(0));
            for p in outer.as_array().expect("ring pts") {
                let lon = p[0].as_f64().unwrap_or(0.0) as f32;
                let lat = p[1].as_f64().unwrap_or(0.0) as f32;
                ring.push((lon, lat));
                if lon < *min_lon { *min_lon = lon; }
                if lon > *max_lon { *max_lon = lon; }
                if lat < *min_lat { *min_lat = lat; }
                if lat > *max_lat { *max_lat = lat; }
                *sum_lon += lon as f64;
                *sum_lat += lat as f64;
                *n += 1;
            }
            rings.push(ring);
        };
        if geom_type == "Polygon" {
            // coords = [ring][pt]; first ring is outer.
            if let Some(outer) = polys.first() {
                process_ring(outer, &mut rings, &mut min_lon, &mut min_lat,
                             &mut max_lon, &mut max_lat, &mut sum_lon, &mut sum_lat, &mut n);
            }
        } else {
            // MultiPolygon: coords = [poly][ring][pt]; first ring of each poly is outer.
            for poly in polys {
                if let Some(outer) = poly.as_array().and_then(|r| r.first()) {
                    process_ring(outer, &mut rings, &mut min_lon, &mut min_lat,
                                 &mut max_lon, &mut max_lat, &mut sum_lon, &mut sum_lat, &mut n);
                }
            }
        }
        if rings.is_empty() { continue; }
        let centroid = if n > 0 {
            ((sum_lon / n as f64) as f32, (sum_lat / n as f64) as f32)
        } else {
            ((min_lon + max_lon) * 0.5, (min_lat + max_lat) * 0.5)
        };
        out.push(CountryPoly { name, iso_a2, iso_a3, rings, bbox: (min_lon, min_lat, max_lon, max_lat), centroid });
    }
    out
}

#[derive(Clone)]
#[allow(dead_code)]
struct PlaceRec {
    adm0: String,
    adm1: String,
    name_en: String,
    pop: u64,
    lat: f32,
    lon: f32,
    sov_a3: String,
    iso_a2: String,
}

fn load_places() -> Vec<PlaceRec> {
    let manifest_dir = std::env::var("CARGO_MANIFEST_DIR").unwrap_or_else(|_| ".".into());
    let path = Path::new(&manifest_dir).join("../geojson/ne_10m_populated_places.geojson");
    let contents = std::fs::read_to_string(&path)
        .unwrap_or_else(|_| panic!("failed to read {}", path.display()));
    let gj: serde_json::Value = serde_json::from_str(&contents).expect("invalid places geojson");
    let mut out = Vec::new();
    for f in gj["features"].as_array().expect("features") {
        let p = &f["properties"];
        let adm1 = p["ADM1NAME"].as_str().unwrap_or("");
        if adm1.is_empty() { continue; }
        out.push(PlaceRec {
            adm0: p["ADM0NAME"].as_str().unwrap_or("").to_string(),
            adm1: adm1.to_string(),
            name_en: p["NAME_EN"].as_str().unwrap_or("").to_string(),
            pop: p["POP2020"].as_u64().unwrap_or(0),
            lat: p["LATITUDE"].as_f64().unwrap_or(0.0) as f32,
            lon: p["LONGITUDE"].as_f64().unwrap_or(0.0) as f32,
            sov_a3: p["SOV_A3"].as_str().unwrap_or("").to_string(),
            iso_a2: p["ISO_A2"].as_str().unwrap_or("").to_string(),
        });
    }
    out
}

/// Cardinal direction from a reference centroid to a point.
fn direction_from(lon: f32, lat: f32, c_lon: f32, c_lat: f32) -> &'static str {
    let dx = lon - c_lon;
    let dy = lat - c_lat;
    if dy > 0.0 && dy.abs() > dx.abs() {
        "North"
    } else if dy < 0.0 && (-dy) > dx.abs() {
        "South"
    } else if dx > 0.0 {
        "East"
    } else {
        "West"
    }
}

fn point_in_ring(lon: f32, lat: f32, ring: &[(f32, f32)]) -> bool {
    let mut inside = false;
    let n = ring.len();
    if n < 3 { return false; }
    let mut j = n - 1;
    for i in 0..n {
        let (xi, yi) = ring[i];
        let (xj, yj) = ring[j];
        if ((yi > lat) != (yj > lat)) && (lon < (xj - xi) * (lat - yi) / (yj - yi) + xi) {
            inside = !inside;
        }
        j = i;
    }
    inside
}

#[allow(dead_code)]
pub fn build_states() -> States {
    build_states_impl(false)
}

/// Build states; `debug` enables the (expensive) per-pixel region map that
/// only the debug overlay needs. Non-debug runs skip it for fast startup.
pub fn build_states_impl(debug: bool) -> States {
    let polys = load_country_polys();
    let places = load_places();

    // Group places by ISO3 (SOV_A3) -> by ADM1NAME.
    // This handles name mismatches (e.g. "Congo (Kinshasa)" vs
    // "Democratic Republic of the Congo" — both have SOV_A3=COD).
    let mut places_by_iso3: HashMap<String, HashMap<String, Vec<PlaceRec>>> = HashMap::new();
    for p in places {
        if p.sov_a3.is_empty() { continue; }
        places_by_iso3
            .entry(p.sov_a3.clone())
            .or_default()
            .entry(p.adm1.clone())
            .or_default()
            .push(p);
    }

    let mut states: HashMap<String, State> = HashMap::new();
    let mut countries: HashMap<String, Country> = HashMap::new();
    let mut state_list: Vec<String> = Vec::new();

    // Colour countries so no two sharing a border get the same fill.
    //
    // The old code assigned hue by index (`idx * golden_angle`), which cannot
    // see borders at all — neighbours landed on similar hues by accident. Now
    // the border graph drives a greedy coloring over a fixed palette.
    let adjacency = build_adjacency(&polys);
    let country_palette_idx = greedy_color(&adjacency, COUNTRY_PALETTE.len());

    // For each country, build its states (subdivisions).
    for (idx, poly) in polys.iter().enumerate() {
        let country_slug = slugify(&poly.name);
        let country_id = format!("country_{}", country_slug);
        let country_color = COUNTRY_PALETTE[country_palette_idx[idx]];
        let country_hue = palette_hue(country_color);

        // Find this country's subdivisions by ISO3 code.
        let adm1_map = places_by_iso3.get(&poly.iso_a3);
        let mut country_state_ids: Vec<String> = Vec::new();

        if let Some(adm1_map) = adm1_map {
            // Determine target state count based on country area.
            // Small countries (e.g. Luxembourg, Switzerland) get 1 state;
            // large countries get up to 50.
            let bbox_area = (poly.bbox.2 - poly.bbox.0) * (poly.bbox.3 - poly.bbox.1);
            let target_max = if bbox_area < 2.0 {
                1 // tiny countries: 1 state
            } else if bbox_area < 10.0 {
                3 // small countries: up to 3
            } else if bbox_area < 30.0 {
                8 // medium countries: up to 8
            } else {
                50 // large countries: up to 50
            };

            let mut subs: Vec<(String, Vec<PlaceRec>)> =
                adm1_map.iter().map(|(k, v)| (k.clone(), v.to_vec())).collect();

            // If too many, merge smallest-population subdivisions into the
            // nearest larger one until <= target_max.
            while subs.len() > target_max {
                let smallest_idx = subs.iter()
                    .enumerate()
                    .min_by_key(|(_, (_, m))| m.iter().map(|p| p.pop).sum::<u64>())
                    .map(|(i, _)| i)
                    .unwrap();
                let (_, smallest) = subs.remove(smallest_idx);
                let sc_lon = smallest.iter().map(|p| p.lon).sum::<f32>() / smallest.len() as f32;
                let sc_lat = smallest.iter().map(|p| p.lat).sum::<f32>() / smallest.len() as f32;
                let mut best_idx = 0;
                let mut best_dist = f32::MAX;
                for (i, (_, m)) in subs.iter().enumerate() {
                    let clon = m.iter().map(|p| p.lon).sum::<f32>() / m.len() as f32;
                    let clat = m.iter().map(|p| p.lat).sum::<f32>() / m.len() as f32;
                    let dx = sc_lon - clon;
                    let dy = sc_lat - clat;
                    let d2 = dx * dx + dy * dy;
                    if d2 < best_dist { best_dist = d2; best_idx = i; }
                }
                subs[best_idx].1.extend(smallest);
            }

            // If too few AND country is large enough, split the largest.
            let target_min = if bbox_area < 2.0 { 1 }
                else if bbox_area < 10.0 { 1 }
                else { 3 };
            while subs.len() < target_min {
                let largest_idx = subs.iter()
                    .enumerate()
                    .max_by_key(|(_, (_, m))| m.iter().map(|p| p.pop).sum::<u64>())
                    .map(|(i, _)| i)
                    .unwrap();
                let (_, largest) = subs.remove(largest_idx);
                if largest.len() < 2 { break; }
                let mid = largest.len() / 2;
                let mut a = Vec::with_capacity(mid);
                let mut b = Vec::with_capacity(largest.len() - mid);
                for (i, p) in largest.into_iter().enumerate() {
                    if i < mid { a.push(p); } else { b.push(p); }
                }
                let base = subs.first().map(|(n, _)| n.clone()).unwrap_or_default();
                subs.push((format!("{} North", base), a));
                subs.push((format!("{} South", base), b));
            }

            for (sub_idx, (adm1, members)) in subs.into_iter().enumerate() {
                let sub_slug = slugify(&adm1);
                let state_id = format!("state_{}_{}", country_slug, sub_slug);
                let seed = members.iter().max_by_key(|p| p.pop).unwrap();
                let pop: u64 = members.iter().map(|p| p.pop).sum();
                let cnt = members.len() as f32;
                let clon = members.iter().map(|p| p.lon).sum::<f32>() / cnt;
                let clat = members.iter().map(|p| p.lat).sum::<f32>() / cnt;
                // Neighbouring states must be tellable apart: golden-angle hue
                // plus an alternating lightness cycle (see `state_color`).
                let color = state_color(country_hue, sub_idx);

                let display = if seed.pop as f32 > pop as f32 * 0.5 {
                    seed.name_en.clone()
                } else {
                    adm1.clone()
                };

                let st = State {
                    id: state_id.clone(),
                    display,
                    country_id: country_id.clone(),
                    iso_a2: poly.iso_a2.clone(),
                    iso_a3: poly.iso_a3.clone(),
                    color,
                    land_ring_indices: Vec::new(),
                    centroid_lon: clon,
                    centroid_lat: clat,
                    population: pop,
                    seed_name: seed.name_en.clone(),
                };
                state_list.push(state_id.clone());
                country_state_ids.push(state_id.clone());
                states.insert(state_id, st);
            }
        }

        // If no ADM1 subdivisions, make a single state covering the country.
        if country_state_ids.is_empty() {
            let state_id = format!("state_{}", country_slug);
            let st = State {
                id: state_id.clone(),
                display: poly.name.clone(),
                country_id: country_id.clone(),
                iso_a2: poly.iso_a2.clone(),
                iso_a3: poly.iso_a3.clone(),
                color: country_color,
                land_ring_indices: Vec::new(),
                centroid_lon: poly.centroid.0,
                centroid_lat: poly.centroid.1,
                population: 0,
                seed_name: String::new(),
            };
            state_list.push(state_id.clone());
            country_state_ids.push(state_id.clone());
            states.insert(state_id, st);
        }

        // Dedupe country_state_ids (slug collisions can produce duplicates).
        country_state_ids.sort();
        country_state_ids.dedup();

        countries.insert(country_id.clone(), Country {
            id: country_id.clone(),
            display: poly.name.clone(),
            iso_a2: poly.iso_a2.clone(),
            iso_a3: poly.iso_a3.clone(),
            color: country_color,
            centroid_lon: poly.centroid.0,
            centroid_lat: poly.centroid.1,
            state_ids: country_state_ids,
        });
    }

    // Dedupe state_list (slug collisions).
    state_list.sort();
    state_list.dedup();

    // Assign each land ring to a state within its country.
    // 1) Find which country contains the ring (point-in-polygon, grid-bucketed).
    // 2) Within that country, assign to nearest state seed (Voronoi).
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

    // Precompute state seeds per country for fast Voronoi.
    // country_id -> Vec<(state_id, lon, lat)>
    let mut country_seeds: HashMap<String, Vec<(String, f32, f32)>> = HashMap::new();
    for st in states.values() {
        country_seeds
            .entry(st.country_id.clone())
            .or_default()
            .push((st.id.clone(), st.centroid_lon, st.centroid_lat));
    }

    let land = land_data();
    for (ring_idx, ring) in land.iter().enumerate() {
        if ring.len() < 3 { continue; }
        let cnt = ring.len() as f32;
        let clon = ring.iter().map(|(lo, _)| *lo).sum::<f32>() / cnt;
        let clat = ring.iter().map(|(_, la)| *la).sum::<f32>() / cnt;

        // Find country.
        let gx = (((clon + 180.0) / cell_w) as usize).min(grid_n - 1);
        let gy = (((90.0 - clat) / cell_h) as usize).min(grid_n - 1);
        let mut country_idx: Option<usize> = None;
        for &pi in &grid[gy * grid_n + gx] {
            let p = &polys[pi];
            let (min_lon, min_lat, max_lon, max_lat) = p.bbox;
            if clon < min_lon || clon > max_lon || clat < min_lat || clat > max_lat { continue; }
            if p.rings.iter().any(|r| point_in_ring(clon, clat, r)) {
                country_idx = Some(pi);
                break;
            }
        }
        let country_idx = match country_idx {
            Some(i) => i,
            None => {
                // Fallback: nearest country by centroid distance.
                let mut best = f32::MAX;
                let mut bi = 0usize;
                for (pi, p) in polys.iter().enumerate() {
                    let dx = clon - p.centroid.0;
                    let dy = clat - p.centroid.1;
                    let d2 = dx * dx + dy * dy;
                    if d2 < best { best = d2; bi = pi; }
                }
                bi
            }
        };
        let country_id = format!("country_{}", slugify(&polys[country_idx].name));

        // Assign to nearest state seed within this country.
        let seeds = &country_seeds[&country_id];
        let mut best_dist = f32::MAX;
        let mut best_sid: Option<&String> = None;
        for (sid, slon, slat) in seeds {
            let dx = clon - slon;
            let dy = clat - slat;
            let d2 = dx * dx + dy * dy;
            if d2 < best_dist {
                best_dist = d2;
                best_sid = Some(sid);
            }
        }
        if let Some(sid) = best_sid {
            if let Some(st) = states.get_mut(sid) {
                st.land_ring_indices.push(ring_idx);
            }
        }
    }

    // Build per-pixel state map at 1/4 resolution.
    // 1) Rasterize a land mask from all land rings (ocean = u32::MAX).
    // 2) Rasterize a country map (which country each land pixel belongs to).
    // 3) For each land pixel, find nearest state seed *within its country*.
    let map_scale = 2usize;
    let map_w = TEX_W as usize / map_scale;
    let map_h = TEX_H as usize / map_scale;
    let mut state_map = vec![u32::MAX; map_w * map_h];

    // Land mask from land rings.
    let mut land_mask = vec![false; map_w * map_h];
    for ring in land_data() {
        if ring.len() < 3 { continue; }
        let pts: Vec<(f32, f32)> = ring.iter().map(|(lon, lat)| {
            let x = (lon + 180.0) / 360.0 * map_w as f32;
            let y = (90.0 - lat) / 180.0 * map_h as f32;
            (x, y)
        }).collect();
        scanline_fill_bool(&mut land_mask, map_w, map_h, &pts);
    }

    // Country map: for each land pixel, which country (index into polys) owns it.
    // We rasterize each country's polygons with its index.
    let mut country_map = vec![u32::MAX; map_w * map_h];
    for (pi, p) in polys.iter().enumerate() {
        for ring in &p.rings {
            let pts: Vec<(f32, f32)> = ring.iter().map(|(lon, lat)| {
                let x = (lon + 180.0) / 360.0 * map_w as f32;
                let y = (90.0 - lat) / 180.0 * map_h as f32;
                (x, y)
            }).collect();
            scanline_fill_u32(&mut country_map, map_w, map_h, &pts, pi as u32);
        }
    }

    // State seeds in map pixel coords, indexed by state index.
    let state_index: HashMap<&str, u32> = state_list.iter().enumerate()
        .map(|(i, s)| (s.as_str(), i as u32)).collect();
    let mut seeds: Vec<(u32, f32, f32)> = vec![(u32::MAX, 0.0, 0.0); state_list.len()];
    // Map each state to its country index for filtering.
    let mut state_country: Vec<u32> = vec![u32::MAX; state_list.len()];
    for st in states.values() {
        let idx = state_index[st.id.as_str()] as usize;
        let px = (st.centroid_lon + 180.0) / 360.0 * map_w as f32;
        let py = (90.0 - st.centroid_lat) / 180.0 * map_h as f32;
        seeds[idx] = (idx as u32, px, py);
        // Find country index for this state.
        let country_slug = slugify(&st.country_id.replace("country_", ""));
        if let Some(pi) = polys.iter().position(|p| slugify(&p.name) == country_slug) {
            state_country[idx] = pi as u32;
        }
    }

    // Grid-bucket seeds: store state indices.
    let grid_n = 32usize;
    let cell_w = map_w as f32 / grid_n as f32;
    let cell_h = map_h as f32 / grid_n as f32;
    let mut grid: Vec<Vec<u32>> = vec![Vec::new(); grid_n * grid_n];
    for (si, &(_, px, py)) in seeds.iter().enumerate() {
        if px == 0.0 && py == 0.0 { continue; } // empty slot
        let gx = ((px / cell_w) as usize).min(grid_n - 1);
        let gy = ((py / cell_h) as usize).min(grid_n - 1);
        grid[gy * grid_n + gx].push(si as u32);
    }

    // For each land pixel, find nearest state seed within its country.
    use rayon::prelude::*;
    state_map.par_chunks_mut(map_w).enumerate().for_each(|(py, row)| {
        for px in 0..map_w {
            if !land_mask[py * map_w + px] { continue; }
            let cm = country_map[py * map_w + px];
            let fx = px as f32 + 0.5;
            let fy = py as f32 + 0.5;
            let gx = ((fx / cell_w) as usize).min(grid_n - 1);
            let gy = ((fy / cell_h) as usize).min(grid_n - 1);

            let mut best_dist = f32::MAX;
            let mut best_si = u32::MAX;
            let mut radius = 0usize;
            loop {
                let x0 = gx.saturating_sub(radius);
                let y0 = gy.saturating_sub(radius);
                let x1 = (gx + radius).min(grid_n - 1);
                let y1 = (gy + radius).min(grid_n - 1);
                for cy in y0..=y1 {
                    for cx in x0..=x1 {
                        if radius > 0 && cx > x0 && cx < x1 && cy > y0 && cy < y1 { continue; }
                        for &si in &grid[cy * grid_n + cx] {
                            if cm != u32::MAX && state_country[si as usize] != cm { continue; }
                            let (_, sx, sy) = seeds[si as usize];
                            if sx == 0.0 && sy == 0.0 { continue; }
                            let dx = fx - sx;
                            let dy = fy - sy;
                            let d2 = dx * dx + dy * dy;
                            if d2 < best_dist { best_dist = d2; best_si = si; }
                        }
                    }
                }
                let shell_min = (radius as f32) * cell_w.min(cell_h);
                if best_si != u32::MAX && shell_min * shell_min > best_dist { break; }
                if radius >= grid_n { break; }
                radius += 1;
            }
            row[px] = best_si;
        }
    });

    // Build ~400 regions by grouping states within each country.
    // Target ~400 regions total; distribute proportionally to state count.
    let total_states = states.len();
    let target_regions = 400usize;
    let mut regions: HashMap<String, Region> = HashMap::new();
    let mut region_list: Vec<String> = Vec::new();

    // For each country, decide how many regions it gets (proportional to
    // its state count, min 1, max = state count).
    let mut country_region_counts: HashMap<String, usize> = HashMap::new();
    let mut assigned = 0usize;
    for (cid, c) in &countries {
        let n = c.state_ids.len();
        let rc = ((n * target_regions) / total_states).max(1).min(n);
        country_region_counts.insert(cid.clone(), rc);
        assigned += rc;
    }
    // Adjust to hit ~400 (add to largest countries that can grow).
    while assigned < target_regions {
        let mut best: Option<String> = None;
        for (cid, rc) in &country_region_counts {
            let n = countries[cid].state_ids.len();
            if *rc < n {
                if best.is_none()
                    || countries[cid].state_ids.len() > countries[best.as_ref().unwrap()].state_ids.len()
                {
                    best = Some(cid.clone());
                }
            }
        }
        if let Some(cid) = best {
            *country_region_counts.get_mut(&cid).unwrap() += 1;
            assigned += 1;
        } else { break; }
    }

    // Build regions: split each country's states into N groups by
    // geographic proximity (farthest-point seeding + nearest assignment).
    let mut region_idx = 0usize;
    for (cid, c) in &countries {
        let rc = country_region_counts[cid];
        let cstate_ids = &c.state_ids;
        if rc == 0 || cstate_ids.is_empty() { continue; }

        let mut seeds: Vec<usize> = Vec::with_capacity(rc);
        seeds.push(0);
        while seeds.len() < rc {
            let mut best_i = 0;
            let mut best_d = -1.0f32;
            for (i, sid) in cstate_ids.iter().enumerate() {
                if seeds.contains(&i) { continue; }
                let st = &states[sid];
                let mut d = f32::MAX;
                for &si in &seeds {
                    let ss = &states[&cstate_ids[si]];
                    let dx = st.centroid_lon - ss.centroid_lon;
                    let dy = st.centroid_lat - ss.centroid_lat;
                    d = d.min(dx*dx + dy*dy);
                }
                if d > best_d { best_d = d; best_i = i; }
            }
            seeds.push(best_i);
        }

        let mut groups: Vec<Vec<usize>> = vec![Vec::new(); rc];
        for (i, sid) in cstate_ids.iter().enumerate() {
            let st = &states[sid];
            let mut best_g = 0;
            let mut best_d = f32::MAX;
            for (g, &si) in seeds.iter().enumerate() {
                let ss = &states[&cstate_ids[si]];
                let dx = st.centroid_lon - ss.centroid_lon;
                let dy = st.centroid_lat - ss.centroid_lat;
                let d2 = dx*dx + dy*dy;
                if d2 < best_d { best_d = d2; best_g = g; }
            }
            groups[best_g].push(i);
        }

        for (g, members) in groups.into_iter().enumerate() {
            if members.is_empty() { continue; }
            let region_id = format!("region_{}", region_idx);
            region_idx += 1;
            let pop: u64 = members.iter()
                .map(|&i| states[&cstate_ids[i]].population).sum();
            let cnt = members.len() as f32;
            let clon = members.iter()
                .map(|&i| states[&cstate_ids[i]].centroid_lon).sum::<f32>() / cnt;
            let clat = members.iter()
                .map(|&i| states[&cstate_ids[i]].centroid_lat).sum::<f32>() / cnt;
            // Regions of one country adjoin each other, so they follow the same
            // rule as states: the country's hue, varying only in lightness.
            let color = state_color(palette_hue(c.color), g);
            // Region name: "<Direction> <Country>" for multi-region countries;
            // just "<Country>" for single-region countries (no direction).
            let display = if rc == 1 {
                c.display.clone()
            } else {
                let dir = direction_from(clon, clat, c.centroid_lon, c.centroid_lat);
                format!("{} {}", dir, c.display)
            };
            let state_ids: Vec<String> = members.iter()
                .map(|&i| cstate_ids[i].clone()).collect();
            regions.insert(region_id.clone(), Region {
                id: region_id.clone(),
                display,
                country_id: cid.clone(),
                state_ids,
                color,
                centroid_lon: clon,
                centroid_lat: clat,
                population: pop,
            });
            region_list.push(region_id);
        }
    }

    // Build per-pixel region map at half the state-map resolution (cheaper;
    // regions are coarse groupings so don't need full res). Skipped entirely
    // in non-debug runs since only the debug overlay uses it.
    let rmap_scale = 2usize;
    let rmap_w = if debug { map_w / rmap_scale } else { 0 };
    let rmap_h = if debug { map_h / rmap_scale } else { 0 };
    let mut region_map: Vec<u32> = if debug {
        vec![u32::MAX; rmap_w * rmap_h]
    } else {
        Vec::new()
    };
    if debug {
    let region_index: HashMap<&str, u32> = region_list.iter().enumerate()
        .map(|(i, s)| (s.as_str(), i as u32)).collect();
    let mut rseeds: Vec<(u32, f32, f32, u32)> = Vec::new();
    for r in regions.values() {
        let idx = region_index[r.id.as_str()];
        let px = (r.centroid_lon + 180.0) / 360.0 * rmap_w as f32;
        let py = (90.0 - r.centroid_lat) / 180.0 * rmap_h as f32;
        let country_slug = slugify(&r.country_id.replace("country_", ""));
        let cidx = polys.iter().position(|p| slugify(&p.name) == country_slug)
            .map(|i| i as u32).unwrap_or(u32::MAX);
        rseeds.push((idx, px, py, cidx));
    }
    let rgrid_n = 32usize;
    let rcell_w = rmap_w as f32 / rgrid_n as f32;
    let rcell_h = rmap_h as f32 / rgrid_n as f32;
    let mut rgrid: Vec<Vec<u32>> = vec![Vec::new(); rgrid_n * rgrid_n];
    for (ri, &(_, px, py, _)) in rseeds.iter().enumerate() {
        if px == 0.0 && py == 0.0 { continue; }
        let gx = ((px / rcell_w) as usize).min(rgrid_n - 1);
        let gy = ((py / rcell_h) as usize).min(rgrid_n - 1);
        rgrid[gy * rgrid_n + gx].push(ri as u32);
    }
    // Build a coarse land+ country mask at region resolution.
    let mut rland = vec![false; rmap_w * rmap_h];
    for ring in land_data() {
        if ring.len() < 3 { continue; }
        let pts: Vec<(f32, f32)> = ring.iter().map(|(lon, lat)| {
            let x = (lon + 180.0) / 360.0 * rmap_w as f32;
            let y = (90.0 - lat) / 180.0 * rmap_h as f32;
            (x, y)
        }).collect();
        scanline_fill_bool(&mut rland, rmap_w, rmap_h, &pts);
    }
    let mut rcountry = vec![u32::MAX; rmap_w * rmap_h];
    for (pi, p) in polys.iter().enumerate() {
        for ring in &p.rings {
            let pts: Vec<(f32, f32)> = ring.iter().map(|(lon, lat)| {
                let x = (lon + 180.0) / 360.0 * rmap_w as f32;
                let y = (90.0 - lat) / 180.0 * rmap_h as f32;
                (x, y)
            }).collect();
            scanline_fill_u32(&mut rcountry, rmap_w, rmap_h, &pts, pi as u32);
        }
    }
    region_map.par_chunks_mut(rmap_w).enumerate().for_each(|(py, row)| {
        for px in 0..rmap_w {
            if !rland[py * rmap_w + px] { continue; }
            let cm = rcountry[py * rmap_w + px];
            let fx = px as f32 + 0.5;
            let fy = py as f32 + 0.5;
            let gx = ((fx / rcell_w) as usize).min(rgrid_n - 1);
            let gy = ((fy / rcell_h) as usize).min(rgrid_n - 1);
            let mut best_dist = f32::MAX;
            let mut best_ri = u32::MAX;
            let mut radius = 0usize;
            loop {
                let x0 = gx.saturating_sub(radius);
                let y0 = gy.saturating_sub(radius);
                let x1 = (gx + radius).min(rgrid_n - 1);
                let y1 = (gy + radius).min(rgrid_n - 1);
                for cy in y0..=y1 {
                    for cx in x0..=x1 {
                        if radius > 0 && cx > x0 && cx < x1 && cy > y0 && cy < y1 { continue; }
                        for &ri in &rgrid[cy * rgrid_n + cx] {
                            let (_, sx, sy, sci) = rseeds[ri as usize];
                            if cm != u32::MAX && sci != u32::MAX && sci != cm { continue; }
                            if sx == 0.0 && sy == 0.0 { continue; }
                            let dx = fx - sx;
                            let dy = fy - sy;
                            let d2 = dx*dx + dy*dy;
                            if d2 < best_dist { best_dist = d2; best_ri = ri; }
                        }
                    }
                }
                let shell_min = (radius as f32) * rcell_w.min(rcell_h);
                if best_ri != u32::MAX && shell_min * shell_min > best_dist { break; }
                if radius >= rgrid_n { break; }
                radius += 1;
            }
            row[px] = best_ri;
        }
    });
    } // end if debug

    States { states, countries, regions, region_list, region_map, rmap_w, rmap_h, state_map, map_w, map_h, state_list }
}

fn scanline_fill_u32(map: &mut [u32], w: usize, h: usize, pts: &[(f32, f32)], val: u32) {
    let min_y = pts.iter().map(|p| p.1).fold(f32::MAX, f32::min).floor() as i32;
    let max_y = pts.iter().map(|p| p.1).fold(f32::MIN, f32::max).ceil() as i32;
    for y in min_y..=max_y {
        if y < 0 || y >= h as i32 { continue; }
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
            for x in x0..=x1 { map[y as usize * w + x] = val; }
            i += 2;
        }
    }
}

fn scanline_fill_bool(mask: &mut [bool], w: usize, h: usize, pts: &[(f32, f32)]) {
    let min_y = pts.iter().map(|p| p.1).fold(f32::MAX, f32::min).floor() as i32;
    let max_y = pts.iter().map(|p| p.1).fold(f32::MIN, f32::max).ceil() as i32;
    for y in min_y..=max_y {
        if y < 0 || y >= h as i32 { continue; }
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
            for x in x0..=x1 { mask[y as usize * w + x] = true; }
            i += 2;
        }
    }
}

#[derive(bevy::prelude::Resource, Clone)]
pub struct StateRes(pub States);
impl Default for StateRes {
    fn default() -> Self {
        let debug = std::env::args().any(|a| a == "--debug");
        Self(build_states_impl(debug))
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
    }

    #[test]
    fn country_count_in_range() {
        let s = build_states();
        assert!(s.countries.len() >= 150 && s.countries.len() <= 300,
            "country count {}", s.countries.len());
    }

    #[test]
    fn state_count_exceeds_countries() {
        let s = build_states();
        assert!(s.states.len() > s.countries.len(),
            "states {} should exceed countries {}", s.states.len(), s.countries.len());
        assert!(s.states.len() >= 1500 && s.states.len() <= 4000,
            "state count {} not in [1500, 4000]", s.states.len());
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
        assert_eq!(assigned, land_rings, "assigned {} of {}", assigned, land_rings);
    }

    #[test]
    fn afro_eurasia_has_many_states() {
        let s = build_states();
        let mut distinct = HashSet::new();
        for py in 0..s.map_h {
            let lat = 90.0 - (py as f32 + 0.5) / s.map_h as f32 * 180.0;
            if !(0.0..=60.0).contains(&lat) { continue; }
            for px in 0..s.map_w {
                let lon = (px as f32 + 0.5) / s.map_w as f32 * 360.0 - 180.0;
                if !(-20.0..=60.0).contains(&lon) { continue; }
                let v = s.state_map[py * s.map_w + px];
                if v != u32::MAX { distinct.insert(v); }
            }
        }
        assert!(distinct.len() > 20, "only {} distinct states in Afro-Eurasia", distinct.len());
    }

    #[test]
    fn known_countries_present() {
        let s = build_states();
        let names: HashSet<&str> = s.countries.values().map(|c| c.display.as_str()).collect();
        for want in &["China", "India", "Brazil", "Egypt", "France"] {
            assert!(names.contains(want), "missing: {}", want);
        }
    }

    #[test]
    fn countries_have_subdivisions() {
        let s = build_states();
        // Large countries should have subdivisions; small ones may have 1.
        let large = s.countries.values().filter(|c| {
            // Large countries (many states) should have >1.
            c.state_ids.len() > 1
        }).count();
        // At least 30% should have subdivisions (large countries).
        assert!(large > s.countries.len() * 3 / 10,
            "only {}/{} countries have subdivisions", large, s.countries.len());
        // No country should have >50 states.
        for c in s.countries.values() {
            assert!(c.state_ids.len() <= 50,
                "{} has {} states (max 50)", c.display, c.state_ids.len());
        }
    }

    #[test]
    fn region_count_near_400() {
        let s = build_states();
        assert!((s.regions.len() as i32 - 400).abs() < 50,
            "region count {} not near 400", s.regions.len());
        // Every region has at least 1 state.
        for r in s.regions.values() {
            assert!(!r.state_ids.is_empty(), "region {} has no states", r.id);
        }
        // Every state belongs to exactly one region.
        let mut state_to_region: HashMap<&str, usize> = HashMap::new();
        for r in s.regions.values() {
            for sid in &r.state_ids {
                *state_to_region.entry(sid).or_insert(0) += 1;
            }
        }
        for st in s.states.keys() {
            assert_eq!(state_to_region.get(st.as_str()).copied().unwrap_or(0), 1,
                "state {} belongs to {} regions", st,
                state_to_region.get(st.as_str()).copied().unwrap_or(0));
        }
    }

    // ---- Coloring ----

    #[test]
    fn greedy_color_gives_neighbours_different_colors() {
        // A 4-cycle: 0-1-2-3-0. Greedy must not repeat a colour on an edge.
        let adj = vec![vec![1, 3], vec![0, 2], vec![1, 3], vec![0, 2]];
        let colors = greedy_color(&adj, COUNTRY_PALETTE.len());
        for node in 0..adj.len() {
            for &nbr in &adj[node] {
                assert_ne!(
                    colors[node], colors[nbr],
                    "adjacent nodes {node} and {nbr} share colour {}",
                    colors[node]
                );
            }
        }
    }

    #[test]
    fn greedy_color_is_deterministic() {
        // Same graph, same colours: the map must not change between runs.
        let adj = vec![vec![1, 2, 3], vec![0, 2], vec![0, 1, 3], vec![0, 2]];
        assert_eq!(greedy_color(&adj, 14), greedy_color(&adj, 14));
    }

    #[test]
    fn greedy_color_terminates_when_palette_is_exhausted() {
        // A node with more neighbours than colours must still get *a* colour
        // rather than panicking — a repeated colour beats no map at all.
        let adj = vec![vec![1, 2, 3], vec![0], vec![0], vec![0]];
        let colors = greedy_color(&adj, 2);
        assert_eq!(colors.len(), 4);
        assert!(colors.iter().all(|c| *c < 2));
    }

    #[test]
    fn state_colors_of_one_country_are_distinguishable() {
        // States must be tellable apart, but as shades of one colour.
        let base = 210.0;
        let a = state_color(base, 0);
        let b = state_color(base, 1);
        let c = state_color(base, 2);
        assert_ne!(a, b, "states 0 and 1 are identical");
        assert_ne!(b, c, "states 1 and 2 are identical");
        assert_ne!(a, c, "states 0 and 2 are identical");
    }

    #[test]
    fn states_of_one_country_share_the_country_hue() {
        // The brief: Germany is one colour, its states lighter/darker versions
        // of it. So hue must be constant and only brightness may vary — a hue
        // shift per state would make one country look like several.
        let base = 210.0;
        for i in 0..8 {
            let c = state_color(base, i);
            let [r, g, b] = c;
            let max = r.max(g).max(b);
            let min = r.min(g).min(b);
            // Saturation must stay > 0, or the hue is undefined and the test
            // would pass vacuously on a grey.
            assert!(max - min > 0.05, "state {i} is grey: {c:?}");
            // Recover hue and compare to the base.
            let d = max - min;
            let hue = if max == r {
                60.0 * (((g - b) / d).rem_euclid(6.0))
            } else if max == g {
                60.0 * ((b - r) / d + 2.0)
            } else {
                60.0 * ((r - g) / d + 4.0)
            };
            let hue = hue.rem_euclid(360.0);
            let diff = (hue - base).abs().min(360.0 - (hue - base).abs());
            assert!(diff < 1.0, "state {i} hue {hue} drifted from {base}");
        }
    }

    #[test]
    fn states_of_one_country_differ_in_brightness() {
        // ...and the variation must be in lightness, not just a different RGB.
        let base = 210.0;
        let brightness = |c: [f32; 3]| c[0].max(c[1]).max(c[2]);
        let vals: Vec<f32> = (0..5).map(|i| brightness(state_color(base, i))).collect();
        // At least three distinct levels across the cycle.
        let mut sorted = vals.clone();
        sorted.sort_by(|a, b| a.partial_cmp(b).unwrap());
        sorted.dedup();
        assert!(
            sorted.len() >= 3,
            "expected several brightness levels, got {sorted:?}"
        );
    }

    #[test]
    fn palette_colors_are_all_distinct() {
        // A palette with duplicates would defeat the whole coloring pass.
        for i in 0..COUNTRY_PALETTE.len() {
            for j in (i + 1)..COUNTRY_PALETTE.len() {
                assert_ne!(
                    COUNTRY_PALETTE[i], COUNTRY_PALETTE[j],
                    "palette entries {i} and {j} are identical"
                );
            }
        }
    }

    /// End-to-end on the real map: no two countries that share a border may
    /// end up with the same fill. This is the property the whole adjacency +
    /// greedy-coloring pass exists to guarantee.
    #[test]
    fn real_map_neighbours_never_share_a_color() {
        let s = build_states();
        let polys = load_country_polys();
        let adj = build_adjacency(&polys);
        let colors = greedy_color(&adj, COUNTRY_PALETTE.len());

        // Guard against a vacuous pass: if the graph had no edges the test
        // would trivially succeed without proving anything.
        let edges: usize = adj.iter().map(|n| n.len()).sum();
        assert!(edges > 100, "adjacency graph looks empty: {edges} edges");

        for (node, nbrs) in adj.iter().enumerate() {
            for &nbr in nbrs {
                assert_ne!(
                    colors[node], colors[nbr],
                    "countries {node} and {nbr} share a border but also colour {}",
                    colors[node]
                );
            }
        }

        // And the map must still be fully coloured.
        assert_eq!(colors.len(), s.countries.len());
    }
}