# Tool Call System — Engine API Reference

This document defines the complete tool call system that the AI uses to interact with the game engine. Each tool has a **qualitative interface** (what the AI provides) and a **deterministic resolution** (what the engine computes).

---

## Tool Call Format

Every tool call follows this structure:

```json
{
  "tool": "<tool_name>",
  "context": {
    "<tool-specific fields>"
  },
  "description": "<human-readable description of what the AI is attempting>"
}
```

The engine validates each tool call against its schema before resolution. Invalid tool calls are rejected with an error message; the AI can retry with corrected parameters.

---

## Tool Categories

Tools are organized into 7 categories:

| Category | Tools | Purpose |
|---|---|---|
| **Military** | `resolve_combat`, `resolve_military_posture` | Combat, troop movements, naval blockades |
| **Diplomacy** | `resolve_diplomacy`, `resolve_alliance`, `resolve_trade` | Relations, alliances, trade agreements |
| **Economy** | `resolve_economy`, `resolve_trade_flow` | Revenue, spending, trade impacts |
| **Internal Affairs** | `resolve_rebellion`, `resolve_succession`, `resolve_reform`, `resolve_scandal`, `resolve_political_crisis`, `resolve_coup_attempt` | Domestic events, split into 6 subcategories |
| **Technology** | `resolve_technology`, `resolve_innovation`, `create_new_technology` | Research progress, tech unlocks, custom tech creation |
| **Flavor** | `create_custom_name`, `rename_polity_temporary` | AI-driven narrative flavor, no engine impact |
| **Population** | `resolve_population`, `resolve_migration` | Demographics, migration, growth |

---

## Military Tools

### resolve_combat

AI proposes a combat engagement. Engine resolves using deterministic simulation.

**AI provides:**
```json
{
  "attacker": "polity_id",
  "defender": "polity_id",
  "region": "region_id",
  "attacker_strength": "weak | moderate | strong | overwhelming",
  "defender_strength": "weak | moderate | strong | overwhelming",
  "terrain_bonus": "none | defensive | offensive | neutral",
  "siege": false,
  "naval": false,
  "air_support": false
}
```

**Engine returns:**
```json
{
  "winner": "polity_id | null",
  "outcome": "decisive_victory | victory | stalemate | retreat | defeat",
  "casualties_attacker": 1234,
  "casualties_defender": 5678,
  "prisoners": 901,
  "territory_changed": true,
  "fortifications_destroyed": 2,
  "turns_to_recover": 3
}
```

**How it works:**
- Engine looks up actual troop numbers, fortifications, terrain modifiers
- Computes: `combat_score = attacker_strength_value * terrain_modifier * morale_factor * equipment_factor`
- Compares scores with randomness (±15%)
- Returns winner, casualties, outcome type

---

### resolve_military_posture

AI proposes troop movements, deployments, or strategic posturing without combat.

**AI provides:**
```json
{
  "polity": "polity_id",
  "action": "deploy | withdraw | reinforce | mobilize | demobilize",
  "from_region": "region_id | null",
  "to_region": "region_id",
  "force_size": "small | medium | large | full",
  "reason": "border_tension | offensive_prep | defensive_posture | internal_security"
}
```

**Engine returns:**
```json
{
  "success": true,
  "units_moved": 12345,
  "supply_cost": 500000,
  "time_taken": 2,
  "defensive_bonus_new_region": 0.15,
  "offensive_bonus_lost_region": -0.10,
  "provokes_response": true,
  "response_polity": "polity_id"
}
```

---

## Diplomacy Tools

### resolve_diplomacy

AI proposes a diplomatic interaction between two polities.

**AI provides:**
```json
{
  "from": "polity_id",
  "to": "polity_id",
  "action": "demand | offer | threaten | apologize | negotiate | sanction | embargo",
  "demand": "text description of what is being demanded",
  "offer": "text description of what is being offered",
  "leverage": "low | moderate | high | decisive",
  "public": true,
  "ultimatum_days": 0
}
```

**Engine returns:**
```json
{
  "result": "accepted | rejected | counter_offer | ignored",
  "relation_change": -15,
  "new_relation_score": -35,
  "new_relation_status": "tense",
  "terms": "text of the counter-offer or reason",
  "domestic_unrest": 5,
  "alliance_impact": "none | positive | negative"
}
```

**How it works:**
- Engine checks: current relation score, military balance, historical ties, government type
- Computes: acceptance probability = base + relation_score * 0.5 + leverage_bonus + random(±20%)
- Returns result + relation score change

---

### resolve_alliance

AI proposes forming, strengthening, or dissolving an alliance.

**AI provides:**
```json
{
  "polities": ["polity_id", "polity_id", ...],
  "action": "form | strengthen | weaken | dissolve",
  "purpose": "mutual_defense | economic | anti_hegemon | cultural | ad_hoc",
  "commitment": "loose | moderate | tight | military_pact"
}
```

**Engine returns:**
```json
{
  "success": true,
  "alliance_id": "alliance_001",
  "members": ["polity_id", ...],
  "stability": 0.75,
  "mutual_defense_triggered": false,
  "dissolution_risk": 0.10
}
```

---

### resolve_trade

AI proposes a trade agreement or economic interaction.

**AI provides:**
```json
{
  "from": "polity_id",
  "to": "polity_id",
  "action": "propose_trade | accept_trade | terminate_trade | impose_tariffs",
  "goods": "resources | manufactured | agricultural | technology | mixed",
  "volume": "minimal | moderate | substantial | exclusive",
  "tariff_rate": 0.10
}
```

**Engine returns:**
```json
{
  "success": true,
  "trade_volume": 2500000000,
  "revenue_from": 125000000,
  "revenue_to": 125000000,
  "duration": 12,
  "dependency_risk": 0.20,
  "domestic_industry_impact": "negative | neutral | positive"
}
```

---

## Economy Tools

### resolve_economy

AI proposes an economic event or policy change.

**AI provides:**
```json
{
  "polity": "polity_id",
  "event": "war_spending | trade_boom | famine | tax_reform | infrastructure | subsidy | austerity | stimulus",
  "impact": "minor | moderate | significant | catastrophic",
  "direction": "positive | negative | mixed",
  "duration": "short | medium | long | permanent"
}
```

**Engine returns:**
```json
{
  "revenue_change": -1500000000,
  "treasury_impact": -4500000000,
  "duration_turns": 6,
  "secondary_effects": ["unemployment_rises", "public_services_deteriorate"],
  "stability_impact": -3,
  "growth_impact": -0.5
}
```

---

### resolve_trade_flow

AI proposes changes to trade routes or economic blockades.

**AI provides:**
```json
{
  "blockader": "polity_id",
  "blockaded": "polity_id",
  "region": "region_id",
  "action": "impose_blockade | lift_blockade | raid_trade | protect_convoys",
  "naval_strength": "weak | moderate | strong | dominant"
}
```

**Engine returns:**
```json
{
  "success": true,
  "trade_disrupted": 800000000,
  "blockader_cost": 50000000,
  "blockaded_loss": 400000000,
  "naval_battles": 2,
  "naval_losses_blockader": 3,
  "naval_losses_blockaded": 7,
  "duration": 4
}
```

---

## Internal Affairs Tools

Internal affairs is split into **6 subcategories**, each with its own tool. This gives the AI granular control over domestic events and gives the player detailed investigation options.

### resolve_rebellion

AI proposes a rebellion or uprising within a polity.

**AI provides:**
```json
{
  "polity": "polity_id",
  "region": "region_id",
  "rebels": "ethnic_minority | separatist | ideological | economic_discontent | religious",
  "strength": "minor | moderate | significant | major",
  "external_support": "none | limited | substantial | full",
  "leader": "text description of rebel leader",
  "demands": "text description of rebel demands"
}
```

**Engine returns:**
```json
{
  "suppressed": true,
  "government_victory": true,
  "casualties_civilians": 1200,
  "casualties_military": 450,
  "stability_impact": -8,
  "international_reaction": "condemnation | neutral | support",
  "duration": 3,
  "root_cause_addressed": false,
  "risk_of_recurrence": 0.60
}
```

---

### resolve_succession

AI proposes a succession event (death, abdication, or transfer of power).

**AI provides:**
```json
{
  "polity": "polity_id",
  "type": "death | abdication | assassination | coup_soft | transfer",
  "successor": "text description of successor",
  "legitimacy": "clear | contested | disputed | unclear",
  "heir_quality": "capable | mediocre | incompetent | child | outsider"
}
```

**Engine returns:**
```json
{
  "success": true,
  "new_leader": "text",
  "stability_impact": -5,
  "government_continuity": true,
  "power_shift": "none | moderate | significant",
  "policy_changes": ["tax_increase", "foreign_policy_shift"],
  "duration": 2,
  "risk_of_instability": 0.30
}
```

---

### resolve_reform

AI proposes a domestic reform or policy change.

**AI provides:**
```json
{
  "polity": "polity_id",
  "area": "political | economic | social | military | educational | religious",
  "direction": "liberalize | centralize | modernize | traditionalize | secularize",
  "ambition": "minimal | moderate | radical | revolutionary",
  "resistance": "low | moderate | high | violent"
}
```

**Engine returns:**
```json
{
  "implemented": true,
  "stability_impact": -2,
  "efficiency_gain": 0.10,
  "public_approval_change": 5,
  "elite_reaction": "supportive | neutral | hostile",
  "implementation_time": 4,
  "unintended_consequences": ["corruption_rises", "regional_tensions"],
  "long_term_benefit": 0.15
}
```

---

### resolve_scandal

AI proposes a scandal or corruption event.

**AI provides:**
```json
{
  "polity": "polity_id",
  "type": "corruption | sexual | financial | military_failure | diplomatic_embarrassment | environmental_disaster",
  "severity": "minor | moderate | major | catastrophic",
  "involved": "leader | minister | general | institution | public_figure",
  "exposure": "media | whistleblower | opposition | foreign_leak | accident"
}
```

**Engine returns:**
```json
{
  "resignations": 2,
  "arrests": 0,
  "stability_impact": -4,
  "public_approval_change": -8,
  "media_coverage": "limited | widespread | international",
  "political_careers_ended": 1,
  "reform_triggered": true,
  "duration": 2
}
```

---

### resolve_political_crisis

AI proposes a political crisis (constitutional, parliamentary, or institutional).

**AI provides:**
```json
{
  "polity": "polity_id",
  "type": "constitutional | parliamentary | judicial | executive_legislative | federal_central",
  "trigger": "election_dispute | budget_deadlock | court_ruling | veto | impeachment",
  "intensity": "low | moderate | high | critical",
  "institutional_strength": "strong | moderate | weak | fragile"
}
```

**Engine returns:**
```json
{
  "resolved": true,
  "resolution_method": "compromise | court_ruling | election | force | negotiation",
  "stability_impact": -6,
  "government_survived": true,
  "power_balance_shift": "executive_weakened | legislature_strengthened | court_asserted",
  "duration": 3,
  "precedent_set": "text description of precedent"
}
```

---

### resolve_coup_attempt

AI proposes a coup d'état or military takeover.

**AI provides:**
```json
{
  "polity": "polity_id",
  "coup_type": "military | palace | popular | foreign-backed | hybrid",
  "plotters": "text description of coup leaders",
  "military_support": "none | partial | majority | full",
  "public_support": "none | limited | moderate | widespread",
  "speed": "quick | gradual | chaotic"
}
```

**Engine returns:**
```json
{
  "success": false,
  "government_survived": true,
  "casualties": 340,
  "stability_impact": -12,
  "military_purges": 5,
  "new_leader": "text | null",
  "regime_change": false,
  "international_response": "condemnation | recognition | sanctions",
  "duration": 6,
  "risk_of_future_coup": 0.40
}
```

---

## Technology Tools

### resolve_technology

AI proposes research progress in an existing technology area.

**AI provides:**
```json
{
  "polity": "polity_id",
  "area": "military | economic | administrative | scientific | medical | agricultural",
  "progress": "slow | steady | rapid | breakthrough",
  "focus": "text description of research focus"
}
```

**Engine returns:**
```json
{
  "research_points": 150,
  "unlock_chance": 0.35,
  "time_to_unlock": 8,
  "existing_tech_bonus": 0.10,
  "spending": 500000000,
  "secondary_benefits": ["education_improves", "attracts_scientists"]
}
```

---

### resolve_innovation

AI proposes an innovation or adoption of existing technology.

**AI provides:**
```json
{
  "polity": "polity_id",
  "technology": "text description of technology being adopted",
  "source": "domestic | foreign | captured | reverse_engineered",
  "adaptation": "direct | modified | improved"
}
```

**Engine returns:**
```json
{
  "adopted": true,
  "military_bonus": 0.05,
  "economic_bonus": 0.03,
  "cost": 200000000,
  "time_to_deploy": 3,
  "countermeasures_possible": true,
  "arms_race_triggered": false
}
```

---

### create_new_technology

AI proposes creating a **new, custom technology** that doesn't exist in the engine's default tech tree. This is a **flavor tool** — it doesn't change engine mechanics, but it adds narrative depth and can be referenced in future events.

**AI provides:**
```json
{
  "polity": "polity_id",
  "name": "text name of the new technology",
  "category": "military | economic | scientific | medical | agricultural | social",
  "description": "text description of what the technology does",
  "impact": "minor | moderate | significant",
  "era_appropriate": true
}
```

**Engine returns:**
```json
{
  "created": true,
  "technology_id": "tech_custom_001",
  "narrative_effect": "The polity develops [technology name], a novel approach to [description].",
  "future_event_modifier": 0.10,
  "historical_significance": "text description of historical impact"
}
```

**How it works:**
- Engine creates a custom technology entry in the world state
- The technology is stored in the event log as a narrative element
- Future AI responses can reference this technology
- The engine does NOT apply mechanical bonuses (that would break balance)
- The technology can be "discovered" by other polities through espionage or trade

**Example:**
```json
{
  "polity": "polity_france",
  "name": "Line Tactics",
  "category": "military",
  "description": "Linear formation warfare with coordinated volley fire",
  "impact": "moderate",
  "era_appropriate": true
}
```

Engine returns:
```json
{
  "created": true,
  "technology_id": "tech_custom_001",
  "narrative_effect": "France develops Line Tactics, a revolutionary approach to infantry warfare emphasizing coordinated volley fire and linear formations.",
  "future_event_modifier": 0.10,
  "historical_significance": "This innovation would become the standard European infantry doctrine for the next century, fundamentally changing the nature of warfare."
}
```

---

## Flavor Tools

These tools add narrative flavor without changing engine mechanics. They make the game feel more alive and personalized.

### create_custom_name

AI proposes a custom name for a region, polity, or event. This is purely narrative — the engine's internal IDs remain unchanged.

**AI provides:**
```json
{
  "target_type": "region | polity | event | battle | treaty",
  "target_id": "region_id | polity_id | event_id",
  "custom_name": "text name to assign",
  "context": "text explaining why this name is appropriate"
}
```

**Engine returns:**
```json
{
  "created": true,
  "display_name": "text name",
  "narrative_effect": "The region is now known as [custom name] in historical records.",
  "temporary": true,
  "expires_after": 12
}
```

**How it works:**
- Engine stores the custom name as a display override
- The name appears in the UI, timeline, and narrative
- The name is temporary (expires after N turns) unless the AI re-applies it
- The engine's internal ID remains unchanged (e.g., `region_flanders` stays `region_flanders`)
- Other polities may use different names for the same region (cultural perspective)

**Example:**
```json
{
  "target_type": "region",
  "target_id": "region_flanders",
  "custom_name": "The Flemish Heartland",
  "context": "France refers to Flanders as the Flemish Heartland, emphasizing its cultural and economic importance."
}
```

---

### rename_polity_temporary

AI proposes a temporary rename for a polity. This reflects how the polity is known during a specific period or context.

**AI provides:**
```json
{
  "polity_id": "polity_id",
  "temporary_name": "text name to use",
  "reason": "text explaining the rename (e.g., revolution, regime change, alias)",
  "duration": "short | medium | long | permanent",
  "perspective": "self | foreign | historical | contemporary"
}
```

**Engine returns:**
```json
{
  "created": true,
  "display_name": "text name",
  "narrative_effect": "The polity is temporarily known as [temporary name].",
  "duration_turns": 6,
  "perspective": "self | foreign | historical | contemporary"
}
```

**How it works:**
- Engine stores the temporary name as a display override
- The name appears in the UI, timeline, and narrative
- The name expires after the specified duration
- The engine's internal ID remains unchanged
- Different perspectives can coexist (e.g., "German Reich" vs "Third Reich" vs "Nazi Germany")

**Example:**
```json
{
  "polity_id": "polity_germany",
  "temporary_name": "The Third Reich",
  "reason": "The Nazi regime rebrands the German state",
  "duration": "long",
  "perspective": "contemporary"
}
```

---

## Population Tools

### resolve_population

AI proposes a population change event.

**AI provides:**
```json
{
  "polity": "polity_id",
  "region": "region_id | null",
  "trend": "growing | stable | declining | collapsing",
  "factors": ["war", "famine", "migration", "plague", "economic_growth"],
  "magnitude": "minor | moderate | significant | catastrophic"
}
```

**Engine returns:**
```json
{
  "population_change": -50000,
  "growth_rate": -0.02,
  "migration_in": 10000,
  "migration_out": 60000,
  "duration": 4,
  "labor_force_impact": -0.05,
  "tax_base_impact": -0.03
}
```

---

### resolve_migration

AI proposes population movement between regions or polities.

**AI provides:**
```json
{
  "from_polity": "polity_id",
  "to_polity": "polity_id",
  "from_region": "region_id | null",
  "to_region": "region_id",
  "type": "refugees | economic | forced | ethnic_return | colonization",
  "volume": "small | moderate | large | mass"
}
```

**Engine returns:**
```json
{
  "migrants": 25000,
  "success_rate": 0.85,
  "arrival_time": 2,
  "origin_impact": -0.02,
  "destination_impact": 0.03,
  "tension_created": true,
  "integration_success": 0.70
}
```

---

## Tool Call Validation

The engine validates every tool call before resolution:

1. **Schema validation** — Does the tool call match the expected format?
2. **ID validation** — Do the polity IDs, region IDs, etc. exist in the world state?
3. **Context validation** — Are the qualitative values valid (e.g., is "weak" a valid strength level)?
4. **Logic validation** — Is the tool call logically consistent (e.g., can't have a naval battle on land)?

Invalid tool calls are rejected with an error message:

```json
{
  "valid": false,
  "errors": [
    {
      "field": "attacker",
      "error": "polity_id 'polity_nonexistent' does not exist in the world state"
    },
    {
      "field": "attacker_strength",
      "error": "invalid value 'extreme'; must be one of: weak, moderate, strong, overwhelming"
    }
  ]
}
```

The AI receives the error and can retry with corrected parameters.

---

## Tool Call Limits

To prevent the AI from overwhelming the engine:

| Limit | Value | Reason |
|---|---|---|
| Max tool calls per turn | 15 | Prevents turn from becoming too complex |
| Max tool calls per category | 5 | Prevents one category from dominating |
| Max custom technologies per game | 50 | Prevents tech tree bloat |
| Max temporary names active | 20 | Prevents UI clutter |
| Max temporary polity renames | 10 | Prevents confusion |

If the AI exceeds these limits, the engine:
1. Accepts the first N tool calls (in order)
2. Rejects the rest with a "limit exceeded" error
3. Logs the rejection for diagnostics

---

## Summary

The tool call system gives the AI **qualitative control** over the game while the engine maintains **deterministic resolution**. The AI provides context and intent; the engine computes outcomes and applies changes. This separation ensures:

- **Fairness** — The engine owns the data and computes outcomes
- **Narrative depth** — The AI provides story and flavor
- **Player agency** — Players can investigate, override, or ignore AI decisions
- **Stability** — The game works without AI; tools have rule-based fallbacks
- **Extensibility** — New tools can be added without changing the core system
