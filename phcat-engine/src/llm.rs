//! LLM provider pipeline: world → prompt → model JSON → tool calls.
//!
//! The engine stays the source of truth; the LLM only *proposes* tool calls
//! that the existing validator and resolvers decide on. This module is
//! unit-testable without Bevy or a network, which is why it lives in the
//! engine rather than the app.

use crate::ai::Ai;
use crate::tools::{ToolCall, ToolKind, ToolResult};
use crate::turn::EventFraming;
use crate::world::WorldState;
use std::sync::Mutex;

/// Simple debug logging for the engine, enabled via PHCAT_DEBUG env var.
/// Mirrors the app's debug_log! macro but works in the engine crate.
macro_rules! debug_log {
    ($($arg:tt)*) => {
        if std::env::var("PHCAT_DEBUG").is_ok() {
            eprintln!("[phcat-engine] {}", format!($($arg)*));
        }
    };
}

/// Connection + model config for an OpenAI-compatible chat endpoint.
#[derive(Debug, Clone)]
pub struct LlmProvider {
    pub base_url: String,
    pub model: String,
    pub api_key: String,
    pub timeout_secs: u64,
}

impl Default for LlmProvider {
    fn default() -> Self {
        LlmProvider {
            base_url: std::env::var("PHCAT_LLM_URL")
                .unwrap_or_else(|_| "http://127.0.0.1:1234/v1".to_string()),
            model: std::env::var("PHCAT_LLM_MODEL")
                .unwrap_or_else(|_| "local-model".to_string()),
            api_key: std::env::var("PHCAT_LLM_KEY").unwrap_or_default(),
            timeout_secs: 30,
        }
    }
}

/// Build the (system, user) prompt pair for a turn.
///
/// The system prompt casts the model as the game's master: it must drive the
/// world by emitting tool calls across the full tool surface, not just combat.
/// The user prompt is the compact world state the model reasons over.
pub fn build_prompt(world: &WorldState) -> (String, String) {
    let system = "You are the Game Master of a grand-strategy simulation. You fully control the world by proposing tool calls; the engine validates and resolves them deterministically. Respond with ONLY a JSON object of this exact shape: {\"narrative\": string, \"tool_calls\": [{\"tool\": string, \"context\": object, \"description\": string}], \"event_framing\": {\"ongoing_tensions\": string, \"player_opportunities\": string, \"risk_factors\": string}}. Every text field you produce has a JSON return path: narrative is the turn's story, event_framing.ongoing_tensions/player_opportunities/risk_factors are the strategic outlook, and each tool call's description is a human-readable summary. Use any of the 20 tools (resolve_combat, resolve_diplomacy, resolve_economy, resolve_population, resolve_technology, resolve_rebellion, resolve_succession, resolve_reform, resolve_scandal, resolve_political_crisis, resolve_coup_attempt, resolve_alliance, resolve_trade, resolve_trade_flow, resolve_migration, resolve_innovation, create_new_technology, create_custom_name, rename_polity_temporary, resolve_military_posture). Provide qualitative context, never exact numbers. At most 15 tool calls, at most 5 of any one tool.".to_string();

    let world_view = serde_json::json!({
        "round": world.round,
        "date": world.date,
        "polities": world.polities,
        "regions": world.regions,
        "relations": world.relations,
    });
    let user = world_view.to_string();
    (system, user)
}

/// A parsed model turn: the narrative, the proposed tool calls, and framing.
#[derive(Debug, Clone)]
pub struct ParsedTurn {
    pub narrative: String,
    pub tool_calls: Vec<ToolCall>,
    pub framing: EventFraming,
}

/// Parse a model's text response into a [`ParsedTurn`].
///
/// Tolerates ```json fences and surrounding prose (takes the first `{..}`
/// span), and maps the design's snake_case tool names (`resolve_combat`) onto
/// the engine's PascalCase [`ToolKind`] (`ResolveCombat`). An unknown tool name
/// or unparseable JSON is an `Err` the retry ladder acts on.
///
/// Enforces the TOOL_SYSTEM.md limits:
/// - At most 15 tool calls per turn
/// - At most 5 of any one tool kind
/// Excess calls are truncated with an error message (consistent with engine behavior
/// in run_turn which rejects excess calls with ValidationError).
pub fn parse_response(text: &str) -> Result<ParsedTurn, String> {
    let json = extract_json_object(text)?;
    let raw: serde_json::Value =
        serde_json::from_str(&json).map_err(|e| format!("invalid JSON: {e}"))?;

    let narrative = raw
        .get("narrative")
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_string();

    let mut tool_calls = Vec::new();
    let mut kind_counts: std::collections::HashMap<ToolKind, usize> = std::collections::HashMap::new();
    
    if let Some(arr) = raw.get("tool_calls").and_then(|v| v.as_array()) {
        for item in arr {
            // Enforce total limit: max 15 tool calls
            if tool_calls.len() >= 15 {
                debug_log!("parse_response: truncating tool_calls at 15 (limit exceeded)");
                break;
            }
            
            let name = item
                .get("tool")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "tool call missing `tool`".to_string())?;
            let tool = tool_kind_from_name(name)?;
            
            // Enforce per-kind limit: max 5 of any one tool
            let count = kind_counts.entry(tool).or_insert(0);
            if *count >= 5 {
                debug_log!("parse_response: skipping tool {:?} (category limit 5 exceeded)", tool);
                continue;
            }
            *count += 1;
            
            let context = item
                .get("context")
                .cloned()
                .unwrap_or(serde_json::Value::Null);
            let description = item
                .get("description")
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_string();
            tool_calls.push(ToolCall {
                tool,
                context,
                description,
            });
        }
    }

    let framing = raw.get("event_framing").map(|f| EventFraming {
        ongoing_tensions: f
            .get("ongoing_tensions")
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_string(),
        player_opportunities: f
            .get("player_opportunities")
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_string(),
        risk_factors: f
            .get("risk_factors")
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_string(),
    });

    Ok(ParsedTurn {
        narrative,
        tool_calls,
        framing: framing.unwrap_or(EventFraming {
            ongoing_tensions: String::new(),
            player_opportunities: String::new(),
            risk_factors: String::new(),
        }),
    })
}

/// Pull the first top-level `{...}` span out of `text`, ignoring ``` fences and
/// any prose around it. Returns `Err` if there is no brace-delimited span.
fn extract_json_object(text: &str) -> Result<String, String> {
    let start = text
        .find('{')
        .ok_or_else(|| "no JSON object in response".to_string())?;
    let end = text.rfind('}').ok_or_else(|| "unterminated JSON object".to_string())?;
    if end <= start {
        return Err("empty JSON object".to_string());
    }
    Ok(text[start..=end].to_string())
}

/// Map a model tool name (snake_case per the design, but tolerant of the
/// engine's PascalCase) to a [`ToolKind`].
fn tool_kind_from_name(name: &str) -> Result<ToolKind, String> {
    let normalized: String = name
        .chars()
        .filter(|c| *c != '_')
        .flat_map(|c| c.to_lowercase())
        .collect();
    let kind = match normalized.as_str() {
        "resolvecombat" => ToolKind::ResolveCombat,
        "resolvediplomacy" => ToolKind::ResolveDiplomacy,
        "resolveeconomy" => ToolKind::ResolveEconomy,
        "resolvepopulation" => ToolKind::ResolvePopulation,
        "resolvetechnology" => ToolKind::ResolveTechnology,
        "resolverebellion" => ToolKind::ResolveRebellion,
        "resolvesuccession" => ToolKind::ResolveSuccession,
        "resolvereform" => ToolKind::ResolveReform,
        "resolvescandal" => ToolKind::ResolveScandal,
        "resolvepoliticalcrisis" => ToolKind::ResolvePoliticalCrisis,
        "resolvecoupattempt" => ToolKind::ResolveCoupAttempt,
        "resolvealliance" => ToolKind::ResolveAlliance,
        "resolvetrade" => ToolKind::ResolveTrade,
        "resolvetradeflow" => ToolKind::ResolveTradeFlow,
        "resolvemigration" => ToolKind::ResolveMigration,
        "resolveinnovation" => ToolKind::ResolveInnovation,
        "createnewtechnology" => ToolKind::CreateNewTechnology,
        "createcustomname" => ToolKind::CreateCustomName,
        "renamepolitytemporary" => ToolKind::RenamePolityTemporary,
        "resolvemilitaryposture" => ToolKind::ResolveMilitaryPosture,
        _ => return Err(format!("unknown tool: {name}")),
    };
    Ok(kind)
}

/// The Game Master AI: proposes tool calls by asking an OpenAI-compatible
/// endpoint, with a retry ladder and a rule-based fallback so a dead or
/// misbehaving endpoint never stalls the world.
pub struct LlmAi {
    provider: LlmProvider,
    cached_narrative: Mutex<String>,
    cached_framing: Mutex<Option<EventFraming>>,
    last_raw_response: Mutex<Option<String>>,
}

impl LlmAi {
    pub fn new(provider: LlmProvider) -> Self {
        LlmAi {
            provider,
            cached_narrative: Mutex::new(String::new()),
            cached_framing: Mutex::new(None),
            last_raw_response: Mutex::new(None),
        }
    }

    /// One blocking POST to the chat endpoint; returns the assistant message
    /// content or an error string.
    fn call_once(&self, system: &str, user: &str) -> Result<String, String> {
        let url = format!("{}/chat/completions", self.provider.base_url);
        let body = serde_json::json!({
            "model": self.provider.model,
            "temperature": 0.7,
            "messages": [
                {"role": "system", "content": system},
                {"role": "user", "content": user},
            ],
        });
        let mut req = ureq::post(&url)
            .set("Content-Type", "application/json")
            .timeout(std::time::Duration::from_secs(self.provider.timeout_secs));
        if !self.provider.api_key.is_empty() {
            req = req.set("Authorization", &format!("Bearer {}", self.provider.api_key));
        }
        let resp = req
            .send_json(body)
            .map_err(|e| format!("request failed: {e}"))?;
        let raw_text = resp
            .into_string()
            .map_err(|e| format!("failed to read response body: {e}"))?;
        
        // Store raw response for debugging
        if let Ok(mut r) = self.last_raw_response.lock() {
            *r = Some(raw_text.clone());
        }
        
        let json: serde_json::Value = serde_json::from_str(&raw_text)
            .map_err(|e| format!("bad response JSON: {e}"))?;
        json.get("choices")
            .and_then(|c| c.get(0))
            .and_then(|c| c.get("message"))
            .and_then(|m| m.get("content"))
            .and_then(|c| c.as_str())
            .map(|s| s.to_string())
            .ok_or_else(|| "no message content in response".to_string())
    }
}

impl Ai for LlmAi {
    fn propose(&self, world: &WorldState) -> Vec<ToolCall> {
        let (system, user) = build_prompt(world);
        let mut last_err = String::new();
        for attempt in 0..3 {
            match self.call_once(&system, &user) {
                Ok(text) => match parse_response(&text) {
                    Ok(parsed) => {
                        if let Ok(mut n) = self.cached_narrative.lock() {
                            *n = parsed.narrative.clone();
                        }
                        if let Ok(mut f) = self.cached_framing.lock() {
                            *f = Some(parsed.framing.clone());
                        }
                        return parsed.tool_calls;
                    }
                    Err(e) => {
                        // Parse error: don't retry, the model output is malformed.
                        // Log and fall back immediately.
                        debug_log!("LLM parse error (attempt {}): {}", attempt + 1, e);
                        last_err = e;
                        break;
                    }
                },
                Err(e) => {
                    // Transport/request error: retry with backoff.
                    debug_log!("LLM request error (attempt {}): {}", attempt + 1, e);
                    last_err = e;
                    if attempt < 2 {
                        // Small backoff: 50ms, 100ms. Keep total blocking time reasonable
                        // since this runs on the Bevy main thread.
                        let backoff_ms = 50 * (attempt + 1);
                        std::thread::sleep(std::time::Duration::from_millis(backoff_ms));
                    }
                }
            }
        }
        // Final failure: fall back to the deterministic rule-based proposals.
        debug_log!("LLM all attempts failed, falling back to RuleBasedAi. Last error: {}", last_err);
        crate::ai::RuleBasedAi.propose(world)
    }

    fn narrate(&self, _world: &WorldState, results: &[ToolResult]) -> String {
        let cached = self
            .cached_narrative
            .lock()
            .map(|n| n.clone())
            .unwrap_or_default();
        if !cached.is_empty() {
            return cached;
        }
        crate::ai::RuleBasedAi.narrate(_world, results)
    }

    fn framing(&self) -> Option<EventFraming> {
        self.cached_framing
            .lock()
            .ok()
            .and_then(|f| f.clone())
    }
}

impl LlmAi {
    /// Returns the raw response from the last LLM call, if any.
    /// Useful for debugging what the model actually returned.
    pub fn last_raw_response(&self) -> Option<String> {
        self.last_raw_response.lock().ok().and_then(|r| r.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prompt_includes_world_and_schema() {
        let w = WorldState::new(1);
        let (system, user) = build_prompt(&w);
        assert!(system.contains("tool_calls"));
        assert!(user.contains("\"polities\""));
    }

    #[test]
    fn prompt_casts_model_as_master_with_full_tool_surface() {
        let w = WorldState::new(1);
        let (system, _) = build_prompt(&w);
        assert!(system.contains("Game Master"));
        // A representative spread across categories, not just combat/economy.
        assert!(system.contains("resolve_diplomacy"));
        assert!(system.contains("resolve_rebellion"));
        assert!(system.contains("create_custom_name"));
    }

    #[test]
    fn prompt_declares_every_text_field_has_a_json_return_path() {
        // Every piece of text the prompt gives the model (narrative, framing
        // sub-fields, tool call description) must have a JSON return path.
        let w = WorldState::new(1);
        let (system, _) = build_prompt(&w);
        assert!(system.contains("narrative"));
        assert!(system.contains("ongoing_tensions"));
        assert!(system.contains("player_opportunities"));
        assert!(system.contains("risk_factors"));
        assert!(system.contains("description"));
    }

    #[test]
    fn parser_extracts_framing_fields() {
        let raw = r#"{"narrative":"x","tool_calls":[],"event_framing":{"ongoing_tensions":"war brewing","player_opportunities":"ally with France","risk_factors":"treasury low"}}"#;
        let t = parse_response(raw).unwrap();
        assert_eq!(t.framing.ongoing_tensions, "war brewing");
        assert_eq!(t.framing.player_opportunities, "ally with France");
        assert_eq!(t.framing.risk_factors, "treasury low");
    }

    #[test]
    fn parser_maps_snake_case_and_strips_fences() {
        let raw = "```json\n{\"narrative\":\"hi\",\"tool_calls\":[{\"tool\":\"resolve_combat\",\"context\":{\"attacker\":\"a\"},\"description\":\"d\"}],\"event_framing\":{}}\n```";
        let t = parse_response(raw).unwrap();
        assert_eq!(t.tool_calls[0].tool, ToolKind::ResolveCombat);
        assert_eq!(t.narrative, "hi");
    }

    #[test]
    fn parser_tolerates_prose_around_json() {
        let raw = "Sure! Here is the turn:\n{\"narrative\":\"x\",\"tool_calls\":[],\"event_framing\":{}}\nDone.";
        let t = parse_response(raw).unwrap();
        assert_eq!(t.narrative, "x");
        assert!(t.tool_calls.is_empty());
    }

    #[test]
    fn parser_rejects_unknown_tool() {
        let raw = "{\"narrative\":\"x\",\"tool_calls\":[{\"tool\":\"resolve_warp_drive\",\"context\":{}}]}";
        assert!(parse_response(raw).is_err());
    }

    #[test]
    fn parser_accepts_pascal_case_tool_names() {
        let raw = "{\"narrative\":\"x\",\"tool_calls\":[{\"tool\":\"ResolveCombat\",\"context\":{}}]}";
        let t = parse_response(raw).unwrap();
        assert_eq!(t.tool_calls[0].tool, ToolKind::ResolveCombat);
    }

    #[test]
    fn llm_falls_back_when_endpoint_is_dead() {
        use crate::ai::run_turn;
        use crate::ids::PolityId;
        use crate::world::{Polity, Region, Relation, Terrain};
        let p = LlmProvider {
            base_url: "http://127.0.0.1:9".into(),
            model: "x".into(),
            api_key: String::new(),
            timeout_secs: 1,
        };
        let ai = LlmAi::new(p);
        let mut w = WorldState::new(1);
        w.polities.push(Polity {
            id: PolityId("polity_player".into()),
            name: "P".into(),
            color: [1.0, 1.0, 1.0],
            treasury: 1000.0,
            tax_rate: 0.2,
            military_strength: 1.0,
        });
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
        let e = run_turn(&mut w, &ai);
        assert!(!e.results.is_empty(), "fallback should still propose");
    }

    // ==== Garbage data rejection tests ====

    #[test]
    fn parser_rejects_tool_call_without_required_fields() {
        // Missing "tool" field
        let raw = r#"{"narrative":"x","tool_calls":[{"context":{}}]}"#;
        assert!(parse_response(raw).is_err());
        
        // Missing "context" (should still parse, context defaults to Null)
        let raw = r#"{"narrative":"x","tool_calls":[{"tool":"resolve_combat"}]}"#;
        let t = parse_response(raw).unwrap();
        assert_eq!(t.tool_calls[0].context, serde_json::Value::Null);
    }

    #[test]
    fn parser_defers_tool_call_with_wrong_context_type() {
        // Context must be an object, not a string/array/number
        // Parser accepts (defers to engine validation), but engine validation will reject
        let raw = r#"{"narrative":"x","tool_calls":[{"tool":"resolve_combat","context":"not an object"}]}"#;
        let t = parse_response(raw).unwrap();
        assert!(t.tool_calls[0].context.is_string());
        
        let raw = r#"{"narrative":"x","tool_calls":[{"tool":"resolve_combat","context":[1,2,3]}]}"#;
        let t = parse_response(raw).unwrap();
        assert!(t.tool_calls[0].context.is_array());
        
        let raw = r#"{"narrative":"x","tool_calls":[{"tool":"resolve_combat","context":42}]}"#;
        let t = parse_response(raw).unwrap();
        assert!(t.tool_calls[0].context.is_number());
    }

    #[test]
    fn parser_defers_extra_unknown_fields_in_tool_call() {
        // Extra fields in tool call object should be ignored (parser lenient)
        let raw = r#"{"narrative":"x","tool_calls":[{"tool":"resolve_combat","context":{},"description":"d","extra_field":"ignored"}]}"#;
        let t = parse_response(raw).unwrap();
        assert_eq!(t.tool_calls.len(), 1);
    }

    #[test]
    fn parser_accepts_non_string_narrative() {
        let raw = r#"{"narrative":123,"tool_calls":[],"event_framing":{}}"#;
        let t = parse_response(raw).unwrap();
        // Parser coerces to string via default if not string
        assert_eq!(t.narrative, "");
    }

    #[test]
    fn parser_accepts_invalid_event_framing() {
        let raw = r#"{"narrative":"x","tool_calls":[],"event_framing":"not an object"}"#;
        let t = parse_response(raw).unwrap();
        // Parser handles gracefully - framing falls back to empty
        assert!(t.framing.ongoing_tensions.is_empty());
    }

    #[test]
    fn parser_accepts_empty_tool_calls_array() {
        let raw = r#"{"narrative":"x","tool_calls":[],"event_framing":{}}"#;
        let t = parse_response(raw).unwrap();
        assert!(t.tool_calls.is_empty());
    }

    #[test]
    fn parser_rejects_unbalanced_braces() {
        // Missing closing brace for outer object - extract_json_object takes first { to last }
        // so this actually parses the inner object. The test should verify the inner object is extracted.
        let raw = r#"{"narrative":"x","tool_calls":[{"tool":"resolve_combat"}]}"#;
        // This has balanced braces for the inner object, so it parses
        let t = parse_response(raw).unwrap();
        assert_eq!(t.narrative, "x");
        
        // Extra closing brace - the rfind finds the last }, which is the extra one
        // This should fail because the JSON is malformed
        let raw = r#"{"narrative":"x","tool_calls":[{"tool":"resolve_combat"}}]}"#;
        assert!(parse_response(raw).is_err());
    }

    #[test]
    fn parser_rejects_multiple_top_level_objects() {
        let raw = r#"{"narrative":"x"}{"tool_calls":[]}"#;
        // extract_json_object takes first { to last }, which spans both objects
        // This is invalid JSON, so it should fail
        assert!(parse_response(raw).is_err());
    }

    // ==== Engine validation integration tests ====

    #[test]
    fn parsed_tool_calls_pass_engine_stage1_schema() {
        // Valid context for resolve_combat passes stage 1
        let raw = r#"{
            "narrative":"x",
            "tool_calls":[{
                "tool":"resolve_combat",
                "context":{
                    "attacker":"polity_a","defender":"polity_b","region":"region_1",
                    "attacker_strength":"moderate","defender_strength":"moderate",
                    "terrain_bonus":"none","siege":false,"naval":false,"air_support":false
                },
                "description":"test"
            }],
            "event_framing":{}
        }"#;
        let t = parse_response(raw).unwrap();
        assert_eq!(t.tool_calls.len(), 1);
        
        // Now validate through engine
        use crate::{WorldState, ids::PolityId, tools::ToolCall, validate_tool_call};
        let mut w = WorldState::new(1);
        w.polities.push(crate::world::Polity {
            id: PolityId("polity_a".into()), name: "A".into(), color: [1.0,0.0,0.0],
            treasury: 1000.0, tax_rate: 0.2, military_strength: 5.0
        });
        w.polities.push(crate::world::Polity {
            id: PolityId("polity_b".into()), name: "B".into(), color: [0.0,0.0,1.0],
            treasury: 500.0, tax_rate: 0.2, military_strength: 2.0
        });
        w.regions.push(crate::world::Region {
            id: crate::ids::RegionId("region_1".into()),
            owner: Some(PolityId("polity_a".into())),
            terrain: crate::world::Terrain::Plains,
            population: 10000, fortification: 0
        });
        
        let call = ToolCall {
            tool: crate::tools::ToolKind::ResolveCombat,
            context: t.tool_calls[0].context.clone(),
            description: "test".into(),
        };
        let ve = validate_tool_call(&w, &call);
        assert!(ve.valid, "stage1 should pass: {:?}", ve.errors);
    }

    #[test]
    fn parsed_tool_calls_with_invalid_context_fail_stage3() {
        // Invalid attacker_strength value
        let raw = r#"{
            "narrative":"x",
            "tool_calls":[{
                "tool":"resolve_combat",
                "context":{
                    "attacker":"polity_a","defender":"polity_b","region":"region_1",
                    "attacker_strength":"super_strong","defender_strength":"moderate",
                    "terrain_bonus":"none","siege":false,"naval":false,"air_support":false
                },
                "description":"test"
            }],
            "event_framing":{}
        }"#;
        let t = parse_response(raw).unwrap();
        assert_eq!(t.tool_calls.len(), 1);
        
        use crate::{WorldState, ids::PolityId, tools::ToolCall, validate_tool_call};
        let mut w = WorldState::new(1);
        w.polities.push(crate::world::Polity {
            id: PolityId("polity_a".into()), name: "A".into(), color: [1.0,0.0,0.0],
            treasury: 1000.0, tax_rate: 0.2, military_strength: 5.0
        });
        w.polities.push(crate::world::Polity {
            id: PolityId("polity_b".into()), name: "B".into(), color: [0.0,0.0,1.0],
            treasury: 500.0, tax_rate: 0.2, military_strength: 2.0
        });
        w.regions.push(crate::world::Region {
            id: crate::ids::RegionId("region_1".into()),
            owner: Some(PolityId("polity_a".into())),
            terrain: crate::world::Terrain::Plains,
            population: 10000, fortification: 0
        });
        
        let call = ToolCall {
            tool: crate::tools::ToolKind::ResolveCombat,
            context: t.tool_calls[0].context.clone(),
            description: "test".into(),
        };
        let ve = validate_tool_call(&w, &call);
        assert!(!ve.valid, "stage3 should reject invalid value");
        assert!(ve.errors.iter().any(|e| e.field == "attacker_strength"));
    }

    #[test]
    fn parsed_tool_calls_with_nonexistent_id_fail_stage2() {
        // Non-existent polity ID
        let raw = r#"{
            "narrative":"x",
            "tool_calls":[{
                "tool":"resolve_combat",
                "context":{
                    "attacker":"polity_nonexistent","defender":"polity_b","region":"region_1",
                    "attacker_strength":"moderate","defender_strength":"moderate",
                    "terrain_bonus":"none","siege":false,"naval":false,"air_support":false
                },
                "description":"test"
            }],
            "event_framing":{}
        }"#;
        let t = parse_response(raw).unwrap();
        
        use crate::{WorldState, ids::PolityId, tools::ToolCall, validate_tool_call};
        let mut w = WorldState::new(1);
        w.polities.push(crate::world::Polity {
            id: PolityId("polity_b".into()), name: "B".into(), color: [0.0,0.0,1.0],
            treasury: 500.0, tax_rate: 0.2, military_strength: 2.0
        });
        w.regions.push(crate::world::Region {
            id: crate::ids::RegionId("region_1".into()),
            owner: Some(PolityId("polity_b".into())),
            terrain: crate::world::Terrain::Plains,
            population: 10000, fortification: 0
        });
        
        let call = ToolCall {
            tool: crate::tools::ToolKind::ResolveCombat,
            context: t.tool_calls[0].context.clone(),
            description: "test".into(),
        };
        let ve = validate_tool_call(&w, &call);
        assert!(!ve.valid, "stage2 should reject nonexistent ID");
        assert!(ve.errors.iter().any(|e| e.field == "attacker" || e.field == "defender" || e.field == "region"));
    }

    #[test]
    fn parsed_tool_calls_with_logic_error_fail_stage4() {
        // Naval on land terrain
        let raw = r#"{
            "narrative":"x",
            "tool_calls":[{
                "tool":"resolve_combat",
                "context":{
                    "attacker":"polity_a","defender":"polity_b","region":"region_1",
                    "attacker_strength":"moderate","defender_strength":"moderate",
                    "terrain_bonus":"none","siege":false,"naval":true,"air_support":false
                },
                "description":"test"
            }],
            "event_framing":{}
        }"#;
        let t = parse_response(raw).unwrap();
        
        use crate::{WorldState, ids::PolityId, tools::ToolCall, validate_tool_call};
        let mut w = WorldState::new(1);
        w.polities.push(crate::world::Polity {
            id: PolityId("polity_a".into()), name: "A".into(), color: [1.0,0.0,0.0],
            treasury: 1000.0, tax_rate: 0.2, military_strength: 5.0
        });
        w.polities.push(crate::world::Polity {
            id: PolityId("polity_b".into()), name: "B".into(), color: [0.0,0.0,1.0],
            treasury: 500.0, tax_rate: 0.2, military_strength: 2.0
        });
        w.regions.push(crate::world::Region {
            id: crate::ids::RegionId("region_1".into()),
            owner: Some(PolityId("polity_a".into())),
            terrain: crate::world::Terrain::Plains,
            population: 10000, fortification: 0
        });
        
        let call = ToolCall {
            tool: crate::tools::ToolKind::ResolveCombat,
            context: t.tool_calls[0].context.clone(),
            description: "test".into(),
        };
        let ve = validate_tool_call(&w, &call);
        assert!(!ve.valid, "stage4 should reject naval on land");
        assert!(ve.errors.iter().any(|e| e.error.contains("naval") || e.error.contains("terrain")));
    }

    // ==== End-to-end: model response → parse → validate → resolve ====

    #[test]
    fn valid_model_response_resolves_successfully() {
        use crate::ai::run_turn;
        use crate::{WorldState, ids::PolityId};
        
        let raw = r#"{
            "narrative":"France attacks England in Calais",
            "tool_calls":[{
                "tool":"resolve_combat",
                "context":{
                    "attacker":"polity_france","defender":"polity_england","region":"region_1",
                    "attacker_strength":"strong","defender_strength":"moderate",
                    "terrain_bonus":"none","siege":false,"naval":false,"air_support":false
                },
                "description":"French forces invade Calais"
            },{
                "tool":"resolve_economy",
                "context":{
                    "polity":"polity_france","event":"war_spending",
                    "impact":"moderate","direction":"negative","duration":"medium"
                },
                "description":"War costs drain the treasury"
            }],
            "event_framing":{
                "ongoing_tensions":"Channel conflict escalates",
                "player_opportunities":"England may seek allies",
                "risk_factors":"French treasury strain"
            }
        }"#;
        
        let t = parse_response(raw).unwrap();
        assert_eq!(t.tool_calls.len(), 2);
        assert_eq!(t.narrative, "France attacks England in Calais");
        assert_eq!(t.framing.ongoing_tensions, "Channel conflict escalates");
        
        // Build world and resolve
        let mut w = WorldState::new(1);
        w.polities.push(crate::world::Polity {
            id: PolityId("polity_france".into()), name: "France".into(), color: [0.2,0.4,0.8],
            treasury: 1_000_000.0, tax_rate: 0.2, military_strength: 10.0
        });
        w.polities.push(crate::world::Polity {
            id: PolityId("polity_england".into()), name: "England".into(), color: [0.8,0.2,0.2],
            treasury: 500_000.0, tax_rate: 0.2, military_strength: 8.0
        });
        w.regions.push(crate::world::Region {
            id: crate::ids::RegionId("region_1".into()),
            owner: Some(PolityId("polity_england".into())),
            terrain: crate::world::Terrain::Plains,
            population: 100_000, fortification: 2
        });
        w.relations.push(crate::world::Relation {
            a: PolityId("polity_france".into()),
            b: PolityId("polity_england".into()),
            score: -40
        });
        
        let mut rng = crate::rng::SeededRng::new(w.rng_state);
        for call in t.tool_calls {
            let result = crate::resolve::resolve_tool_call(&mut w, &call, &mut rng);
            // Should resolve, not error
            assert!(!matches!(result.outcome, crate::tools::Outcome::Error(_)), 
                "tool {:?} failed: {:?}", call.tool, result.outcome);
        }
        
        // Run full turn with ScriptedAi (which will also propose, but we just want to test resolve)
        let mut w2 = w.clone();
        let _event = run_turn(&mut w2, &crate::ai::ScriptedAi);
        // Just verify the world is still consistent
        assert!(w2.polities.iter().all(|p| p.treasury.is_finite()));
    }

    #[test]
    fn model_with_all_20_tools_parsed_and_validated() {
        // Test that the parser can handle all 20 tool types
        use crate::tools::ToolKind;
        
        let all_tools: Vec<ToolKind> = vec![
            ToolKind::ResolveCombat, ToolKind::ResolveDiplomacy, ToolKind::ResolveEconomy,
            ToolKind::ResolvePopulation, ToolKind::ResolveTechnology, ToolKind::ResolveRebellion,
            ToolKind::ResolveSuccession, ToolKind::ResolveReform, ToolKind::ResolveScandal,
            ToolKind::ResolvePoliticalCrisis, ToolKind::ResolveCoupAttempt, ToolKind::ResolveAlliance,
            ToolKind::ResolveTrade, ToolKind::ResolveTradeFlow, ToolKind::ResolveMigration,
            ToolKind::ResolveInnovation, ToolKind::CreateNewTechnology, ToolKind::CreateCustomName,
            ToolKind::RenamePolityTemporary, ToolKind::ResolveMilitaryPosture,
        ];
        
        for tool in all_tools {
            let tool_name = format!("{:?}", tool).to_lowercase();
            let raw = format!(r#"{{"narrative":"test","tool_calls":[{{"tool":"{}","context":{{}}}}],"event_framing":{{}}}}"#, tool_name.to_lowercase());
            let result = parse_response(&raw);
            assert!(result.is_ok(), "Failed to parse {}: {:?}", tool_name, result);
        }
    }

    // ==== Limit enforcement tests ====

    #[test]
    fn parse_response_truncates_at_15_tool_calls() {
        // Build a response with 20 tool calls of DIFFERENT kinds - should truncate to 15
        // (if we used the same kind, the 5-per-kind limit would apply first)
        let kinds = [
            "resolve_combat", "resolve_economy", "resolve_diplomacy", "resolve_population",
            "resolve_technology", "resolve_rebellion", "resolve_succession", "resolve_reform",
            "resolve_scandal", "resolve_political_crisis", "resolve_coup_attempt", "resolve_alliance",
            "resolve_trade", "resolve_trade_flow", "resolve_migration", "resolve_innovation",
            "create_new_technology", "create_custom_name", "rename_polity_temporary", "resolve_military_posture",
        ];
        let mut calls = Vec::new();
        for (i, kind) in kinds.iter().enumerate().take(20) {
            calls.push(serde_json::json!({
                "tool": kind,
                "context": {
                    "polity": "p", "event": "tax_reform",
                    "impact": "minor", "direction": "positive", "duration": "short"
                },
                "description": format!("{}", i)
            }));
        }
        let raw = serde_json::json!({
            "narrative": "x",
            "tool_calls": calls,
            "event_framing": {}
        });
        let t = parse_response(&raw.to_string()).unwrap();
        assert_eq!(t.tool_calls.len(), 15, "should truncate to 15");
    }

    #[test]
    fn parse_response_enforces_5_per_tool_kind() {
        // Build a response with 10 resolve_combat calls - should keep only 5
        let mut calls = Vec::new();
        for i in 0..10 {
            calls.push(serde_json::json!({
                "tool": "resolve_combat",
                "context": {
                    "attacker": "a", "defender": "b", "region": "r",
                    "attacker_strength": "moderate", "defender_strength": "moderate",
                    "terrain_bonus": "none", "siege": false, "naval": false, "air_support": false
                },
                "description": format!("c{}", i)
            }));
        }
        let raw = serde_json::json!({
            "narrative": "x",
            "tool_calls": calls,
            "event_framing": {}
        });
        let t = parse_response(&raw.to_string()).unwrap();
        assert_eq!(t.tool_calls.len(), 5, "should keep only 5 of same kind");
    }

    #[test]
    fn parse_response_allows_5_of_each_kind_up_to_15_total() {
        // 3 kinds x 5 = 15, should all pass
        let mut calls = Vec::new();
        for kind in ["resolve_combat", "resolve_economy", "resolve_diplomacy"] {
            for i in 0..5 {
                calls.push(serde_json::json!({
                    "tool": kind,
                    "context": {
                        "polity": "p", "event": "tax_reform",
                        "impact": "minor", "direction": "positive", "duration": "short"
                    },
                    "description": format!("{}{}", kind, i)
                }));
            }
        }
        let raw = serde_json::json!({
            "narrative": "x",
            "tool_calls": calls,
            "event_framing": {}
        });
        let t = parse_response(&raw.to_string()).unwrap();
        assert_eq!(t.tool_calls.len(), 15, "should allow 5 of each of 3 kinds");
    }
}