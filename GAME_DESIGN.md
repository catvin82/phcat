# Game Design — Core Mechanics and AI Architecture

## Philosophy

The game runs on a **deterministic engine** that owns all data, locations, and rules. The AI does the "moving" — it analyzes the world, proposes changes, and tells the engine what to do. The engine decides whether those changes are valid and applies them.

The game is **AI-driven but not AI-dependent**. Every feature the AI can influence has a rule-based fallback. The AI makes the game feel alive; the rules make it feel fair.

---

## Implementation Status (verified 2026-11-29)

This section tracks what is actually built, so the design above can be read
against reality. It is the only part of this document that is expected to go
stale; update it when a milestone lands.

### Done

- **Map → engine bridge.** The map builds ~250 countries, ~2600 states and
  ~400 regions from Natural Earth data; `phcat/src/world_bridge.rs` converts
  that into the engine's `WorldState` (one `Polity` per country, one `Region`
  per region). Before this, the engine's world had **zero regions**, so every
  tool call failed ID validation and nothing could resolve.
- **Deterministic engine core.** World/polity/region/relation types, seeded
  RNG, JSON save/load with exact round-trip.
- **4-stage tool-call validation** (schema → ID existence → value validity →
  logic consistency) with the `{valid, errors:[{field, error}]}` shape.
- **All 20 resolvers implemented**, matching the "Engine returns" payloads in
  `TOOL_SYSTEM.md`:
  - Military: `resolve_combat`, `resolve_military_posture`
  - Diplomacy: `resolve_diplomacy`, `resolve_alliance`, `resolve_trade`
  - Economy: `resolve_economy`, `resolve_trade_flow`
  - Population: `resolve_population`, `resolve_migration`
  - Technology: `resolve_technology`, `resolve_innovation`, `create_new_technology`
  - Internal affairs (6): `resolve_rebellion`, `resolve_succession`,
    `resolve_reform`, `resolve_scandal`, `resolve_political_crisis`,
    `resolve_coup_attempt`
  - Flavor: `create_custom_name`, `rename_polity_temporary`
- **Turn runner** with the 15-per-turn and 5-per-category limits, rejecting
  excess calls with a `ValidationError` instead of aborting the turn.
- **Rule-based AI** (`RuleBasedAi`) that emits combat + economy calls for
  polities at war (relation < -30), plus `StubAi`.
- **Bevy client:** 5-layer map render, camera, click-select, Material 3 HUD,
  event log with detail panel, Advance Turn, Save/Load, persistent config.
- **Layer 2 detail renderer** (`phcat_engine::render_detail`). Every resolved
  tool call produces a prose narrative from its structured outcome, replacing
  the `{:?}` dump. Errors list every failed field. `summarize()` gives one-line
  tags for the event log list.
- **Config wiring.** `panel_alpha` → panel frame opacity; `show_regions` →
  region overlay visibility. Dead `ui_support.rs` scaffolding removed.

### Not done

- **LLM provider (Layer 1) landed.** `LlmAi` drives turns over an
  OpenAI-compatible endpoint (prompt builder, response parser with
  snake_case↔PascalCase mapping, 3-attempt retry ladder, rule-based fallback),
  selectable via `--ai=llm`. `ScriptedAi` is a deterministic offline stand-in.
  The live endpoint test is user-run on Windows.
- **Layer 2 AI detail** does not exist. The rule-based renderer works; an LLM
  detail response would replace only the narrative step, not the data
  extraction.
- **No undo/snapshot**, no map editor, no units or structures.
- **Difficulty is defined but not yet read by anything.** It is in
  `GameSettings` and the save file; the prompt-scaling behaviour below is
  unimplemented.

### Deliberate deviations from the design

- **Regions are the engine's unit of ownership, and the ~2600 states are
  map-only.** The design says the AI manages regions; states exist purely so
  the map has crisp borders. `State` never enters `WorldState`.
- **Polity ids are `polity_<slug>` while map country ids are
  `country_<slug>`.** Every tool-call example in `TOOL_SYSTEM.md` addresses
  polities as `polity_*`, so the bridge swaps the prefix rather than letting
  `country_*` leak into polity fields. Region ids are `region_<n>` on both
  sides and pass through unchanged, so the debug overlay and the event log
  name the same region.
- **All regions start unowned and all relations start empty.** The map's
  country borders are the *initial* picture only; the engine owns ownership
  from turn 1. `resolve_diplomacy` creates a `Relation` on first contact, so
  an empty relation list is a valid start state rather than missing data.
- **Terrain is a stable hash of the region id**, not real elevation. The
  project ships no elevation raster yet, and determinism matters more than
  realism because the engine replays from a seed.

## The Two-Layer AI System

### Overview

Instead of a single prompt → single response cycle (like Open Historia), the game uses a **multi-prompt, multi-response** architecture:

1. **Main AI response** — generates the story AND makes tool calls for the engine to resolve
2. **Detail AI responses** — optional, triggered when the player wants to investigate a specific outcome

This keeps the main turn fast (the AI doesn't need to compute exact numbers) while giving the player depth when they want it.

See [TOOL_SYSTEM.md](TOOL_SYSTEM.md) for the complete tool call API reference.

### Layer 1: Main AI Response

The main AI response does four things simultaneously:

**A. Story generation** — narrative text describing what happened this turn

**B. Tool calls** — structured requests for the engine to resolve specific mechanics

**C. Flavor generation** — custom names, temporary renames, new technologies for narrative depth

**D. Event framing** — contextual framing that sets up future events and player expectations

```json
{
  "narrative": "France, emboldened by recent victories, turns its attention to the Low Countries...",
  "tool_calls": [
    {
      "tool": "resolve_combat",
      "context": {
        "attacker": "polity_france",
        "defender": "polity_dutch",
        "region": "region_flanders",
        "attacker_strength": "moderate",
        "defender_strength": "weak"
      },
      "description": "French forces invade Flanders"
    },
    {
      "tool": "resolve_diplomacy",
      "context": {
        "from": "polity_france",
        "to": "polity_england",
        "action": "demand",
        "demand": "neutrality in the Low Countries conflict",
        "leverage": "high"
      },
      "description": "France demands English neutrality"
    },
    {
      "tool": "resolve_economy",
      "context": {
        "polity": "polity_france",
        "event": "war_spending",
        "impact": "moderate",
        "direction": "negative"
      },
      "description": "War costs drain the treasury"
    },
    {
      "tool": "create_new_technology",
      "context": {
        "polity": "polity_france",
        "name": "Line Tactics",
        "category": "military",
        "description": "Linear formation warfare with coordinated volley fire",
        "impact": "moderate",
        "era_appropriate": true
      },
      "description": "France develops new infantry tactics"
    },
    {
      "tool": "create_custom_name",
      "context": {
        "target_type": "region",
        "target_id": "region_flanders",
        "custom_name": "The Flemish Heartland",
        "context": "France refers to Flanders as the Flemish Heartland, emphasizing its cultural and economic importance."
      },
      "description": "France gives Flanders a descriptive name"
    }
  ],
  "event_framing": {
    "ongoing_tensions": "The Low Countries conflict will likely escalate in coming turns",
    "player_opportunities": "England may exploit French distraction to advance its own interests",
    "risk_factors": "French treasury strain may limit future military operations"
  }
}
```

The engine receives these tool calls and resolves them using **rule-based simulation** with basic numbers. The AI doesn't compute exact values — it provides qualitative context ("moderate", "weak", "high leverage") and the engine computes the actual outcome.

Flavor tools (create_new_technology, create_custom_name, rename_polity_temporary) do NOT change engine mechanics. They add narrative depth and can be referenced in future events. See [TOOL_SYSTEM.md](TOOL_SYSTEM.md) for details.

### Layer 2: Detail AI Responses

When the player clicks on a resolved event to investigate further, a **detail AI response** is triggered:

```
Player clicks "View Details" on the Flanders combat result
  → Engine sends: resolved outcome + full context + player's question
  → AI responds: detailed narrative + refined numbers + historical flavor
```

Detail AI responses are **categorized by event type**. Each category has a specialized prompt that gives the AI context-specific guidance for generating detailed responses.

#### Combat Detail Response

**Trigger:** Player clicks "View Details" on a combat event

**Engine sends:**
```
Resolved outcome: France wins, 60-40. Dutch forces retreat.
Casualties: French 3,200, Dutch 5,800.
Context: Region Flanders, French strength moderate, Dutch strength weak, terrain defensive.
Player question: "Why did France win?"
```

**AI responds:**
```
"The French army, numbering approximately 45,000 men under Marshal de Luxembourg,
faced the Dutch garrison of roughly 18,000 in the fortified town of Tournai.
Despite the Dutch fortifications, French artillery superiority (82 guns vs 34)
and the garrison's low morale after weeks of siege forced a surrender within
12 days. The French line infantry, trained in coordinated volley fire, broke
through the Dutch pike squares at the Battle of the Scheldt. Casualties:
French ~3,200 (including 800 killed), Dutch ~5,800 (including 2,400 prisoners)."
```

#### Diplomacy Detail Response

**Trigger:** Player clicks "View Details" on a diplomacy event

**Engine sends:**
```
Resolved outcome: Rejected. Relation change: -40 → -45.
Context: France demands English neutrality, leverage high, current relations hostile.
Player question: "Why did England reject the demand?"
```

**AI responds:**
```
"England's rejection was driven by three factors: (1) The current hostile
relationship (-40) made any concession politically impossible for King Charles;
(2) England's naval superiority gave them confidence to ignore French pressure;
(3) The Dutch had already offered England a trade agreement worth £2M annually,
creating an economic incentive to support the Dutch rather than France. The
rejection was announced in a public statement by the English Foreign Secretary,
who described French demands as 'unreasonable and inconsistent with the balance
of power in Europe.' Domestic approval for the rejection was 72%."
```

#### Economy Detail Response

**Trigger:** Player clicks "View Details" on an economy event

**Engine sends:**
```
Resolved outcome: -15B this turn, lasts 3 turns.
Context: China military expenditure, impact moderate_negative.
Player question: "How does this affect China's economy?"
```

**AI responds:**
```
"The increased military spending represents a 12% increase in China's defense
budget, bringing total military expenditure to $230B annually. This is funded
by redirecting funds from infrastructure projects (reduced by $8B) and increasing
corporate taxes on state-owned enterprises (increased by 2%). The short-term
impact is a 0.3% reduction in GDP growth, but the long-term benefit is a 5%
increase in military readiness. The spending is expected to continue for 3 turns
(12 months) before stabilizing at the new higher level."
```

#### Internal Affairs Detail Responses

Internal affairs events are split into **6 subcategories**, each with its own detail response format. This gives the player granular investigation options and lets the AI provide highly specific narrative detail.

##### Rebellion Detail Response

**Trigger:** Player clicks "View Details" on a rebellion event

**Engine sends:**
```
Resolved outcome: Suppressed. Government victory.
Casualties: Civilians 1,200, Military 450.
Context: Ethnic minority rebellion in region X, strength moderate, external support limited.
Player question: "What caused the rebellion?"
```

**AI responds:**
```
"The rebellion was sparked by decades of systemic discrimination against the
Kurdish minority in the region. Key triggers included: (1) The closure of
Kurdish-language schools in 2023, (2) The arrest of 15 Kurdish community
leaders on fabricated charges, (3) The seizure of 3,000 hectares of Kurdish-
owned land for a military base. The rebellion was led by the Kurdish Freedom
Movement (KFM), a guerrilla organization with approximately 5,000 fighters.
External support came from neighboring countries providing weapons and training
to an estimated 500 fighters. The government's response involved deploying
two divisions (15,000 troops) and conducting aerial bombardment of rebel
strongholds. The rebellion was suppressed after 6 months of fighting, but
root causes remain unaddressed, creating a 60% risk of recurrence."
```

##### Succession Detail Response

**Trigger:** Player clicks "View Details" on a succession event

**Engine sends:**
```
Resolved outcome: New leader installed. Stability impact -5.
Context: Death of leader, successor capable, legitimacy clear.
Player question: "Who is the new leader and what are their plans?"
```

**AI responds:**
```
"President X has died at age 78 after a 20-year rule. He is succeeded by
Vice President Y, his chosen successor and political ally for 15 years. Y is
considered capable but lacks X's charisma and international standing. Y's
immediate plans include: (1) Continuation of X's economic reform program,
(2) A softer approach to neighboring countries, (3) Increased spending on
social programs to win public support. Y's approval rating is currently 45%,
down from X's 62% at death. The transition is expected to take 2 turns
(8 months) to stabilize, during which time Y will need to consolidate power
within the ruling party and establish their own authority."
```

##### Reform Detail Response

**Trigger:** Player clicks "View Details" on a reform event

**Engine sends:**
```
Resolved outcome: Implemented. Stability impact -2. Efficiency gain +10%.
Context: Political liberalization, ambition moderate, resistance moderate.
Player question: "What reforms were implemented?"
```

**AI responds:**
```
"The reform package includes: (1) Expansion of parliamentary powers, allowing
the legislature to override executive vetoes with a 60% majority (down from
the previous 75%), (2) Independent judicial appointments, removing the
executive's ability to appoint judges without legislative approval, (3)
Freedom of assembly legislation, legalizing protests with 48-hour notice.
The reforms were passed after 3 months of negotiation between the ruling
party and the opposition. Elite reaction was mixed: moderate reformers
supported the changes, while hardliners threatened to withdraw support.
The reforms are expected to improve government efficiency by 10% over the
next 4 turns, but may increase political instability in the short term as
new power dynamics play out."
```

##### Scandal Detail Response

**Trigger:** Player clicks "View Details" on a scandal event

**Engine sends:**
```
Resolved outcome: 2 resignations, 0 arrests. Stability impact -4.
Context: Financial scandal, severity major, exposure media.
Player question: "What was the scandal about?"
```

**AI responds:**
```
"The scandal involves the Minister of Finance, who was found to have diverted
$50M in public funds to offshore accounts in the Cayman Islands. The funds
were originally allocated for infrastructure projects in rural regions. The
scandal was exposed by an investigative journalist who obtained leaked bank
records showing the transfers. The minister resigned on day 3 of the scandal,
but was not arrested due to lack of prosecutorial evidence linking the funds
to personal enrichment. Two other officials (the Minister's deputy and the
Central Bank governor) also resigned under pressure. Public approval of the
government dropped 8 points to 38%, the lowest in 5 years. The scandal has
triggered calls for a parliamentary inquiry and increased opposition support
in opinion polls."
```

##### Political Crisis Detail Response

**Trigger:** Player clicks "View Details" on a political crisis event

**Engine sends:**
```
Resolved outcome: Resolved by compromise. Stability impact -6.
Context: Constitutional crisis, trigger election dispute, intensity high.
Player question: "How was the crisis resolved?"
```

**AI responds:**
```
"The crisis was triggered when the opposition party challenged the results
of the recent presidential election, alleging widespread voter fraud in 12
of 20 regions. The dispute reached the Constitutional Court, which ruled
5-4 that while irregularities were found, they were not sufficient to
invalidate the election. The ruling party refused to accept the court's
partial validation, leading to mass protests and a parliamentary deadlock.
The crisis was resolved through a compromise agreement: (1) A new election
will be held in 6 months with international observers, (2) Electoral reform
will be implemented to address the identified irregularities, (3) The
opposition will receive 3 cabinet positions in a unity government. The
compromise was brokered by the military, which threatened intervention if
a resolution was not reached within 30 days. The precedent set is that
electoral disputes will be resolved through negotiation rather than court
ruling alone."
```

##### Coup Attempt Detail Response

**Trigger:** Player clicks "View Details" on a coup attempt event

**Engine sends:**
```
Resolved outcome: Failed. Government survived. Casualties 340.
Context: Military coup, partial military support, speed chaotic.
Player question: "What happened during the coup attempt?"
```

**AI responds:**
```
"The coup attempt began at 0300 hours when General Z, commander of the
Northern Military District, ordered three armored brigades to march on the
capital. The coup was chaotic: General Z failed to secure the radio
stations (which broadcast the government's counter-order), and the
presidential guard (5,000 troops) resisted the advance. Fighting lasted
18 hours, with 340 casualties (280 government forces, 60 coup forces).
The coup failed because: (1) Only 40% of the military supported the coup,
(2) The presidential guard remained loyal, (3) International pressure
(US and EU sanctions threats) isolated the coup leaders. General Z was
arrested on day 2 and executed after a summary trial. Five other officers
were purged from the military. The government has since increased military
spending by 15% and arrested 20 suspected coup sympathizers. The risk of
future coup attempts remains at 40%."
```

#### Technology Detail Response

**Trigger:** Player clicks "View Details" on a technology event

**Engine sends:**
```
Resolved outcome: Research points 150, unlock chance 35%.
Context: France military research, progress rapid, focus artillery.
Player question: "What technology is being developed?"
```

**AI responds:**
```
"France is investing heavily in artillery technology, specifically: (1)
Self-propelled howitzers with improved range and accuracy, (2) Precision-
guided munitions for artillery shells, (3) Digital fire control systems
that integrate with drone reconnaissance. The research is being conducted
at the French Army's Weapons Development Center in Vincennes, with a team
of 200 engineers and 50 military advisors. The expected timeline is 8 turns
(32 months) for initial deployment, with full operational capability in
12 turns. If successful, this technology would give France a 10% advantage
in artillery engagements and a 5% advantage in combined arms operations."
```

#### Population Detail Response

**Trigger:** Player clicks "View Details" on a population event

**Engine sends:**
```
Resolved outcome: Population change -50,000. Growth rate -2%.
Context: Plague in region X, magnitude significant.
Player question: "How bad is the plague?"
```

**AI responds:**
```
"The plague outbreak in region X has infected approximately 120,000 people,
with a mortality rate of 40%. This represents 15% of the region's population.
The outbreak began 3 months ago when infected rats arrived on merchant ships
from the east. The government's response has been inadequate: quarantine
measures were implemented too late, and medical supplies are insufficient.
The plague has spread to 3 neighboring regions, though with lower infection
rates (5-8%). The economic impact is severe: trade has collapsed in the
affected region, and unemployment has risen to 35%. The population decline
of 50,000 represents a 2% reduction in the polity's total population, with
long-term labor force and tax base implications."
```

#### Migration Detail Response

**Trigger:** Player clicks "View Details" on a migration event

**Engine sends:**
```
Resolved outcome: 25,000 migrants, success rate 85%.
Context: Refugees from polity X to polity Y, volume large.
Player question: "Where are the refugees going?"
```

**AI responds:**
```
"The 25,000 refugees from polity X are primarily heading to neighboring
polity Y, with smaller numbers going to polity Z (5,000) and polity W
(3,000). The refugees are mostly urban professionals and skilled workers
fleeing the civil war in polity X. They are settling in cities along the
border, with the largest concentration in polity Y's capital (12,000
refugees). The integration success rate is 70%, with most refugees finding
employment within 3 months. However, the influx has created tension with
local populations, who complain about competition for housing and jobs.
Polity Y's government has established refugee camps and is providing
temporary assistance, but long-term integration remains a challenge."
```

#### Trade Detail Response

**Trigger:** Player clicks "View Details" on a trade event

**Engine sends:**
```
Resolved outcome: Trade volume $2.5B, revenue $125M each.
Context: Trade agreement between polity X and Y, volume substantial.
Player question: "What goods are being traded?"
```

**AI responds:**
```
"The trade agreement covers: (1) Polity X exports manufactured goods
(electronics, machinery, vehicles) worth $1.8B annually, (2) Polity Y
exports resources (oil, minerals, agricultural products) worth $1.5B
annually, (3) The remaining $0.7B is services (finance, tourism,
consulting). The agreement eliminates tariffs on 80% of goods, with
the remaining 20% subject to a 5% tariff. The trade has created a
$250M surplus for polity X (exports exceed imports), which is being
used to pay down national debt. Polity Y's domestic industry is
struggling to compete with cheaper manufactured imports, leading to
calls for protectionist policies."
```

#### Alliance Detail Response

**Trigger:** Player clicks "View Details" on an alliance event

**Engine sends:**
```
Resolved outcome: Alliance formed. Stability 75%.
Context: Mutual defense alliance, members 4 polities, commitment tight.
Player question: "What are the terms of the alliance?"
```

**AI responds:**
```
"The alliance includes: (1) Mutual defense clause: an attack on one member
is considered an attack on all, (2) Joint military exercises: quarterly
exercises involving all member states, (3) Intelligence sharing: real-time
intelligence exchange through a joint command center, (4) Economic
cooperation: reduced tariffs on member-to-member trade, (5) Dispute
resolution: arbitration through a joint council before any military action.
The alliance is modeled on NATO's Article 5, but with weaker enforcement
mechanisms. The stability rating of 75% reflects the members' shared
concern about a common threat, but also their differing economic interests
and political systems. The dissolution risk is 10% per turn, primarily
driven by potential disagreements over defense spending commitments."
```

#### Trade Flow / Naval Blockade Detail Response

**Trigger:** Player clicks "View Details" on a trade flow event

**Engine sends:**
```
Resolved outcome: Trade disrupted $800M, naval battles 2.
Context: Blockade by polity X on polity Y, naval strength strong.
Player question: "How effective is the blockade?"
```

**AI responds:**
```
"The blockade is 80% effective, intercepting 80% of polity Y's maritime
trade. Polity X's navy (12 destroyers, 4 submarines) patrols the key
shipping lanes, while polity Y's navy (6 destroyers, 2 submarines) lacks
the strength to break through. Two naval battles have occurred: the first
resulted in the sinking of 1 polity Y merchant vessel and 1 polity X
destroyer; the second was inconclusive. Polity Y has resorted to using
neutral flag vessels to bypass the blockade, but this has reduced trade
volume by an additional 20%. The blockade is costing polity X $50M per
turn in naval operations, while costing polity Y $400M per turn in lost
trade. The blockade is expected to continue for 4 more turns before
polity Y's economy collapses or international pressure forces its lifting."
```

### When Detail AI Runs

| Trigger | Detail AI runs? |
|---|---|
| Main turn completes | No — just the main response |
| Player clicks "View Details" on an event | Yes |
| Player types a question about an event | Yes |
| Player clicks "Simulate Again" on an event | Yes (AI re-resolves with different parameters) |
| Player opens the timeline and expands an event | Yes |
| Player is the active polity and an event affects them | Yes (auto-shows for player-relevant events) |
| Player clicks "Why?" on a resolved outcome | Yes |

---

## Engine Tool System

The engine provides a set of **tools** (mechanics) that the AI can call. Each tool has:

1. **A qualitative interface** — the AI provides context in plain language
2. **A deterministic resolution** — the engine computes the actual outcome
3. **A quantitative result** — the engine returns numbers the AI can use

See [TOOL_SYSTEM.md](TOOL_SYSTEM.md) for the complete tool call API reference.

### Tool Categories

| Category | Tools | Purpose |
|---|---|---|
| **Military** | `resolve_combat`, `resolve_military_posture` | Combat, troop movements, naval blockades |
| **Diplomacy** | `resolve_diplomacy`, `resolve_alliance`, `resolve_trade` | Relations, alliances, trade agreements |
| **Economy** | `resolve_economy`, `resolve_trade_flow` | Revenue, spending, trade impacts |
| **Internal Affairs** | `resolve_rebellion`, `resolve_succession`, `resolve_reform`, `resolve_scandal`, `resolve_political_crisis`, `resolve_coup_attempt` | Domestic events, split into 6 subcategories |
| **Technology** | `resolve_technology`, `resolve_innovation`, `create_new_technology` | Research progress, tech unlocks, custom tech creation |
| **Flavor** | `create_custom_name`, `rename_polity_temporary` | AI-driven narrative flavor, no engine impact |
| **Population** | `resolve_population`, `resolve_migration` | Demographics, migration, growth |

### Combat

```rust
/// AI calls: resolve_combat with qualitative context
/// Engine resolves: deterministic combat simulation
pub enum CombatTool {
    /// AI provides: attacker, defender, region, qualitative strength assessment
    /// Engine returns: winner, casualties, outcome type (decisive/victory/retreat/stalemate)
    ResolveCombat {
        attacker: PolityId,
        defender: PolityId,
        region: RegionId,
        attacker_strength: StrengthLevel,  // weak / moderate / strong / overwhelming
        defender_strength: StrengthLevel,
        terrain_modifier: TerrainBonus,    // from map data
        siege_bonus: Option<SiegeBonus>,   // if attacker has artillery
    },
}

pub enum StrengthLevel {
    Weak,
    Moderate,
    Strong,
    Overwhelming,
}

pub enum CombatOutcome {
    DecisiveVictory { attacker_wins: true, casualties_attacker: u32, casualties_defender: u32 },
    Victory { attacker_wins: true, casualties_attacker: u32, casualties_defender: u32 },
    Stalemate { casualties_attacker: u32, casualties_defender: u32 },
    Retreat { attacker_wins: false, defender_advances: bool },
    Defeat { attacker_wins: false, casualties_attacker: u32, casualties_defender: u32 },
}
```

**How it works:**
- AI says "France has moderate strength, Dutch have weak strength"
- Engine looks up actual troop numbers, terrain, fortifications
- Engine computes: `combat_score = attacker_strength * terrain_modifier * morale_factor`
- Engine returns: winner, casualties, outcome type
- AI can then narrate the result with the actual numbers

### Diplomacy

```rust
pub enum DiplomacyTool {
    /// AI provides: from, to, action, qualitative leverage
    /// Engine returns: result, relation score change, probability
    ResolveDiplomacy {
        from: PolityId,
        to: PolityId,
        action: DiplomaticAction,  // demand, offer, threaten, apologize
        leverage: LeverageLevel,   // low / moderate / high / decisive
        historical_context: Option<String>,
    },
}

pub enum LeverageLevel {
    Low,
    Moderate,
    High,
    Decisive,
}

pub enum DiplomaticResult {
    Accepted { relation_change: i32, reason: String },
    Rejected { relation_change: i32, reason: String },
    CounterOffer { relation_change: i32, terms: String },
    Ignored { relation_change: i32 },
}
```

**How it works:**
- AI says "France demands English neutrality with high leverage"
- Engine checks: current relations, military balance, historical ties, player input
- Engine computes: acceptance probability based on relation score + leverage
- Engine returns: result + relation score change
- AI narrates with the actual numbers

### Economy

```rust
pub enum EconomyTool {
    /// AI provides: polity, event type, qualitative impact
    /// Engine returns: revenue change, treasury impact, duration
    ResolveEconomy {
        polity: PolityId,
        event: EconomicEvent,  // war_spending, trade_boom, famine, tax_reform
        impact: ImpactLevel,   // minor / moderate / significant / catastrophic
        duration: Duration,    // turns the effect lasts
    },
}

pub enum ImpactLevel {
    Minor,
    Moderate,
    Significant,
    Catastrophic,
}
```

**How it works:**
- AI says "war spending has moderate negative impact on France"
- Engine looks up: France's treasury, region count, military size, trade income
- Engine computes: exact revenue change per turn
- Engine returns: treasury delta, duration, any secondary effects

### Population / Growth

```rust
pub enum PopulationTool {
    /// AI provides: polity, region, qualitative trend
    /// Engine returns: population change, growth rate, migration
    ResolvePopulation {
        polity: PolityId,
        region: RegionId,
        trend: PopulationTrend,  // growing / stable / declining / collapsing
        factors: Vec<PopulationFactor>,
    },
}

pub enum PopulationTrend {
    Growing,
    Stable,
    Declining,
    Collapsing,
}
```

### Technology / Innovation

```rust
pub enum TechnologyTool {
    /// AI provides: polity, technology area, qualitative progress
    /// Engine returns: research progress, unlock chance, time to unlock
    ResolveTechnology {
        polity: PolityId,
        area: TechnologyArea,  // military, economic, administrative, scientific
        progress: ProgressLevel,  // slow / steady / rapid / breakthrough
    },
}
```

### Internal Affairs

Internal affairs is split into **6 subcategories**, each with its own tool:

```rust
pub enum InternalAffairsTool {
    /// AI provides: polity, rebellion type, strength, external support
    /// Engine returns: suppressed, casualties, stability impact, recurrence risk
    ResolveRebellion {
        polity: PolityId,
        region: RegionId,
        rebels: RebelType,  // ethnic_minority, separatist, ideological, economic_discontent, religious
        strength: StrengthLevel,
        external_support: SupportLevel,  // none, limited, substantial, full
    },
    /// AI provides: polity, succession type, successor quality, legitimacy
    /// Engine returns: new leader, stability impact, policy changes, instability risk
    ResolveSuccession {
        polity: PolityId,
        type: SuccessionType,  // death, abdication, assassination, coup_soft, transfer
        successor_quality: LeaderQuality,  // capable, mediocre, incompetent, child, outsider
        legitimacy: LegitimacyLevel,  // clear, contested, disputed, unclear
    },
    /// AI provides: polity, reform area, direction, ambition, resistance
    /// Engine returns: implemented, stability impact, efficiency gain, elite reaction
    ResolveReform {
        polity: PolityId,
        area: ReformArea,  // political, economic, social, military, educational, religious
        direction: ReformDirection,  // liberalize, centralize, modernize, traditionalize, secularize
        ambition: AmbitionLevel,  // minimal, moderate, radical, revolutionary
        resistance: ResistanceLevel,  // low, moderate, high, violent
    },
    /// AI provides: polity, scandal type, severity, involved, exposure
    /// Engine returns: resignations, arrests, stability impact, media coverage
    ResolveScandal {
        polity: PolityId,
        type: ScandalType,  // corruption, sexual, financial, military_failure, diplomatic_embarrassment, environmental_disaster
        severity: SeverityLevel,  // minor, moderate, major, catastrophic
        involved: InvolvedLevel,  // leader, minister, general, institution, public_figure
        exposure: ExposureType,  // media, whistleblower, opposition, foreign_leak, accident
    },
    /// AI provides: polity, crisis type, trigger, intensity, institutional strength
    /// Engine returns: resolved, resolution method, stability impact, power balance shift
    ResolvePoliticalCrisis {
        polity: PolityId,
        type: CrisisType,  // constitutional, parliamentary, judicial, executive_legislative, federal_central
        trigger: CrisisTrigger,  // election_dispute, budget_deadlock, court_ruling, veto, impeachment
        intensity: IntensityLevel,  // low, moderate, high, critical
        institutional_strength: InstitutionStrength,  // strong, moderate, weak, fragile
    },
    /// AI provides: polity, coup type, military support, public support, speed
    /// Engine returns: success, casualties, stability impact, regime change, future risk
    ResolveCoupAttempt {
        polity: PolityId,
        type: CoupType,  // military, palace, popular, foreign-backed, hybrid
        military_support: SupportLevel,  // none, partial, majority, full
        public_support: SupportLevel,  // none, limited, moderate, widespread
        speed: SpeedLevel,  // quick, gradual, chaotic
    },
}
```

---

## The Full Turn Flow

```
1. Player clicks "Advance Turn" (or types a text action)
2. Engine serializes world state → compact JSON for AI
3. AI receives prompt + world state
4. AI returns:
   a. Narrative text (story of what happened)
   b. Tool calls (requests for engine to resolve mechanics)
   c. Flavor calls (custom names, temporary renames, new technologies)
   d. Event framing (contextual framing for future events)
5. Engine validates tool calls against schema
6. Engine resolves each tool call using rule-based simulation
7. Engine applies results to world state (deterministic, no cloning)
8. Engine appends Event to log (narrative + resolved outcomes)
9. Engine creates snapshot if needed
10. UI updates via Bevy ECS
11. Player can:
    a. Accept the turn as-is
    b. Click "View Details" on any event → triggers Detail AI
    c. Click "Simulate Again" on any event → re-resolves with different parameters
    d. Type a text action → triggers another AI turn focused on that action
    e. Click "Undo" → reverts the turn
```

### Text Actions

The player can also type free-text actions at any time:

```
Player types: "I want to negotiate a trade agreement with the Dutch"
  → Engine sends: player's polity + text action + world context
  → AI responds: tool call for diplomacy + narrative
  → Engine resolves the diplomacy tool
  → Result applied to world state
```

This is how the player interacts with minor nations, initiates specific actions, and drives the narrative.

---

## Rule-Based Fallbacks

Every AI-influenced feature has a rule-based fallback. The game never breaks if the AI fails.

| Feature | AI Role | Rule-Based Fallback |
|---|---|---|
| Combat | AI proposes who fights where, provides qualitative strength | Engine computes exact outcome from troop numbers, terrain, fortifications |
| Diplomacy | AI proposes negotiations, provides leverage assessment | Engine computes acceptance probability from relation scores, military balance |
| Economy | AI proposes events (war spending, trade boom) | Engine computes exact revenue from region count, trade routes, military size |
| Population | AI proposes trends (growing, collapsing) | Engine computes actual numbers from birth rates, migration, events |
| Technology | AI proposes research focus and progress rate | Engine computes research progress from budget, existing tech, events |
| Internal Affairs | AI proposes events (rebellion, scandal) | Engine computes stability impact from government type, relations, events |
| AI failure | — | Engine uses default simulation: basic combat, automatic diplomacy, no narrative |

### AI Failure Handling

If the AI fails to respond (timeout, error, invalid JSON):

1. **First failure** — engine uses default simulation (basic combat, automatic diplomacy)
2. **Second failure** — engine pauses AI, notifies player, continues with rule-based simulation
3. **Third failure** — engine offers to switch to "fully rule-based" mode for this turn

The game never breaks. The AI is a feature, not a requirement.

---

## Game Features (AI-Driven but Not AI-Dependent)

### Core Mechanics (Always Available)

1. **Region ownership** — paint regions, assign owners, see borders
2. **Polity management** — create, rename, recolor polities
3. **Relation tracking** — view and modify bilateral relations
4. **Unit deployment** — place, move, disband military units
5. **Structure building** — add fortifications, cities, infrastructure
6. **Economy overview** — view income, expenses, treasury for all polities
7. **Military overview** — view troop numbers, strength, deployment
8. **Timeline** — view event history, expand events for details
9. **Save / load** — save games, load saves, undo turns
10. **Map editor** — edit regions, borders, ownership, flags

### AI-Enhanced Features (Work Without AI)

11. **Event generation** — AI generates narrative events; fallback is automatic event generation based on world state changes
12. **Diplomatic suggestions** — AI suggests diplomatic actions; fallback is player-initiated diplomacy
13. **Combat resolution** — AI proposes combat scenarios; fallback is player-initiated combat with engine resolution
14. **Economic events** — AI generates economic events; fallback is automatic events based on economy changes
15. **Historical narrative** — AI provides historical flavor; fallback is engine-generated summaries

### Player-Driven Features (No AI Needed)

16. **Player actions** — player types text actions at any time
17. **Manual diplomacy** — player sets relation scores directly
18. **Manual combat** — player deploys units and initiates combat
19. **Manual economy** — player adjusts tax rates, trade policies
20. **Scenario creation** — player creates custom scenarios with the map editor

---

## Difficulty Settings

The difficulty setting controls how much the AI guides vs. how much the player decides:

| Setting | AI Role | Player Role |
|---|---|---|
| **Casual** | AI handles most events, provides detailed suggestions | Player reviews, accepts/rejects, types occasional actions |
| **Normal** | AI generates events and tool calls, player reviews outcomes | Player investigates details, types actions, overrides AI |
| **Hard** | AI generates events, player must actively engage | Player initiates most actions, AI assists with resolution |
| **Expert** | AI is minimal, engine does most work | Player drives everything, AI provides narrative only |
| **Rule-Based** | AI is disabled | Full control, no AI involvement |

---

## Data Ownership

### Engine Owns (Source of Truth)

- Region geometry and topology
- Region ownership (which polity controls which region)
- Polity data (name, color, relations, tags)
- Unit data (type, location, strength, orders)
- Structure data (type, location, owner)
- Economy data (income, expenses, treasury)
- Military data (troop numbers, fortifications)
- History log (append-only event log)
- Game state (date, round, settings)

### AI Owns (Proposals Only)

- Narrative text (story of what happened)
- Tool call proposals (requests for engine to resolve)
- Qualitative assessments (strength levels, leverage levels)
- Diplomatic suggestions (what to propose, to whom)
- Economic event suggestions (what events to trigger)
- Flavor proposals (custom names, temporary renames, new technologies)

The AI never directly modifies engine data. It proposes; the engine decides.

---

## Example Turn: Modern Day Scenario

### World State (simplified)

```
Date: 2024-01-01, Round: 1
Polities: USA, China, Russia, EU, India, Brazil, ...
Relations: USA-China: -20 (tense), USA-Russia: -40 (hostile), EU-China: -10 (cautious)
USA: treasury $500B, military 1.4M active, 12 carrier groups
China: treasury $300B, military 2.0M active, 3 carrier groups
```

### Main AI Response

```json
{
  "narrative": "The new year begins with heightened tensions in the South China Sea.
    Chinese naval exercises near disputed islands draw US carrier groups to the region.
    Meanwhile, Russia increases pressure on its western border, testing NATO's resolve.",
  "tool_calls": [
    {
      "tool": "resolve_combat",
      "context": {
        "attacker": "polity_china",
        "defender": "polity_usa",
        "region": "region_south_china_sea",
        "attacker_strength": "strong",
        "defender_strength": "strong",
        "description": "Naval standoff in the South China Sea"
      }
    },
    {
      "tool": "resolve_diplomacy",
      "context": {
        "from": "polity_russia",
        "to": "polity_nato",
        "action": "threaten",
        "leverage": "moderate",
        "description": "Russia threatens military response to NATO expansion"
      }
    },
    {
      "tool": "resolve_economy",
      "context": {
        "polity": "polity_china",
        "event": "military_expenditure",
        "impact": "moderate",
        "direction": "negative",
        "description": "China increases military spending due to tensions"
      }
    }
  ]
}
```

### Engine Resolution

```
Combat: South China Sea standoff
  → USA strength: strong (12 carrier groups, regional bases)
  → China strength: strong (regional power, A2/AD systems)
  → Terrain: naval (no land bonus)
  → Result: Stalemate. Both sides maintain positions.
  → Casualties: 0 (no actual combat, just posturing)

Diplomacy: Russia threatens NATO
  → Leverage: moderate (Russia has nuclear deterrent, but conventional weakness)
  → NATO relations with Russia: -40 (hostile)
  → NATO response: Counter-statement, no escalation
  → Result: Rejected. Relation change: -40 → -45

Economy: China military spending
  → Impact: moderate_negative
  → Current treasury: $300B
  → Result: -$15B this turn, lasts 3 turns
```

### Player Interaction

Player clicks "View Details" on the South China Sea event:

```
AI detail response:
  "The USS Gerald R. Ford carrier strike group, accompanied by the
   destroyer USS Decatur, patrolled within 12 nautical miles of the
   Spratly Islands on January 15. Three Chinese Type 055 destroyers
   and two Type 052D destroyers intercepted at a distance of 5 nautical
   miles. Both sides maintained radio contact on international frequencies.
   No weapons were locked on. The standoff lasted 6 hours before both
   forces disengaged. This marks the 4th such incident this quarter."
```

---

## Summary

The two-layer AI system gives you the best of both worlds:

- **Fast turns** — the AI doesn't compute exact numbers, the engine does
- **Deep investigation** — the player can click into any event for AI-generated detail
- **Rule-based fairness** — the engine owns the data and computes outcomes deterministically
- **AI-driven narrative** — the AI provides the story, the engine provides the numbers
- **No AI dependency** — the game works perfectly without the AI
