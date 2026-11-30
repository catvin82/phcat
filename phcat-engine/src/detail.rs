//! Layer 2: detail responses.
//!
//! When the player clicks an event, the engine renders a human-readable account
//! of what each resolved tool call actually did — the numbers it computed, in
//! prose, rather than the `{:?}` dump the UI used to show.
//!
//! This is the *rule-based* half of GAME_DESIGN.md's Layer 2. The design has an
//! LLM write these narratives when one is configured; until then the engine
//! writes them from the same `ToolResult` data, which is why every category
//! here is a pure function of the outcome and needs no world access.
//!
//! The split is deliberate: `render_detail` is deterministic and testable, and
//! an eventual AI detail response replaces only the narrative step, not the
//! data extraction.

use crate::tools::{
    CombatOutcome, DiplomaticResult, EconomyResult, InternalKind, Outcome, ToolKind, ToolResult,
    TradeKind,
};

/// Render one resolved tool call as prose, for the event detail panel.
///
/// Returns a multi-line string: a heading, the narrative, then the key numbers.
pub fn render_detail(result: &ToolResult) -> String {
    let mut out = String::new();

    // The AI's own description is the player's entry point, so it leads.
    out.push_str(&result.description);
    out.push('\n');

    match &result.outcome {
        Outcome::Combat(c) => {
            out.push_str(&combat_narrative(c));
            out.push('\n');
            out.push_str(&format!(
                "Casualties — attacker: {}, defender: {}.",
                c.casualties_attacker, c.casualties_defender
            ));
        }
        Outcome::Diplomacy(d) => {
            out.push_str(&diplomacy_narrative(d));
            out.push('\n');
            out.push_str(&format!(
                "Relations {}.",
                signed(d.relation_change)
            ));
        }
        Outcome::Economy(e) => {
            out.push_str(&economy_narrative(e));
            out.push('\n');
            out.push_str(&format!("Treasury {}.", money(e.treasury_impact)));
        }
        Outcome::Population { population, migration } => {
            if let Some(p) = population {
                out.push_str(&population_narrative(p));
                out.push('\n');
                out.push_str(&format!(
                    "Population {} ({}), over {} turns.",
                    signed_i64(p.change),
                    percent(p.growth_rate),
                    p.duration_turns
                ));
            } else if let Some(m) = migration {
                out.push_str(&migration_narrative(m));
                out.push('\n');
                out.push_str(&format!(
                    "{} migrants, {} integration success.",
                    m.migrants,
                    percent(m.integration_success)
                ));
            }
        }
        Outcome::Technology { technology, innovation } => {
            if let Some(t) = technology {
                out.push_str(&technology_narrative(t));
                out.push('\n');
                out.push_str(&format!(
                    "{} research points, {} unlock chance, ~{} turns.",
                    t.research_points,
                    percent(t.unlock_chance),
                    t.time_to_unlock
                ));
            } else if let Some(i) = innovation {
                out.push_str(&innovation_narrative(i));
                out.push('\n');
                out.push_str(&format!(
                    "Cost {}, deployable in {} turns.",
                    money(i.cost),
                    i.time_to_deploy
                ));
            }
        }
        Outcome::Internal(i) => {
            out.push_str(&internal_narrative(i));
            out.push('\n');
            out.push_str(&format!(
                "Stability {}.",
                signed(i.stability_impact)
            ));
            if i.casualties_civilians > 0 || i.casualties_military > 0 {
                out.push_str(&format!(
                    " Casualties — civilians: {}, military: {}.",
                    i.casualties_civilians, i.casualties_military
                ));
            }
            if i.risk_of_recurrence > 0.0 {
                out.push_str(&format!(" Recurrence risk {}.", percent(i.risk_of_recurrence)));
            }
        }
        Outcome::Trade(t) => {
            out.push_str(&trade_narrative(t));
            out.push('\n');
            if t.volume != 0.0 {
                out.push_str(&format!("Volume {}.", money(t.volume)));
            }
        }
        Outcome::Military(m) => {
            out.push_str(&military_narrative(m));
            out.push('\n');
            out.push_str(&format!(
                "{} troops moved at a supply cost of {}.",
                m.units_moved,
                money(m.supply_cost)
            ));
            if m.provokes_response {
                out.push_str(&format!(
                    " This draws a response from {}.",
                    m.response_polity.as_deref().unwrap_or("a neighbour")
                ));
            }
        }
        Outcome::Flavor(f) => {
            out.push_str(&f.narrative_effect);
            if let Some(expires) = f.expires_after {
                out.push_str(&format!(" (lasts {} turns)", expires));
            }
        }
        Outcome::Error(ve) => {
            out.push_str("The engine rejected this call, so nothing changed:\n");
            for err in &ve.errors {
                out.push_str(&format!("  • {}: {}\n", err.field, err.error));
            }
        }
    }

    if !result.narrative_hint.is_empty() {
        out.push_str(&result.narrative_hint);
        out.push('\n');
    }

    out.trim_end().to_string()
}

/// Render every result of one event.
pub fn render_event(results: &[ToolResult]) -> String {
    if results.is_empty() {
        return "Nothing was resolved this turn.".to_string();
    }
    results
        .iter()
        .map(render_detail)
        .collect::<Vec<_>>()
        .join("\n\n")
}

/// One-line summary of an outcome, for the event log list.
pub fn summarize(result: &ToolResult) -> String {
    match &result.outcome {
        Outcome::Combat(c) => format!("combat: {:?}", c.outcome),
        Outcome::Diplomacy(d) => format!("diplomacy: {:?}", d.result),
        Outcome::Economy(e) => format!("economy: {:?}", e.result),
        Outcome::Population { population, migration } => {
            if population.is_some() {
                "population change".to_string()
            } else if migration.is_some() {
                "migration".to_string()
            } else {
                "population".to_string()
            }
        }
        Outcome::Technology { .. } => "technology".to_string(),
        Outcome::Internal(i) => format!("internal: {:?}", i.kind),
        Outcome::Trade(t) => format!("trade: {:?}", t.kind),
        Outcome::Military(_) => "military posture".to_string(),
        Outcome::Flavor(_) => "flavor".to_string(),
        Outcome::Error(_) => "rejected".to_string(),
    }
}

// ---------------------------------------------------------------------------
// Per-category narratives
// ---------------------------------------------------------------------------

fn combat_narrative(c: &crate::tools::CombatOutcomeData) -> String {
    let winner = c.winner.as_deref().unwrap_or("neither side");
    match c.outcome {
        CombatOutcome::DecisiveVictory => format!(
            "{} won decisively; the losing side broke and the field was carried.",
            winner
        ),
        CombatOutcome::Victory => format!("{} held the field.", winner),
        CombatOutcome::Stalemate => {
            "Neither side could force a decision; both held their ground.".to_string()
        }
        CombatOutcome::Retreat => format!("{} withdrew in good order.", winner),
        CombatOutcome::Defeat => format!("{} was driven from the field.", winner),
    }
}

fn diplomacy_narrative(d: &crate::tools::DiplomaticResultData) -> String {
    match d.result {
        DiplomaticResult::Accepted => "The proposal was accepted.".to_string(),
        DiplomaticResult::Rejected => "The proposal was rejected.".to_string(),
        DiplomaticResult::CounterOffer => "A counter-offer was returned.".to_string(),
        DiplomaticResult::Ignored => "The proposal went unanswered.".to_string(),
    }
}

fn economy_narrative(e: &crate::tools::EconomyResultData) -> String {
    match e.result {
        EconomyResult::Positive => "The treasury gained ground.".to_string(),
        EconomyResult::Negative => "The treasury was drained.".to_string(),
        EconomyResult::Mixed => "Gains and costs offset one another.".to_string(),
    }
}

fn population_narrative(p: &crate::tools::PopulationResultData) -> String {
    if p.change > 0 {
        format!("The population grew by {}.", p.change)
    } else if p.change < 0 {
        format!("The population fell by {}.", -p.change)
    } else {
        "The population held steady.".to_string()
    }
}

fn migration_narrative(m: &crate::tools::MigrationResultData) -> String {
    if m.tension_created {
        format!(
            "{} migrants arrived, and the influx created local tension.",
            m.migrants
        )
    } else {
        format!("{} migrants were absorbed without incident.", m.migrants)
    }
}

fn technology_narrative(t: &crate::tools::TechnologyResultData) -> String {
    if t.unlock_chance >= 0.5 {
        "Research advanced sharply; a breakthrough is close.".to_string()
    } else if t.research_points > 0 {
        "Research progressed steadily.".to_string()
    } else {
        "Research stalled.".to_string()
    }
}

fn innovation_narrative(i: &crate::tools::InnovationResultData) -> String {
    if i.adopted {
        format!(
            "The technology was adopted{}; deployment takes {} turns.",
            if i.arms_race_triggered {
                ", triggering an arms race"
            } else {
                ""
            },
            i.time_to_deploy
        )
    } else {
        "The technology was not adopted.".to_string()
    }
}

fn internal_narrative(i: &crate::tools::InternalResultData) -> String {
    let subject = match i.tool {
        ToolKind::ResolveRebellion => "The rebellion",
        ToolKind::ResolveSuccession => "The succession",
        ToolKind::ResolveReform => "The reform",
        ToolKind::ResolveScandal => "The scandal",
        ToolKind::ResolvePoliticalCrisis => "The crisis",
        ToolKind::ResolveCoupAttempt => "The coup attempt",
        _ => "The event",
    };

    let outcome = match (&i.kind, i.succeeded, i.government_survived) {
        (InternalKind::StabilityGain, _, _) => "improved the government's standing",
        (InternalKind::StabilityLoss, true, true) => "achieved its aim, at a cost",
        (InternalKind::StabilityLoss, false, true) => "failed, and the government held",
        (InternalKind::StabilityLoss, _, false) => "brought down the government",
        (InternalKind::Continuity, _, _) => "passed without a change of hands",
    };

    format!("{} {}; {}.", subject, outcome, i.headline)
}

fn trade_narrative(t: &crate::tools::TradeResultData) -> String {
    if t.headline.is_empty() {
        return match t.kind {
            TradeKind::Established => "An agreement was reached.".to_string(),
            TradeKind::Expanded => "Existing ties were deepened.".to_string(),
            TradeKind::Reduced => "Ties were curtailed.".to_string(),
            TradeKind::Terminated => "Ties were severed.".to_string(),
        };
    }
    let verdict = match t.kind {
        TradeKind::Established => "agreed",
        TradeKind::Expanded => "expanded",
        TradeKind::Reduced => "reduced",
        TradeKind::Terminated => "terminated",
    };
    format!("{}; the arrangement was {}.", t.headline, verdict)
}

fn military_narrative(m: &crate::tools::MilitaryPostureData) -> String {
    if m.success {
        "Forces were redeployed as ordered.".to_string()
    } else {
        "The movement could not be carried out.".to_string()
    }
}

// ---------------------------------------------------------------------------
// Formatting helpers
// ---------------------------------------------------------------------------

/// A signed integer, e.g. `-40` / `+15`.
fn signed(v: i32) -> String {
    signed_i64(v as i64)
}

/// A signed 64-bit integer, for population counts.
fn signed_i64(v: i64) -> String {
    if v > 0 {
        format!("+{}", v)
    } else {
        v.to_string()
    }
}

/// A 0..1 ratio as a percentage.
fn percent(v: f64) -> String {
    format!("{:.0}%", v * 100.0)
}

/// A money amount, abbreviated so panels stay readable.
fn money(v: f64) -> String {
    let abs = v.abs();
    let sign = if v < 0.0 { "-" } else { "" };
    if abs >= 1_000_000_000.0 {
        format!("{}${:.1}B", sign, abs / 1_000_000_000.0)
    } else if abs >= 1_000_000.0 {
        format!("{}${:.1}M", sign, abs / 1_000_000.0)
    } else if abs >= 1_000.0 {
        format!("{}${:.0}K", sign, abs / 1_000.0)
    } else {
        format!("{}${:.0}", sign, abs)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tools::*;

    fn result(outcome: Outcome) -> ToolResult {
        ToolResult {
            tool: ToolKind::ResolveCombat,
            description: "French forces invade Flanders".into(),
            outcome,
            narrative_hint: String::new(),
        }
    }

    #[test]
    fn combat_detail_names_the_winner_and_casualties() {
        let text = render_detail(&result(Outcome::Combat(CombatOutcomeData {
            outcome: CombatOutcome::DecisiveVictory,
            winner: Some("polity_france".into()),
            casualties_attacker: 3_200,
            casualties_defender: 5_800,
        })));
        assert!(text.contains("France") || text.contains("polity_france"), "{text}");
        assert!(text.contains("3,200") || text.contains("3200"), "{text}");
        assert!(text.contains("5,800") || text.contains("5800"), "{text}");
        assert!(text.contains("decisively"), "{text}");
    }

    #[test]
    fn rejected_call_lists_every_error() {
        let text = render_detail(&result(Outcome::Error(ValidationError {
            valid: false,
            errors: vec![
                FieldError { field: "attacker".into(), error: "does not exist".into() },
                FieldError { field: "attacker_strength".into(), error: "invalid value".into() },
            ],
        })));
        assert!(text.contains("attacker: does not exist"), "{text}");
        assert!(text.contains("attacker_strength: invalid value"), "{text}");
        assert!(text.contains("nothing changed"), "{text}");
    }

    #[test]
    fn internal_detail_distinguishes_the_six_subcategories() {
        let cases = [
            (ToolKind::ResolveRebellion, "rebellion"),
            (ToolKind::ResolveSuccession, "succession"),
            (ToolKind::ResolveReform, "reform"),
            (ToolKind::ResolveScandal, "scandal"),
            (ToolKind::ResolvePoliticalCrisis, "crisis"),
            (ToolKind::ResolveCoupAttempt, "coup"),
        ];
        for (tool, word) in cases {
            let text = render_detail(&result(Outcome::Internal(InternalResultData {
                kind: InternalKind::StabilityLoss,
                tool,
                stability_impact: -5,
                government_survived: true,
                succeeded: false,
                casualties_civilians: 0,
                casualties_military: 0,
                duration_turns: 2,
                risk_of_recurrence: 0.3,
                headline: "something happened".into(),
            })));
            assert!(text.to_lowercase().contains(word), "{tool:?} -> {text}");
            assert!(text.contains("Stability -5"), "{tool:?} -> {text}");
        }
    }

    #[test]
    fn money_and_percent_format_for_panel_width() {
        assert_eq!(money(-1_500_000_000.0), "-$1.5B");
        assert_eq!(money(125_000_000.0), "$125.0M");
        assert_eq!(percent(0.35), "35%");
        assert_eq!(signed(-40), "-40");
        assert_eq!(signed(15), "+15");
    }

    #[test]
    fn flavor_detail_shows_the_narrative_effect() {
        let text = render_detail(&result(Outcome::Flavor(FlavorData {
            display_name: "The Flemish Heartland".into(),
            target_id: Some("region_0".into()),
            narrative_effect: "The region is now known as The Flemish Heartland.".into(),
            expires_after: Some(12),
        })));
        assert!(text.contains("Flemish Heartland"), "{text}");
        assert!(text.contains("12 turns"), "{text}");
    }

    #[test]
    fn empty_event_says_so_rather_than_rendering_blank() {
        assert_eq!(render_event(&[]), "Nothing was resolved this turn.");
    }
}