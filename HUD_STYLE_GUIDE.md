# Phcat HUD Style Guide — Material 3 (Bevy + egui)

> A practical, token-based style guide for the phcat HUD, implementing
> [Material Design 3](https://m3.material.io/) in Bevy 0.15 + `bevy_egui` 0.31.
> The goal: MD3 look and feel with a touch of transparency so the map shows
> through panels.

---

## 1. Why a custom theme (not a crate)

| Crate | Targets | Verdict for phcat |
|---|---|---|
| [`egui-material3`](https://crates.io/crates/egui_material3) | egui 0.31 ✓ | Viable, but pre-1.0 and opinionated; we want transparency control |
| [`egui_mineral_material`](https://crates.io/crates/egui_mineral_material) | egui 0.37 ✗ | Wrong egui version |
| [`bevy_material_ui`](https://docs.rs/bevy_material_ui) | Bevy 0.17 ✗ | Wrong Bevy version (we're on 0.15) |

**Decision:** define our own `MaterialTheme` resource + `apply_md3_style(ctx)`
function. This keeps full control over transparency and avoids version
churn. The token values below are the MD3 baseline (dark scheme, seed
`#6750A4`-style purple) and can be regenerated from any seed via the HCT
algorithm if we later add `material-color-utilities`.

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

In egui, set `Color32` with the alpha baked in:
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

**phcat defaults:** top bar title = `title_medium`, panel headings =
`title_large`, body = `body_medium`, labels/metadata = `label_small`.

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

In egui: `style.visuals.widgets.inactive.rounding = Rounding::same(8.0)`.

**phcat:** windows/panels = `medium` (12), buttons = `small` (8), FAB =
`extra_large` (28).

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

**phcat:** panels get a subtle shadow (`shadow` @ 50%, offset 0, blur 8);
windows use `surface_container` with a 1px `outline_variant` border.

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
- Height: 48dp. Background: `surface_container` @ 88%.
- Title (`title_medium`, `on_surface`) left; actions right.
- Primary action (Advance Turn): `primary` bg, `on_primary` label,
  `small` rounding, 8dp horizontal padding.

### Panels / windows (Polities, Event Log, Selected State)
- Background: `surface_container` @ 88%, `medium` rounding, 1px
  `outline_variant` border, shadow.
- Title bar: `title_large` `on_surface`, 16dp padding.
- Scroll area max height: 260dp (Event Log), 200dp (detail).

### Chips / badges
- `secondary_container` bg, `on_secondary_container` label,
  `extra_small` rounding, 4dp vertical / 8dp horizontal padding.

### Buttons
- **Filled** (primary): `primary` / `on_primary`.
- **Tonal**: `secondary_container` / `on_secondary_container`.
- **Outlined**: transparent bg, 1px `outline` border, `primary` label.
- **Text**: transparent, `primary` label.
- All: `small` rounding, 8dp min height.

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

## 9. Implementation in phcat

```rust
// material.rs
use bevy_egui::egui::{self, Color32, FontId, Rounding, Vec2, Margin};

#[derive(Clone)]
pub struct MaterialTheme {
    pub primary: Color32,
    pub on_primary: Color32,
    pub primary_container: Color32,
    pub on_primary_container: Color32,
    pub secondary: Color32,
    pub secondary_container: Color32,
    pub on_secondary_container: Color32,
    pub tertiary: Color32,
    pub error: Color32,
    pub surface: Color32,                  // @ 85%
    pub on_surface: Color32,
    pub on_surface_variant: Color32,
    pub surface_container: Color32,        // @ 88%
    pub surface_container_high: Color32,   // @ 88%
    pub outline: Color32,
    pub outline_variant: Color32,
    pub scrim: Color32,                    // @ 60%
    pub shadow: Color32,                   // @ 50%
}

impl Default for MaterialTheme {
    fn default() -> Self { /* baseline dark values from §2 */ }
}

pub fn apply_md3_style(ctx: &egui::Context, t: &MaterialTheme) {
    let mut s = (*ctx.style()).clone();
    s.spacing.item_spacing = Vec2::new(8.0, 6.0);
    s.spacing.window_margin = Margin::same(12.0);
    s.visuals.dark_mode = true;
    s.visuals.panel_fill = t.surface;
    s.visuals.window_fill = t.surface_container;
    s.visuals.window_stroke = egui::Stroke::new(1.0, t.outline_variant);
    s.visuals.widgets.inactive.rounding = Rounding::same(8.0);
    // ... map remaining roles to widget states ...
    ctx.set_style(s);
}
```

Then in `ui_system`: `apply_md3_style(ctx, &MaterialTheme::default())`
once per frame (cheap; egui dedupes).

---

## 10. Checklist for new HUD elements

- [ ] Uses a role from §2 (no raw hex outside the theme)
- [ ] Surface alpha in {85, 88, 92}% (no fully opaque panels)
- [ ] Text/icon alpha = 100%
- [ ] Rounding from §4 (no ad-hoc radii)
- [ ] Spacing is a multiple of 4 (§6)
- [ ] Type size from §3 (no arbitrary font sizes)
- [ ] Interactive elements have hover/press state layers (§5)
- [ ] Contrast ≥ 4.5:1 for body text (WCAG AA)

---

## References

- [Material 3 color system](https://m3.material.io/styles/color/system/how-the-system-works)
- [bevy_material_ui MaterialTheme (token reference)](https://docs.rs/bevy_material_ui/0.2.6/bevy_material_ui/theme/struct.MaterialTheme.html)
- [egui-material3 crate](https://crates.io/crates/egui_material3)
- [Material 3 visual design guidelines](https://github.com/lioensky/vcptoolbox/blob/d824df3c02b89028f89226a200d3ffb24d7b9f37/Plugin/SkillBridge/SKILL/android-native-dev/references/visual-design.md)