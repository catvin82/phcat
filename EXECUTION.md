# Execution Order — How to Build This

This document describes the recommended order of work. Each phase builds on the previous one, producing a working increment at every step. The goal is to have something playable as early as possible, then iterate toward fidelity.

---

## Phase 0: Project Setup

**Goal:** Workspace compiles, CI works, conventions are set.

1. Create the Cargo workspace with all 9 crates
2. Set up `Cargo.toml` workspace configuration
3. Choose and pin dependency versions for each crate
4. Configure `clippy`, `rustfmt`, `cargo-audit`
5. Write a README with build instructions
6. Set up the license file (AGPL-3.0)

**Deliverable:** `cargo build` succeeds. All crates compile.

**Why first:** Everything depends on this. No point writing code that doesn't compile.

---

## Phase 1: Core Types + Event System

**Goal:** World state types exist, actions are typed, the event log works.

1. **`ph-core`** — Define all world state types:
   - `RegionId`, `PolityId`, `UnitId`, `EventId` (newtype wrappers, not raw strings)
   - `Region` — geometry reference, name, current owner, tags
   - `Polity` — name, color, relations, tags, structures
   - `Relation` — bilateral score, status, summary
   - `Unit` — type, location, orders
   - `Structure` — type, location, owner
   - `GameDate`, `Color`, `RelationStatus`, `UnitType`, `StructureType`
   - `WorldState` — the top-level container

2. **`ph-events`** — Build the action/event system:
   - Define the `Action` enum with all variants
   - Define the `Event` struct (actions + narrative + metadata)
   - Implement `EventLog` with append, apply, snapshot, undo
   - Implement MessagePack serialization (`rmp-serde`)
   - Implement parallel action grouping
   - Write unit tests for every operation

3. **`ph-sim`** — Basic rule-based simulation:
   - Combat resolution (simple: compare military strength)
   - Economy (simple: income per region)
   - Country tags (rule-based application)
   - Engine tool system skeleton (combat, diplomacy, economy, population, technology, internal affairs)

**Deliverable:** You can create a world state, define actions, apply them to the world, save to disk, load from disk, and undo. No UI yet. The engine tool system has a basic framework ready for AI integration in Phase 5.

**Why this order:** The event system is the heart of the game. Everything else depends on it. Get it right first.

---

## Phase 2: Map Data Pipeline

**Goal:** Real-world map data loads and is usable in the engine.

1. **`ph-map`** — Map data pipeline:
   - Download Natural Earth 10m data (public domain)
   - Parse GeoJSON features into `ph-core` region types
   - Implement PMTiles reader (or start with GeoJSON directly)
   - Implement tile caching (`moka` LRU)
   - Implement projection (Mercator or similar)
   - Parse GADM subdivisions (local-only, not shipped)
   - Parse city data

2. **`ph-core`** — Add geometry types:
   - `Polygon` wrapper around `geo-types::Polygon`
   - `BBox` for region bounding boxes
   - Spatial index for fast region lookup

3. **`ph-app`** — Asset loading:
   - Download/map data at first launch
   - Cache in a local directory
   - Verify checksums

**Deliverable:** The engine can load a real-world map with ~200 regions, each with a name, owner, and geometry.

**Why now:** You need map data before you can render it or edit it. This is the foundation for phases 3 and 4.

---

## Phase 3: Map Renderer

**Goal:** The map renders on screen.

1. **`ph-render`** — wgpu map renderer:
   - Set up wgpu device, swap chain, render pipeline
   - Draw region polygons with owner coloring
   - Draw borders between regions
   - Draw disputed stripes (two colors)
   - Draw city markers
   - Draw unit markers
   - Implement camera: pan, zoom, rotate (3D globe optional)
   - Implement label rendering (text on map)

2. **`ph-render`** — Basemap:
   - Fetch ESRI World Imagery tiles
   - Cache tiles locally
   - Draw tiles as textured quads behind regions
   - Implement terrain/hillshade overlay (optional)

3. **`ph-app`** — Bevy app setup:
   - Initialize wgpu via Bevy
   - Wire up the renderer to the world state
   - Handle window events (resize, close)

**Deliverable:** A window shows a real-world map with colored regions. You can pan and zoom.

**Why now:** This is the first thing that looks like a game. It's motivating and validates the map data pipeline.

---

## Phase 4: Basic UI

**Goal:** The player can interact with the game through a UI.

1. **`ph-ui`** — Core UI:
   - Main menu (new game, load game, settings)
   - Date widget (current date, advance turn button)
   - Toolbar (play/pause, speed controls)
   - Region info panel (click a region, see details)
   - Polity info panel (click a polity, see details)

2. **`ph-ui`** — Game panels:
   - Advisor panel (AI feedback, warnings)
   - Timeline panel (event history)
   - Settings panel (AI config, map settings)
   - Stats panel (economy, military overview)

3. **`ph-app`** — Game loop:
   - Bevy systems for turn advancement
   - ECS event dispatch (`WorldStateChanged`)
   - Save/load integration

**Deliverable:** A playable game loop. You can advance turns, see the map update, click regions, and save/load games.

**Why now:** The game is now technically playable, even without AI. This is a major milestone.

---

## Phase 5: AI Integration

**Goal:** The LLM drives events and diplomacy using the two-layer AI system.

See [GAME_DESIGN.md](GAME_DESIGN.md) for the full two-layer AI architecture, engine tool system, and player interaction flow.

1. **`ph-ai`** — LLM pipeline:
   - Provider abstraction (Ollama, LM Studio, OpenAI-compatible)
   - HTTP client with streaming support
   - Prompt builder (assembles world state + instructions)
   - Response parser (validates JSON against action schema)
   - Retry ladder (tool → JSON schema → JSON object → text)
   - Timeout handling (generation limit, not elapsed time)
   - Error classification and retry by kind
   - Two-layer AI system: main response + detail responses

2. **`ph-ai`** — Prompt design:
   - System prompt (role, rules, output format, tool call schema)
   - World state injection (compact JSON)
   - Task prompts (events, diplomacy, narrative)
   - Few-shot examples (good responses with tool calls)
   - Difficulty scaling (easy = more guidance, hard = less)

3. **`ph-sim`** — Engine tool system:
   - Combat resolution tool (qualitative input → deterministic outcome)
   - Diplomacy resolution tool (leverage assessment → acceptance probability)
   - Economy resolution tool (event type → revenue impact)
   - Population resolution tool (trend → actual numbers)
   - Technology resolution tool (progress level → research progress)
   - Internal affairs resolution tool (severity → stability impact)

4. **`ph-app`** — AI integration:
   - Wire AI into the turn loop (main response + tool resolution)
   - Wire detail AI into the UI (click "View Details" on events)
   - Show AI progress in the UI
   - Handle AI errors gracefully (fallback to rule-based simulation)
   - Allow player to override AI decisions
   - Implement difficulty settings (Casual → Rule-Based)

**Deliverable:** The AI generates events and applies them to the world using the two-layer system. The game is now AI-driven.

**Why now:** The AI is the unique feature. Everything before this was infrastructure. This is where the game becomes interesting.

---

## Phase 6: Map Editor

**Goal:** Players can create and edit custom maps.

1. **`ph-editor`** — Editor tools:
   - Region selection and ownership painting
   - Polity creation and deletion
   - Flag upload and management
   - Tag editing
   - Vertex editing with snapping
   - Polygon boolean ops (sliver detection, border weld)
   - Undo/redo

2. **`ph-editor`** — World generation:
   - Integrate Azgaar Fantasy Map Generator (vendored)
   - Generate custom worlds from noise functions
   - Export to game format

3. **`ph-app`** — Editor integration:
   - Launch editor from main menu
   - Save edited maps as scenarios
   - Import/export scenario files

**Deliverable:** A map editor that can create custom scenarios. Players can design their own worlds.

**Why now:** Editor work is complex and benefits from having a working renderer and world state already in place.

---

## Phase 7: Polish & Optimization

**Goal:** The game is fast, stable, and pleasant to use.

1. **Performance:**
   - Profile and optimize hot paths
   - Implement custom binary serialization if MessagePack is too slow
   - Optimize map rendering (batch draws, LOD)
   - Reduce memory footprint

2. **Stability:**
   - Comprehensive error handling
   - Diagnostics logging
   - Crash recovery
   - Save file validation

3. **UX:**
   - Keyboard shortcuts
   - Tooltips and help
   - Tutorial / onboarding
   - Accessibility (font scaling, colorblind modes)

4. **Content:**
   - Default scenarios (modern day, historical)
   - Flag pack
   - Language packs (i18n)

**Deliverable:** A polished, stable game ready for distribution.

**Why last:** Polish is always last. Get the features working first, then make them good.

---

## Phase 8: Distribution

**Goal:** Players can install and play the game.

1. **Desktop:**
   - Windows installer (NSIS or similar)
   - Code signing (optional but recommended)
   - Auto-update mechanism

2. **Android:**
   - Build with `cargo-apk` or `cross`
   - Google Play submission (if desired)
   - Direct APK download

3. **Documentation:**
   - User guide
   - Scenario creation guide
   - AI configuration guide
   - Contributing guide

4. **Distribution:**
   - GitHub releases
   - Website (optional)
   - Community hub (scenario sharing)

**Deliverable:** Players can download, install, and play the game.

---

## Summary: Phase Dependencies

```
Phase 0 (Setup)
    ↓
Phase 1 (Core + Events) ←─── Phase 6 (Editor) depends on this
    ↓                           ↑
Phase 2 (Map Data) ───────────┘
    ↓
Phase 3 (Renderer)
    ↓
Phase 4 (UI)
    ↓
Phase 5 (AI)
    ↓
Phase 6 (Editor)
    ↓
Phase 7 (Polish)
    ↓
Phase 8 (Distribution)
```

**Key insight:** Phases 1-4 produce a playable game without AI. Phase 5 adds the AI using the two-layer system described in [GAME_DESIGN.md](../GAME_DESIGN.md). Phase 6 adds the editor. This means you can test the core game mechanics before committing to the AI integration, and you can iterate on the editor independently.

**Estimated timeline:** 6-12 months for a playable beta (phases 0-5), 12-18 months for a polished release (phases 0-7). This is a large project — take it one phase at a time.
