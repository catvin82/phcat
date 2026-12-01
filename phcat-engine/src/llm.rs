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
    if let Some(arr) = raw.get("tool_calls").and_then(|v| v.as_array()) {
        for item in arr {
            let name = item
                .get("tool")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "tool call missing `tool`".to_string())?;
            let tool = tool_kind_from_name(name)?;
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
}

impl LlmAi {
    pub fn new(provider: LlmProvider) -> Self {
        LlmAi {
            provider,
            cached_narrative: Mutex::new(String::new()),
            cached_framing: Mutex::new(None),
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
        let json: serde_json::Value = resp
            .into_json()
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
        for _ in 0..3 {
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
                    Err(e) => last_err = e,
                },
                Err(e) => last_err = e,
            }
        }
        // Final failure: fall back to the deterministic rule-based proposals.
        let _ = last_err;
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
}