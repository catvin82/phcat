//! Bridge: map-side [`States`] -> engine-side [`WorldState`].
//!
//! `states.rs` builds ~250 countries, ~2600 states and ~400 regions from real
//! geopolitical data, but the deterministic engine in `phcat-engine` knows
//! nothing about them: it only sees `WorldState { polities, regions, ... }`.
//! Until this module exists every `resolve_combat` / `resolve_diplomacy` /
//! `resolve_economy` call fails stage-2 ID validation, because no `region_id`
//! or `polity_id` in the AI's context resolves.
//!
//! The mapping is:
//!
//! | map (`states.rs`)        | engine (`phcat-engine`)        |
//! |--------------------------|--------------------------------|
//! | `Country`                | `Polity` (one per country)     |
//! | `Region` (~400)          | `Region` (the AI's unit of play)|
//! | `Region.population`      | `Region.population`            |
//! | `Country.color`          | `Polity.color`                 |
//!
//! Regions — not the ~2600 states — are the engine's unit of ownership, which
//! is the whole point of the mid-level region layer: it keeps the AI's world
//! small enough to reason about.
//!
//! Every region starts unowned and every pair of polities starts at relation 0.
//! The engine is the source of truth for ownership from then on; the map's
//! country borders are only the *initial* picture.

use std::collections::HashMap;

use phcat_engine::{Polity, PolityId, Region as EngineRegion, RegionId, Terrain, WorldState};

use crate::states::{Region as MapRegion, States};

/// Start-of-game date used when the scenario is generated from map data.
pub const SCENARIO_DATE: &str = "Spring 2020";

/// Starting treasury for a polity, scaled by how many regions it holds.
const BASE_TREASURY: f64 = 50_000.0;
/// Treasury added per owned region.
const TREASURY_PER_REGION: f64 = 2_500.0;

/// Map a country id to the engine's polity id.
///
/// `Country.id` is `country_<slug>`, but `TOOL_SYSTEM.md` addresses polities as
/// `polity_<x>` in every tool-call example, and `RuleBasedAi` passes these ids
/// straight through into tool contexts. So the prefix is swapped here rather
/// than letting `country_*` leak into polity fields.
///
/// This is the one place the two id spaces differ; region ids are already
/// `region_<n>` on both sides and pass through unchanged.
fn polity_id_for_country(country_id: &str) -> PolityId {
    let slug = country_id.strip_prefix("country_").unwrap_or(country_id);
    PolityId(format!("polity_{}", slug))
}

/// Engine region id for a map region.
///
/// Map region ids are `region_<n>`, already matching the `region_*` shape the
/// tool-call examples use, so they are reused verbatim. This keeps the map's
/// debug overlay, the selected-region panel and the engine's event log talking
/// about the same `region_17`.
fn region_id_for_map_region(region_id: &str) -> RegionId {
    RegionId(region_id.to_string())
}

/// Deterministic pseudo-random terrain for a region, from its id.
///
/// Real terrain would need a raster elevation dataset the project does not
/// ship yet. Until then this is a stable hash so a given region always gets
/// the same terrain across runs and saves — determinism matters more than
/// realism here, because the engine replays from a seed.
fn terrain_for_region(region_id: &str) -> Terrain {
    // FNV-1a, 64-bit.
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in region_id.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    match h % 6 {
        0 => Terrain::Plains,
        1 => Terrain::Forest,
        2 => Terrain::Hills,
        3 => Terrain::Mountains,
        4 => Terrain::Urban,
        _ => Terrain::Plains,
    }
}

/// A map region on its way into the engine world.
struct RegionSeed {
    id: RegionId,
    population: u32,
}

/// Build the engine world from map data.
///
/// `seed` fixes the engine RNG; the same seed plus the same map always yields
/// the same world.
pub fn world_from_states(states: &States, seed: u64) -> WorldState {
    let mut world = WorldState::new(seed);
    world.date = SCENARIO_DATE.to_string();

    // One polity per country, in a stable order so saves diff cleanly.
    let mut country_ids: Vec<&String> = states.countries.keys().collect();
    country_ids.sort();

    // Region seeds are collected first so treasury can be scaled by how many
    // regions each country ends up with.
    let mut seeds: Vec<RegionSeed> = Vec::with_capacity(states.regions.len());
    let mut regions_per_country: HashMap<String, usize> = HashMap::new();

    for region in sorted_regions(states) {
        let pop = u32::try_from(region.population.min(u64::from(u32::MAX))).unwrap_or(u32::MAX);
        *regions_per_country.entry(region.country_id.clone()).or_default() += 1;
        seeds.push(RegionSeed {
            id: region_id_for_map_region(&region.id),
            population: pop,
        });
    }

    for cid in country_ids {
        let country = &states.countries[cid];
        let held = *regions_per_country.get(cid).unwrap_or(&0);
        world.polities.push(Polity {
            id: polity_id_for_country(cid),
            name: country.display.clone(),
            color: country.color,
            treasury: BASE_TREASURY + TREASURY_PER_REGION * held as f64,
            tax_rate: 0.2,
            military_strength: 1.0 + held as f32 * 0.5,
        });
    }

    for seed in seeds {
        let terrain = terrain_for_region(&seed.id.0);
        world.regions.push(EngineRegion {
            id: seed.id,
            // Unowned at scenario start: the engine assigns ownership from
            // here on, and the map's country borders are only the initial view.
            owner: None,
            terrain,
            population: seed.population,
            fortification: 0,
        });
    }

    // No relations yet. `resolve_diplomacy` creates a Relation on first
    // contact, so the empty list is a valid starting state rather than a gap.
    world.relations.clear();
    world
}

/// Regions in id order, so world generation is byte-stable across runs.
///
/// `states.regions` is a `HashMap`, whose iteration order varies per process;
/// sorting here is what makes `world_from_states` deterministic.
fn sorted_regions(states: &States) -> Vec<&MapRegion> {
    let mut regions: Vec<&MapRegion> = states.regions.values().collect();
    regions.sort_by(|a, b| a.id.cmp(&b.id));
    regions
}

/// Total population across all engine regions — used by the HUD and by tests.
#[cfg(test)]
pub fn total_population(world: &WorldState) -> u64 {
    world.regions.iter().map(|r| u64::from(r.population)).sum()
}

/// Number of regions with an owner, i.e. how much of the map has been claimed.
#[cfg(test)]
pub fn owned_regions(world: &WorldState) -> usize {
    world.regions.iter().filter(|r| r.owner.is_some()).count()
}

#[cfg(test)]
mod tests {
    use super::*;
    use phcat_engine::{run_turn, RuleBasedAi};

    /// A miniature map with the same shape as the real one: 2 countries,
    /// 4 states, 2 regions. Building the real map takes ~40s, which is far
    /// too slow for a unit test, so the bridge is tested against this.
    fn mini_states() -> States {
        let mut states = States {
            states: HashMap::new(),
            countries: HashMap::new(),
            regions: HashMap::new(),
            region_list: Vec::new(),
            region_map: Vec::new(),
            rmap_w: 0,
            rmap_h: 0,
            state_map: Vec::new(),
            map_w: 0,
            map_h: 0,
            state_list: Vec::new(),
        };

        for (cid, name, color) in [
            ("country_france", "France", [0.29, 0.47, 0.80]),
            ("country_england", "England", [0.80, 0.29, 0.33]),
        ] {
            states.countries.insert(
                cid.to_string(),
                crate::states::Country {
                    id: cid.to_string(),
                    display: name.to_string(),
                    iso_a2: String::new(),
                    iso_a3: String::new(),
                    color,
                    centroid_lon: 0.0,
                    centroid_lat: 0.0,
                    state_ids: Vec::new(),
                },
            );
        }

        for (rid, cid, pop) in [
            ("region_0", "country_france", 1_000u64),
            ("region_1", "country_france", 2_000),
            ("region_2", "country_england", 3_000),
            ("region_3", "country_england", 4_000),
        ] {
            states.regions.insert(
                rid.to_string(),
                crate::states::Region {
                    id: rid.to_string(),
                    display: rid.to_string(),
                    country_id: cid.to_string(),
                    state_ids: Vec::new(),
                    color: [0.5, 0.5, 0.5],
                    centroid_lon: 0.0,
                    centroid_lat: 0.0,
                    population: pop,
                },
            );
        }
        states
    }

    #[test]
    fn bridge_creates_one_polity_per_country() {
        let w = world_from_states(&mini_states(), 7);
        assert_eq!(w.polities.len(), 2);
        let mut names: Vec<&str> = w.polities.iter().map(|p| p.name.as_str()).collect();
        names.sort();
        assert_eq!(names, vec!["England", "France"]);
    }

    #[test]
    fn bridge_creates_one_region_per_map_region_with_population() {
        let w = world_from_states(&mini_states(), 7);
        assert_eq!(w.regions.len(), 4);
        assert_eq!(total_population(&w), 10_000);
    }

    #[test]
    fn bridge_ids_match_the_tool_call_id_shapes() {
        let w = world_from_states(&mini_states(), 7);
        // TOOL_SYSTEM.md examples address polities as "polity_<x>".
        assert!(w.polities.iter().all(|p| p.id.0.starts_with("polity_")));
        // ... and regions as "region_<n>".
        assert!(w.regions.iter().all(|r| r.id.0.starts_with("region_")));
        // The map's own region ids survive the crossing, so the debug
        // overlay and the event log name the same region.
        assert!(w.regions.iter().any(|r| r.id.0 == "region_2"));
        assert!(w.polities.iter().any(|p| p.id.0 == "polity_france"));
    }

    #[test]
    fn bridge_starts_every_region_unowned() {
        let w = world_from_states(&mini_states(), 7);
        assert_eq!(owned_regions(&w), 0);
    }

    #[test]
    fn bridge_is_deterministic_across_runs() {
        // HashMap iteration order varies per process; the bridge must not.
        let a = world_from_states(&mini_states(), 42);
        let b = world_from_states(&mini_states(), 42);
        let ids_a: Vec<&str> = a.regions.iter().map(|r| r.id.0.as_str()).collect();
        let ids_b: Vec<&str> = b.regions.iter().map(|r| r.id.0.as_str()).collect();
        assert_eq!(ids_a, ids_b);
        assert_eq!(ids_a, vec!["region_0", "region_1", "region_2", "region_3"]);
    }

    #[test]
    fn same_seed_gives_same_terrain() {
        let a = world_from_states(&mini_states(), 1);
        let b = world_from_states(&mini_states(), 1);
        let t: Vec<String> = a.regions.iter().map(|r| format!("{:?}", r.terrain)).collect();
        let u: Vec<String> = b.regions.iter().map(|r| format!("{:?}", r.terrain)).collect();
        assert_eq!(t, u);
    }

    #[test]
    fn bridge_output_survives_save_load() {
        let w = world_from_states(&mini_states(), 99);
        let json = phcat_engine::save_world(&w).unwrap();
        let back = phcat_engine::load_world(&json).unwrap();
        assert_eq!(back.regions.len(), 4);
        assert_eq!(back.polities.len(), 2);
        assert_eq!(total_population(&back), 10_000);
    }

    #[test]
    fn bridged_world_is_what_the_engine_needs_to_resolve() {
        // The point of the bridge: before it, every tool call failed stage-2
        // ID validation because no region existed. Now a real turn resolves.
        let mut w = world_from_states(&mini_states(), 5);
        let region = w.regions[0].id.0.clone();
        let call = phcat_engine::ToolCall {
            tool: phcat_engine::ToolKind::ResolveEconomy,
            context: serde_json::json!({
                "polity": "polity_france",
                "event": "tax_reform",
                "impact": "moderate",
                "direction": "positive",
                "duration": "short"
            }),
            description: "France reforms its tax code".into(),
        };
        let mut rng = phcat_engine::SeededRng::new(w.rng_state);
        let result = phcat_engine::resolve_tool_call(&mut w, &call, &mut rng);
        assert!(
            !matches!(result.outcome, phcat_engine::Outcome::Error(_)),
            "expected a resolved economy call, got {:?}",
            result.outcome
        );
        assert!(region.starts_with("region_"));
    }

    #[test]
    fn rule_based_ai_can_now_find_a_region_to_fight_over() {
        // RuleBasedAi only emits a combat call when it finds a region owned by
        // the aggressor. With an unowned map it stays quiet — so assign one,
        // which is exactly what the engine does after the first conquest.
        let mut w = world_from_states(&mini_states(), 5);
        let france = polity_id_for_country("country_france");
        let england = polity_id_for_country("country_england");
        w.regions[0].owner = Some(france.clone());
        w.relations.push(phcat_engine::Relation {
            a: france,
            b: england,
            score: -50,
        });

        let event = run_turn(&mut w, &RuleBasedAi);
        assert!(
            event.results.iter().any(|r| r.description.contains("attacks")),
            "expected a combat call, got {:?}",
            event.results.iter().map(|r| &r.description).collect::<Vec<_>>()
        );
    }
}

#[cfg(test)]
mod real_map_tests {
    use super::*;
    use crate::states;

    /// Slow but decisive: the real map must produce a world the engine can
    /// actually resolve against. This is the end-to-end proof that the
    /// map/engine disconnect is closed.
    #[test]
    fn real_map_yields_a_resolvable_world() {
        let states = states::build_states();
        let w = world_from_states(&states, 0);

        assert!(w.polities.len() >= 150, "polities {}", w.polities.len());
        assert!(
            (350..=460).contains(&w.regions.len()),
            "regions {} not near the ~400 the design calls for",
            w.regions.len()
        );
        assert!(w.polities.iter().all(|p| p.id.0.starts_with("polity_")));
        assert!(w.regions.iter().all(|r| r.id.0.starts_with("region_")));

        // Every region id must be unique, or stage-2 validation is ambiguous.
        let mut ids: Vec<&str> = w.regions.iter().map(|r| r.id.0.as_str()).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), w.regions.len(), "duplicate region ids");

        // The engine's own validator must accept a call against the real world.
        let polity = w.polities[0].id.0.clone();
        let call = phcat_engine::ToolCall {
            tool: phcat_engine::ToolKind::ResolveEconomy,
            context: serde_json::json!({
                "polity": polity, "event": "tax_reform", "impact": "moderate",
                "direction": "positive", "duration": "short"
            }),
            description: "probe".into(),
        };
        let ve = phcat_engine::validate_tool_call(&w, &call);
        assert!(ve.valid, "validation failed: {:?}", ve.errors);

        assert!(total_population(&w) > 0, "world has no population");
    }
}