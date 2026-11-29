use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolCall {
    pub tool: ToolKind,
    pub context: Value,
    pub description: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Eq, Hash, PartialEq)]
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

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolResult {
    pub tool: ToolKind,
    pub description: String,
    pub outcome: Outcome,
    pub narrative_hint: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum Outcome {
    Combat(CombatOutcomeData),
    Diplomacy(DiplomaticResultData),
    Economy(EconomyResultData),
    Population(PopulationResult),
    Technology(TechnologyResult),
    Internal(InternalResult),
    Trade(TradeResult),
    Flavor(String),
    Error(ValidationError),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ValidationError {
    pub valid: bool,
    pub errors: Vec<FieldError>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FieldError {
    pub field: String,
    pub error: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StrengthLevel {
    Weak,
    Moderate,
    Strong,
    Overwhelming,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LeverageLevel {
    Low,
    Moderate,
    High,
    Decisive,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ImpactLevel {
    Minor,
    Moderate,
    Significant,
    Catastrophic,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PopulationTrend {
    Growing,
    Stable,
    Declining,
    Collapsing,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProgressLevel {
    Slow,
    Steady,
    Rapid,
    Breakthrough,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RebelType {
    EthnicMinority,
    Separatist,
    Ideological,
    EconomicDiscontent,
    Religious,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SupportLevel {
    None,
    Limited,
    Substantial,
    Full,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SuccessionType {
    Death,
    Abdication,
    Assassination,
    CoupSoft,
    Transfer,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LeaderQuality {
    Capable,
    Mediocre,
    Incompetent,
    Child,
    Outsider,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LegitimacyLevel {
    Clear,
    Contested,
    Disputed,
    Unclear,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReformArea {
    Political,
    Economic,
    Social,
    Military,
    Educational,
    Religious,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReformDirection {
    Liberalize,
    Centralize,
    Modernize,
    Traditionalize,
    Secularize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AmbitionLevel {
    Minimal,
    Moderate,
    Radical,
    Revolutionary,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResistanceLevel {
    Low,
    Moderate,
    High,
    Violent,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScandalType {
    Corruption,
    Sexual,
    Financial,
    MilitaryFailure,
    DiplomaticEmbarrassment,
    EnvironmentalDisaster,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SeverityLevel {
    Minor,
    Moderate,
    Major,
    Catastrophic,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InvolvedLevel {
    Leader,
    Minister,
    General,
    Institution,
    PublicFigure,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExposureType {
    Media,
    Whistleblower,
    Opposition,
    ForeignLeak,
    Accident,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CrisisType {
    Constitutional,
    Parliamentary,
    Judicial,
    ExecutiveLegislative,
    FederalCentral,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CrisisTrigger {
    ElectionDispute,
    BudgetDeadlock,
    CourtRuling,
    Veto,
    Impeachment,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IntensityLevel {
    Low,
    Moderate,
    High,
    Critical,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InstitutionStrength {
    Strong,
    Moderate,
    Weak,
    Fragile,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CoupType {
    Military,
    Palace,
    Popular,
    ForeignBacked,
    Hybrid,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpeedLevel {
    Quick,
    Gradual,
    Chaotic,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CombatOutcome {
    DecisiveVictory,
    Victory,
    Stalemate,
    Retreat,
    Defeat,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiplomaticResult {
    Accepted,
    Rejected,
    CounterOffer,
    Ignored,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EconomyResult {
    Positive,
    Negative,
    Mixed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PopulationResult {
    Growth,
    Decline,
    Stabilization,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TechnologyResult {
    Breakthrough,
    Progress,
    Stagnation,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InternalResult {
    StabilityGain,
    StabilityLoss,
    Continuity,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TradeResult {
    Established,
    Expanded,
    Reduced,
    Terminated,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TerrainBonus {
    None,
    Defensive,
    Offensive,
    Neutral,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ForceSize {
    Small,
    Medium,
    Large,
    Full,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MilitaryAction {
    Deploy,
    Withdraw,
    Reinforce,
    Mobilize,
    Demobilize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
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

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AllianceAction {
    Form,
    Strengthen,
    Weaken,
    Dissolve,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TradeAction {
    ProposeTrade,
    AcceptTrade,
    TerminateTrade,
    ImposeTariffs,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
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

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Duration {
    Short,
    Medium,
    Long,
    Permanent,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BlockadeAction {
    ImposeBlockade,
    LiftBlockade,
    RaidTrade,
    ProtectConvoys,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NavalStrength {
    Weak,
    Moderate,
    Strong,
    Dominant,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MigrationType {
    Refugees,
    Economic,
    Forced,
    EthnicReturn,
    Colonization,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MigrationVolume {
    Small,
    Moderate,
    Large,
    Mass,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InnovationSource {
    Domestic,
    Foreign,
    Captured,
    ReverseEngineered,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Adaptation {
    Direct,
    Modified,
    Improved,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CustomTechCategory {
    Military,
    Economic,
    Scientific,
    Medical,
    Agricultural,
    Social,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CustomNameTarget {
    Region,
    Polity,
    Event,
    Battle,
    Treaty,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RenameDuration {
    Short,
    Medium,
    Long,
    Permanent,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RenamePerspective {
    SelfPerspective,
    Foreign,
    Historical,
    Contemporary,
}

// ---- Data wrappers for Outcome variants (carry structured data) ----

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CombatOutcomeData {
    pub outcome: CombatOutcome,
    pub winner: Option<String>,
    pub casualties_attacker: u32,
    pub casualties_defender: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiplomaticResultData {
    pub result: DiplomaticResult,
    pub relation_change: i32,
    pub new_relation_score: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EconomyResultData {
    pub result: EconomyResult,
    pub treasury_impact: f64,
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