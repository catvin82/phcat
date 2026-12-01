//! LLM provider pipeline: world → prompt → model JSON → tool calls.
//!
//! The engine stays the source of truth; the LLM only *proposes* tool calls
//! that the existing validator and resolvers decide on. This module is
//! unit-testable without Bevy or a network, which is why it lives in the
//! engine rather than the app.

use crate::world::WorldState;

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
    let system = "You are the Game Master of a grand-strategy simulation. You fully control the world by proposing tool calls; the engine validates and resolves them deterministically. Respond with ONLY a JSON object of the form {\"narrative\": string, \"tool_calls\": [{\"tool\": string, \"context\": object, \"description\": string}], \"event_framing\": {\"ongoing_tensions\": string, \"player_opportunities\": string, \"risk_factors\": string}}. Use any of the 20 tools (resolve_combat, resolve_diplomacy, resolve_economy, resolve_population, resolve_technology, resolve_rebellion, resolve_succession, resolve_reform, resolve_scandal, resolve_political_crisis, resolve_coup_attempt, resolve_alliance, resolve_trade, resolve_trade_flow, resolve_migration, resolve_innovation, create_new_technology, create_custom_name, rename_polity_temporary, resolve_military_posture). Provide qualitative context, never exact numbers. At most 15 tool calls, at most 5 of any one tool.".to_string();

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
}