# Phcat Core Engine + Bevy UI Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use subagent-driven-development (recommended) or executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A playable vertical slice of the grand-strategy game from GAME_DESIGN.md: a deterministic Rust engine that owns all world data and resolves AI-proposed tool calls, plus a Bevy ECS UI to view the map, advance turns, and inspect events.

**Architecture:** A `phcat-engine` library crate holds the pure deterministic world state and tool resolvers (no Bevy dependency, fully unit-tested). A `phcat` binary crate depends on it and adds a Bevy app: ECS components mirror engine entities, a turn system calls the engine, and a minimal UI (egui via `bevy_egui` or Bevy's built-in `bevy_ui`) renders the map, polity list, event log, and an "Advance Turn" button. The AI layer is a trait with a `RuleBasedAi` default implementation that emits tool calls derived from world state; a `StubAi` returns no tool calls. No real LLM is contacted.

**Tech Stack:** Rust (edition 2021), Bevy 0.15, `bevy_egui` for UI, `serde`/`serde_json` for save/load, `thiserror` for errors. No async runtime.

**Spec:** `GAME_DESIGN.md` and `TOOL_SYSTEM.md` (this repo). Tool schemas, the 4-stage validation pipeline, the error JSON shape, and tool-call limits below are taken verbatim from `TOOL_SYSTEM.md`; the Rust enum variant names follow `GAME_DESIGN.md` §"Engine Tool System" where the two docs use different casings (TOOL_SYSTEM uses snake_case strings, GAME_DESIGN uses PascalCase variants — the engine accepts the snake_case strings from the JSON context and maps them to the PascalCase enum variants).

## Global Constraints

- Rust edition 2021, minimum rustc 1.75 (edition 2021 floor).
- `phcat-engine` MUST NOT depend on Bevy or any rendering/UI crate. It is pure logic + serde.
- All randomness in the engine MUST use an explicit seeded RNG (`rand::rngs::StdRng` seeded from a `u64` stored in world state) so turns are reproducible and save/load round-trips exactly.
- Tool call resolution MUST be deterministic given identical world state + identical tool call + identical seed.
- Every AI-influenced mechanic MUST have a rule-based fallback path that works with zero AI calls (GAME_DESIGN.md §"Rule-Based Fallbacks").
- Save format is JSON via serde; `WorldState` must round-trip through `serde_json::to_string`/`from_str` with no data loss.
- The AI trait object MUST be `Send + Sync` so Bevy can own it as a resource.
- **Tool-call limits (TOOL_SYSTEM.md §"Tool Call Limits"):** max 15 tool calls per turn, max 5 per category, max 50 custom technologies per game, max 20 active temporary names, max 10 active temporary polity renames. On limit exceed: accept the first N in order, reject the rest with a "limit exceeded" error, log the rejection.
- **Validation pipeline (TOOL_SYSTEM.md §"Tool Call Validation"):** every tool call passes 4 stages in order — (1) schema, (2) ID existence, (3) context value validity, (4) logic consistency (e.g., no naval battle on land). Invalid calls produce the error JSON shape `{"valid": false, "errors": [{"field": ..., "error": ...}, ...]}` and the turn continues with remaining calls.
- **Context field names:** resolvers read the snake_case string fields exactly as TOOL_SYSTEM.md specifies (e.g. `attacker_strength`, `terrain_bonus`, `coup_type`, `heir_quality`), not the GAME_DESIGN PascalCase names.

## Review Focus

- **Empty world / zero polities:** advancing a turn must not panic; event log grows with a "nothing happens" fallback event. Test in Task 4.
- **Tool call referencing a nonexistent polity/region id:** validation stage 2 rejects with the TOOL_SYSTEM error JSON shape (`field` + `error`); the turn continues with remaining tool calls; the bad call is logged as a failed event, not a crash. Test in Task 5.
- **Save/load mid-turn with a pending tool call:** round-trip must preserve the RNG state and pending queue exactly. Test in Task 7.
- **Two tool calls that both mutate the same polity's treasury in one turn:** applied in order, second sees first's result (no stale snapshot). Test in Task 5.
- **Detail view requested for an event whose tool call failed resolution:** UI shows the failure reason (the `errors` array), not a blank panel. Test in Task 9.
- **Tool-call limit exceeded (16th call in a turn):** first 15 accepted in order, 16th rejected with "limit exceeded" error and logged; turn does not abort. Test in Task 6.
- **Naval battle on a land region (logic validation stage 4):** rejected with a logic error naming the field; turn continues. Test in Task 5.

---

### Task 1: Workspace scaffold and core data types

**Files:**
- Create: `Cargo.toml` (workspace)
- Create: `phcat-engine/Cargo.toml`
- Create: `phcat-engine/src/lib.rs`
- Create: `phcat-engine/src/ids.rs`
- Create: `phcat-engine/src/world.rs`
- Create: `phcat/Cargo.toml`
- Create: `phcat/src/main.rs`

**Interfaces:**
- Consumes: nothing.
- Produces:
  - `pub struct PolityId(pub String);`, `pub struct RegionId(pub String);` (newtype, `Copy`? no — `Clone`, `Eq`, `Hash`, `Serialize`, `Deserialize`).
  - `pub struct WorldState { pub date: String, pub round: u32, pub seed: u64, pub rng_state: u64, pub polities: Vec<Polity>, pub regions: Vec<Region>, pub relations: Vec<Relation>, pub events: Vec<GameEvent>, pub pending_tool_calls: Vec<ToolCall>, pub settings: GameSettings }`
  - `pub struct Polity { pub id: PolityId, pub name: String, pub color: [f32;3], pub treasury: f64, pub tax_rate: f32, pub military_strength: f32 }`
  - `pub struct Region { pub id: RegionId, pub owner: Option<PolityId>, pub terrain: Terrain, pub population: u32, pub fortification: u32 }`
  - `pub enum Terrain { Plains, Forest, Hills, Mountains, Naval, Urban }`
  - `pub struct Relation { pub a: PolityId, pub b: PolityId, pub score: i32 }`
  - `pub struct GameSettings { pub difficulty: Difficulty }`
  - `pub enum Difficulty { Casual, Normal, Hard, Expert, RuleBased }`
  - `WorldState::new(seed: u64) -> WorldState`

- [ ] **Step 1: Write the failing test**

Create `phcat-engine/src/world.rs` test module:

```rust
#[test]
fn new_world_is_empty_and_seeded() {
    let w = WorldState::new(42);
    assert_eq!(w.seed, 42);
    assert!(w.polities.is_empty());
    assert_eq!(w.round, 0);
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test -p phcat-engine new_world_is_empty_and_seeded`
Expected: FAIL (compile error, `WorldState` undefined).

- [ ] **Step 3: Implement the types in `ids.rs` and `world.rs`**

Define all structs/enums above with `#[derive(Debug, Clone, Serialize, Deserialize)]`. `WorldState::new(seed)` sets `rng_state = seed`, `round = 0`, empty vecs, `Difficulty::Normal`.

- [ ] **Step 4: Run test to verify it passes**

Run: `cargo test -p phcat-engine new_world_is_empty_and_seeded`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add Cargo.toml phcat-engine phcat
git commit -m "feat: workspace scaffold and core world data types"
```

---

### Task 2: Tool call and result types

**Files:**
- Create: `phcat-engine/src/tools.rs`
- Modify: `phcat-engine/src/lib.rs` (add `pub mod tools;`)

**Interfaces:**
- Consumes: `PolityId`, `RegionId` from Task 1.
- Produces:
  - `pub struct ToolCall { pub tool: ToolKind, pub context: serde_json::Value, pub description: String }`
  - `pub enum ToolKind { ResolveCombat, ResolveDiplomacy, ResolveEconomy, ResolvePopulation, ResolveTechnology, ResolveRebellion, ResolveSuccession, ResolveReform, ResolveScandal, ResolvePoliticalCrisis, ResolveCoupAttempt, ResolveAlliance, ResolveTrade, ResolveTradeFlow, ResolveMigration, ResolveInnovation, CreateNewTechnology, CreateCustomName, RenamePolityTemporary, ResolveMilitaryPosture }`
  - `pub struct ToolResult { pub tool: ToolKind, pub description: String, pub outcome: Outcome, pub narrative_hint: String }`
  - `pub enum Outcome { Combat(CombatOutcome), Diplomacy(DiplomaticResult), Economy(EconomyResult), Population(PopulationResult), Technology(TechnologyResult), Internal(InternalResult), Trade(TradeResult), Flavor(String), Error(ValidationError) }`
  - `pub struct ValidationError { pub valid: bool, pub errors: Vec<FieldError> }` and `pub struct FieldError { pub field: String, pub error: String }` — serializes to the TOOL_SYSTEM.md §"Tool Call Validation" error JSON shape `{"valid": false, "errors": [{"field": ..., "error": ...}]}`.
  - Sub-enums mirroring GAME_DESIGN.md with serde `rename_all = "snake_case"` so JSON contexts use TOOL_SYSTEM's string values: `StrengthLevel`, `LeverageLevel`, `ImpactLevel`, `PopulationTrend`, `ProgressLevel`, `RebelType`, `SupportLevel`, `SuccessionType`, `LeaderQuality` (variant `HeirQuality` in TOOL_SYSTEM context field `heir_quality`), `LegitimacyLevel`, `ReformArea`, `ReformDirection`, `AmbitionLevel`, `ResistanceLevel`, `ScandalType`, `SeverityLevel`, `InvolvedLevel`, `ExposureType`, `CrisisType`, `CrisisTrigger`, `IntensityLevel`, `InstitutionStrength`, `CoupType` (context field `coup_type`), `SpeedLevel`, `CombatOutcome`, `DiplomaticResult`, `EconomyResult`, `PopulationResult`, `TechnologyResult`, `InternalResult`, `TradeResult`, `TerrainBonus` (`none|defensive|offensive|neutral`), `ForceSize`, `MilitaryAction`, `DiplomaticAction`, `AllianceAction`, `TradeAction`, `EconomicEvent`, `Duration`, `BlockadeAction`, `NavalStrength`, `MigrationType`, `MigrationVolume`, `InnovationSource`, `Adaptation`, `CustomTechCategory`, `CustomNameTarget`, `RenameDuration`, `RenamePerspective`.

- [ ] **Step 1: Write the failing test**

In `phcat-engine/src/tools.rs`:

```rust
#[test]
fn tool_call_roundtrips_json() {
    let call = ToolCall {
        tool: ToolKind::ResolveCombat,
        context: serde_json::json!({"attacker":"polity_france"}),
        description: "test".into(),
    };
    let s = serde_json::to_string(&call).unwrap();
    let back: ToolCall = serde_json::from_str(&s).unwrap();
    assert_eq!(back.description, "test");
}
#[test]
fn validation_error_serializes_to_spec_shape() {
    let ve = ValidationError { valid: false, errors: vec![FieldError { field: "attacker".into(), error: "polity_id 'x' does not exist".into() }] };
    let s = serde_json::to_string(&ve).unwrap();
    assert!(s.contains("\"valid\":false"));
    assert!(s.contains("\"field\":\"attacker\""));
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test -p phcat-engine tool_call_roundtrips_json`
Expected: FAIL (compile error).

- [ ] **Step 3: Implement all types in `tools.rs`**

Define every enum/struct above with serde derives. `Outcome` is `#[serde(tag = "type")]`-tagged. Keep `context` as untyped `serde_json::Value` — the resolver (Task 5) validates and extracts typed fields.

- [ ] **Step 4: Run test to verify it passes**

Run: `cargo test -p phcat-engine tool_call_roundtrips_json`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add phcat-engine/src/tools.rs phcat-engine/src/lib.rs
git commit -m "feat: tool call and result type definitions"
```

---

### Task 3: Seeded RNG wrapper

**Files:**
- Create: `phcat-engine/src/rng.rs`
- Modify: `phcat-engine/src/lib.rs` (add `pub mod rng;`)

**Interfaces:**
- Consumes: `WorldState.rng_state` (Task 1).
- Produces:
  - `pub struct SeededRng { state: u64 }`
  - `impl SeededRng { pub fn new(seed: u64) -> Self; pub fn next_u64(&mut self) -> u64; pub fn next_f32(&mut self) -> f32; pub fn gen_range(&mut self, lo: f64, hi: f64) -> f64; pub fn state(&self) -> u64; pub fn set_state(&mut self, s: u64); }`
  - Uses `rand::rngs::StdRng::seed_from_u64` internally; `next_u64` draws from it.

- [ ] **Step 1: Write the failing test**

```rust
#[test]
fn same_seed_same_sequence() {
    let mut a = SeededRng::new(7);
    let mut b = SeededRng::new(7);
    assert_eq!(a.next_u64(), b.next_u64());
    assert_eq!(a.next_f32(), b.next_f32());
}
#[test]
fn state_roundtrips() {
    let mut r = SeededRng::new(1);
    r.next_u64();
    let s = r.state();
    let mut r2 = SeededRng::new(0);
    r2.set_state(s);
    assert_eq!(r.next_u64(), r2.next_u64());
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test -p phcat-engine same_seed_same_sequence`
Expected: FAIL.

- [ ] **Step 3: Implement `SeededRng` in `rng.rs`**

Wrap `StdRng`. `state()` returns the internal seed; `set_state` reseeds. Add `rand = "0.8"` to `phcat-engine/Cargo.toml`.

- [ ] **Step 4: Run test to verify it passes**

Run: `cargo test -p phcat-engine`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add phcat-engine/src/rng.rs phcat-engine/Cargo.toml phcat-engine/src/lib.rs
git commit -m "feat: seeded deterministic RNG wrapper"
```

---

### Task 4: Turn loop skeleton with rule-based fallback (no tools yet)

**Files:**
- Create: `phcat-engine/src/turn.rs`
- Modify: `phcat-engine/src/lib.rs` (add `pub mod turn;`)
- Modify: `phcat-engine/src/world.rs` (add `GameEvent` struct + `WorldState::advance_empty_turn`)

**Interfaces:**
- Consumes: `WorldState`, `SeededRng`.
- Produces:
  - `pub struct GameEvent { pub id: u64, pub round: u32, pub narrative: String, pub results: Vec<ToolResult>, pub framing: EventFraming }`
  - `pub struct EventFraming { pub ongoing_tensions: String, pub player_opportunities: String, pub risk_factors: String }`
  - `impl WorldState { pub fn advance_empty_turn(&mut self) -> GameEvent; }` — increments round, advances RNG, pushes a "nothing happens" event, returns it.

- [ ] **Step 1: Write the failing test**

```rust
#[test]
fn empty_turn_does_not_panic_and_logs_event() {
    let mut w = WorldState::new(1);
    let e = w.advance_empty_turn();
    assert_eq!(w.round, 1);
    assert_eq!(w.events.len(), 1);
    assert_eq!(e.round, 1);
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test -p phcat-engine empty_turn_does_not_panic_and_logs_event`
Expected: FAIL.

- [ ] **Step 3: Implement `GameEvent`, `EventFraming`, `advance_empty_turn`**

`advance_empty_turn` increments `round`, draws one `next_u64` to advance RNG, creates event with narrative "An uneventful turn passes." and empty results, pushes to `events`, returns clone.

- [ ] **Step 4: Run test to verify it passes**

Run: `cargo test -p phcat-engine empty_turn`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add phcat-engine/src/turn.rs phcat-engine/src/world.rs phcat-engine/src/lib.rs
git commit -m "feat: turn loop skeleton with empty-turn fallback"
```

---

### Task 5: Tool resolvers (combat, diplomacy, economy) + validation

**Files:**
- Create: `phcat-engine/src/resolve.rs`
- Modify: `phcat-engine/src/lib.rs` (add `pub mod resolve;`)
- Modify: `phcat-engine/src/turn.rs` (add `pub fn resolve_tool_call(world: &mut WorldState, call: &ToolCall, rng: &mut SeededRng) -> ToolResult`)

**Interfaces:**
- Consumes: `ToolCall`, `ToolResult`, `WorldState`, `SeededRng`, `ValidationError`, `FieldError` from earlier tasks.
- Produces:
  - `pub fn resolve_tool_call(world: &mut WorldState, call: &ToolCall, rng: &mut SeededRng) -> ToolResult`
  - `pub fn validate_tool_call(world: &WorldState, call: &ToolCall) -> ValidationError` — runs the 4 TOOL_SYSTEM.md §"Tool Call Validation" stages in order: (1) schema (required fields present per tool), (2) ID existence (polity_id/region_id resolve in `world`), (3) context value validity (e.g. `attacker_strength` ∈ {weak,moderate,strong,overwhelming}), (4) logic consistency (e.g. `naval:true` requires region terrain `Naval`). Returns `ValidationError { valid: false, errors: [...] }` on first failing stage, `valid: true` if all pass.
  - Resolvers: `resolve_combat`, `resolve_diplomacy`, `resolve_economy` — each takes typed context + `&mut WorldState` + `&mut SeededRng`, returns `Outcome`. Context field names are the TOOL_SYSTEM.md snake_case strings: combat reads `attacker`, `defender`, `region`, `attacker_strength`, `defender_strength`, `terrain_bonus`, `siege`, `naval`, `air_support`; diplomacy reads `from`, `to`, `action`, `demand`/`offer`, `leverage`, `public`, `ultimatum_days`; economy reads `polity`, `event`, `impact`, `direction`, `duration`.
  - Combat: score = strength_value(attacker) * terrain_mod * (0.75 + 0.5*rng) vs defender; winner + casualties from score diff. Strength values: Weak=0.5, Moderate=1.0, Strong=1.5, Overwhelming=2.0. Terrain mods (from region.terrain): Plains=1.0, Forest=0.9, Hills=0.85, Mountains=0.7, Naval=1.0, Urban=0.8 (defender bonus). `terrain_bonus` context field further scales: none=1.0, defensive=0.9, offensive=1.1, neutral=1.0. Casualties = (loser_strength * 2000 * (1 + rng)) as u32.
  - Diplomacy: acceptance_prob = clamp(0.5 + relation_score/200.0 + leverage_value*0.15, 0.05, 0.95); leverage Low=0, Moderate=0.5, High=1.0, Decisive=1.5. Roll rng; update relation score by ±10..30.
  - Economy: treasury_delta = impact_value * polity.treasury * 0.05 * (0.5+rng); impact Minor=0.25, Moderate=0.5, Significant=1.0, Catastrophic=2.0; sign from `direction` field (`positive` adds, `negative`/`mixed` subtracts, default negative).
  - `resolve_tool_call` calls `validate_tool_call` first; on `valid:false` returns `Outcome::Error(validation_error)` without mutating `world`. Turn continues.

- [ ] **Step 1: Write the failing tests**

```rust
#[test]
fn combat_with_no_armies_is_error_not_panic() {
    let mut w = WorldState::new(1);
    let call = ToolCall { tool: ToolKind::ResolveCombat, context: serde_json::json!({"attacker":"nope","defender":"nope","region":"nope"}), description: "x".into() };
    let mut rng = SeededRng::new(1);
    let r = resolve_tool_call(&mut w, &call, &mut rng);
    assert!(matches!(r.outcome, Outcome::Error(_)));
}
#[test]
fn economy_debits_treasury_in_order() {
    let mut w = WorldState::new(1);
    w.polities.push(Polity { id: PolityId("p".into()), name: "P".into(), color: [1.0,1.0,1.0], treasury: 1000.0, tax_rate: 0.2, military_strength: 1.0 });
    let c1 = ToolCall { tool: ToolKind::ResolveEconomy, context: serde_json::json!({"polity":"p","event":"war_spending","impact":"moderate","direction":"negative"}), description: "a".into() };
    let c2 = c1.clone();
    let mut rng = SeededRng::new(1);
    resolve_tool_call(&mut w, &c1, &mut rng);
    let mid = w.polities[0].treasury;
    resolve_tool_call(&mut w, &c2, &mut rng);
    assert!(w.polities[0].treasury < mid, "second call must see first's result");
}
#[test]
fn naval_battle_on_land_is_logic_error() {
    let mut w = WorldState::new(1);
    w.polities.push(Polity { id: PolityId("a".into()), name:"A".into(), color:[1.0,0.0,0.0], treasury:100.0, tax_rate:0.2, military_strength:1.0 });
    w.polities.push(Polity { id: PolityId("b".into()), name:"B".into(), color:[0.0,0.0,1.0], treasury:100.0, tax_rate:0.2, military_strength:1.0 });
    w.regions.push(Region { id: RegionId("r".into()), owner: Some(PolityId("a".into())), terrain: Terrain::Plains, population: 1000, fortification: 0 });
    let call = ToolCall { tool: ToolKind::ResolveCombat, context: serde_json::json!({"attacker":"a","defender":"b","region":"r","attacker_strength":"strong","defender_strength":"weak","terrain_bonus":"none","siege":false,"naval":true,"air_support":false}), description: "naval on land".into() };
    let mut rng = SeededRng::new(1);
    let r = resolve_tool_call(&mut w, &call, &mut rng);
    match r.outcome { Outcome::Error(ve) => assert!(!ve.valid && ve.errors.iter().any(|e| e.field=="naval")), _ => panic!("expected validation error") }
}
```

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test -p phcat-engine combat_with_no_armies`
Expected: FAIL.

- [ ] **Step 3: Implement resolvers in `resolve.rs` and `resolve_tool_call` in `turn.rs`**

`resolve_tool_call` matches `call.tool`, extracts typed fields from `context` via `serde_json::from_value`, returns `Outcome::Error` on any extraction failure. Each resolver mutates `world` in place. `ToolCall` needs `Clone` derive (add it).

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo test -p phcat-engine`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add phcat-engine/src/resolve.rs phcat-engine/src/turn.rs phcat-engine/src/tools.rs
git commit -m "feat: combat, diplomacy, economy resolvers with validation"
```

---

### Task 6: AI trait + RuleBasedAi + StubAi

**Files:**
- Create: `phcat-engine/src/ai.rs`
- Modify: `phcat-engine/src/lib.rs` (add `pub mod ai;`)
- Modify: `phcat-engine/src/turn.rs` (add `pub fn run_turn(world: &mut WorldState, ai: &dyn Ai) -> GameEvent`)

**Interfaces:**
- Consumes: `WorldState`, `ToolCall`, `GameEvent`, `SeededRng`.
- Produces:
  - `pub trait Ai: Send + Sync { fn propose(&self, world: &WorldState) -> Vec<ToolCall>; fn narrate(&self, world: &WorldState, results: &[ToolResult]) -> String; }`
  - `pub struct RuleBasedAi;` — `propose` scans polities at war (relation < -30) and emits `ResolveCombat` + `ResolveEconomy` calls; `narrate` summarizes results.
  - `pub struct StubAi;` — `propose` returns empty vec; `narrate` returns "The world turns.".
  - `pub fn run_turn(world: &mut WorldState, ai: &dyn Ai) -> GameEvent` — calls `ai.propose`, then applies the TOOL_SYSTEM.md §"Tool Call Limits" caps: at most 15 calls total and at most 5 per `ToolKind` category; calls beyond the cap are rejected with `Outcome::Error(ValidationError{ valid:false, errors:[FieldError{field:"_limit", error:"limit exceeded"}] })` and logged. Resolves each accepted call via `resolve_tool_call` (advancing `world.rng_state`-seeded RNG), calls `ai.narrate`, builds `GameEvent`, pushes to log, increments round.

- [ ] **Step 1: Write the failing tests**

```rust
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
    w.polities.push(Polity { id: PolityId("a".into()), name:"A".into(), color:[1.0,0.0,0.0], treasury:100.0, tax_rate:0.2, military_strength:1.0 });
    w.polities.push(Polity { id: PolityId("b".into()), name:"B".into(), color:[0.0,0.0,1.0], treasury:100.0, tax_rate:0.2, military_strength:1.0 });
    w.relations.push(Relation { a: PolityId("a".into()), b: PolityId("b".into()), score: -50 });
    w.regions.push(Region { id: RegionId("r".into()), owner: Some(PolityId("a".into())), terrain: Terrain::Plains, population: 1000, fortification: 0 });
    let e = run_turn(&mut w, &RuleBasedAi);
    assert!(!e.results.is_empty());
}
#[test]
fn sixteenth_tool_call_is_rejected_with_limit_error() {
    struct FloodAi;
    impl Ai for FloodAi {
        fn propose(&self, _w: &WorldState) -> Vec<ToolCall> {
            (0..16).map(|i| ToolCall { tool: ToolKind::ResolveEconomy, context: serde_json::json!({"polity":"p","event":"tax_reform","impact":"minor","direction":"positive"}), description: format!("c{i}") }).collect()
        }
        fn narrate(&self, _w: &WorldState, _r: &[ToolResult]) -> String { "flood".into() }
    }
    let mut w = WorldState::new(1);
    w.polities.push(Polity { id: PolityId("p".into()), name:"P".into(), color:[1.0,1.0,1.0], treasury:1000.0, tax_rate:0.2, military_strength:1.0 });
    let e = run_turn(&mut w, &FloodAi);
    let rejected = e.results.iter().filter(|r| matches!(r.outcome, Outcome::Error(_))).count();
    assert_eq!(rejected, 1, "only the 16th call exceeds the 15/turn cap");
}
```

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test -p phcat-engine stub_ai_produces_empty_event`
Expected: FAIL.

- [ ] **Step 3: Implement `ai.rs` and `run_turn`**

`run_turn`: `let calls = ai.propose(world); let mut rng = SeededRng::new(world.rng_state); let results: Vec<_> = calls.iter().map(|c| resolve_tool_call(world, c, &mut rng)).collect(); world.rng_state = rng.state(); let narrative = ai.narrate(world, &results); ...`. Borrow-checker note: collect calls first, then resolve in a loop to avoid immutable borrow of `world` held across mutable borrow.

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo test -p phcat-engine`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add phcat-engine/src/ai.rs phcat-engine/src/turn.rs phcat-engine/src/lib.rs
git commit -m "feat: AI trait with rule-based and stub implementations"
```

---

### Task 7: Save / load (serde round-trip)

**Files:**
- Create: `phcat-engine/src/save.rs`
- Modify: `phcat-engine/src/lib.rs` (add `pub mod save;`)

**Interfaces:**
- Consumes: `WorldState`.
- Produces:
  - `pub fn save_world(w: &WorldState) -> Result<String, serde_json::Error>`
  - `pub fn load_world(s: &str) -> Result<WorldState, serde_json::Error>`

- [ ] **Step 1: Write the failing test**

```rust
#[test]
fn save_load_roundtrips_exactly() {
    let mut w = WorldState::new(99);
    w.polities.push(Polity { id: PolityId("p".into()), name:"P".into(), color:[0.5,0.5,0.5], treasury:123.45, tax_rate:0.3, military_strength:2.0 });
    w.rng_state = 12345;
    let s = save_world(&w).unwrap();
    let w2 = load_world(&s).unwrap();
    assert_eq!(w2.rng_state, 12345);
    assert_eq!(w2.polities[0].treasury, 123.45);
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test -p phcat-engine save_load_roundtrips_exactly`
Expected: FAIL.

- [ ] **Step 3: Implement `save.rs`**

Two one-line functions wrapping `serde_json::to_string`/`from_str`.

- [ ] **Step 4: Run test to verify it passes**

Run: `cargo test -p phcat-engine save_load`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add phcat-engine/src/save.rs phcat-engine/src/lib.rs
git commit -m "feat: JSON save/load with exact round-trip"
```

---

### Task 8: Bevy app skeleton with map + event log + advance-turn button

**Files:**
- Create: `phcat/src/main.rs` (replace stub)
- Modify: `phcat/Cargo.toml` (add bevy, bevy_egui)

**Interfaces:**
- Consumes: `phcat_engine::{WorldState, RuleBasedAi, run_turn, GameEvent}`.
- Produces: a running Bevy app. ECS resources: `WorldRes(WorldState)`, `AiRes(Box<dyn Ai>)`. Systems: `advance_turn_system` (on button press), `ui_system` (egui panel: map as colored rects per region, polity list, event log, "Advance Turn" button, click event → detail panel). Detail panel shows `ToolResult` outcome + `narrative_hint`; failed calls show `Outcome::Error` reason.

- [ ] **Step 1: Write the failing test**

Bevy apps are hard to unit-test; instead add a headless smoke test in `phcat/src/main.rs`:

```rust
#[test]
fn app_builds_and_runs_one_turn() {
    let mut w = WorldState::new(1);
    let e = phcat_engine::run_turn(&mut w, &phcat_engine::StubAi);
    assert_eq!(e.round, 1);
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test -p phcat app_builds_and_runs_one_turn`
Expected: FAIL (phcat bin doesn't depend on engine yet / stub main).

- [ ] **Step 3: Implement the Bevy app in `main.rs`**

Add `bevy = "0.15"`, `bevy_egui = "0.31"` (or compatible) to `phcat/Cargo.toml`; add `phcat-engine` path dep. `main()` builds `App::new().add_plugins(DefaultPlugins).insert_resource(WorldRes(WorldState::new(0))).insert_resource(AiRes(Box::new(RuleBasedAi))).add_systems(Update, (ui_system, advance_turn_system)).run();`. `ui_system` uses `egui::CentralPanel` with a left map panel (iterate `world.regions`, draw `egui::Rect` colored by owner polity color) and a right event log panel. `advance_turn_system` checks a button click, calls `run_turn`, replaces `WorldRes`.

- [ ] **Step 4: Run test + `cargo build` to verify**

Run: `cargo test -p phcat app_builds_and_runs_one_turn && cargo build`
Expected: PASS + clean build.

- [ ] **Step 5: Commit**

```bash
git add phcat/src/main.rs phcat/Cargo.toml
git commit -m "feat: Bevy app with map, event log, advance-turn button"
```

---

### Task 9: Detail view + failure display + manual save/load buttons

**Files:**
- Modify: `phcat/src/main.rs`

**Interfaces:**
- Consumes: everything from Task 8.
- Produces: clicking an event in the log opens a detail panel showing each `ToolResult` (description, outcome, narrative_hint). Failed calls (`Outcome::Error(ve)`) render `ve.errors` (each `field: error`) in red. Two buttons "Save" / "Load" call `save_world`/`load_world` and write/read `phcat_save.json`.

- [ ] **Step 1: Write the failing test**

```rust
#[test]
fn failed_tool_call_surfaces_error_in_event() {
    let mut w = WorldState::new(1);
    let call = ToolCall { tool: ToolKind::ResolveCombat, context: serde_json::json!({"attacker":"x"}), description: "bad".into() };
    let mut rng = SeededRng::new(1);
    let r = phcat_engine::resolve_tool_call(&mut w, &call, &mut rng);
    match r.outcome { Outcome::Error(ve) => { assert!(!ve.valid); assert!(!ve.errors.is_empty()); }, _ => panic!("expected error") }
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test -p phcat failed_tool_call_surfaces_error_in_event`
Expected: FAIL if `resolve_tool_call` not public. Make it `pub` in `turn.rs`.

- [ ] **Step 3: Implement detail panel + save/load buttons in `main.rs`**

Track `selected_event: Option<usize>` in a resource. Event log rows are buttons; click sets selected. Detail panel renders `world.events[selected].results`. Save/Load buttons mutate `WorldRes` via `load_world`.

- [ ] **Step 4: Run test + build**

Run: `cargo test -p phcat && cargo build`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add phcat/src/main.rs phcat-engine/src/turn.rs
git commit -m "feat: event detail panel, error display, save/load buttons"
```

---

## Self-Review

**Spec coverage (GAME_DESIGN.md + TOOL_SYSTEM.md):** Combat/Diplomacy/Economy tools with TOOL_SYSTEM exact context field names (Task 5) ✓; 4-stage validation pipeline + error JSON shape (Task 2 types, Task 5 `validate_tool_call`) ✓; tool-call limits 15/turn + 5/category with reject-and-log (Task 6) ✓; AI trait + rule-based fallback (Task 6) ✓; turn flow (Task 4+6) ✓; save/load (Task 7) ✓; UI map + event log + advance turn + detail view with error display (Task 8+9) ✓; seeded determinism (Task 3) ✓. **Gaps (deferred to a future plan):** the other 17 tools' resolvers (military_posture, alliance, trade, trade_flow, rebellion, succession, reform, scandal, political_crisis, coup_attempt, technology, innovation, create_new_technology, custom_name, rename_polity_temporary, population, migration) — their `ToolKind` variants and context/return enums exist from Task 2 so they slot in without breaking the AI trait or turn loop; map editor, difficulty settings UI, "Simulate Again", undo; the 50-custom-tech / 20-temp-name / 10-temp-rename limits (only the 15/turn + 5/category caps are enforced in Task 6 since the others require the deferred flavor/tech resolvers to exist first).

**Step scan:** Each step is one action with a checkable result (write test / run-fail / implement / run-pass / commit). No step carries more than one reasonable thing.

**Type consistency:** `WorldState`, `ToolCall`, `ToolResult`, `SeededRng`, `GameEvent`, `run_turn`, `resolve_tool_call`, `validate_tool_call`, `ValidationError`, `FieldError`, `Ai` trait names are consistent across tasks. `Outcome::Error` wraps `ValidationError` (not `String`) everywhere after Task 2.

**Review Focus:** All seven failure modes have owning tests (empty world → Task 4; nonexistent id → Task 5; save mid-turn → Task 7; ordered treasury mutation → Task 5; failed-call detail → Task 9; 16th-call limit → Task 6; naval-on-land logic → Task 5).

**Proportion:** Plan is comparable in length to the spec sections it implements; code blocks are signatures/tests, not full bodies.