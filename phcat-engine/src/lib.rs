pub mod ai;
pub mod detail;
pub mod ids;
pub mod llm;
pub mod resolve;
pub mod rng;
pub mod save;
pub mod tools;
pub mod turn;
pub mod world;

// Re-export key types for convenient access (API freeze contract)
pub use ai::{Ai, PlayerAi, PlayerQueue, RuleBasedAi, ScriptedAi, StubAi, run_turn};
pub use llm::{LlmAi, LlmProvider, ParsedTurn, build_prompt, parse_response};
pub use detail::{render_detail, render_event, summarize};
pub use ids::{PolityId, RegionId};
pub use resolve::{resolve_tool_call, validate_tool_call};
pub use rng::SeededRng;
pub use save::{load_world, save_world};
pub use tools::{
    FieldError, Outcome, ToolCall, ToolKind, ToolResult, ValidationError,
    CombatOutcomeData, DiplomaticResultData, EconomyResultData,
};
pub use turn::{EventFraming, GameEvent};
pub use world::{Difficulty, GameSettings, Polity, Region, Relation, Terrain, WorldState};