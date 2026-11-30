use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToolCall {
    pub tool: ToolKind,
    pub context: Value,
    pub description: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ToolKind {
    ResolveCombat,
    ResolveDiplomacy,
    ResolveEconomy,
    ResolvePopulation,
    ResolveTechnology,
    ResolveRebellion,
    ResolveSuccession,
    ResolveReform,
    ResolveScandal,
    ResolvePoliticalCrisis,
    ResolveCoupAttempt,
    ResolveAlliance,
    ResolveTrade,
    ResolveTradeFlow,
    ResolveMigration,
    ResolveInnovation,
    CreateNewTechnology,
    CreateCustomName,
    RenamePolityTemporary,
    ResolveMilitaryPosture,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToolResult {
    pub tool: ToolKind,
    pub description: String,
    pub outcome: Outcome,
    pub narrative_hint: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum Outcome {
    Combat(CombatOutcomeData),
    Diplomacy(DiplomaticResultData),
    Economy(EconomyResultData),
    /// `resolve_population` and `resolve_migration` both report demographic
    /// change, so they share a variant and differ by which payload is `Some`.
    Population {
        population: Option<PopulationResultData>,
        migration: Option<MigrationResultData>,
    },
    /// `resolve_technology` and `resolve_innovation` likewise.
    Technology {
        technology: Option<TechnologyResultData>,
        innovation: Option<InnovationResultData>,
    },
    Internal(InternalResultData),
    Trade(TradeResultData),
    Military(MilitaryPostureData),
    Flavor(FlavorData),
    Error(ValidationError),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ValidationError {
    pub valid: bool,
    pub errors: Vec<FieldError>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FieldError {
    pub field: String,
    pub error: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StrengthLevel {
    Weak,
    Moderate,
    Strong,
    Overwhelming,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LeverageLevel {
    Low,
    Moderate,
    High,
    Decisive,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ImpactLevel {
    Minor,
    Moderate,
    Significant,
    Catastrophic,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PopulationTrend {
    Growing,
    Stable,
    Declining,
    Collapsing,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProgressLevel {
    Slow,
    Steady,
    Rapid,
    Breakthrough,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RebelType {
    EthnicMinority,
    Separatist,
    Ideological,
    EconomicDiscontent,
    Religious,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SupportLevel {
    None,
    Limited,
    Substantial,
    Full,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SuccessionType {
    Death,
    Abdication,
    Assassination,
    CoupSoft,
    Transfer,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LeaderQuality {
    Capable,
    Mediocre,
    Incompetent,
    Child,
    Outsider,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LegitimacyLevel {
    Clear,
    Contested,
    Disputed,
    Unclear,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReformArea {
    Political,
    Economic,
    Social,
    Military,
    Educational,
    Religious,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReformDirection {
    Liberalize,
    Centralize,
    Modernize,
    Traditionalize,
    Secularize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AmbitionLevel {
    Minimal,
    Moderate,
    Radical,
    Revolutionary,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResistanceLevel {
    Low,
    Moderate,
    High,
    Violent,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScandalType {
    Corruption,
    Sexual,
    Financial,
    MilitaryFailure,
    DiplomaticEmbarrassment,
    EnvironmentalDisaster,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SeverityLevel {
    Minor,
    Moderate,
    Major,
    Catastrophic,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InvolvedLevel {
    Leader,
    Minister,
    General,
    Institution,
    PublicFigure,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExposureType {
    Media,
    Whistleblower,
    Opposition,
    ForeignLeak,
    Accident,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CrisisType {
    Constitutional,
    Parliamentary,
    Judicial,
    ExecutiveLegislative,
    FederalCentral,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CrisisTrigger {
    ElectionDispute,
    BudgetDeadlock,
    CourtRuling,
    Veto,
    Impeachment,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IntensityLevel {
    Low,
    Moderate,
    High,
    Critical,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InstitutionStrength {
    Strong,
    Moderate,
    Weak,
    Fragile,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CoupType {
    Military,
    Palace,
    Popular,
    ForeignBacked,
    Hybrid,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpeedLevel {
    Quick,
    Gradual,
    Chaotic,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CombatOutcome {
    DecisiveVictory,
    Victory,
    Stalemate,
    Retreat,
    Defeat,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiplomaticResult {
    Accepted,
    Rejected,
    CounterOffer,
    Ignored,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EconomyResult {
    Positive,
    Negative,
    Mixed,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PopulationKind {
    Growth,
    Decline,
    Stabilization,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TechnologyKind {
    Breakthrough,
    Progress,
    Stagnation,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InternalKind {
    StabilityGain,
    StabilityLoss,
    Continuity,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum TradeKind {
    Established,
    Expanded,
    Reduced,
    Terminated,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TerrainBonus {
    None,
    Defensive,
    Offensive,
    Neutral,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ForceSize {
    Small,
    Medium,
    Large,
    Full,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MilitaryAction {
    Deploy,
    Withdraw,
    Reinforce,
    Mobilize,
    Demobilize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiplomaticAction {
    Demand,
    Offer,
    Threaten,
    Apologize,
    Negotiate,
    Sanction,
    Embargo,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AllianceAction {
    Form,
    Strengthen,
    Weaken,
    Dissolve,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TradeAction {
    ProposeTrade,
    AcceptTrade,
    TerminateTrade,
    ImposeTariffs,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EconomicEvent {
    WarSpending,
    TradeBoom,
    Famine,
    TaxReform,
    Infrastructure,
    Subsidy,
    Austerity,
    Stimulus,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Duration {
    Short,
    Medium,
    Long,
    Permanent,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BlockadeAction {
    ImposeBlockade,
    LiftBlockade,
    RaidTrade,
    ProtectConvoys,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NavalStrength {
    Weak,
    Moderate,
    Strong,
    Dominant,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MigrationType {
    Refugees,
    Economic,
    Forced,
    EthnicReturn,
    Colonization,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MigrationVolume {
    Small,
    Moderate,
    Large,
    Mass,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InnovationSource {
    Domestic,
    Foreign,
    Captured,
    ReverseEngineered,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Adaptation {
    Direct,
    Modified,
    Improved,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CustomTechCategory {
    Military,
    Economic,
    Scientific,
    Medical,
    Agricultural,
    Social,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CustomNameTarget {
    Region,
    Polity,
    Event,
    Battle,
    Treaty,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RenameDuration {
    Short,
    Medium,
    Long,
    Permanent,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RenamePerspective {
    SelfPerspective,
    Foreign,
    Historical,
    Contemporary,
}

// ---- Qualitative input levels shared by the remaining resolvers ----
//
// TOOL_SYSTEM.md gives each tool its own vocabulary. They are kept as distinct
// enums (rather than one generic `Level`) so a bad value is a type error at the
// call site instead of a string that fails validation at runtime.

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RebellionStrength {
    Minor,
    Moderate,
    Significant,
    Major,
}

// ---- Data wrappers for Outcome variants (carry structured data) ----
//
// Field names follow the "Engine returns" JSON blocks in TOOL_SYSTEM.md so a
// detail response can quote them directly. Fields the engine cannot yet model
// (fortifications destroyed, naval losses, ...) are omitted rather than faked;
// the detail layer narrates around what is actually known.

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CombatOutcomeData {
    pub outcome: CombatOutcome,
    pub winner: Option<String>,
    pub casualties_attacker: u32,
    pub casualties_defender: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DiplomaticResultData {
    pub result: DiplomaticResult,
    pub relation_change: i32,
    pub new_relation_score: i32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EconomyResultData {
    pub result: EconomyResult,
    pub treasury_impact: f64,
}

/// `resolve_population` — region-level demographic change.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PopulationResultData {
    pub change: i64,
    pub growth_rate: f64,
    pub migration_in: i64,
    pub migration_out: i64,
    pub duration_turns: u32,
    pub labor_force_impact: f64,
    pub tax_base_impact: f64,
}

/// `resolve_migration` — movement between two polities.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MigrationResultData {
    pub migrants: i64,
    pub success_rate: f64,
    pub arrival_time: u32,
    pub origin_impact: f64,
    pub destination_impact: f64,
    pub tension_created: bool,
    pub integration_success: f64,
}

/// `resolve_technology` — research progress.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TechnologyResultData {
    pub research_points: i64,
    pub unlock_chance: f64,
    pub time_to_unlock: u32,
    pub existing_tech_bonus: f64,
    pub spending: f64,
}

/// `resolve_innovation` — adopting an existing technology.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InnovationResultData {
    pub adopted: bool,
    pub military_bonus: f64,
    pub economic_bonus: f64,
    pub cost: f64,
    pub time_to_deploy: u32,
    pub countermeasures_possible: bool,
    pub arms_race_triggered: bool,
}

/// The six `resolve_*` internal-affairs tools, plus the shared shape they all
/// report through. `kind` says which subcategory produced it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InternalResultData {
    pub kind: InternalKind,
    /// Which tool produced this, so the detail layer can pick a prompt.
    pub tool: ToolKind,
    pub stability_impact: i32,
    /// True when the government/incumbent came through intact.
    pub government_survived: bool,
    /// True when the event achieved what the initiator wanted.
    pub succeeded: bool,
    pub casualties_civilians: u32,
    pub casualties_military: u32,
    pub duration_turns: u32,
    /// 0.0..1.0 — how likely the event recurs.
    pub risk_of_recurrence: f64,
    pub headline: String,
}

/// `resolve_alliance` / `resolve_trade` / `resolve_trade_flow`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TradeResultData {
    pub kind: TradeKind,
    pub success: bool,
    /// Alliance stability, or trade dependency risk, depending on `kind`.
    pub score: f64,
    pub volume: f64,
    pub revenue_from: f64,
    pub revenue_to: f64,
    pub duration_turns: u32,
    pub headline: String,
}

/// `resolve_military_posture` — movement without combat.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MilitaryPostureData {
    pub success: bool,
    pub units_moved: u32,
    pub supply_cost: f64,
    pub time_taken: u32,
    pub defensive_bonus: f64,
    pub provokes_response: bool,
    pub response_polity: Option<String>,
}

/// `create_new_technology` / `create_custom_name` / `rename_polity_temporary`.
///
/// Flavor tools never change engine mechanics; they only record a narrative
/// override the UI and future prompts can reference.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FlavorData {
    /// The name as it should now be displayed.
    pub display_name: String,
    /// Engine id that was overridden (region/polity/event id), if any.
    pub target_id: Option<String>,
    pub narrative_effect: String,
    /// Turns until the override lapses; `None` means permanent.
    pub expires_after: Option<u32>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn tool_call_roundtrips_json() {
        let call = ToolCall {
            tool: ToolKind::ResolveCombat,
            context: json!({"attacker":"polity_france"}),
            description: "test".into(),
        };
        let s = serde_json::to_string(&call).unwrap();
        let back: ToolCall = serde_json::from_str(&s).unwrap();
        assert_eq!(back.description, "test");
    }

    #[test]
    fn validation_error_serializes_to_spec_shape() {
        let ve = ValidationError {
            valid: false,
            errors: vec![FieldError {
                field: "attacker".into(),
                error: "polity_id 'x' does not exist".into(),
            }],
        };
        let s = serde_json::to_string(&ve).unwrap();
        assert!(s.contains("\"valid\":false"));
        assert!(s.contains("\"field\":\"attacker\""));
    }
}