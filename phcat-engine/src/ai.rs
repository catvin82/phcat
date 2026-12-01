use crate::rng::SeededRng;
use crate::tools::{ToolCall, ToolKind, ToolResult};
use crate::world::WorldState;
use std::collections::HashMap;

/// AI interface — the engine calls `propose` to get tool calls, then `narrate` to get the turn narrative.
/// Must be `Send + Sync` so Bevy can own it as a resource.
pub trait Ai: Send + Sync {
    fn propose(&self, world: &WorldState) -> Vec<ToolCall>;
    fn narrate(&self, world: &WorldState, results: &[ToolResult]) -> String;
    /// Optional structured framing the model returned with its turn (ongoing
    /// tensions, player opportunities, risk factors). `None` for AIs that do
    /// not produce framing; `run_turn` falls back to empty framing.
    fn framing(&self) -> Option<crate::turn::EventFraming> {
        None
    }
    /// Optional raw response from the last LLM call (for debugging).
    /// `None` for AIs that don't use an LLM.
    fn last_raw_response(&self) -> Option<String> {
        None
    }
}

/// Player-driven AI: replays tool calls the player queued from the HUD.
///
/// The design's "player actions" pillar — the player picks a tool, fills in its
/// qualitative context, and the engine resolves it exactly as it would an AI
/// proposal.
///
/// The queue is shared, not owned: `PlayerAi` holds an
/// `Arc<Mutex<Vec<ToolCall>>>` and the UI keeps a clone, so pushing an action
/// needs no downcasting of the `Box<dyn Ai>` resource. `Ai` requires
/// `Send + Sync`, which `Arc<Mutex<_>>` satisfies.
#[derive(Debug, Clone, Default)]
pub struct PlayerAi {
    queued: std::sync::Arc<std::sync::Mutex<Vec<ToolCall>>>,
}

impl PlayerAi {
    pub fn new() -> Self {
        Self::default()
    }

    /// A handle the UI can push actions into.
    pub fn queue_handle(&self) -> PlayerQueue {
        PlayerQueue(self.queued.clone())
    }

    /// Take everything queued, leaving the queue empty.
    fn take(&self) -> Vec<ToolCall> {
        match self.queued.lock() {
            Ok(mut q) => std::mem::take(&mut *q),
            Err(_) => Vec::new(),
        }
    }
}

/// Cloneable handle to a `PlayerAi`'s pending-action queue.
#[derive(Debug, Clone, Default)]
pub struct PlayerQueue(std::sync::Arc<std::sync::Mutex<Vec<ToolCall>>>);

impl PlayerQueue {
    /// Queue a call for the next `run_turn`.
    pub fn enqueue(&self, call: ToolCall) {
        if let Ok(mut q) = self.0.lock() {
            q.push(call);
        }
    }

    /// How many actions are waiting.
    pub fn len(&self) -> usize {
        self.0.lock().map(|q| q.len()).unwrap_or(0)
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Drop everything queued.
    pub fn clear(&self) {
        if let Ok(mut q) = self.0.lock() {
            q.clear();
        }
    }
}

impl Ai for PlayerAi {
    fn propose(&self, _world: &WorldState) -> Vec<ToolCall> {
        self.take()
    }

    fn narrate(&self, _world: &WorldState, results: &[ToolResult]) -> String {
        if results.is_empty() {
            return "An uneventful turn passes.".to_string();
        }
        // The engine's detail layer already writes per-call prose; the
        // narrative just frames it.
        let resolved = results
            .iter()
            .filter(|r| !matches!(r.outcome, crate::tools::Outcome::Error(_)))
            .count();
        let rejected = results.len() - resolved;
        match (resolved, rejected) {
            (0, 0) => "An uneventful turn passes.".to_string(),
            (0, n) => format!("{} action(s) were rejected by the engine.", n),
            (n, 0) => format!("Your council carried out {} action(s).", n),
            (n, r) => format!(
                "Your council carried out {} action(s); {} were rejected.",
                n, r
            ),
        }
    }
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

/// Scripted AI — a deterministic, offline stand-in for a real LLM.
///
/// It reuses `RuleBasedAi`'s relation scan so the whole pipeline
/// (propose → validate → resolve → narrate) is exercisable with no model
/// server. Determinism is the point: the same world always yields the same
/// calls, which makes it a stable unit-test substrate for the LLM layer.
#[derive(Debug, Clone, Default)]
pub struct ScriptedAi;

impl Ai for ScriptedAi {
    fn propose(&self, world: &WorldState) -> Vec<ToolCall> {
        RuleBasedAi.propose(world)
    }
    fn narrate(&self, _world: &WorldState, results: &[ToolResult]) -> String {
        if results.is_empty() {
            "An uneventful turn passes.".to_string()
        } else {
            format!("Turn resolved {} events.", results.len())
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
                tool: call.tool,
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
                tool: call.tool,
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

    // Get narrative and framing from AI
    let narrative = ai.narrate(world, &results);
    let framing = ai
        .framing()
        .unwrap_or(crate::turn::EventFraming {
            ongoing_tensions: String::new(),
            player_opportunities: String::new(),
            risk_factors: String::new(),
        });

    // Build GameEvent
    let event = crate::turn::GameEvent {
        id: world.round as u64 + 1,
        round: world.round + 1,
        narrative,
        results,
        framing,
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

    // ---- PlayerAi ----

    fn economy_call(polity: &str) -> ToolCall {
        ToolCall {
            tool: ToolKind::ResolveEconomy,
            context: json!({
                "polity": polity, "event": "tax_reform", "impact": "moderate",
                "direction": "positive", "duration": "short"
            }),
            description: "player action".into(),
        }
    }

    fn player_world() -> WorldState {
        let mut w = WorldState::new(3);
        w.polities.push(Polity {
            id: PolityId("polity_player".into()),
            name: "Player".into(),
            color: [1.0, 1.0, 1.0],
            treasury: 1_000_000.0,
            tax_rate: 0.2,
            military_strength: 5.0,
        });
        w
    }

    #[test]
    fn player_ai_resolves_queued_actions() {
        // The whole point: a queued action must actually resolve, not vanish.
        let ai = PlayerAi::new();
        ai.queue_handle().enqueue(economy_call("polity_player"));

        let mut w = player_world();
        let event = run_turn(&mut w, &ai);

        assert_eq!(event.results.len(), 1, "queued action was not resolved");
        assert!(
            !matches!(event.results[0].outcome, crate::tools::Outcome::Error(_)),
            "queued action was rejected: {:?}",
            event.results[0].outcome
        );
    }

    #[test]
    fn player_queue_drains_after_a_turn() {
        // A queued action must not fire twice.
        let ai = PlayerAi::new();
        let q = ai.queue_handle();
        q.enqueue(economy_call("polity_player"));

        let mut w = player_world();
        run_turn(&mut w, &ai);
        let second = run_turn(&mut w, &ai);

        assert!(second.results.is_empty(), "queue did not drain");
        assert_eq!(second.narrative, "An uneventful turn passes.");
    }

    #[test]
    fn player_ai_with_empty_queue_is_uneventful() {
        let ai = PlayerAi::new();
        let mut w = player_world();
        let event = run_turn(&mut w, &ai);
        assert!(event.results.is_empty());
        assert_eq!(event.narrative, "An uneventful turn passes.");
    }

    #[test]
    fn player_queue_reports_length_and_clears() {
        let ai = PlayerAi::new();
        let q = ai.queue_handle();
        assert!(q.is_empty());
        q.enqueue(economy_call("polity_player"));
        q.enqueue(economy_call("polity_player"));
        assert_eq!(q.len(), 2);
        q.clear();
        assert!(q.is_empty());
    }

    #[test]
    fn scripted_ai_is_deterministic_and_resolves() {
        let mut w = player_world();
        w.relations.push(Relation {
            a: PolityId("polity_player".into()),
            b: PolityId("x".into()),
            score: -50,
        });
        w.regions.push(Region {
            id: crate::ids::RegionId("r".into()),
            owner: Some(PolityId("polity_player".into())),
            terrain: Terrain::Plains,
            population: 1000,
            fortification: 0,
        });
        let e1 = run_turn(&mut w.clone(), &ScriptedAi);
        let e2 = run_turn(&mut w, &ScriptedAi);
        assert_eq!(e1.results.len(), e2.results.len());
        assert!(!e1.results.is_empty());
    }

    #[test]
    fn player_ai_narrative_counts_rejections() {
        // A rejected call must be visible in the narrative, not silently lost.
        let ai = PlayerAi::new();
        ai.queue_handle().enqueue(economy_call("polity_nonexistent"));
        let mut w = player_world();
        let event = run_turn(&mut w, &ai);
        assert!(
            event.narrative.contains("rejected"),
            "narrative hid the rejection: {}",
            event.narrative
        );
    }
}