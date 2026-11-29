use crate::rng::SeededRng;
use crate::tools::{ToolCall, ToolKind, ToolResult};
use crate::world::WorldState;
use std::collections::HashMap;

/// AI interface — the engine calls `propose` to get tool calls, then `narrate` to get the turn narrative.
/// Must be `Send + Sync` so Bevy can own it as a resource.
pub trait Ai: Send + Sync {
    fn propose(&self, world: &WorldState) -> Vec<ToolCall>;
    fn narrate(&self, world: &WorldState, results: &[ToolResult]) -> String;
}

/// Stub AI — does nothing, returns empty proposal and a default narrative.
#[derive(Debug, Clone, Default)]
pub struct StubAi;

impl Ai for StubAi {
    fn propose(&self, _world: &WorldState) -> Vec<ToolCall> {
        Vec::new()
    }
    fn narrate(&self, _world: &WorldState, _results: &[ToolResult]) -> String {
        "The world turns.".to_string()
    }
}

/// Rule-based AI — scans for polities at war (relation < -30) and emits combat + economy calls.
#[derive(Debug, Clone, Default)]
pub struct RuleBasedAi;

impl Ai for RuleBasedAi {
    fn propose(&self, world: &WorldState) -> Vec<ToolCall> {
        let mut calls = Vec::new();
        for rel in &world.relations {
            if rel.score < -30 {
                if let Some(region) = world.regions.iter().find(|r| r.owner.as_ref() == Some(&rel.a)) {
                    calls.push(ToolCall {
                        tool: ToolKind::ResolveCombat,
                        context: serde_json::json!({
                            "attacker": rel.a.0,
                            "defender": rel.b.0,
                            "region": region.id.0,
                            "attacker_strength": "moderate",
                            "defender_strength": "moderate",
                            "terrain_bonus": "none",
                            "siege": false,
                            "naval": false,
                            "air_support": false
                        }),
                        description: format!("{} attacks {}", rel.a.0, rel.b.0),
                    });
                    calls.push(ToolCall {
                        tool: ToolKind::ResolveEconomy,
                        context: serde_json::json!({
                            "polity": rel.a.0,
                            "event": "war_spending",
                            "impact": "moderate",
                            "direction": "negative",
                            "duration": "medium"
                        }),
                        description: format!("War spending for {}", rel.a.0),
                    });
                    calls.push(ToolCall {
                        tool: ToolKind::ResolveEconomy,
                        context: serde_json::json!({
                            "polity": rel.b.0,
                            "event": "war_spending",
                            "impact": "moderate",
                            "direction": "negative",
                            "duration": "medium"
                        }),
                        description: format!("War spending for {}", rel.b.0),
                    });
                }
            }
        }
        calls
    }
    fn narrate(&self, _world: &WorldState, results: &[ToolResult]) -> String {
        if results.is_empty() {
            "An uneventful turn passes.".to_string()
        } else {
            format!(
                "Turn resolved {} events: {}.",
                results.len(),
                results.iter().map(|r| r.description.as_str()).collect::<Vec<_>>().join("; ")
            )
        }
    }
}

/// Run one turn: call AI for proposals, enforce tool-call limits, resolve each call,
/// collect results, call AI for narrative, create GameEvent, append to log, increment round.
pub fn run_turn(world: &mut WorldState, ai: &dyn Ai) -> crate::turn::GameEvent {
    let calls = ai.propose(world);

    // Enforce TOOL_SYSTEM.md "Tool Call Limits":
    // - Max 15 tool calls per turn
    // - Max 5 per ToolKind category
    // Excess calls are rejected with a ValidationError (limit exceeded) and logged,
    // but the turn continues with remaining calls.

    let mut cat_counts: HashMap<String, usize> = HashMap::new();
    let mut accepted: Vec<ToolCall> = Vec::new();
    let mut results: Vec<ToolResult> = Vec::new();

    let mut rng = SeededRng::new(world.rng_state);

    for call in calls {
        let cat_key = format!("{:?}", call.tool);
        let count = cat_counts.entry(cat_key.clone()).or_insert(0);

        // Check category limit (5)
        if *count >= 5 {
            let cat_name = format!("{:?}", call.tool);
            results.push(ToolResult {
                tool: call.tool.clone(),
                description: call.description,
                outcome: crate::tools::Outcome::Error(crate::tools::ValidationError {
                    valid: false,
                    errors: vec![crate::tools::FieldError {
                        field: "_limit".to_string(),
                        error: format!("category limit exceeded: max 5 calls of type {} per turn", cat_name),
                    }],
                }),
                narrative_hint: "Rejected by category limit".to_string(),
            });
            continue;
        }
        // Check total limit (15)
        if accepted.len() >= 15 {
            results.push(ToolResult {
                tool: call.tool.clone(),
                description: call.description,
                outcome: crate::tools::Outcome::Error(crate::tools::ValidationError {
                    valid: false,
                    errors: vec![crate::tools::FieldError {
                        field: "_limit".to_string(),
                        error: "turn limit exceeded: max 15 tool calls per turn".to_string(),
                    }],
                }),
                narrative_hint: "Rejected by turn limit".to_string(),
            });
            continue;
        }
        *count += 1;
        accepted.push(call);
    }

    // Resolve accepted calls in order
    for call in accepted {
        let result = crate::resolve::resolve_tool_call(world, &call, &mut rng);
        results.push(result);
    }

    // Update RNG state
    world.rng_state = rng.state();

    // Get narrative from AI
    let narrative = ai.narrate(world, &results);

    // Build GameEvent
    let event = crate::turn::GameEvent {
        id: world.round as u64 + 1,
        round: world.round + 1,
        narrative,
        results,
        framing: crate::turn::EventFraming {
            ongoing_tensions: String::new(),
            player_opportunities: String::new(),
            risk_factors: String::new(),
        },
    };

    // Push to log and increment round
    world.events.push(event.clone());
    world.round += 1;

    event
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ids::PolityId;
    use crate::world::{Polity, Region, Relation, Terrain, WorldState};
    use serde_json::json;

    #[test]
    fn stub_ai_produces_empty_event() {
        let mut w = WorldState::new(1);
        let e = run_turn(&mut w, &StubAi);
        assert!(e.results.is_empty());
        assert_eq!(w.round, 1);
    }

    #[test]
    fn rule_based_ai_with_warring_polities_emits_combat() {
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
        w.relations.push(Relation {
            a: PolityId("a".into()),
            b: PolityId("b".into()),
            score: -50,
        });
        w.regions.push(Region {
            id: crate::ids::RegionId("r".into()),
            owner: Some(PolityId("a".into())),
            terrain: Terrain::Plains,
            population: 1000,
            fortification: 0,
        });
        let e = run_turn(&mut w, &RuleBasedAi);
        assert!(!e.results.is_empty(), "expected at least one combat call");
    }

    #[test]
    fn sixteenth_tool_call_is_rejected_with_limit_error() {
        // 15 valid calls (5 each of 3 kinds, all passing validation) + 1 extra = 16.
        // The 16th is rejected by the turn limit (15).
        struct FloodAi;
        impl Ai for FloodAi {
            fn propose(&self, _w: &WorldState) -> Vec<ToolCall> {
                let mut calls = Vec::new();
                for i in 0..5 {
                    calls.push(ToolCall {
                        tool: ToolKind::ResolveEconomy,
                        context: json!({
                            "polity": "p", "event": "tax_reform", "impact": "minor",
                            "direction": "positive", "duration": "short"
                        }),
                        description: format!("e{}", i),
                    });
                }
                for i in 0..5 {
                    calls.push(ToolCall {
                        tool: ToolKind::ResolveCombat,
                        context: json!({
                            "attacker": "p", "defender": "p", "region": "r",
                            "attacker_strength": "moderate", "defender_strength": "moderate",
                            "terrain_bonus": "none", "siege": false, "naval": false, "air_support": false
                        }),
                        description: format!("c{}", i),
                    });
                }
                for i in 0..5 {
                    calls.push(ToolCall {
                        tool: ToolKind::ResolveDiplomacy,
                        context: json!({
                            "from": "p", "to": "p", "action": "offer", "leverage": "low", "public": false
                        }),
                        description: format!("d{}", i),
                    });
                }
                calls.push(ToolCall {
                    tool: ToolKind::ResolvePopulation,
                    context: json!({"polity": "p", "region": "r", "trend": "stable"}),
                    description: "extra".into(),
                });
                calls
            }
            fn narrate(&self, _w: &WorldState, _r: &[ToolResult]) -> String {
                "flood".into()
            }
        }
        let mut w = WorldState::new(1);
        w.polities.push(Polity {
            id: PolityId("p".into()),
            name: "P".into(),
            color: [1.0, 1.0, 1.0],
            treasury: 1000.0,
            tax_rate: 0.2,
            military_strength: 1.0,
        });
        w.regions.push(Region {
            id: crate::ids::RegionId("r".into()),
            owner: Some(PolityId("p".into())),
            terrain: Terrain::Plains,
            population: 1000,
            fortification: 0,
        });
        let e = run_turn(&mut w, &FloodAi);
        let rejected = e
            .results
            .iter()
            .filter(|r| matches!(r.outcome, crate::tools::Outcome::Error(_)))
            .count();
        assert_eq!(rejected, 1, "only the 16th call exceeds the 15/turn cap");
    }

    #[test]
    fn category_limit_rejects_sixth_call_of_same_kind() {
        struct CategoryFloodAi;
        impl Ai for CategoryFloodAi {
            fn propose(&self, _w: &WorldState) -> Vec<ToolCall> {
                (0..6)
                    .map(|i| ToolCall {
                        tool: ToolKind::ResolveCombat,
                        context: json!({
                            "attacker": "a",
                            "defender": "b",
                            "region": "r",
                            "attacker_strength": "moderate",
                            "defender_strength": "moderate",
                            "terrain_bonus": "none",
                            "siege": false,
                            "naval": false,
                            "air_support": false
                        }),
                        description: format!("c{}", i),
                    })
                    .collect()
            }
            fn narrate(&self, _w: &WorldState, _r: &[ToolResult]) -> String {
                "catflood".into()
            }
        }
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
            id: crate::ids::RegionId("r".into()),
            owner: Some(PolityId("a".into())),
            terrain: Terrain::Plains,
            population: 1000,
            fortification: 0,
        });
        let e = run_turn(&mut w, &CategoryFloodAi);
        let rejected = e
            .results
            .iter()
            .filter(|r| matches!(r.outcome, crate::tools::Outcome::Error(_)))
            .count();
        assert_eq!(rejected, 1, "6th combat call rejected by 5/category limit");
    }
}