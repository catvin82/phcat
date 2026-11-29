use crate::ids::{PolityId, RegionId};
use crate::tools::{FieldError, ToolCall, ToolKind, ValidationError};
use crate::world::{Terrain, WorldState};
use serde_json::Value;

/// Run the TOOL_SYSTEM.md "Tool Call Validation" stages in order and return
/// `valid:false` with `FieldError` entries at the first failing stage.
///
/// Stages:
/// 1. Schema — required context fields present for the tool.
/// 2. ID existence — every polity_id/region_id resolves in `world`.
/// 3. Context value validity — e.g. `attacker_strength` ∈ {weak,moderate,strong,overwhelming}.
/// 4. Logic consistency — e.g. `naval:true` requires the region's terrain to be `Naval`.
pub fn validate_tool_call(world: &WorldState, call: &ToolCall) -> ValidationError {
    // Stage 1: schema — required fields present per tool.
    if let Some(errors) = stage1_schema(call) {
        return invalid(errors);
    }
    // Stage 2: ID existence.
    if let Some(errors) = stage2_ids(world, call) {
        return invalid(errors);
    }
    // Stage 3: context value validity.
    if let Some(errors) = stage3_values(call) {
        return invalid(errors);
    }
    // Stage 4: logic consistency.
    if let Some(errors) = stage4_logic(world, call) {
        return invalid(errors);
    }
    ValidationError {
        valid: true,
        errors: Vec::new(),
    }
}

fn invalid(errors: Vec<FieldError>) -> ValidationError {
    ValidationError {
        valid: false,
        errors,
    }
}

fn ctx_str<'a>(call: &'a ToolCall, key: &str) -> Option<&'a str> {
    call.context.get(key).and_then(Value::as_str)
}

fn ctx_bool(call: &ToolCall, key: &str) -> Option<bool> {
    call.context.get(key).and_then(Value::as_bool)
}

/// Required context fields per tool (schema stage). Returns Some(errors) on failure.
fn stage1_schema(call: &ToolCall) -> Option<Vec<FieldError>> {
    let required: &[&str] = match call.tool {
        ToolKind::ResolveCombat => &[
            "attacker",
            "defender",
            "region",
            "attacker_strength",
            "defender_strength",
            "terrain_bonus",
            "siege",
            "naval",
            "air_support",
        ],
        ToolKind::ResolveDiplomacy => &["from", "to", "action", "leverage", "public"],
        ToolKind::ResolveEconomy => &["polity", "event", "impact", "direction", "duration"],
        _ => &[],
    };
    let mut errors = Vec::new();
    for field in required {
        if call.context.get(*field).is_none() {
            errors.push(FieldError {
                field: (*field).to_string(),
                error: format!("missing required field '{}'", field),
            });
        }
    }
    if errors.is_empty() {
        None
    } else {
        Some(errors)
    }
}

/// Stage 2: every polity_id / region_id referenced resolves in the world.
fn stage2_ids(world: &WorldState, call: &ToolCall) -> Option<Vec<FieldError>> {
    let mut errors = Vec::new();
    // (field_name, kind) pairs to check, per tool.
    let checks: &[(&str, IdKind)] = match call.tool {
        ToolKind::ResolveCombat => &[
            ("attacker", IdKind::Polity),
            ("defender", IdKind::Polity),
            ("region", IdKind::Region),
        ],
        ToolKind::ResolveDiplomacy => &[("from", IdKind::Polity), ("to", IdKind::Polity)],
        ToolKind::ResolveEconomy => &[("polity", IdKind::Polity)],
        _ => &[],
    };
    for (field, kind) in checks {
        if let Some(s) = ctx_str(call, field) {
            let exists = match kind {
                IdKind::Polity => world.polities.iter().any(|p| p.id.0 == s),
                IdKind::Region => world.regions.iter().any(|r| r.id.0 == s),
            };
            if !exists {
                errors.push(FieldError {
                    field: (*field).to_string(),
                    error: format!("{} '{}' does not exist in the world state", kind_str(*kind), s),
                });
            }
        }
    }
    if errors.is_empty() {
        None
    } else {
        Some(errors)
    }
}

#[derive(Clone, Copy)]
enum IdKind {
    Polity,
    Region,
}

fn kind_str(k: IdKind) -> &'static str {
    match k {
        IdKind::Polity => "polity_id",
        IdKind::Region => "region_id",
    }
}

/// Stage 3: qualitative context values are valid.
fn stage3_values(call: &ToolCall) -> Option<Vec<FieldError>> {
    let mut errors = Vec::new();
    match call.tool {
        ToolKind::ResolveCombat => {
            for field in ["attacker_strength", "defender_strength"] {
                if let Some(s) = ctx_str(call, field) {
                    if !matches!(s, "weak" | "moderate" | "strong" | "overwhelming") {
                        errors.push(FieldError {
                            field: field.to_string(),
                            error: format!(
                                "invalid value '{}'; must be one of: weak, moderate, strong, overwhelming",
                                s
                            ),
                        });
                    }
                }
            }
            if let Some(s) = ctx_str(call, "terrain_bonus") {
                if !matches!(s, "none" | "defensive" | "offensive" | "neutral") {
                    errors.push(FieldError {
                        field: "terrain_bonus".to_string(),
                        error: format!(
                            "invalid value '{}'; must be one of: none, defensive, offensive, neutral",
                            s
                        ),
                    });
                }
            }
        }
        ToolKind::ResolveDiplomacy => {
            if let Some(s) = ctx_str(call, "leverage") {
                if !matches!(s, "low" | "moderate" | "high" | "decisive") {
                    errors.push(FieldError {
                        field: "leverage".to_string(),
                        error: format!(
                            "invalid value '{}'; must be one of: low, moderate, high, decisive",
                            s
                        ),
                    });
                }
            }
        }
        ToolKind::ResolveEconomy => {
            if let Some(s) = ctx_str(call, "impact") {
                if !matches!(s, "minor" | "moderate" | "significant" | "catastrophic") {
                    errors.push(FieldError {
                        field: "impact".to_string(),
                        error: format!(
                            "invalid value '{}'; must be one of: minor, moderate, significant, catastrophic",
                            s
                        ),
                    });
                }
            }
            if let Some(s) = ctx_str(call, "direction") {
                if !matches!(s, "positive" | "negative" | "mixed") {
                    errors.push(FieldError {
                        field: "direction".to_string(),
                        error: format!(
                            "invalid value '{}'; must be one of: positive, negative, mixed",
                            s
                        ),
                    });
                }
            }
        }
        _ => {}
    }
    if errors.is_empty() {
        None
    } else {
        Some(errors)
    }
}

/// Stage 4: logic consistency (e.g. naval battle requires Naval terrain).
fn stage4_logic(world: &WorldState, call: &ToolCall) -> Option<Vec<FieldError>> {
    let mut errors = Vec::new();
    if matches!(call.tool, ToolKind::ResolveCombat) {
        if ctx_bool(call, "naval") == Some(true) {
            if let Some(region_id) = ctx_str(call, "region") {
                if let Some(region) = world.regions.iter().find(|r| r.id.0 == region_id) {
                    if !matches!(region.terrain, Terrain::Naval) {
                        errors.push(FieldError {
                            field: "naval".to_string(),
                            error: format!(
                                "naval:true requires region '{}' terrain to be Naval, but it is {:?}",
                                region_id, region.terrain
                            ),
                        });
                    }
                }
            }
        }
    }
    if errors.is_empty() {
        None
    } else {
        Some(errors)
    }
}

// Silence unused warnings for helpers used only in some cfg.
#[allow(dead_code)]
fn _unused(_: &PolityId, _: &RegionId) {}

/// Dispatch a tool call to the appropriate resolver.
/// Each resolver calls `validate_tool_call` internally; if invalid, returns Outcome::Error without mutating world.
/// For unimplemented tools, returns Outcome::Error with a "not yet implemented" message.
pub fn resolve_tool_call(
    world: &mut WorldState,
    call: &ToolCall,
    rng: &mut crate::rng::SeededRng,
) -> crate::tools::ToolResult {
    use crate::tools::{Outcome, ToolResult, ValidationError, FieldError};

    let outcome = match call.tool {
        ToolKind::ResolveCombat => resolve_combat(world, &call.context, rng),
        ToolKind::ResolveDiplomacy => resolve_diplomacy(world, &call.context, rng),
        ToolKind::ResolveEconomy => resolve_economy(world, &call.context, rng),
        _ => {
            // Not yet implemented
            Outcome::Error(ValidationError {
                valid: false,
                errors: vec![FieldError {
                    field: "tool".to_string(),
                    error: format!("resolver not yet implemented for {:?}", call.tool),
                }],
            })
        }
    };

    ToolResult {
        tool: call.tool.clone(),
        description: call.description.clone(),
        outcome,
        narrative_hint: String::new(),
    }
}

/// Resolve combat: attacker vs defender in a region.
fn resolve_combat(
    world: &mut WorldState,
    context: &Value,
    rng: &mut crate::rng::SeededRng,
) -> crate::tools::Outcome {
    use crate::tools::{CombatOutcome, Outcome};

    // Validate first
    let ve = validate_tool_call(world, &ToolCall {
        tool: ToolKind::ResolveCombat,
        context: context.clone(),
        description: String::new(),
    });
    if !ve.valid {
        return Outcome::Error(ve);
    }

    let attacker = context.get("attacker").and_then(Value::as_str).unwrap_or("");
    let defender = context.get("defender").and_then(Value::as_str).unwrap_or("");
    let region_id = context.get("region").and_then(Value::as_str).unwrap_or("");
    let attacker_strength = strength_value(context.get("attacker_strength").and_then(Value::as_str).unwrap_or("moderate"));
    let defender_strength = strength_value(context.get("defender_strength").and_then(Value::as_str).unwrap_or("moderate"));

    let region = world.regions.iter().find(|r| r.id.0 == region_id);
    let terrain_mod = region.map(|r| terrain_modifier(&r.terrain)).unwrap_or(1.0);
    let terrain_bonus = terrain_bonus_value(context.get("terrain_bonus").and_then(Value::as_str).unwrap_or("none"));

    // combat_score = attacker_strength * terrain_mod * (0.75 + 0.5*rng) vs defender
    let roll_a = rng.gen_range(0.75f32, 1.25f32);
    let roll_d = rng.gen_range(0.75f32, 1.25f32);
    let score_a = attacker_strength * terrain_mod * terrain_bonus * roll_a;
    let score_d = defender_strength * terrain_mod * roll_d;

    let (outcome_type, winner, _loser, cas_a, cas_d) = if score_a > score_d * 1.5 {
        (CombatOutcome::DecisiveVictory, attacker, defender, 0u32, (defender_strength * 2000.0 * (1.0 + rng.gen_range(0.0f32, 1.0f32))) as u32)
    } else if score_a > score_d {
        (CombatOutcome::Victory, attacker, defender, (attacker_strength * 500.0 * rng.gen_range(0.0f32, 1.0f32)) as u32, (defender_strength * 2000.0 * (1.0 + rng.gen_range(0.0f32, 1.0f32))) as u32)
    } else if (score_a - score_d).abs() < score_a * 0.15 {
        (CombatOutcome::Stalemate, "", "", (attacker_strength * 1000.0 * rng.gen_range(0.0f32, 1.0f32)) as u32, (defender_strength * 1000.0 * rng.gen_range(0.0f32, 1.0f32)) as u32)
    } else if score_a < score_d * 0.5 {
        (CombatOutcome::Retreat, defender, attacker, (attacker_strength * 1500.0 * rng.gen_range(0.0f32, 1.0f32)) as u32, (defender_strength * 500.0 * rng.gen_range(0.0f32, 1.0f32)) as u32)
    } else {
        (CombatOutcome::Defeat, defender, attacker, (attacker_strength * 2000.0 * (1.0 + rng.gen_range(0.0f32, 1.0f32))) as u32, (defender_strength * 500.0 * rng.gen_range(0.0f32, 1.0f32)) as u32)
    };

    // Apply casualties to military_strength
    if let Some(p) = world.polities.iter_mut().find(|p| p.id.0 == attacker) {
        p.military_strength = (p.military_strength - cas_a as f32 / 10000.0).max(0.0);
    }
    if let Some(p) = world.polities.iter_mut().find(|p| p.id.0 == defender) {
        p.military_strength = (p.military_strength - cas_d as f32 / 10000.0).max(0.0);
    }

    // Transfer region ownership on decisive victory
    if matches!(outcome_type, CombatOutcome::DecisiveVictory) {
        if let Some(r) = world.regions.iter_mut().find(|r| r.id.0 == region_id) {
            r.owner = Some(crate::ids::PolityId(winner.to_string()));
        }
    }

    Outcome::Combat(crate::tools::CombatOutcomeData {
        outcome: outcome_type,
        winner: if winner.is_empty() { None } else { Some(winner.to_string()) },
        casualties_attacker: cas_a,
        casualties_defender: cas_d,
    })
}

fn strength_value(s: &str) -> f32 {
    match s {
        "weak" => 0.5,
        "moderate" => 1.0,
        "strong" => 1.5,
        "overwhelming" => 2.0,
        _ => 1.0,
    }
}

fn terrain_modifier(t: &Terrain) -> f32 {
    match t {
        Terrain::Plains => 1.0,
        Terrain::Forest => 0.9,
        Terrain::Hills => 0.85,
        Terrain::Mountains => 0.7,
        Terrain::Naval => 1.0,
        Terrain::Urban => 0.8,
    }
}

fn terrain_bonus_value(s: &str) -> f32 {
    match s {
        "none" => 1.0,
        "defensive" => 0.9,
        "offensive" => 1.1,
        "neutral" => 1.0,
        _ => 1.0,
    }
}

/// Resolve diplomacy: from → to with action and leverage.
fn resolve_diplomacy(
    world: &mut WorldState,
    context: &Value,
    rng: &mut crate::rng::SeededRng,
) -> crate::tools::Outcome {
    use crate::tools::{DiplomaticResult, Outcome};

    let ve = validate_tool_call(world, &ToolCall {
        tool: ToolKind::ResolveDiplomacy,
        context: context.clone(),
        description: String::new(),
    });
    if !ve.valid {
        return Outcome::Error(ve);
    }

    let from = context.get("from").and_then(Value::as_str).unwrap_or("");
    let to = context.get("to").and_then(Value::as_str).unwrap_or("");
    let leverage = leverage_value(context.get("leverage").and_then(Value::as_str).unwrap_or("moderate"));

    // Find current relation score
    let current_score = world.relations.iter()
        .find(|r| (r.a.0 == from && r.b.0 == to) || (r.a.0 == to && r.b.0 == from))
        .map(|r| r.score)
        .unwrap_or(0);

    // acceptance_prob = clamp(0.5 + relation_score/200.0 + leverage_value*0.15, 0.05, 0.95)
    let acceptance_prob = (0.5 + current_score as f32 / 200.0 + leverage * 0.15).clamp(0.05, 0.95);
    let roll = rng.gen_range(0.0f32, 1.0f32);

    let (result, score_change) = if roll < acceptance_prob {
        (DiplomaticResult::Accepted, rng.gen_range(10.0f32, 30.0f32) as i32)
    } else {
        (DiplomaticResult::Rejected, -(rng.gen_range(10.0f32, 30.0f32) as i32))
    };

    // Update relation
    if let Some(rel) = world.relations.iter_mut().find(|r| (r.a.0 == from && r.b.0 == to) || (r.a.0 == to && r.b.0 == from)) {
        rel.score += score_change;
    } else {
        world.relations.push(crate::world::Relation {
            a: crate::ids::PolityId(from.to_string()),
            b: crate::ids::PolityId(to.to_string()),
            score: score_change,
        });
    }

    Outcome::Diplomacy(crate::tools::DiplomaticResultData {
        result,
        relation_change: score_change,
        new_relation_score: current_score + score_change,
    })
}

fn leverage_value(s: &str) -> f32 {
    match s {
        "low" => 0.0,
        "moderate" => 0.5,
        "high" => 1.0,
        "decisive" => 1.5,
        _ => 0.5,
    }
}

/// Resolve economy: treasury impact for a polity.
fn resolve_economy(
    world: &mut WorldState,
    context: &Value,
    rng: &mut crate::rng::SeededRng,
) -> crate::tools::Outcome {
    use crate::tools::{EconomyResult, Outcome};

    let ve = validate_tool_call(world, &ToolCall {
        tool: ToolKind::ResolveEconomy,
        context: context.clone(),
        description: String::new(),
    });
    if !ve.valid {
        return Outcome::Error(ve);
    }

    let polity_id = context.get("polity").and_then(Value::as_str).unwrap_or("");
    let impact = impact_value(context.get("impact").and_then(Value::as_str).unwrap_or("moderate"));
    let direction = context.get("direction").and_then(Value::as_str).unwrap_or("negative");

    let treasury = world.polities.iter().find(|p| p.id.0 == polity_id).map(|p| p.treasury).unwrap_or(0.0);

    // treasury_delta = impact_value * treasury * 0.05 * (0.5 + rng)
    let delta = impact * treasury as f32 * 0.05 * (0.5 + rng.gen_range(0.0f32, 1.0f32));
    let signed_delta = match direction {
        "positive" => delta,
        "negative" | "mixed" => -delta,
        _ => -delta,
    };

    if let Some(p) = world.polities.iter_mut().find(|p| p.id.0 == polity_id) {
        p.treasury += signed_delta as f64;
    }

    let result_type = if signed_delta > 0.0 {
        EconomyResult::Positive
    } else if signed_delta < 0.0 {
        EconomyResult::Negative
    } else {
        EconomyResult::Mixed
    };

    Outcome::Economy(crate::tools::EconomyResultData {
        result: result_type,
        treasury_impact: signed_delta as f64,
    })
}

fn impact_value(s: &str) -> f32 {
    match s {
        "minor" => 0.25,
        "moderate" => 0.5,
        "significant" => 1.0,
        "catastrophic" => 2.0,
        _ => 0.5,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ids::{PolityId, RegionId};
    use crate::world::{Polity, Region};
    use serde_json::json;

    fn world_with_combat() -> WorldState {
        let mut w = WorldState::new(1);
        w.polities.push(Polity {
            id: PolityId("a".into()),
            name: "A".into(),
            color: [1.0, 0.0, 0.0],
            treasury: 100.0,
            tax_rate: 0.2,
            military_strength: 1.0,
        });
        w.polities.push(Polity {
            id: PolityId("b".into()),
            name: "B".into(),
            color: [0.0, 0.0, 1.0],
            treasury: 100.0,
            tax_rate: 0.2,
            military_strength: 1.0,
        });
        w.regions.push(Region {
            id: RegionId("r".into()),
            owner: Some(PolityId("a".into())),
            terrain: Terrain::Plains,
            population: 1000,
            fortification: 0,
        });
        w
    }

    fn combat_call(context: Value) -> ToolCall {
        ToolCall {
            tool: ToolKind::ResolveCombat,
            context,
            description: "test".into(),
        }
    }

    #[test]
    fn validate_missing_required_field_is_stage1_error() {
        let w = world_with_combat();
        // attacker_strength omitted -> stage 1 schema error
        let call = combat_call(json!({
            "attacker": "a", "defender": "b", "region": "r",
            "defender_strength": "weak", "terrain_bonus": "none",
            "siege": false, "naval": false, "air_support": false
        }));
        let ve = validate_tool_call(&w, &call);
        assert!(!ve.valid, "expected invalid");
        assert!(
            ve.errors.iter().any(|e| e.field == "attacker_strength"),
            "expected a FieldError naming attacker_strength, got {:?}",
            ve.errors
        );
    }

    #[test]
    fn validate_invalid_polity_id_is_stage2_error() {
        let w = world_with_combat();
        let call = combat_call(json!({
            "attacker": "nonexistent", "defender": "b", "region": "r",
            "attacker_strength": "strong", "defender_strength": "weak",
            "terrain_bonus": "none", "siege": false, "naval": false, "air_support": false
        }));
        let ve = validate_tool_call(&w, &call);
        assert!(!ve.valid, "expected invalid");
        assert!(
            ve.errors.iter().any(|e| e.field == "attacker"),
            "expected a FieldError naming attacker, got {:?}",
            ve.errors
        );
    }

    #[test]
    fn validate_naval_on_land_is_stage4_logic_error() {
        let w = world_with_combat();
        let call = combat_call(json!({
            "attacker": "a", "defender": "b", "region": "r",
            "attacker_strength": "strong", "defender_strength": "weak",
            "terrain_bonus": "none", "siege": false, "naval": true, "air_support": false
        }));
        let ve = validate_tool_call(&w, &call);
        assert!(!ve.valid, "expected invalid");
        assert!(
            ve.errors.iter().any(|e| e.field == "naval"),
            "expected a FieldError with field \"naval\", got {:?}",
            ve.errors
        );
    }
}