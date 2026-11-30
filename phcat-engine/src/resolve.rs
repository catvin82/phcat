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

/// The validation stages below read fields off a `&ToolCall`; the resolvers
/// further down work from the context `Value` directly. Both spellings exist
/// because each reads more naturally at its own call sites.
fn call_str<'a>(call: &'a ToolCall, key: &str) -> Option<&'a str> {
    call.context.get(key).and_then(Value::as_str)
}

fn call_bool(call: &ToolCall, key: &str) -> Option<bool> {
    call.context.get(key).and_then(Value::as_bool)
}

/// A string field, or `None` when absent / not a string.
fn ctx_str<'a>(call: &'a Value, key: &str) -> Option<&'a str> {
    call.get(key).and_then(Value::as_str)
}

/// Required context fields per tool (schema stage). Returns Some(errors) on failure.
///
/// One entry per `ToolKind`, so a new tool cannot be added without deciding its
/// schema — the `all_tools_have_schemas` test enforces the match is exhaustive.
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
        ToolKind::ResolveMilitaryPosture => &[
            "polity",
            "action",
            "to_region",
            "force_size",
            "reason",
        ],
        ToolKind::ResolveAlliance => &["polities", "action", "purpose", "commitment"],
        ToolKind::ResolveTrade => &["from", "to", "action", "goods", "volume"],
        ToolKind::ResolveTradeFlow => &[
            "blockader",
            "blockaded",
            "region",
            "action",
            "naval_strength",
        ],
        ToolKind::ResolvePopulation => &["polity", "trend", "factors", "magnitude"],
        ToolKind::ResolveMigration => &[
            "from_polity",
            "to_polity",
            "to_region",
            "type",
            "volume",
        ],
        ToolKind::ResolveTechnology => &["polity", "area", "progress"],
        ToolKind::ResolveInnovation => &["polity", "technology", "source", "adaptation"],
        ToolKind::CreateNewTechnology => &["polity", "name", "category", "description", "impact"],
        ToolKind::ResolveRebellion => &[
            "polity",
            "region",
            "rebels",
            "strength",
            "external_support",
        ],
        ToolKind::ResolveSuccession => &["polity", "type", "successor", "legitimacy", "heir_quality"],
        ToolKind::ResolveReform => &["polity", "area", "direction", "ambition", "resistance"],
        ToolKind::ResolveScandal => &["polity", "type", "severity", "involved", "exposure"],
        ToolKind::ResolvePoliticalCrisis => &[
            "polity",
            "type",
            "trigger",
            "intensity",
            "institutional_strength",
        ],
        ToolKind::ResolveCoupAttempt => &[
            "polity",
            "coup_type",
            "military_support",
            "public_support",
            "speed",
        ],
        ToolKind::CreateCustomName => &["target_type", "target_id", "custom_name", "context"],
        ToolKind::RenamePolityTemporary => &[
            "polity_id",
            "temporary_name",
            "reason",
            "duration",
            "perspective",
        ],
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
        ToolKind::ResolveMilitaryPosture => &[
            ("polity", IdKind::Polity),
            ("to_region", IdKind::Region),
        ],
        ToolKind::ResolveAlliance => &[("polities", IdKind::PolityList)],
        ToolKind::ResolveTrade => &[("from", IdKind::Polity), ("to", IdKind::Polity)],
        ToolKind::ResolveTradeFlow => &[
            ("blockader", IdKind::Polity),
            ("blockaded", IdKind::Polity),
            ("region", IdKind::Region),
        ],
        ToolKind::ResolvePopulation => &[("polity", IdKind::Polity), ("region", IdKind::Region)],
        ToolKind::ResolveMigration => &[
            ("from_polity", IdKind::Polity),
            ("to_polity", IdKind::Polity),
            ("to_region", IdKind::Region),
        ],
        ToolKind::ResolveTechnology => &[("polity", IdKind::Polity)],
        ToolKind::ResolveInnovation => &[("polity", IdKind::Polity)],
        ToolKind::CreateNewTechnology => &[("polity", IdKind::Polity)],
        ToolKind::ResolveRebellion => &[
            ("polity", IdKind::Polity),
            ("region", IdKind::Region),
        ],
        ToolKind::ResolveSuccession => &[("polity", IdKind::Polity)],
        ToolKind::ResolveReform => &[("polity", IdKind::Polity)],
        ToolKind::ResolveScandal => &[("polity", IdKind::Polity)],
        ToolKind::ResolvePoliticalCrisis => &[("polity", IdKind::Polity)],
        ToolKind::ResolveCoupAttempt => &[("polity", IdKind::Polity)],
        // Flavor tools carry a free-text target id that may legitimately name
        // something the engine has no row for (a battle, a treaty), so they are
        // deliberately not ID-checked.
        ToolKind::CreateCustomName => &[],
        ToolKind::RenamePolityTemporary => &[("polity_id", IdKind::Polity)],
    };
    for (field, kind) in checks {
        match kind {
            IdKind::PolityList => {
                if let Some(items) = call.context.get(*field).and_then(Value::as_array) {
                    if items.is_empty() {
                        errors.push(FieldError {
                            field: (*field).to_string(),
                            error: "list must contain at least one polity_id".to_string(),
                        });
                    }
                    for item in items {
                        if let Some(s) = item.as_str() {
                            if !world.polities.iter().any(|p| p.id.0 == s) {
                                errors.push(FieldError {
                                    field: (*field).to_string(),
                                    error: format!("polity_id '{}' does not exist in the world state", s),
                                });
                            }
                        }
                    }
                }
            }
            kind => {
                if let Some(s) = call_str(call, field) {
                    let exists = match kind {
                        IdKind::Polity => world.polities.iter().any(|p| p.id.0 == s),
                        IdKind::Region => world.regions.iter().any(|r| r.id.0 == s),
                        IdKind::PolityList => unreachable!("handled above"),
                    };
                    if !exists {
                        errors.push(FieldError {
                            field: (*field).to_string(),
                            error: format!("{} '{}' does not exist in the world state", kind_str(*kind), s),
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

#[derive(Clone, Copy)]
enum IdKind {
    Polity,
    Region,
    PolityList,
}

fn kind_str(k: IdKind) -> &'static str {
    match k {
        IdKind::Polity => "polity_id",
        IdKind::Region => "region_id",
        IdKind::PolityList => "polity_id",
    }
}

/// Stage 3: qualitative context values are valid.
///
/// Each tool's vocabulary comes from its "AI provides" block in TOOL_SYSTEM.md.
/// `enum_values!` keeps the long `matches!` arms readable.
macro_rules! enum_values {
    ($field:expr, $errors:expr, $value:expr, [$($variant:literal),+ $(,)?]) => {{
        let v = $value;
        if !matches!(v, $($variant)|+) {
            $errors.push(FieldError {
                field: $field.to_string(),
                error: format!(
                    "invalid value '{}'; must be one of: {}",
                    v,
                    [$($variant),+].join(", ")
                ),
            });
        }
    }};
}

fn stage3_values(call: &ToolCall) -> Option<Vec<FieldError>> {
    let mut errors = Vec::new();
    match call.tool {
        ToolKind::ResolveCombat => {
            for field in ["attacker_strength", "defender_strength"] {
                if let Some(s) = call_str(call, field) {
                    enum_values!(field, errors, s, ["weak", "moderate", "strong", "overwhelming"]);
                }
            }
            if let Some(s) = call_str(call, "terrain_bonus") {
                enum_values!("terrain_bonus", errors, s, ["none", "defensive", "offensive", "neutral"]);
            }
        }
        ToolKind::ResolveDiplomacy => {
            if let Some(s) = call_str(call, "leverage") {
                enum_values!("leverage", errors, s, ["low", "moderate", "high", "decisive"]);
            }
            if let Some(s) = call_str(call, "action") {
                enum_values!("action", errors, s, [
                    "demand", "offer", "threaten", "apologize", "negotiate", "sanction", "embargo",
                ]);
            }
        }
        ToolKind::ResolveEconomy => {
            if let Some(s) = call_str(call, "impact") {
                enum_values!("impact", errors, s, ["minor", "moderate", "significant", "catastrophic"]);
            }
            if let Some(s) = call_str(call, "direction") {
                enum_values!("direction", errors, s, ["positive", "negative", "mixed"]);
            }
            if let Some(s) = call_str(call, "duration") {
                enum_values!("duration", errors, s, ["short", "medium", "long", "permanent"]);
            }
            if let Some(s) = call_str(call, "event") {
                enum_values!("event", errors, s, [
                    "war_spending", "trade_boom", "famine", "tax_reform",
                    "infrastructure", "subsidy", "austerity", "stimulus",
                ]);
            }
        }
        ToolKind::ResolveMilitaryPosture => {
            if let Some(s) = call_str(call, "action") {
                enum_values!("action", errors, s, [
                    "deploy", "withdraw", "reinforce", "mobilize", "demobilize",
                ]);
            }
            if let Some(s) = call_str(call, "force_size") {
                enum_values!("force_size", errors, s, ["small", "medium", "large", "full"]);
            }
            if let Some(s) = call_str(call, "reason") {
                enum_values!("reason", errors, s, [
                    "border_tension", "offensive_prep", "defensive_posture", "internal_security",
                ]);
            }
        }
        ToolKind::ResolveAlliance => {
            if let Some(s) = call_str(call, "action") {
                enum_values!("action", errors, s, ["form", "strengthen", "weaken", "dissolve"]);
            }
            if let Some(s) = call_str(call, "purpose") {
                enum_values!("purpose", errors, s, [
                    "mutual_defense", "economic", "anti_hegemon", "cultural", "ad_hoc",
                ]);
            }
            if let Some(s) = call_str(call, "commitment") {
                enum_values!("commitment", errors, s, ["loose", "moderate", "tight", "military_pact"]);
            }
        }
        ToolKind::ResolveTrade => {
            if let Some(s) = call_str(call, "action") {
                enum_values!("action", errors, s, [
                    "propose_trade", "accept_trade", "terminate_trade", "impose_tariffs",
                ]);
            }
            if let Some(s) = call_str(call, "goods") {
                enum_values!("goods", errors, s, ["resources", "manufactured", "agricultural", "technology", "mixed"]);
            }
            if let Some(s) = call_str(call, "volume") {
                enum_values!("volume", errors, s, ["minimal", "moderate", "substantial", "exclusive"]);
            }
        }
        ToolKind::ResolveTradeFlow => {
            if let Some(s) = call_str(call, "action") {
                enum_values!("action", errors, s, [
                    "impose_blockade", "lift_blockade", "raid_trade", "protect_convoys",
                ]);
            }
            if let Some(s) = call_str(call, "naval_strength") {
                enum_values!("naval_strength", errors, s, ["weak", "moderate", "strong", "dominant"]);
            }
        }
        ToolKind::ResolvePopulation => {
            if let Some(s) = call_str(call, "trend") {
                enum_values!("trend", errors, s, ["growing", "stable", "declining", "collapsing"]);
            }
            if let Some(s) = call_str(call, "magnitude") {
                enum_values!("magnitude", errors, s, ["minor", "moderate", "significant", "catastrophic"]);
            }
            if let Some(items) = call.context.get("factors").and_then(Value::as_array) {
                for item in items {
                    if let Some(s) = item.as_str() {
                        enum_values!("factors", errors, s, [
                            "war", "famine", "migration", "plague", "economic_growth",
                        ]);
                    }
                }
            }
        }
        ToolKind::ResolveMigration => {
            if let Some(s) = call_str(call, "type") {
                enum_values!("type", errors, s, [
                    "refugees", "economic", "forced", "ethnic_return", "colonization",
                ]);
            }
            if let Some(s) = call_str(call, "volume") {
                enum_values!("volume", errors, s, ["small", "moderate", "large", "mass"]);
            }
        }
        ToolKind::ResolveTechnology => {
            if let Some(s) = call_str(call, "area") {
                enum_values!("area", errors, s, [
                    "military", "economic", "administrative", "scientific", "medical", "agricultural",
                ]);
            }
            if let Some(s) = call_str(call, "progress") {
                enum_values!("progress", errors, s, ["slow", "steady", "rapid", "breakthrough"]);
            }
        }
        ToolKind::ResolveInnovation => {
            if let Some(s) = call_str(call, "source") {
                enum_values!("source", errors, s, ["domestic", "foreign", "captured", "reverse_engineered"]);
            }
            if let Some(s) = call_str(call, "adaptation") {
                enum_values!("adaptation", errors, s, ["direct", "modified", "improved"]);
            }
        }
        ToolKind::CreateNewTechnology => {
            if let Some(s) = call_str(call, "category") {
                enum_values!("category", errors, s, [
                    "military", "economic", "scientific", "medical", "agricultural", "social",
                ]);
            }
            if let Some(s) = call_str(call, "impact") {
                enum_values!("impact", errors, s, ["minor", "moderate", "significant"]);
            }
        }
        ToolKind::ResolveRebellion => {
            if let Some(s) = call_str(call, "rebels") {
                enum_values!("rebels", errors, s, [
                    "ethnic_minority", "separatist", "ideological", "economic_discontent", "religious",
                ]);
            }
            if let Some(s) = call_str(call, "strength") {
                enum_values!("strength", errors, s, ["minor", "moderate", "significant", "major"]);
            }
            if let Some(s) = call_str(call, "external_support") {
                enum_values!("external_support", errors, s, ["none", "limited", "substantial", "full"]);
            }
        }
        ToolKind::ResolveSuccession => {
            if let Some(s) = call_str(call, "type") {
                enum_values!("type", errors, s, ["death", "abdication", "assassination", "coup_soft", "transfer"]);
            }
            if let Some(s) = call_str(call, "legitimacy") {
                enum_values!("legitimacy", errors, s, ["clear", "contested", "disputed", "unclear"]);
            }
            if let Some(s) = call_str(call, "heir_quality") {
                enum_values!("heir_quality", errors, s, ["capable", "mediocre", "incompetent", "child", "outsider"]);
            }
        }
        ToolKind::ResolveReform => {
            if let Some(s) = call_str(call, "area") {
                enum_values!("area", errors, s, [
                    "political", "economic", "social", "military", "educational", "religious",
                ]);
            }
            if let Some(s) = call_str(call, "direction") {
                enum_values!("direction", errors, s, [
                    "liberalize", "centralize", "modernize", "traditionalize", "secularize",
                ]);
            }
            if let Some(s) = call_str(call, "ambition") {
                enum_values!("ambition", errors, s, ["minimal", "moderate", "radical", "revolutionary"]);
            }
            if let Some(s) = call_str(call, "resistance") {
                enum_values!("resistance", errors, s, ["low", "moderate", "high", "violent"]);
            }
        }
        ToolKind::ResolveScandal => {
            if let Some(s) = call_str(call, "type") {
                enum_values!("type", errors, s, [
                    "corruption", "sexual", "financial", "military_failure",
                    "diplomatic_embarrassment", "environmental_disaster",
                ]);
            }
            if let Some(s) = call_str(call, "severity") {
                enum_values!("severity", errors, s, ["minor", "moderate", "major", "catastrophic"]);
            }
            if let Some(s) = call_str(call, "involved") {
                enum_values!("involved", errors, s, [
                    "leader", "minister", "general", "institution", "public_figure",
                ]);
            }
            if let Some(s) = call_str(call, "exposure") {
                enum_values!("exposure", errors, s, [
                    "media", "whistleblower", "opposition", "foreign_leak", "accident",
                ]);
            }
        }
        ToolKind::ResolvePoliticalCrisis => {
            if let Some(s) = call_str(call, "type") {
                enum_values!("type", errors, s, [
                    "constitutional", "parliamentary", "judicial",
                    "executive_legislative", "federal_central",
                ]);
            }
            if let Some(s) = call_str(call, "trigger") {
                enum_values!("trigger", errors, s, [
                    "election_dispute", "budget_deadlock", "court_ruling", "veto", "impeachment",
                ]);
            }
            if let Some(s) = call_str(call, "intensity") {
                enum_values!("intensity", errors, s, ["low", "moderate", "high", "critical"]);
            }
            if let Some(s) = call_str(call, "institutional_strength") {
                enum_values!("institutional_strength", errors, s, ["strong", "moderate", "weak", "fragile"]);
            }
        }
        ToolKind::ResolveCoupAttempt => {
            if let Some(s) = call_str(call, "coup_type") {
                enum_values!("coup_type", errors, s, [
                    "military", "palace", "popular", "foreign_backed", "hybrid",
                ]);
            }
            if let Some(s) = call_str(call, "military_support") {
                enum_values!("military_support", errors, s, ["none", "partial", "majority", "full"]);
            }
            if let Some(s) = call_str(call, "public_support") {
                enum_values!("public_support", errors, s, ["none", "limited", "moderate", "widespread"]);
            }
            if let Some(s) = call_str(call, "speed") {
                enum_values!("speed", errors, s, ["quick", "gradual", "chaotic"]);
            }
        }
        ToolKind::CreateCustomName => {
            if let Some(s) = call_str(call, "target_type") {
                enum_values!("target_type", errors, s, ["region", "polity", "event", "battle", "treaty"]);
            }
        }
        ToolKind::RenamePolityTemporary => {
            if let Some(s) = call_str(call, "duration") {
                enum_values!("duration", errors, s, ["short", "medium", "long", "permanent"]);
            }
            if let Some(s) = call_str(call, "perspective") {
                enum_values!("perspective", errors, s, [
                    "self", "foreign", "historical", "contemporary",
                ]);
            }
        }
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
    if matches!(call.tool, ToolKind::ResolveCombat)
        && call_bool(call, "naval") == Some(true)
    {
        if let Some(region_id) = call_str(call, "region") {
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
///
/// Every `ToolKind` has an arm, so adding a tool is a compile error until its
/// resolver exists. Each resolver validates first and returns `Outcome::Error`
/// without mutating the world when the call is invalid.
///
/// All resolvers take `rng` for a uniform signature, but several are purely
/// deterministic (flavor tools, trade, technology) and ignore it — the
/// `unused rng` warnings that produces are expected and suppressed here rather
/// than hidden with `_rng` at a dozen call sites.
#[allow(unused_variables)]
pub fn resolve_tool_call(
    world: &mut WorldState,
    call: &ToolCall,
    rng: &mut crate::rng::SeededRng,
) -> crate::tools::ToolResult {
    use crate::tools::ToolResult;

    let outcome = match call.tool {
        ToolKind::ResolveCombat => resolve_combat(world, &call.context, rng),
        ToolKind::ResolveDiplomacy => resolve_diplomacy(world, &call.context, rng),
        ToolKind::ResolveEconomy => resolve_economy(world, &call.context, rng),
        ToolKind::ResolveMilitaryPosture => resolve_military_posture(world, &call.context, rng),
        ToolKind::ResolveAlliance => resolve_alliance(world, &call.context, rng),
        ToolKind::ResolveTrade => resolve_trade(world, &call.context, rng),
        ToolKind::ResolveTradeFlow => resolve_trade_flow(world, &call.context, rng),
        ToolKind::ResolvePopulation => resolve_population(world, &call.context, rng),
        ToolKind::ResolveMigration => resolve_migration(world, &call.context, rng),
        ToolKind::ResolveTechnology => resolve_technology(world, &call.context, rng),
        ToolKind::ResolveInnovation => resolve_innovation(world, &call.context, rng),
        ToolKind::CreateNewTechnology => create_new_technology(world, &call.context, rng),
        ToolKind::ResolveRebellion => resolve_rebellion(world, &call.context, rng),
        ToolKind::ResolveSuccession => resolve_succession(world, &call.context, rng),
        ToolKind::ResolveReform => resolve_reform(world, &call.context, rng),
        ToolKind::ResolveScandal => resolve_scandal(world, &call.context, rng),
        ToolKind::ResolvePoliticalCrisis => resolve_political_crisis(world, &call.context, rng),
        ToolKind::ResolveCoupAttempt => resolve_coup_attempt(world, &call.context, rng),
        ToolKind::CreateCustomName => create_custom_name(world, &call.context, rng),
        ToolKind::RenamePolityTemporary => rename_polity_temporary(world, &call.context, rng),
    };

    ToolResult {
        tool: call.tool,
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

// ---------------------------------------------------------------------------
// Shared helpers for the resolvers below.
// ---------------------------------------------------------------------------

/// Validate `call` for `tool`, returning `Some(Outcome::Error)` when invalid.
///
/// Every resolver starts with this so an invalid call can never mutate the
/// world — the engine's "propose, then decide" contract.
fn reject_invalid(
    world: &WorldState,
    tool: ToolKind,
    context: &Value,
) -> Option<crate::tools::Outcome> {
    let ve = validate_tool_call(
        world,
        &ToolCall {
            tool,
            context: context.clone(),
            description: String::new(),
        },
    );
    if ve.valid {
        None
    } else {
        Some(crate::tools::Outcome::Error(ve))
    }
}

/// Parse an `f64` context field, defaulting when absent or malformed.
fn ctx_f64(call: &Value, key: &str, default: f64) -> f64 {
    call.get(key).and_then(Value::as_f64).unwrap_or(default)
}

/// A string list context field, empty when absent or not an array.
fn ctx_str_list(call: &Value, key: &str) -> Vec<String> {
    call.get(key)
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

/// Map a qualitative level to a multiplier, 0.0..1.5 scale.
///
/// The vocabularies differ per tool but all reduce to "how big is this", so
/// one ladder keeps the resolvers' arithmetic consistent and tunable in one
/// place. `f64` because treasuries are `f64`.
fn level_value(s: &str) -> f64 {
    match s {
        "none" | "minor" | "small" | "low" | "weak" | "slow" | "minimal" => 0.25,
        "limited" | "moderate" | "medium" | "steady" | "partial" => 0.5,
        "substantial" | "significant" | "large" | "high" | "strong" | "rapid" | "major" => 1.0,
        "full" | "mass" | "decisive" | "overwhelming" | "dominant" | "catastrophic"
        | "majority" | "widespread" | "breakthrough" | "radical" | "exclusive" => 1.5,
        _ => 0.5,
    }
}

/// Turns a qualitative duration into a turn count.
fn duration_turns(s: &str) -> u32 {
    match s {
        "short" => 2,
        "medium" => 4,
        "long" => 8,
        "permanent" => u32::MAX,
        _ => 4,
    }
}

/// Clamp a 0.0..1.0 probability.
///
/// Generic because stability/probability fields are `f32` on the result
/// structs while treasury arithmetic is `f64`.
fn clamp01<T: ToF64 + From<f64>>(v: T) -> T {
    T::from(v.to_f64().clamp(0.0, 1.0))
}

/// `f64` view of a clamped-or-not numeric, for the generic clamp above.
trait ToF64 {
    fn to_f64(self) -> f64;
}

impl ToF64 for f32 {
    fn to_f64(self) -> f64 {
        self as f64
    }
}

impl ToF64 for f64 {
    fn to_f64(self) -> f64 {
        self
    }
}

// ---------------------------------------------------------------------------
// Resolvers
//
// Every resolver takes `rng` for a uniform signature, but the deterministic
// ones (flavor, trade, technology) ignore it. The resulting warnings are
// expected, so they are allowed for this section rather than papered over with
// `_rng` at each definition.
// ---------------------------------------------------------------------------

/// `resolve_military_posture` — move troops without fighting.
#[allow(unused_variables)]
fn resolve_military_posture(
    world: &mut WorldState,
    context: &Value,
    rng: &mut crate::rng::SeededRng,
) -> crate::tools::Outcome {
    use crate::tools::{MilitaryPostureData, Outcome};

    if let Some(err) = reject_invalid(world, ToolKind::ResolveMilitaryPosture, context) {
        return err;
    }

    let polity = ctx_str(context, "polity").unwrap_or("");
    let to_region = ctx_str(context, "to_region").unwrap_or("");
    let force = level_value(ctx_str(context, "force_size").unwrap_or("medium"));

    // A polity's available manpower is its military_strength, scaled so the
    // numbers read like troops rather than abstract points.
    let available = world
        .polities
        .iter()
        .find(|p| p.id.0 == polity)
        .map(|p| p.military_strength as f64)
        .unwrap_or(0.0);
    let mut units_moved = (available * 10_000.0 * force) as u32;

    // Only a fraction can move in one turn; the rest stays behind.
    let movable = (available * 10_000.0 * 0.5) as u32;
    let success = units_moved > 0 && units_moved <= movable.max(1);
    units_moved = units_moved.min(movable);

    let supply_cost = units_moved as f64 * 40.0;
    if let Some(p) = world.polities.iter_mut().find(|p| p.id.0 == polity) {
        p.treasury -= supply_cost;
    }

    // A move toward someone else's border may draw a response.
    let border: Option<String> = world
        .regions
        .iter()
        .find(|r| r.id.0 == to_region)
        .and_then(|r| r.owner.as_ref().map(|o| o.0.clone()));
    let provokes_response = border.is_some() && border.as_deref() != Some(polity);

    Outcome::Military(MilitaryPostureData {
        success,
        units_moved,
        supply_cost,
        time_taken: 1 + (force * 2.0) as u32,
        defensive_bonus: 0.15 * force,
        provokes_response,
        response_polity: if provokes_response { border } else { None },
    })
}

// ---------------------------------------------------------------------------
// Diplomacy
// ---------------------------------------------------------------------------

/// `resolve_alliance` — form, strengthen, weaken or dissolve a bloc.
#[allow(unused_variables)]
fn resolve_alliance(
    world: &mut WorldState,
    context: &Value,
    rng: &mut crate::rng::SeededRng,
) -> crate::tools::Outcome {
    use crate::tools::{Outcome, TradeKind, TradeResultData};

    if let Some(err) = reject_invalid(world, ToolKind::ResolveAlliance, context) {
        return err;
    }

    let members = ctx_str_list(context, "polities");
    let action = ctx_str(context, "action").unwrap_or("form");
    let commitment = level_value(ctx_str(context, "commitment").unwrap_or("moderate"));

    // Willingness depends on how the members already feel about each other:
    // an alliance among hostile polities is fragile.
    let mut worst = 0i32;
    for (i, a) in members.iter().enumerate() {
        for b in members.iter().skip(i + 1) {
            if let Some(rel) = world
                .relations
                .iter()
                .find(|r| (r.a.0 == *a && r.b.0 == *b) || (r.a.0 == *b && r.b.0 == *a))
            {
                worst = worst.min(rel.score);
            }
        }
    }

    let (success, stability, kind) = match action {
        "dissolve" => (true, 0.0, TradeKind::Terminated),
        "weaken" => (true, 0.25, TradeKind::Reduced),
        "strengthen" => (true, clamp01(0.6 + commitment * 0.2), TradeKind::Expanded),
        // Forming: hostile members make it unlikely to hold.
        _ => {
            let ok = worst > -50;
            (ok, clamp01(0.5 + commitment * 0.2 + worst as f64 / 500.0), TradeKind::Established)
        }
    };

    let headline = format!(
        "{} alliance of {} polities",
        if success { "Formed" } else { "Failed to form" },
        members.len()
    );

    // A successful alliance nudges relations upward between members.
    if success {
        for (i, a) in members.iter().enumerate() {
            for b in members.iter().skip(i + 1) {
                if let Some(rel) = world
                    .relations
                    .iter_mut()
                    .find(|r| (r.a.0 == *a && r.b.0 == *b) || (r.a.0 == *b && r.b.0 == *a))
                {
                    rel.score += 10;
                }
            }
        }
    }

    Outcome::Trade(TradeResultData {
        kind,
        success,
        score: stability,
        volume: 0.0,
        revenue_from: 0.0,
        revenue_to: 0.0,
        duration_turns: 0,
        headline,
    })
}

/// `resolve_trade` — a bilateral trade agreement.
#[allow(unused_variables)]
fn resolve_trade(
    world: &mut WorldState,
    context: &Value,
    rng: &mut crate::rng::SeededRng,
) -> crate::tools::Outcome {
    use crate::tools::{Outcome, TradeKind, TradeResultData};

    if let Some(err) = reject_invalid(world, ToolKind::ResolveTrade, context) {
        return err;
    }

    let from = ctx_str(context, "from").unwrap_or("");
    let to = ctx_str(context, "to").unwrap_or("");
    let action = ctx_str(context, "action").unwrap_or("propose_trade");
    let volume = level_value(ctx_str(context, "volume").unwrap_or("moderate"));
    let tariff = ctx_f64(context, "tariff_rate", 0.10).clamp(0.0, 1.0);

    // Both sides' economic weight sets the ceiling on trade volume.
    let weight = |id: &str| -> f64 {
        world
            .polities
            .iter()
            .find(|p| p.id.0 == id)
            .map(|p| p.treasury)
            .unwrap_or(0.0)
    };
    let scale = weight(from).min(weight(to)).max(1.0);
    let gross = scale * 0.05 * volume;

    let (kind, success) = match action {
        "terminate_trade" => (TradeKind::Terminated, true),
        "impose_tariffs" => (TradeKind::Reduced, true),
        "accept_trade" | "propose_trade" => (TradeKind::Established, true),
        _ => (TradeKind::Expanded, true),
    };

    // Tariffs shrink the volume and shift revenue toward the imposer.
    let net = if kind == TradeKind::Terminated {
        0.0
    } else {
        gross * (1.0 - tariff)
    };
    let revenue_from = net * 0.05;
    let revenue_to = net * 0.05;

    if kind != TradeKind::Terminated {
        if let Some(p) = world.polities.iter_mut().find(|p| p.id.0 == from) {
            p.treasury += revenue_from;
        }
        if let Some(p) = world.polities.iter_mut().find(|p| p.id.0 == to) {
            p.treasury += revenue_to;
        }
    }

    Outcome::Trade(TradeResultData {
        kind,
        success,
        score: 1.0 - tariff,
        volume: net,
        revenue_from,
        revenue_to,
        duration_turns: duration_turns("long"),
        headline: format!("Trade between {} and {}", from, to),
    })
}

/// `resolve_trade_flow` — blockade, raid or convoy protection.
#[allow(unused_variables)]
fn resolve_trade_flow(
    world: &mut WorldState,
    context: &Value,
    rng: &mut crate::rng::SeededRng,
) -> crate::tools::Outcome {
    use crate::tools::{Outcome, TradeKind, TradeResultData};

    if let Some(err) = reject_invalid(world, ToolKind::ResolveTradeFlow, context) {
        return err;
    }

    let blockader = ctx_str(context, "blockader").unwrap_or("");
    let blockaded = ctx_str(context, "blockaded").unwrap_or("");
    let action = ctx_str(context, "action").unwrap_or("impose_blockade");
    let naval = level_value(ctx_str(context, "naval_strength").unwrap_or("moderate"));

    let target_treasury = world
        .polities
        .iter()
        .find(|p| p.id.0 == blockaded)
        .map(|p| p.treasury)
        .unwrap_or(0.0);

    let lifting = action == "lift_blockade";
    // Blockade effectiveness rises with naval strength, capped at 80%.
    let effectiveness = if lifting { 0.0 } else { clamp01(naval * 0.5) * 0.8 };
    let disrupted = target_treasury * 0.10 * effectiveness;
    let blockader_cost = target_treasury * 0.01 * naval;

    if let Some(p) = world.polities.iter_mut().find(|p| p.id.0 == blockaded) {
        p.treasury -= disrupted;
    }
    if let Some(p) = world.polities.iter_mut().find(|p| p.id.0 == blockader) {
        p.treasury -= blockader_cost;
    }

    let kind = if lifting {
        TradeKind::Established
    } else if effectiveness > 0.0 {
        TradeKind::Reduced
    } else {
        TradeKind::Terminated
    };

    Outcome::Trade(TradeResultData {
        kind,
        success: true,
        score: effectiveness,
        volume: disrupted,
        revenue_from: -blockader_cost,
        revenue_to: -disrupted,
        duration_turns: duration_turns("medium"),
        headline: if lifting {
            format!("Blockade of {} lifted", blockaded)
        } else {
            format!("{} blockades {}", blockader, blockaded)
        },
    })
}

// ---------------------------------------------------------------------------
// Population
// ---------------------------------------------------------------------------

/// `resolve_population` — demographic change in a region or a whole polity.
#[allow(unused_variables)]
fn resolve_population(
    world: &mut WorldState,
    context: &Value,
    rng: &mut crate::rng::SeededRng,
) -> crate::tools::Outcome {
    use crate::tools::{Outcome, PopulationResultData};

    if let Some(err) = reject_invalid(world, ToolKind::ResolvePopulation, context) {
        return err;
    }

    let polity = ctx_str(context, "polity").unwrap_or("");
    let region = ctx_str(context, "region");
    let trend = ctx_str(context, "trend").unwrap_or("stable");
    let magnitude = level_value(ctx_str(context, "magnitude").unwrap_or("moderate"));

    // Scope: one region if named, otherwise the whole polity.
    let base: u64 = match &region {
        Some(rid) => world
            .regions
            .iter()
            .find(|r| r.id.0 == *rid)
            .map(|r| u64::from(r.population))
            .unwrap_or(0),
        None => world
            .regions
            .iter()
            .filter(|r| r.owner.as_ref().map(|o| o.0.as_str()) == Some(polity))
            .map(|r| u64::from(r.population))
            .sum(),
    };

    // Sign and size come from the trend; magnitude scales it.
    let rate = match trend {
        "growing" => 0.03,
        "stable" => 0.0,
        "declining" => -0.02,
        "collapsing" => -0.05,
        _ => 0.0,
    } * magnitude;

    let change = (base as f64 * rate) as i64;
    let applied = (base as i64 + change).max(0) as u32;

    match &region {
        Some(rid) => {
            if let Some(r) = world.regions.iter_mut().find(|r| r.id.0 == *rid) {
                r.population = applied;
            }
        }
        None => {
            // Distribute proportionally across the polity's regions.
            let owned: Vec<String> = world
                .regions
                .iter()
                .filter(|r| r.owner.as_ref().map(|o| o.0.as_str()) == Some(polity))
                .map(|r| r.id.0.clone())
                .collect();
            let share = (change as f64 / owned.len().max(1) as f64) as i64;
            for rid in owned {
                if let Some(r) = world.regions.iter_mut().find(|r| r.id.0 == rid) {
                    r.population = ((r.population as i64 + share).max(0)) as u32;
                }
            }
        }
    }

    let migration_out = if rate < 0.0 { (-change).max(0) } else { 0 };
    let migration_in = if rate > 0.0 { change.max(0) } else { 0 };

    Outcome::Population {
        population: Some(PopulationResultData {
            change,
            growth_rate: rate,
            migration_in,
            migration_out,
            duration_turns: duration_turns("medium"),
            labor_force_impact: rate * 2.0,
            tax_base_impact: rate * 1.5,
        }),
        migration: None,
    }
}

/// `resolve_migration` — move people from one polity to another.
#[allow(unused_variables)]
fn resolve_migration(
    world: &mut WorldState,
    context: &Value,
    rng: &mut crate::rng::SeededRng,
) -> crate::tools::Outcome {
    use crate::tools::{MigrationResultData, Outcome};

    if let Some(err) = reject_invalid(world, ToolKind::ResolveMigration, context) {
        return err;
    }

    let from_polity = ctx_str(context, "from_polity").unwrap_or("");
    let to_polity = ctx_str(context, "to_polity").unwrap_or("");
    let to_region = ctx_str(context, "to_region").unwrap_or("");
    let kind = ctx_str(context, "type").unwrap_or("economic");
    let volume = level_value(ctx_str(context, "volume").unwrap_or("moderate"));

    let origin_pop: u64 = world
        .regions
        .iter()
        .filter(|r| r.owner.as_ref().map(|o| o.0.as_str()) == Some(from_polity))
        .map(|r| u64::from(r.population))
        .sum();

    // Refugees move in larger numbers relative to the origin than economic
    // migrants do.
    let share = match kind {
        "refugees" => 0.05,
        "forced" => 0.04,
        "mass" => 0.05,
        _ => 0.02,
    };
    let migrants = (origin_pop as f64 * share * volume) as i64;

    // Integration is harder the larger the influx relative to the destination.
    let dest_pop: u64 = world
        .regions
        .iter()
        .find(|r| r.id.0 == to_region)
        .map(|r| u64::from(r.population))
        .unwrap_or(0);
    let pressure = if dest_pop > 0 {
        migrants as f64 / dest_pop as f64
    } else {
        1.0
    };
    let integration = clamp01(0.9 - pressure * 2.0);
    let success_rate = clamp01(integration + 0.15);

    // Move the people: out of the origin, into the destination.
    if migrants > 0 {
        let origin_ids: Vec<String> = world
            .regions
            .iter()
            .filter(|r| r.owner.as_ref().map(|o| o.0.as_str()) == Some(from_polity))
            .map(|r| r.id.0.clone())
            .collect();
        let per = migrants as u32 / origin_ids.len().max(1) as u32;
        for rid in origin_ids {
            if let Some(r) = world.regions.iter_mut().find(|r| r.id.0 == rid) {
                r.population = r.population.saturating_sub(per);
            }
        }
        if let Some(r) = world.regions.iter_mut().find(|r| r.id.0 == to_region) {
            r.population = r.population.saturating_add(migrants as u32);
        }
    }

    Outcome::Population {
        population: None,
        migration: Some(MigrationResultData {
            migrants,
            success_rate,
            arrival_time: 1 + (volume * 2.0) as u32,
            origin_impact: -share * volume,
            destination_impact: share * volume * 0.5,
            tension_created: pressure > 0.05,
            integration_success: integration,
        }),
    }
}

// ---------------------------------------------------------------------------
// Technology
// ---------------------------------------------------------------------------

/// `resolve_technology` — research progress toward an unlock.
#[allow(unused_variables)]
fn resolve_technology(
    world: &mut WorldState,
    context: &Value,
    rng: &mut crate::rng::SeededRng,
) -> crate::tools::Outcome {
    use crate::tools::{Outcome, TechnologyResultData};

    if let Some(err) = reject_invalid(world, ToolKind::ResolveTechnology, context) {
        return err;
    }

    let polity = ctx_str(context, "polity").unwrap_or("");
    let progress = ctx_str(context, "progress").unwrap_or("steady");

    let treasury = world
        .polities
        .iter()
        .find(|p| p.id.0 == polity)
        .map(|p| p.treasury)
        .unwrap_or(0.0);

    let rate = level_value(progress);
    let research_points = (rate * 100.0) as i64;
    let spending = treasury * 0.02 * rate;

    if let Some(p) = world.polities.iter_mut().find(|p| p.id.0 == polity) {
        p.treasury -= spending;
    }

    // Chance rises with progress; a breakthrough is near-certain but slow.
    let unlock_chance = clamp01(rate * 0.35);
    let time_to_unlock = if unlock_chance >= 0.5 {
        2
    } else {
        (4.0 / rate.max(0.25)) as u32
    };

    Outcome::Technology {
        technology: Some(TechnologyResultData {
            research_points,
            unlock_chance,
            time_to_unlock,
            existing_tech_bonus: 0.10 * rate,
            spending,
        }),
        innovation: None,
    }
}

/// `resolve_innovation` — adopt an existing technology.
#[allow(unused_variables)]
fn resolve_innovation(
    world: &mut WorldState,
    context: &Value,
    rng: &mut crate::rng::SeededRng,
) -> crate::tools::Outcome {
    use crate::tools::{InnovationResultData, Outcome};

    if let Some(err) = reject_invalid(world, ToolKind::ResolveInnovation, context) {
        return err;
    }

    let polity = ctx_str(context, "polity").unwrap_or("");
    let source = ctx_str(context, "source").unwrap_or("domestic");
    let adaptation = ctx_str(context, "adaptation").unwrap_or("direct");

    let treasury = world
        .polities
        .iter()
        .find(|p| p.id.0 == polity)
        .map(|p| p.treasury)
        .unwrap_or(0.0);

    // Captured and reverse-engineered tech is cheaper but slower to deploy.
    let (cost_factor, time) = match source {
        "captured" => (0.4, 1),
        "reverse_engineered" => (0.6, 4),
        "foreign" => (0.8, 2),
        _ => (1.0, 3),
    };
    let cost = treasury * 0.03 * cost_factor;
    if let Some(p) = world.polities.iter_mut().find(|p| p.id.0 == polity) {
        p.treasury -= cost;
    }

    let bonus = level_value(adaptation) * 0.05;

    Outcome::Technology {
        technology: None,
        innovation: Some(InnovationResultData {
            adopted: true,
            military_bonus: bonus,
            economic_bonus: bonus * 0.6,
            cost,
            time_to_deploy: time,
            countermeasures_possible: source != "domestic",
            arms_race_triggered: source == "foreign",
        }),
    }
}

/// `create_new_technology` — flavor only, never touches mechanics.
#[allow(unused_variables)]
fn create_new_technology(
    world: &mut WorldState,
    context: &Value,
    rng: &mut crate::rng::SeededRng,
) -> crate::tools::Outcome {
    use crate::tools::{FlavorData, Outcome};

    if let Some(err) = reject_invalid(world, ToolKind::CreateNewTechnology, context) {
        return err;
    }

    let polity = ctx_str(context, "polity").unwrap_or("");
    let name = ctx_str(context, "name").unwrap_or("an unnamed technology");
    let description = ctx_str(context, "description").unwrap_or("");

    let polity_name = world
        .polities
        .iter()
        .find(|p| p.id.0 == polity)
        .map(|p| p.name.clone())
        .unwrap_or_else(|| polity.to_string());

    // Deliberately no mechanical effect: TOOL_SYSTEM.md is explicit that
    // flavor tools must not apply bonuses, because that would break balance.
    Outcome::Flavor(FlavorData {
        display_name: name.to_string(),
        target_id: None,
        narrative_effect: format!(
            "{} develops {}, a novel approach to {}.",
            polity_name,
            name,
            if description.is_empty() { "its field" } else { description }
        ),
        expires_after: None,
    })
}

// ---------------------------------------------------------------------------
// Internal affairs (6 subcategories)
// ---------------------------------------------------------------------------

/// Shared shape for the six internal-affairs resolvers.
struct InternalOutcome {
    stability_impact: i32,
    government_survived: bool,
    succeeded: bool,
    casualties_civilians: u32,
    casualties_military: u32,
    duration_turns: u32,
    risk_of_recurrence: f64,
    headline: String,
}

/// Apply an internal-affairs result to the polity's stability and package it.
///
/// `WorldState` has no stability field yet, so stability is carried on the
/// result and applied to `military_strength` only where the event is violent.
/// Adding a real stability field is a later, engine-wide change.
fn finish_internal(
    world: &mut WorldState,
    polity: &str,
    kind: crate::tools::InternalKind,
    tool: ToolKind,
    out: InternalOutcome,
) -> crate::tools::Outcome {
    use crate::tools::{InternalResultData, Outcome};

    if out.casualties_military > 0 {
        if let Some(p) = world.polities.iter_mut().find(|p| p.id.0 == polity) {
            p.military_strength =
                (p.military_strength - out.casualties_military as f32 / 10_000.0).max(0.0);
        }
    }

    Outcome::Internal(InternalResultData {
        kind,
        tool,
        stability_impact: out.stability_impact,
        government_survived: out.government_survived,
        succeeded: out.succeeded,
        casualties_civilians: out.casualties_civilians,
        casualties_military: out.casualties_military,
        duration_turns: out.duration_turns,
        risk_of_recurrence: out.risk_of_recurrence,
        headline: out.headline,
    })
}

/// `resolve_rebellion` — an uprising in a region.
#[allow(unused_variables)]
fn resolve_rebellion(
    world: &mut WorldState,
    context: &Value,
    rng: &mut crate::rng::SeededRng,
) -> crate::tools::Outcome {
    use crate::tools::InternalKind;

    if let Some(err) = reject_invalid(world, ToolKind::ResolveRebellion, context) {
        return err;
    }

    let polity = ctx_str(context, "polity").unwrap_or("");
    let region = ctx_str(context, "region").unwrap_or("");
    let strength = level_value(ctx_str(context, "strength").unwrap_or("moderate"));
    let support = level_value(ctx_str(context, "external_support").unwrap_or("none"));

    // The government wins unless the rebels are strong and externally backed.
    let rebel_score = strength + support * 0.5;
    let government_score = 1.0 + rng.gen_range_f64(0.0, 0.5);
    let suppressed = government_score >= rebel_score;

    let scale = if suppressed { 0.5 } else { 1.0 };
    let out = InternalOutcome {
        stability_impact: -(4.0 + strength * 6.0) as i32,
        government_survived: suppressed,
        succeeded: suppressed,
        casualties_civilians: (strength * 4_000.0 * scale) as u32,
        casualties_military: (strength * 1_500.0 * scale) as u32,
        duration_turns: 1 + (strength * 3.0) as u32,
        // Unaddressed root causes are the design's stated recurrence driver.
        risk_of_recurrence: clamp01(0.3 + strength * 0.3),
        headline: format!(
            "{} rebellion in {}",
            if suppressed { "Suppressed" } else { "Successful" },
            if region.is_empty() { polity } else { &region }
        ),
    };

    // A successful rebellion takes the region for the rebels' backers.
    if !suppressed {
        if let Some(r) = world.regions.iter_mut().find(|r| r.id.0 == region) {
            r.owner = None;
        }
    }

    finish_internal(world, polity, InternalKind::StabilityLoss, ToolKind::ResolveRebellion, out)
}

/// `resolve_succession` — a change of head of state.
#[allow(unused_variables)]
fn resolve_succession(
    world: &mut WorldState,
    context: &Value,
    rng: &mut crate::rng::SeededRng,
) -> crate::tools::Outcome {
    use crate::tools::InternalKind;

    if let Some(err) = reject_invalid(world, ToolKind::ResolveSuccession, context) {
        return err;
    }

    let polity = ctx_str(context, "polity").unwrap_or("");
    let legitimacy = ctx_str(context, "legitimacy").unwrap_or("clear");
    let heir = ctx_str(context, "heir_quality").unwrap_or("capable");
    let successor = ctx_str(context, "successor").unwrap_or("an unnamed successor");

    let legitimacy_factor = level_value(legitimacy);
    let heir_factor = level_value(heir);
    let stable = legitimacy_factor >= 0.5 && heir_factor >= 0.5;

    let out = InternalOutcome {
        stability_impact: -(2.0 + (1.0 - legitimacy_factor) * 6.0) as i32,
        government_survived: true,
        succeeded: true,
        casualties_civilians: 0,
        casualties_military: 0,
        duration_turns: 1 + (1.0 - legitimacy_factor) as u32 * 2,
        risk_of_recurrence: clamp01(0.5 - legitimacy_factor * 0.4),
        headline: format!("{} succeeds in {}", successor, polity),
    };

    finish_internal(world, polity, InternalKind::Continuity, ToolKind::ResolveSuccession, out)
}

/// `resolve_reform` — a domestic policy change.
#[allow(unused_variables)]
fn resolve_reform(
    world: &mut WorldState,
    context: &Value,
    rng: &mut crate::rng::SeededRng,
) -> crate::tools::Outcome {
    use crate::tools::InternalKind;

    if let Some(err) = reject_invalid(world, ToolKind::ResolveReform, context) {
        return err;
    }

    let polity = ctx_str(context, "polity").unwrap_or("");
    let ambition = level_value(ctx_str(context, "ambition").unwrap_or("moderate"));
    let resistance = level_value(ctx_str(context, "resistance").unwrap_or("moderate"));

    // Ambitious reform against strong resistance often fails to land.
    let implemented = ambition <= resistance + 0.5;
    let efficiency = if implemented { 0.10 * ambition } else { 0.0 };

    let out = InternalOutcome {
        stability_impact: -(1.0 + resistance * 4.0) as i32,
        government_survived: true,
        succeeded: implemented,
        casualties_civilians: 0,
        casualties_military: 0,
        duration_turns: 1 + (ambition * 3.0) as u32,
        risk_of_recurrence: clamp01(resistance * 0.4),
        headline: format!(
            "{} reform in {}",
            if implemented { "Implemented" } else { "Stalled" },
            polity
        ),
    };

    if efficiency > 0.0 {
        if let Some(p) = world.polities.iter_mut().find(|p| p.id.0 == polity) {
            p.tax_rate += efficiency as f32 * 0.1;
        }
    }

    finish_internal(world, polity, InternalKind::StabilityLoss, ToolKind::ResolveReform, out)
}

/// `resolve_scandal` — corruption or misconduct coming to light.
#[allow(unused_variables)]
fn resolve_scandal(
    world: &mut WorldState,
    context: &Value,
    rng: &mut crate::rng::SeededRng,
) -> crate::tools::Outcome {
    use crate::tools::InternalKind;

    if let Some(err) = reject_invalid(world, ToolKind::ResolveScandal, context) {
        return err;
    }

    let polity = ctx_str(context, "polity").unwrap_or("");
    let severity = level_value(ctx_str(context, "severity").unwrap_or("moderate"));
    let involved = ctx_str(context, "involved").unwrap_or("minister");
    let exposure = ctx_str(context, "exposure").unwrap_or("media");

    // A leader is a bigger fall than a mid-level official; a media leak
    // amplifies whatever the severity is.
    let rank = match involved {
        "leader" => 1.5,
        "minister" | "general" => 1.2,
        "institution" => 1.0,
        _ => 0.8,
    };
    let reach = match exposure {
        "media" | "foreign_leak" => 1.3,
        "whistleblower" => 1.1,
        _ => 1.0,
    };
    let impact = severity * rank * reach;

    let out = InternalOutcome {
        stability_impact: -(2.0 + impact * 5.0) as i32,
        government_survived: involved != "leader",
        succeeded: false,
        casualties_civilians: 0,
        casualties_military: 0,
        duration_turns: 1 + (impact * 2.0) as u32,
        risk_of_recurrence: clamp01(impact * 0.2),
        headline: format!("{} scandal in {}", involved, polity),
    };

    finish_internal(world, polity, InternalKind::StabilityLoss, ToolKind::ResolveScandal, out)
}

/// `resolve_political_crisis` — constitutional or institutional deadlock.
#[allow(unused_variables)]
fn resolve_political_crisis(
    world: &mut WorldState,
    context: &Value,
    rng: &mut crate::rng::SeededRng,
) -> crate::tools::Outcome {
    use crate::tools::InternalKind;

    if let Some(err) = reject_invalid(world, ToolKind::ResolvePoliticalCrisis, context) {
        return err;
    }

    let polity = ctx_str(context, "polity").unwrap_or("");
    let intensity = level_value(ctx_str(context, "intensity").unwrap_or("moderate"));
    let institutions = level_value(ctx_str(context, "institutional_strength").unwrap_or("moderate"));

    // Strong institutions resolve crises; fragile ones do not.
    let resolved = institutions >= intensity * 0.75;
    let survived = resolved || institutions >= 0.5;

    let out = InternalOutcome {
        stability_impact: -(2.0 + intensity * 6.0) as i32,
        government_survived: survived,
        succeeded: resolved,
        casualties_civilians: 0,
        casualties_military: 0,
        duration_turns: 1 + (intensity * 3.0) as u32,
        risk_of_recurrence: clamp01(intensity * 0.3 - institutions * 0.1),
        headline: format!("{} crisis in {}", if resolved { "Resolved" } else { "Ongoing" }, polity),
    };

    finish_internal(
        world,
        polity,
        InternalKind::StabilityLoss,
        ToolKind::ResolvePoliticalCrisis,
        out,
    )
}

/// `resolve_coup_attempt` — an attempt to seize power.
#[allow(unused_variables)]
fn resolve_coup_attempt(
    world: &mut WorldState,
    context: &Value,
    rng: &mut crate::rng::SeededRng,
) -> crate::tools::Outcome {
    use crate::tools::InternalKind;

    if let Some(err) = reject_invalid(world, ToolKind::ResolveCoupAttempt, context) {
        return err;
    }

    let polity = ctx_str(context, "polity").unwrap_or("");
    let military = level_value(ctx_str(context, "military_support").unwrap_or("none"));
    let public = level_value(ctx_str(context, "public_support").unwrap_or("none"));
    let speed = ctx_str(context, "speed").unwrap_or("gradual");

    // Coups need the army; public support is a tiebreaker.
    let coup_score = military * 0.7 + public * 0.3;
    let loyalty = 0.6 + rng.gen_range_f64(0.0, 0.4);
    let success = coup_score > loyalty;

    // Chaotic coups are bloodier.
    let chaos = if speed == "chaotic" { 1.5 } else { 1.0 };

    let out = InternalOutcome {
        stability_impact: -(6.0 + coup_score * 8.0) as i32,
        government_survived: !success,
        succeeded: success,
        casualties_civilians: (coup_score * 2_000.0 * chaos) as u32,
        casualties_military: (coup_score * 3_000.0 * chaos) as u32,
        duration_turns: 2 + (coup_score * 4.0) as u32,
        risk_of_recurrence: clamp01(0.2 + coup_score * 0.3),
        headline: format!(
            "Coup {} in {}",
            if success { "succeeds" } else { "fails" },
            polity
        ),
    };

    finish_internal(world, polity, InternalKind::StabilityLoss, ToolKind::ResolveCoupAttempt, out)
}

// ---------------------------------------------------------------------------
// Flavor
// ---------------------------------------------------------------------------

/// `create_custom_name` — a display override; the engine id is untouched.
#[allow(unused_variables)]
fn create_custom_name(
    world: &mut WorldState,
    context: &Value,
    rng: &mut crate::rng::SeededRng,
) -> crate::tools::Outcome {
    use crate::tools::{FlavorData, Outcome};

    if let Some(err) = reject_invalid(world, ToolKind::CreateCustomName, context) {
        return err;
    }

    let target_id = ctx_str(context, "target_id").map(str::to_string);
    let custom_name = ctx_str(context, "custom_name").unwrap_or("an unnamed place");
    let why = ctx_str(context, "context").unwrap_or("");

    Outcome::Flavor(FlavorData {
        display_name: custom_name.to_string(),
        target_id,
        narrative_effect: format!(
            "The place is now known as {} in the historical record.{ }",
            custom_name,
            if why.is_empty() { "" } else { why }
        ),
        // Custom names lapse unless the AI keeps re-applying them.
        expires_after: Some(12),
    })
}

/// `rename_polity_temporary` — a temporary polity rename.
#[allow(unused_variables)]
fn rename_polity_temporary(
    world: &mut WorldState,
    context: &Value,
    rng: &mut crate::rng::SeededRng,
) -> crate::tools::Outcome {
    use crate::tools::{FlavorData, Outcome};

    if let Some(err) = reject_invalid(world, ToolKind::RenamePolityTemporary, context) {
        return err;
    }

    let polity_id = ctx_str(context, "polity_id").unwrap_or("");
    let temporary_name = ctx_str(context, "temporary_name").unwrap_or("an unnamed state");
    let duration = ctx_str(context, "duration").unwrap_or("medium");
    let reason = ctx_str(context, "reason").unwrap_or("");

    Outcome::Flavor(FlavorData {
        display_name: temporary_name.to_string(),
        target_id: Some(polity_id.to_string()),
        narrative_effect: format!(
            "The polity is temporarily known as {}.{}",
            temporary_name,
            if reason.is_empty() { String::new() } else { format!(" {}", reason) }
        ),
        expires_after: match duration {
            "permanent" => None,
            other => Some(duration_turns(other)),
        },
    })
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