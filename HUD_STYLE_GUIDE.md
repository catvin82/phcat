# Phcat HUD Style Guide — Material 3 (Bevy + egui)

> A practical, token-based style guide for the phcat HUD, implementing
> [Material Design 3](https://m3.material.io/) in Bevy 0.20 + `bevy_egui` 0.43 (egui 0.36).
> The goal: MD3 look and feel with a touch of transparency so the map shows
> through panels.

---

## 1. Why a custom theme (not a crate)

| Crate | Targets | Verdict for phcat |
|---|---|---|
| [`egui-material3`](https://crates.io/crates/egui_material3) | egui 0.26 ✗ | Pre-1.0, GPL-3.0, wrong egui version |
| [`egui_mineral_material`](https://crates.io/crates/egui_mineral_material) | egui 0.37 ✗ | Wrong egui version (project is on 0.36) |
| [`bevy_material_ui`](https://docs.rs/bevy_material_ui) | Bevy 0.17 ✗ | Wrong Bevy version (project is on 0.20) |

**Decision (verified 2026-11-29, re-verified 2026-11-30):** Both M3 crates were evaluated and rejected. `material-egui` targets egui 0.26 (project is on 0.36) and is GPL-3.0; `egui_mineral_material` requires egui 0.37. Neither can be used, so M3 is implemented directly in `phcat/src/hud.rs` via `apply_style`, `md3_frame` (panels) and `md3_frame_dialog` (top bar, settings). Tokens are the MD3 baseline dark scheme (seed `#6750A4`).


---

## 2. Color roles (tokens)

MD3 defines 26+ roles. We use the subset the HUD needs. Each role has a
`base`, `container`, and `on-*` (content) variant.

| Role | Use in phcat | Dark value (baseline) |
|---|---|---|
| `primary` | FAB, primary buttons (Advance Turn) | `#D0BCFF` |
| `on_primary` | Text/icon on primary | `#381E72` |
| `primary_container` | Selected chips, active nav | `#4F378B` |
| `on_primary_container` | Text on primary container | `#EADDFF` |
| `secondary` | Secondary buttons, less emphasis | `#CCC2DC` |
| `secondary_container` | Filter chips, badges | `#4A4458` |
| `tertiary` | Accent (notifications, links) | `#EFB8C8` |
| `tertiary_container` | Tertiary badges | `#633B48` |
| `error` | Destructive actions, errors | `#F2B8B5` |
| `error_container` | Error banners | `#8C1D18` |
| `surface` | App background (dimmed) | `#141218` @ 85% |
| `on_surface` | Primary text | `#E6E0E9` |
| `on_surface_variant` | Secondary text, labels | `#CAC4D0` |
| `surface_container_lowest` | Dialog/window base | `#0F0D13` @ 92% |
| `surface_container_low` | Cards | `#1D1B20` @ 90% |
| `surface_container` | Default panel | `#211F26` @ 88% |
| `surface_container_high` | Hovered panels | `#2B2930` @ 88% |
| `surface_container_highest` | Pressed panels | `#36343B` @ 88% |
| `outline` | Borders, dividers | `#938F99` |
| `outline_variant` | Subtle borders | `#49454F` |
| `scrim` | Modal backdrop | `#000000` @ 60% |
| `shadow` | Elevation shadow | `#000000` @ 50% |

### Transparency policy

The user wants "a little bit of transparency." Apply alpha to **surface
containers only** (not text/icons):

- `surface` (app bg): **85%** — map faintly visible behind everything.
- `surface_container*`: **88–92%** — panels readable but not opaque.
- `scrim`: **60%** — modal focus without fully hiding the map.
- Text, icons, borders: **100%** (always crisp).

In egui, set `Color32` with the alpha baked in (egui brushes do not support separate alpha):
```rust
Color32::from_rgba_premultiplied(r, g, b, 220) // ~86%
```

---

## 3. Typography (MD3 type scale)

MD3 uses a 5-category scale. Map to egui `FontId`:

| Token | Size (sp) | Weight | egui |
|---|---|---|---|
| `display_large` | 57 | 400 | `FontId::proportional(57.0)` |
| `headline_large` | 32 | 400 | `FontId::proportional(32.0)` |
| `headline_medium` | 28 | 400 | `FontId::proportional(28.0)` |
| `title_large` | 22 | 400 | `FontId::proportional(22.0)` |
| `title_medium` | 16 | 500 | `FontId::proportional(16.0)` |
| `body_large` | 16 | 400 | `FontId::proportional(16.0)` |
| `body_medium` | 14 | 400 | `FontId::proportional(14.0)` |
| `label_large` | 14 | 500 | `FontId::proportional(14.0)` |
| `label_small` | 11 | 500 | `FontId::proportional(11.0)` |

**phcat defaults (verified):** top bar title = `title_medium` (16sp), panel headings = `title_large` (22sp), body = `body_medium` (14sp), labels = `label_small` (11sp). Implemented in `hud::type_scale` and applied in `apply_style` via `Style::text_styles`.


Font: **Roboto** is the MD3 default; egui's built-in is fine for now. If we
add `egui-material3`'s `setup_google_fonts(Some("Roboto"))` later, swap.

---

## 4. Shape (corner radii)

MD3 shape scale:

| Token | Radius | Use |
|---|---|---|
| `none` | 0 | Dividers |
| `extra_small` | 4 | Chips, tooltips |
| `small` | 8 | Buttons, text fields |
| `medium` | 12 | Cards |
| `large` | 16 | Dialogs, sheets |
| `extra_large` | 28 | FAB |

In egui: `style.visuals.widgets.inactive.corner_radius = CornerRadius::same(8)`.

**phcat (verified):** windows/panels = `medium` (12dp), buttons = `small` (8dp), dialogs = `large` (16dp), chips/banners = `extra_small` (4dp). Implemented in `hud::shape` and applied in `apply_style`, `md3_frame`, `md3_frame_dialog`. egui 0.36 names this field `corner_radius` (not `rounding`) and the type `CornerRadius` (not `Rounding`).


---

## 5. Elevation & state layers

MD3 expresses elevation via **surface tint + shadow**, and interaction
states via **state layers** (an overlay of `on_surface` at low alpha):

| State | Layer opacity |
|---|---|
| hover | 8% |
| focus | 10% |
| pressed | 10% |
| dragged | 16% |

In egui, `WidgetVisuals` per state handles this — set `bg_fill` to the
container color and let egui's `expansion` + `bg_stroke` show state. For
custom state layers, blend `on_surface` at the opacities above.

**phcat (verified):** Panels use `surface_container` with a 1px `outline_variant` border and `Shadow(offset=[0,2], blur=8, spread=0, color=#00000080)`. Dialogs (top bar, settings) use `surface_container_lowest` with `Shadow(offset=[0,4], blur=12, spread=0, color=#00000080)`. State layers use `WidgetVisuals.expansion` (hover 2dp, pressed 2dp) plus `bg_fill` overrides: hover = `surface_container_high`, pressed = `primary_container`.


---

## 6. Spacing (4dp grid)

MD3 uses a 4dp base grid. In egui (1 unit ≈ 1dp at 1× DPI):

| Token | Value | Use |
|---|---|---|
| `space_extra_small` | 4 | Icon-to-label gap |
| `space_small` | 8 | Item spacing within a group |
| `space_medium` | 12 | Group separation |
| `space_large` | 16 | Section padding |
| `space_extra_large` | 24 | Window padding |

**phcat:** `style.spacing.item_spacing = vec2(8.0, 6.0)`, window margin =
`Margin::same(12.0)`.

---

## 7. Component specs

### Top bar
- Height: 48dp. Background: `surface_container_lowest` @ 92%, `large` (16dp) rounding, elevated shadow `offset=[0,4] blur=12 spread=0 color=#00000080`.
- Title: `title_medium` (16sp) `on_surface` left; actions right.
- Primary action (Advance Turn): `primary` bg, `on_primary` label, `small` (8dp) rounding, 8dp padding, 32dp min-height.
- Settings FAB: 40dp diameter, 22pt glyph, `on_surface_variant` on `surface_lowest`.


### Panels / windows (Polities, Event Log, Selected State)
- Background: `surface_container` @ 88%, `medium` rounding, 1px
  `outline_variant` border, shadow.
- Title bar: `title_large` `on_surface`, 16dp padding.
- Scroll area max height: 260dp (Event Log), 200dp (detail).

### Chips / badges
- `secondary_container` bg, `on_secondary_container` label,
  `extra_small` rounding, 4dp vertical / 8dp horizontal padding.

### Buttons (verified)
- **Filled** (primary): `primary` bg, `on_primary` label, `small` (8dp) rounding, 32dp min-height.
- **Tonal**: `secondary_container` / `on_secondary_container`.
- **Outlined**: transparent bg, 1px `outline` border, `primary` label.
- **Text**: transparent, `primary` label.
- FAB (settings gear): 40dp, `surface_lowest` bg, 22pt glyph.
- Rounding from `hud::shape` only.

### FAB (if added)
- `primary_container` bg, `on_primary_container` icon, `extra_large`
  rounding, 56dp diameter, `shadow`.

### Dividers
- 1px, `outline_variant`.

---

## 8. Motion

MD3 motion tokens (durations, easing):

| Token | Duration | Easing |
|---|---|---|
| `short1` | 50ms | standard |
| `short2` | 100ms | standard |
| `medium1` | 250ms | standard |
| `long1` | 450ms | decelerate |

egui doesn't animate windows by default; if we add transitions (panel
open/close), use `emath::lerp` with these durations. For now, motion is
limited to hover/press state layers (instant).

---

## 9. Implementation in phcat (verified)

The theme lives in `phcat/src/hud.rs`:

- `mod m3` - colour role tokens (§2).
- `mod shape` - shape scale + `shape::r()` helper (§4).
- `mod type_scale` - `FontId` constructors per §3 role.
- `apply_style(ctx)` - builds `egui::Style`/`Visuals`/`WidgetVisuals` from the tokens and calls `ctx.set_global_style`. Called once per frame from `ui_system` (cheap; egui dedupes).
- `md3_frame(ctx, opacity)` - panel frame: `surface_container`, 12dp, shadow `[0,2] blur 8`.
- `md3_frame_dialog(ctx, opacity)` - dialog frame: `surface_container_lowest` @ 92%, 16dp, shadow `[0,4] blur 12`.

### egui 0.36 API notes (verified 2026-11-30, these differ from older examples)

- `WidgetVisuals` uses `corner_radius: CornerRadius` (u8), **not** `rounding: Rounding` (f32).
- `CornerRadius::same(u8)`; `Rounding` does not exist at the crate root in 0.36.
- `Visuals.window_corner_radius` (not `window_rounding`).
- `Style::text_styles` is a `BTreeMap<TextStyle, FontId>`; insert with `s.text_styles.insert(...)`.
- `FontId::proportional(size)` for the whole type scale.
- `egui::Window::open(&mut bool)` controls visibility; the window's own x button writes it back.
- `ctx.set_pixels_per_point(scale)` must be called when DPI scale changes, or text is blurry.
- `Context::global_style()` / `set_global_style()` (not `style()` / `set_style()`).
- `Context::egui_is_using_pointer()` (not `is_using_pointer()`).
- `Context::is_pointer_over_egui()` (not `is_pointer_over_area()`).
- `Context::egui_wants_keyboard_input()` (not `wants_keyboard_input()`).
- `Context::content_rect()` (not `screen_rect()`).
- `Frame::corner_radius()` (not `.rounding()`); `Frame::NONE` (not `Frame::none()`).
- `Margin::symmetric(i8, i8)`; `Shadow { offset: [i8; 2], blur: u8, spread: u8, color }`.
- `EventWriter::write()` (not `.send()`); `Query::single()` / `single_mut()` (not `get_single()` / `get_single_mut()`).


---

## 10. Checklist for new HUD elements

- [x] Uses a role from §2 (no raw hex outside the theme)
- [x] Surface alpha in {85, 88, 92}% (no fully opaque panels)
- [x] Text/icon alpha = 100%
- [x] Rounding from §4 (no ad-hoc radii)
- [x] Spacing is a multiple of 4 (§6)
- [x] Type size from §3 (no arbitrary font sizes)
- [x] Interactive elements have hover/press state layers (§5)
- [x] Contrast ≥ 4.5:1 for body text (WCAG AA)

---

## References

- [Material 3 color system](https://m3.material.io/styles/color/system/how-the-system-works)
- [bevy_material_ui MaterialTheme (token reference)](https://docs.rs/bevy_material_ui/0.2.6/bevy_material_ui/theme/struct.MaterialTheme.html)
- [egui-material3 crate](https://crates.io/crates/egui_material3)
- [Material 3 visual design guidelines](https://github.com/lioensky/vcptoolbox/blob/d824df3c02b89028f89226a200d3ffb24d7b9f37/Plugin/SkillBridge/SKILL/android-native-dev/references/visual-design.md)