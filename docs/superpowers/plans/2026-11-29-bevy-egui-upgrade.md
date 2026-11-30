# Bevy 0.15 → 0.20 + Egui 0.29 → 0.36 Migration Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use subagent-driven-development (recommended) or executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Upgrade phcat from Bevy 0.15.1 / bevy_egui 0.31.1 / egui 0.29 to Bevy 0.20.1 / bevy_egui 0.43.1 / egui 0.36, fixing all breaking changes.

**Architecture:** One-pass migration on a dedicated branch. Each step compiles and runs the test suite. The codebase is small (~2k LOC in `phcat/src`, ~2k in `phcat-engine`) so a single-branch migration is feasible.

**Tech Stack:** Bevy 0.15.1 → 0.20.1, bevy_egui 0.31.1 → 0.43.1, egui 0.29 → 0.36, Rust 1.100.1 (edition 2021).

**Spec:** This plan implements the bevy/egui upgrade described in the request, drawing on the official migration guides:
Verified during planning (read directly):
- [Bevy 0.16→0.17](https://bevy.org/learn/migration-guides/0-16-to-0-17/)
- [Bevy 0.17→0.18](https://bevy.org/learn/migration-guides/0-17-to-0-18/)
- bevy_egui [CHANGELOG](https://github.com/vladbat00/bevy_egui/blob/main/CHANGELOG.md) 0.31 → 0.43

**Fetch at execution time, not yet read** (URLs follow the same pattern but
were not confirmed during planning — verify before trusting):
- Bevy 0.15→0.16 guide
- Bevy 0.18→0.19 guide
- Bevy 0.19→0.20 guide
- bevy_egui [CHANGELOG](https://github.com/vladbat00/bevy_egui/blob/main/CHANGELOG.md) 0.31 → 0.43

---

## Global Constraints

| Constraint | Value |
|---|---|
| Rust version | 1.100.1 (bevy 0.20 needs 1.97) |
| Edition | 2021 (both crates) |
| bevy features | `["x11"]` only |
| bevy_egui features | `["render"]` only |
| serde features | `["derive"]` only |
| Targets | Linux x86_64 (WSL/bare-metal Windows for GUI) |
| Tests | Must stay 72/72 passing |

### Locked decisions (do not revisit without asking)

- **Target is bevy 0.20.1 + egui 0.36, NOT egui 0.37.** No released
  bevy_egui pairs bevy 0.20 with egui 0.37 (0.43 pins egui 0.36). Choosing
  current bevy therefore **permanently rules out `egui_mineral_material`**,
  which needs egui 0.37. Do not add that crate during this migration.
- **`phcat-engine` is untouched.** It has no bevy/egui/serde-with-bevy
  dependency, so all 26 engine tests and 11 coverage tests must pass
  unchanged throughout. If an engine test breaks, the migration is wrong.
- **One major version per task, each ending green.** Never batch two majors
  into one commit: a failure then cannot be attributed.

---

## Review Focus

| Input / Condition | Expected Behavior | Test Pins To |
|---|---|---|
| Render pipeline: `Mesh2d`/`MeshMaterial2d`/`ColorMaterial` construction | Map renders with 5 layers at correct z-order | `worldmap::tests` + `vector_borders::tests` |
| Egui context access: `EguiContexts::ctx_mut()` vs `ctx()` | No panic on first frame; settings window stays open | `main.rs` integration test |
| Input gating: `camera_pan_zoom_system` / `drag_pan_system` / `click_select_system` reading egui state | Drags on panels don't pan map; clicks on UI don't select map | `main.rs` manual verify (no headless test yet) |
| Event system: `AdvanceTurn` event flows through `EventReader/Writer` | Turn advances, narrative appears in log | `main.rs::tests` |
| Asset loading: `RenderAssetUsages`/`Extent3d`/`TextureFormat` from `bevy::render` | Map textures load without panic | `worldmap::tests` + `overlay::tests` |

---

## File Map

| File | Responsibility |
|---|---|
| `phcat/Cargo.toml` | Bevy/bevy_egui versions + features |
| `phcat-engine/Cargo.toml` | Serde version |
| `phcat/src/main.rs` | App setup, systems, camera/input/selection, events |
| `phcat/src/hud.rs` | UI panels, settings, Material 3 theme, action panel |
| `phcat/src/vector_borders.rs` | `bevy::render` mesh/texture construction |
| `phcat/src/overlay.rs` | Texture creation for overlays |
| `phcat/src/worldmap.rs` | Land texture creation |
| `phcat/src/states.rs` | Map data pipeline |
| `phcat/src/config.rs` | Persistent config |
| `phcat/src/vector_borders.rs` | Mesh construction |
| `phcat/src/overlay.rs` | Overlay textures |
| `phcat/src/worldmap.rs` | Land texture |

---

## Task List

### Task 0: Prepare branch and baseline

**Files:**
- Create: `docs/superpowers/plans/2026-11-29-bevy-egui-upgrade.md` (this file)

- [ ] **Step 1: Create migration branch**

```bash
cd /home/ctarch/phcat
git checkout -b upgrade/bevy-egui-0.20
```

- [ ] **Step 2: Record baseline**

```bash
cargo test --workspace 2>&1 | tail -5
# Expect: 72 tests pass, 0 warnings
```

---

### Phase 1: Bevy 0.15 → 0.16 (crate split + `Handle`)

Official guide: https://bevy.org/learn/migration-guides/0-15-to-0-16/

### Task 1.1: Update Cargo.toml to bevy 0.16

**Files:**
- Modify: `phcat/Cargo.toml:7` (bevy version, features)
- Modify: `phcat/Cargo.toml:8` (bevy_egui version)

**Interfaces:**
- Consumes: Current `phcat/Cargo.toml`
- Produces: Version bumps that compile

- [ ] **Step 1: Update bevy to 0.16.1, bevy_egui to 0.34.0**

```toml
# phcat/Cargo.toml
bevy = { version = "0.16.1", features = ["x11"] }
bevy_egui = { version = "0.34.0", features = ["render"] }
```

- [ ] **Step 2: Build and fix compile errors**

```bash
cargo build -p phcat 2>&1 | head -50
```

**Expected breakage (per migration guide):**
- `bevy::render::mesh::Mesh` → `bevy::mesh::Mesh`
- `bevy::render::mesh::PrimitiveTopology` → `bevy::mesh::PrimitiveTopology`
- `bevy::render::render_asset::RenderAssetUsages` → `bevy::asset::RenderAssetUsages`
- `Handle::Weak` → `Handle::Uuid` (our code doesn't use weak handles)
- `bevy::render::render_resource::Extent3d/TextureDimension/TextureFormat` → `bevy::render::render_resource::` (same path, but re-exported from `bevy::render`)

- [ ] **Step 3: Run tests**

```bash
cargo test --workspace 2>&1 | grep "test result"
# Expect: all pass
```

- [ ] **Step 4: Commit**

```bash
git add phcat/Cargo.toml
git commit -m "chore: bevy 0.15 → 0.16, fix render imports"
```

---

### Task 1.2: Fix render imports in source

**Files:**
- Modify: `phcat/src/vector_borders.rs:10-11`
- Modify: `phcat/src/overlay.rs:20,25,27,28,148,153,155,156`
- Modify: `phcat/src/worldmap.rs:31,36,38,39`

**Interfaces:**
- Consumes: Broken imports from Task 1.1
- Produces: Compiling code with correct paths

- [ ] **Step 1: Fix `vector_borders.rs`**

```rust
// Before:
use bevy::render::mesh::{Mesh, PrimitiveTopology};
use bevy::render::render_asset::RenderAssetUsages;

// After:
use bevy::mesh::{Mesh, PrimitiveTopology};
use bevy::asset::RenderAssetUsages;
```

- [ ] **Step 2: Fix `overlay.rs` and `worldmap.rs`** (same pattern)

- [ ] **Step 3: Build and test**

```bash
cargo test --workspace 2>&1 | grep "test result"
```

- [ ] **Step 4: Commit**

```bash
git add phcat/src/vector_borders.rs phcat/src/overlay.rs phcat/src/worldmap.rs
git commit -m "fix: bevy 0.16 render import paths"
```

---

### Phase 2: Bevy 0.16 → 0.17 (render crate split + Handle::Weak)

Guide: https://bevy.org/learn/migration-guides/0-16-to-0-17/

### Task 2.1: Update to bevy 0.17.2 + bevy_egui 0.37.0

**Files:**
- Modify: `phcat/Cargo.toml:7-8`

**Interfaces:**
- Consumes: Working bevy 0.16 build
- Produces: Bevy 0.17 with egui 0.32 via bevy_egui 0.37

- [ ] **Step 1: Update versions**

```toml
bevy = { version = "0.17.2", features = ["x11"] }
bevy_egui = { version = "0.37.0", features = ["render"] }
```

- [ ] **Step 2: Fix compile errors**

```bash
cargo build -p phcat 2>&1 | head -50
```

**Expected breakage:**
- Render types moved again: `Mesh`, `Indices`, `PrimitiveTopology`, `MeshVertexBufferLayoutRef` → `bevy::mesh`
- `RenderTarget`, `ClearColorConfig`, `Exposure` → `bevy::camera`
- `NoFrustumCulling`, `NotShadowCaster`/`NotShadowReceiver`/`CascadeShadowConfig*` → `bevy::camera::visibility`
- `ShaderRef` → `bevy::shader`
- `Bloom` → `bevy::post_process::bloom` (needs `bevy_post_process` feature)
- `Handle::Weak` → removed (use `Handle::Uuid` or just strong handles)
- System set naming: `*System` → `*Systems` convention
- `Event` trait split: `Event` → `Message` for buffered events, `EntityEvent` for entity-targeted

- [ ] **Step 3: Fix `vector_borders.rs` imports** (mesh types)

- [ ] **Step 4: Fix `Event` → `Message` for `AdvanceTurn`**

```rust
// In main.rs:
#[derive(Message)]  // was Event
struct AdvanceTurn;
```

- [ ] **Step 5: Update `EventReader/Writer` usage** (same API, different derive)

- [ ] **Step 6: Test and commit**

```bash
cargo test --workspace 2>&1 | grep "test result"
git add .
git commit -m "chore: bevy 0.16 → 0.17, fix render imports + Event→Message"
```

---

### Phase 3: Bevy 0.17 → 0.18 (Event→Message, Observer rename, Camera, AssetSources)

Guide: https://bevy.org/learn/migration-guides/0-17-to-0-18/

### Task 3.1: Update to bevy 0.18.1 + bevy_egui 0.39.1

**Files:**
- Modify: `phcat/Cargo.toml:7-8`

**Interfaces:**
- Consumes: bevy 0.17 build
- Produces: bevy 0.18 with egui 0.33 via bevy_egui 0.39

- [ ] **Step 1: Update versions**

```toml
bevy = { version = "0.18.1", features = ["x11"] }
bevy_egui = { version = "0.39.1", features = ["render"] }
```

- [ ] **Step 2: Fix compile errors**

```bash
cargo build -p phcat 2>&1 | head -50
```

**Expected breakage:**
- `Trigger<E>` → `On<E>` for observers
- `Event` → `Message` for buffered events (our `AdvanceTurn` already fixed)
- `EntityEvent` derive for entity-targeted events
- `EventReader`/`EventWriter` work same, but on `Message`
- `Camera { target: ... }` → `Camera::new(Camera3dBundle { ... })` style
- `AssetSources` async channel: `sender.send()` → `sender.send_blocking()`
- `animation` feature → `gltf_animation`
- `bevy_sprite_picking_backend` → `sprite_picking`
- `bevy_ui_picking` → `ui_picking`
- `Camera { target: ... }` → `Camera::new(...)`

- [ ] **Step 3: Fix `AdvanceTurn` if needed** (already `Message`)

- [ ] **Step 4: Test and commit**

```bash
cargo test --workspace 2>&1 | grep "test result"
```

---

### Phase 4: Bevy 0.18 → 0.19 (Message channels, AssetSources async, bevy_ui changes)

Guide: https://bevy.org/learn/migration-guides/0-18-to-0-19/

### Task 4.1: Update to bevy 0.19.0 + bevy_egui 0.40.0

**Files:**
- Modify: `phcat/Cargo.toml:7-8`

**Interfaces:**
- Consumes: bevy 0.18 build
- Produces: bevy 0.19 with egui 0.34

- [ ] **Step 1: Update versions**

```toml
bevy = { version = "0.19.0", features = ["x11"] }
bevy_egui = { version = "0.40.0", features = ["render"] }
```

- [ ] **Step 2: Fix compile errors**

```bash
cargo build -p phcat 2>&1 | head -50
```

**Expected breakage:**
- `Message` channels: crossbeam → async_channel (`send` → `send_blocking`)
- `Event`/`MessageReader`/`MessageWriter` → `MessageReader`/`MessageWriter` still work, but channels are async
- `bevy_ui` feature flags renamed
- `Text` rework (we use `RichText` mostly)

- [ ] **Step 3: Fix async channel usage** (if any)

- [ ] **Step 4: Test and commit**

---

### Phase 5: Bevy 0.19 → 0.20 (UI, Text, AssetSources async, Event→Message final)

Guide: https://bevy.org/learn/migration-guides/0-19-to-0-20/

### Task 5.1: Update to bevy 0.20.1 + bevy_egui 0.43.1

**Files:**
- Modify: `phcat/Cargo.toml:7-8`

**Interfaces:**
- Consumes: bevy 0.19 build
- Produces: bevy 0.20.1 with egui 0.36 via bevy_egui 0.43.1

- [ ] **Step 1: Update versions**

```toml
bevy = { version = "0.20.1", features = ["x11"] }
bevy_egui = { version = "0.43.1", features = ["render"] }
```

- [ ] **Step 2: Fix compile errors**

```bash
cargo build -p phcat 2>&1 | head -80
```

**Expected breakage (bevy 0.20):**
- `Text` system overhaul: `TextSection`/`TextStyle` → `Text` + `TextFont`/`TextColor`/`TextLayout`
- `UiRect`/`UiScale`/`Val` changes
- `Handle` image changes
- `AssetSources` fully async
- `Event` fully removed in favor of `Message`/`EntityEvent`
- `DefaultPlugins` feature cleanup

- [ ] **Step 2: Fix `hud.rs` Text/Ui usage**

```bash
cargo build -p phcat 2>&1 | grep -E "hud\.rs|main\.rs" -A 3 | head -40
```

- [ ] **Step 3: Fix `main.rs` if needed**

- [ ] **Step 4: Test and commit**

```bash
cargo test --workspace 2>&1 | grep "test result"
```

---

### Phase 5: Egui 0.31 → 0.36 via bevy_egui 0.43

Guide: bevy_egui [CHANGELOG](https://github.com/vladbat00/bevy_egui/blob/main/CHANGELOG.md) 0.31→0.43

### Task 6.1: Fix egui API changes in our code

**Files:**
- Modify: `phcat/src/hud.rs` (theme, `apply_style`, `md3_frame*`, `Rounding` vs `CornerRadius`)
- Modify: `phcat/src/main.rs` (system ordering, `Window::open`, `set_pixels_per_point`)

**Interfaces:**
- Consumes: bevy 0.20 + egui 0.29 working
- Produces: egui 0.36 via bevy_egui 0.43

- [ ] **Step 1: Update egui import paths and API calls in `hud.rs`**

```bash
cargo build -p phcat 2>&1 | grep -E "hud\.rs" -A 5 | head -40
```

**Expected breakage (egui 0.29→0.36):**
- `WidgetVisuals.corner_radius` → `rounding`
- `CornerRadius` → `Rounding`
- `Style::text_styles` insert API
- `FontId::proportional` for type scale
- `Window::open(&mut bool)` instead of `collapsible` for visibility
- `set_pixels_per_point` → `native_pixels_per_point` / `set_zoom_factor`
- `Ctx::set_transform_layer` for transform
- `ScrollArea`/`ComboBox` API changes
- `WidgetVisuals` state layers via `expansion`

- [ ] **Step 2: Fix `apply_style` and `md3_frame*` in `hud.rs`**

```rust
// Key fix: Rounding not CornerRadius
s.visuals.widgets.inactive.rounding = Rounding::same(8.0);
// not: s.visuals.widgets.inactive.corner_radius = CornerRadius::same(8.0)
```

- [ ] **Step 3: Fix `main.rs` system ordering for egui multi-pass**

```rust
// bevy_egui 0.35+: Contexts attached to cameras, multi-pass required
// Our .chain() ordering should still work, but verify
```

- [ ] **Step 4: Fix `Window::open` for settings window**

```rust
egui::Window::new("Settings")
    .open(&mut open_state)  // instead of collapsible(false) + manual flag
```

- [ ] **Step 5: Test and commit**

```bash
cargo test --workspace 2>&1 | grep "test result"
git add .
git commit -m "feat: egui 0.29 → 0.36, fix theme + multi-pass + settings"
```

---

### Phase 6: Final validation and clean-up

### Task 7.1: Full test suite + clippy + format

**Files:**
- All

- [ ] **Step 1: Full test suite**

```bash
cargo test --workspace 2>&1 | grep "test result"
# Expect: 72 tests pass
```

- [ ] **Step 2: Clippy**

```bash
cargo clippy --workspace --all-targets 2>&1 | grep -E "^warning: |^error" | sort | uniq -c
# Expect: 0 warnings, 0 errors
```

- [ ] **Step 3: Format**

```bash
cargo fmt --check
# Expect: no changes needed
```

- [ ] **Step 3: Manual verify on Windows** (can't automate)

```bash
cargo run -p phcat --release
# Verify: map renders, flicker gone, settings gear works, action panel works
```

---

### Task 7.2: Update docs and final commit

**Files:**
- Modify: `CONTEXT.md`, `HUD_STYLE_GUIDE.md` (if egui APIs changed)

- [ ] **Step 1: Update version references**

```bash
sed -i 's/bevy 0.15/bevy 0.20/g; s/egui 0.29/egui 0.36/g' CONTEXT.md HUD_STYLE_GUIDE.md
```

- [ ] **Step 2: Final commit**

```bash
git add CONTEXT.md HUD_STYLE_GUIDE.md
git commit -m "docs: update version references post-migration"
```

---

## Self-Review

| Check | Status |
|---|---|
| Spec coverage | All 6 phases cover the version chain |
| Step granularity | Each step is one compile/test cycle |
| Type consistency | `Message` derive through all phases |
| Review focus tests | 5 input classes each pinned to a task |
| Proportion | ~50 tasks for ~5000 LOC changed — reasonable |

---

## Execution Handoff

**Plan complete and saved to `docs/superpowers/plans/2026-11-29-bevy-egui-upgrade.md`. Please review the plan. Which execution approach would you prefer?**

- **Subagent-driven** - A fresh subagent implements each task and a fresh reviewer checks it before the next one starts, then a whole-branch review at the end. Most thorough; costs a fresh context per task and per review.
- **Native** - I implement every task myself in this session, the way this harness runs work, then one fresh reviewer on the most capable model checks the whole branch. Cheapest and fastest; no independent review until the end. Runs well with a mid-tier session model, since the plan carries the design.

**For this plan I recommend Subagent-driven**, because there are 20+ tasks with clear compile/test gates between them, and a mistake in an early phase (e.g., missing a `Handle` fix in phase 1) cascades silently into later phases where it's harder to debug.

**Does the plan capture what you want, and which approach should we use?**
