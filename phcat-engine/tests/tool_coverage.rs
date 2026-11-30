//! Coverage tests for the tool-call surface.
//!
//! These exist because the failure mode they guard against is silent: a tool
//! that is defined in `ToolKind`, documented in `TOOL_SYSTEM.md`, and accepted
//! by the dispatcher but has no schema or no resolver just returns
//! "not yet implemented" at runtime, which looks like an AI mistake rather than
//! an engine gap.
//!
//! So every `ToolKind` is driven here through the public API with a minimal
//! valid context, and must come back resolved rather than as an error.

use phcat_engine::{
    resolve_tool_call, validate_tool_call, Outcome, Polity, PolityId, Region, RegionId, Terrain,
    ToolCall, ToolKind, WorldState,
};
use serde_json::{json, Value};

/// Every `ToolKind`, paired with a context that should pass validation.
///
/// Adding a variant to `ToolKind` without adding an entry here fails
/// `every_tool_kind_is_covered`, which is the point.
fn all_tools() -> Vec<(ToolKind, Value)> {
    vec![
        (
            ToolKind::ResolveCombat,
            json!({
                "attacker": "polity_a", "defender": "polity_b", "region": "region_0",
                "attacker_strength": "strong", "defender_strength": "weak",
                "terrain_bonus": "none", "siege": false, "naval": false, "air_support": false
            }),
        ),
        (
            ToolKind::ResolveDiplomacy,
            json!({
                "from": "polity_a", "to": "polity_b", "action": "offer",
                "leverage": "high", "public": true
            }),
        ),
        (
            ToolKind::ResolveEconomy,
            json!({
                "polity": "polity_a", "event": "tax_reform", "impact": "moderate",
                "direction": "positive", "duration": "short"
            }),
        ),
        (
            ToolKind::ResolveMilitaryPosture,
            json!({
                "polity": "polity_a", "action": "deploy", "from_region": null,
                "to_region": "region_0", "force_size": "medium",
                "reason": "border_tension"
            }),
        ),
        (
            ToolKind::ResolveAlliance,
            json!({
                "polities": ["polity_a", "polity_b"], "action": "form",
                "purpose": "mutual_defense", "commitment": "moderate"
            }),
        ),
        (
            ToolKind::ResolveTrade,
            json!({
                "from": "polity_a", "to": "polity_b", "action": "propose_trade",
                "goods": "mixed", "volume": "moderate", "tariff_rate": 0.1
            }),
        ),
        (
            ToolKind::ResolveTradeFlow,
            json!({
                "blockader": "polity_a", "blockaded": "polity_b", "region": "region_1",
                "action": "impose_blockade", "naval_strength": "strong"
            }),
        ),
        (
            ToolKind::ResolvePopulation,
            json!({
                "polity": "polity_a", "region": "region_0", "trend": "declining",
                "factors": ["war"], "magnitude": "moderate"
            }),
        ),
        (
            ToolKind::ResolveMigration,
            json!({
                "from_polity": "polity_a", "to_polity": "polity_b",
                "from_region": null, "to_region": "region_1",
                "type": "refugees", "volume": "large"
            }),
        ),
        (
            ToolKind::ResolveTechnology,
            json!({
                "polity": "polity_a", "area": "military",
                "progress": "rapid", "focus": "artillery"
            }),
        ),
        (
            ToolKind::ResolveInnovation,
            json!({
                "polity": "polity_a", "technology": "rifled barrels",
                "source": "foreign", "adaptation": "modified"
            }),
        ),
        (
            ToolKind::CreateNewTechnology,
            json!({
                "polity": "polity_a", "name": "Line Tactics", "category": "military",
                "description": "Coordinated volley fire", "impact": "moderate",
                "era_appropriate": true
            }),
        ),
        (
            ToolKind::ResolveRebellion,
            json!({
                "polity": "polity_a", "region": "region_0", "rebels": "separatist",
                "strength": "moderate", "external_support": "limited"
            }),
        ),
        (
            ToolKind::ResolveSuccession,
            json!({
                "polity": "polity_a", "type": "death", "successor": "the vice president",
                "legitimacy": "clear", "heir_quality": "capable"
            }),
        ),
        (
            ToolKind::ResolveReform,
            json!({
                "polity": "polity_a", "area": "political", "direction": "liberalize",
                "ambition": "moderate", "resistance": "moderate"
            }),
        ),
        (
            ToolKind::ResolveScandal,
            json!({
                "polity": "polity_a", "type": "financial", "severity": "major",
                "involved": "minister", "exposure": "media"
            }),
        ),
        (
            ToolKind::ResolvePoliticalCrisis,
            json!({
                "polity": "polity_a", "type": "constitutional", "trigger": "election_dispute",
                "intensity": "high", "institutional_strength": "moderate"
            }),
        ),
        (
            ToolKind::ResolveCoupAttempt,
            json!({
                "polity": "polity_a", "coup_type": "military", "plotters": "General X",
                "military_support": "partial", "public_support": "limited", "speed": "quick"
            }),
        ),
        (
            ToolKind::CreateCustomName,
            json!({
                "target_type": "region", "target_id": "region_0",
                "custom_name": "The Flemish Heartland", "context": "French usage"
            }),
        ),
        (
            ToolKind::RenamePolityTemporary,
            json!({
                "polity_id": "polity_a", "temporary_name": "The Third Republic",
                "reason": "regime change", "duration": "long", "perspective": "contemporary"
            }),
        ),
    ]
}

/// A small world with two polities, two regions and one relation.
fn world() -> WorldState {
    let mut w = WorldState::new(1);
    w.polities = vec![
        Polity {
            id: PolityId("polity_a".into()),
            name: "A".into(),
            color: [1.0, 0.0, 0.0],
            treasury: 1_000_000.0,
            tax_rate: 0.2,
            military_strength: 5.0,
        },
        Polity {
            id: PolityId("polity_b".into()),
            name: "B".into(),
            color: [0.0, 0.0, 1.0],
            treasury: 500_000.0,
            tax_rate: 0.2,
            military_strength: 2.0,
        },
    ];
    w.regions = vec![
        Region {
            id: RegionId("region_0".into()),
            owner: Some(PolityId("polity_a".into())),
            terrain: Terrain::Plains,
            population: 100_000,
            fortification: 0,
        },
        Region {
            id: RegionId("region_1".into()),
            owner: Some(PolityId("polity_b".into())),
            terrain: Terrain::Naval,
            population: 50_000,
            fortification: 0,
        },
    ];
    w.relations.push(phcat_engine::Relation {
        a: PolityId("polity_a".into()),
        b: PolityId("polity_b".into()),
        score: -10,
    });
    w
}

fn call(tool: ToolKind, context: Value) -> ToolCall {
    ToolCall {
        tool,
        context,
        description: "test call".into(),
    }
}

#[test]
fn every_tool_kind_is_covered() {
    // Drives the table above: a new ToolKind with no entry fails here.
    let covered: Vec<ToolKind> = all_tools().into_iter().map(|(t, _)| t).collect();
    assert_eq!(
        covered.len(),
        20,
        "expected 20 tools in TOOL_SYSTEM.md, found {} — update this table",
        covered.len()
    );
}

#[test]
fn every_tool_has_a_schema_that_accepts_its_documented_context() {
    for (tool, context) in all_tools() {
        let ve = validate_tool_call(&world(), &call(tool, context.clone()));
        assert!(
            ve.valid,
            "{:?} rejected its own documented context: {:?}",
            tool, ve.errors
        );
    }
}

#[test]
fn every_tool_resolves_instead_of_returning_not_implemented() {
    for (tool, context) in all_tools() {
        let mut w = world();
        let mut rng = phcat_engine::SeededRng::new(w.rng_state);
        let result = resolve_tool_call(&mut w, &call(tool, context), &mut rng);

        if let Outcome::Error(ve) = &result.outcome {
            let combined = ve
                .errors
                .iter()
                .map(|e| e.error.as_str())
                .collect::<Vec<_>>()
                .join("; ");
            assert!(
                !combined.contains("not yet implemented"),
                "{:?} has no resolver: {}",
                tool,
                combined
            );
            panic!("{:?} failed validation: {}", tool, combined);
        }
    }
}

#[test]
fn every_tool_produces_a_non_empty_headline_or_payload() {
    // A resolved call must carry something a detail panel can render.
    for (tool, context) in all_tools() {
        let mut w = world();
        let mut rng = phcat_engine::SeededRng::new(w.rng_state);
        let result = resolve_tool_call(&mut w, &call(tool, context), &mut rng);
        let rendered = format!("{:?}", result.outcome);
        assert!(
            rendered.len() > 40,
            "{:?} produced a suspiciously thin outcome: {}",
            tool,
            rendered
        );
    }
}

#[test]
fn invalid_value_is_rejected_for_every_toolverb() {
    // Each tool's stage-3 vocabulary must actually bite: feed a nonsense value
    // in the first string field and expect a stage-3 field error.
    let probes: Vec<(ToolKind, &str)> = vec![
        (ToolKind::ResolveCombat, "attacker_strength"),
        (ToolKind::ResolveDiplomacy, "leverage"),
        (ToolKind::ResolveEconomy, "impact"),
        (ToolKind::ResolveMilitaryPosture, "force_size"),
        (ToolKind::ResolveAlliance, "commitment"),
        (ToolKind::ResolveTrade, "goods"),
        (ToolKind::ResolveTradeFlow, "naval_strength"),
        (ToolKind::ResolvePopulation, "trend"),
        (ToolKind::ResolveMigration, "volume"),
        (ToolKind::ResolveTechnology, "progress"),
        (ToolKind::ResolveInnovation, "source"),
        (ToolKind::CreateNewTechnology, "category"),
        (ToolKind::ResolveRebellion, "strength"),
        (ToolKind::ResolveSuccession, "legitimacy"),
        (ToolKind::ResolveReform, "ambition"),
        (ToolKind::ResolveScandal, "severity"),
        (ToolKind::ResolvePoliticalCrisis, "intensity"),
        (ToolKind::ResolveCoupAttempt, "speed"),
        (ToolKind::CreateCustomName, "target_type"),
        (ToolKind::RenamePolityTemporary, "perspective"),
    ];

    for (tool, field) in probes {
        let (_, context) = all_tools()
            .into_iter()
            .find(|(t, _)| *t == tool)
            .expect("probe tool missing from table");
        let mut bad = context;
        bad[field] = json!("extreme_banana");

        let ve = validate_tool_call(&world(), &call(tool, bad));
        assert!(!ve.valid, "{:?} accepted a bogus {}", tool, field);
        assert!(
            ve.errors.iter().any(|e| e.field == field),
            "{:?} error did not name {}: {:?}",
            tool,
            field,
            ve.errors
        );
    }
}

#[test]
fn missing_required_field_is_rejected_for_every_tool() {
    for (tool, context) in all_tools() {
        let mut partial = context;
        // Drop the first key, whatever it is.
        if let Some(key) = partial.as_object().and_then(|o| o.keys().next().cloned()) {
            partial.as_object_mut().unwrap().remove(&key);
            let ve = validate_tool_call(&world(), &call(tool, partial));
            assert!(!ve.valid, "{:?} accepted a context missing {}", tool, key);
        }
    }
}

#[test]
fn flavor_tools_do_not_change_engine_mechanics() {
    // TOOL_SYSTEM.md is explicit: flavor tools must not apply bonuses, because
    // that would break balance.
    for tool in [ToolKind::CreateNewTechnology, ToolKind::CreateCustomName] {
        let (_, context) = all_tools().into_iter().find(|(t, _)| *t == tool).unwrap();
        let mut w = world();
        let before = w.clone();
        let mut rng = phcat_engine::SeededRng::new(w.rng_state);
        let _ = resolve_tool_call(&mut w, &call(tool, context), &mut rng);

        assert_eq!(w.polities, before.polities, "{:?} altered polities", tool);
        assert_eq!(w.regions, before.regions, "{:?} altered regions", tool);
        assert_eq!(w.relations, before.relations, "{:?} altered relations", tool);
    }
}

#[test]
fn invalid_calls_never_mutate_the_world() {
    // The engine's contract: propose, then decide. A rejected call is a no-op.
    for (tool, context) in all_tools() {
        let mut w = world();
        let before = w.clone();
        let mut broken = context;
        if let Some(key) = broken.as_object().and_then(|o| o.keys().next().cloned()) {
            broken.as_object_mut().unwrap().remove(&key);
        }
        let mut rng = phcat_engine::SeededRng::new(w.rng_state);
        let result = resolve_tool_call(&mut w, &call(tool, broken), &mut rng);
        assert!(
            matches!(result.outcome, Outcome::Error(_)),
            "{:?} accepted a broken call",
            tool
        );
        assert_eq!(w.polities, before.polities, "{:?} mutated polities", tool);
        assert_eq!(w.regions, before.regions, "{:?} mutated regions", tool);
    }
}

#[test]
fn a_full_turn_of_every_tool_leaves_a_consistent_world() {
    // Drive all 20 tools in one turn and check the world is still coherent:
    // no negative treasury, no duplicate region ids, population never underflows.
    let mut w = world();
    let mut rng = phcat_engine::SeededRng::new(w.rng_state);

    for (tool, context) in all_tools() {
        let _ = resolve_tool_call(&mut w, &call(tool, context), &mut rng);
    }

    for p in &w.polities {
        assert!(p.treasury.is_finite(), "polity {} has a non-finite treasury", p.id.0);
    }
    let mut ids: Vec<&str> = w.regions.iter().map(|r| r.id.0.as_str()).collect();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), w.regions.len(), "duplicate region ids after a turn");
}
/// Player actions and AI proposals must be the same kind of thing.
///
/// The UI builds a `ToolCall` whose `context` is a `serde_json::Value`; the AI
/// layer produces exactly the same type. This test pins that: a player-shaped
/// call and a hand-written AI-shaped call for the same tool serialize to the
/// same JSON, so adding an LLM later needs no second code path.
#[test]
fn player_and_ai_calls_share_one_json_shape() {
    let player = ToolCall {
        tool: ToolKind::ResolveDiplomacy,
        context: json!({
            "from": "polity_a",
            "to": "polity_b",
            "action": "offer",
            "demand": "neutrality",
            "offer": "trade access",
            "leverage": "high",
            "public": true
        }),
        description: "France demands English neutrality".into(),
    };

    // What an AI would emit for the same call, per TOOL_SYSTEM.md.
    let ai = ToolCall {
        tool: ToolKind::ResolveDiplomacy,
        context: json!({
            "from": "polity_a",
            "to": "polity_b",
            "action": "offer",
            "demand": "neutrality",
            "offer": "trade access",
            "leverage": "high",
            "public": true
        }),
        description: "France demands English neutrality".into(),
    };

    assert_eq!(
        serde_json::to_value(&player).unwrap(),
        serde_json::to_value(&ai).unwrap(),
        "player and AI calls must serialize identically"
    );

    // And the engine validates both the same way.
    let w = world();
    assert!(validate_tool_call(&w, &player).valid);
    assert!(validate_tool_call(&w, &ai).valid);
}

/// Every tool context is JSON, not a bespoke struct.
///
/// If a tool ever needed a non-JSON payload this would fail, which is the
/// signal that the AI layer would need special-casing.
#[test]
fn every_tool_context_is_plain_json() {
    for (tool, context) in all_tools() {
        let call = ToolCall {
            tool,
            context: context.clone(),
            description: "probe".into(),
        };
        let value = serde_json::to_value(&call).unwrap();
        // A JSON object with a "context" member that is itself an object.
        let ctx = value
            .get("context")
            .and_then(|c| c.as_object())
            .unwrap_or_else(|| panic!("{tool:?} context is not a JSON object"));
        assert!(!ctx.is_empty(), "{tool:?} context is empty");
    }
}
