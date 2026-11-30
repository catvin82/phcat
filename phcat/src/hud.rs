//! HUD elements (Material 3 styled egui windows).
//!
//! All floating menus, the top bar, and the settings page live here to keep
//! `main.rs` focused on app wiring. Each function takes the resources it
//! needs and draws one window/panel.

use bevy::prelude::EventWriter;
use bevy_egui::egui::{self, Color32, FontId, Margin, Rounding, Stroke};

use crate::config::Config;
use crate::states::StateRes;
use crate::{AdvanceTurn, SaveLoadFlags, SelectedEvent, SelectedRegion, SelectedState, WorldRes};

/// Material 3 dark baseline colors.
///
/// Token names and values follow HUD_STYLE_GUIDE.md §2 (baseline dark scheme,
/// seed `#6750A4`). Add new UI with these, not raw hex.
pub mod m3 {
    use super::Color32;

    // Surfaces. Alpha is applied by `md3_frame`, not baked in here.
    pub const SURFACE: Color32 = Color32::from_rgb(20, 18, 24);
    pub const SURFACE_CONTAINER: Color32 = Color32::from_rgb(33, 31, 38);
    pub const SURFACE_CONTAINER_HIGH: Color32 = Color32::from_rgb(43, 41, 48);
    pub const SURFACE_LOWEST: Color32 = Color32::from_rgb(15, 13, 19);

    // Content.
    pub const ON_SURFACE: Color32 = Color32::from_rgb(230, 224, 233);
    pub const ON_SURFACE_VARIANT: Color32 = Color32::from_rgb(202, 196, 208);

    // Primary / secondary / tertiary roles.
    pub const PRIMARY: Color32 = Color32::from_rgb(208, 188, 255);
    pub const ON_PRIMARY: Color32 = Color32::from_rgb(56, 30, 114);
    pub const PRIMARY_CONTAINER: Color32 = Color32::from_rgb(79, 55, 139);
    pub const ON_PRIMARY_CONTAINER: Color32 = Color32::from_rgb(234, 221, 255);
    pub const SECONDARY_CONTAINER: Color32 = Color32::from_rgb(74, 68, 88);
    pub const ON_SECONDARY_CONTAINER: Color32 = Color32::from_rgb(232, 222, 248);
    pub const TERTIARY: Color32 = Color32::from_rgb(239, 184, 200);

    // Status.
    pub const ERROR: Color32 = Color32::from_rgb(242, 184, 181);
    pub const ERROR_CONTAINER: Color32 = Color32::from_rgb(140, 29, 24);

    // Outlines.
    pub const OUTLINE: Color32 = Color32::from_rgb(147, 143, 153);
    pub const OUTLINE_VARIANT: Color32 = Color32::from_rgb(73, 69, 79);
}

/// Material 3 shape scale (§4): extra_small 4, small 8, medium 12, large 16.
pub mod shape {
    use bevy_egui::egui::Rounding;
    pub const EXTRA_SMALL: f32 = 4.0;
    pub const SMALL: f32 = 8.0;
    pub const MEDIUM: f32 = 12.0;
    pub const LARGE: f32 = 16.0;

    pub fn r(radius: f32) -> Rounding {
        Rounding::same(radius)
    }
}

/// Material 3 type scale (§3), as egui `FontId`s.
///
/// MD3 roles map onto four sizes here; `display_large` (57sp) is omitted
/// because nothing in the HUD is a hero element.
pub mod type_scale {
    use bevy_egui::egui::FontId;
    pub fn title_large() -> FontId { FontId::proportional(22.0) }
    pub fn title_medium() -> FontId { FontId::proportional(16.0) }
    pub fn body_medium() -> FontId { FontId::proportional(14.0) }
    pub fn label_small() -> FontId { FontId::proportional(11.0) }
}

/// Apply the MD3 theme to the egui context.
///
/// Written against egui 0.31's `Style`/`Visuals`/`WidgetVisuals` directly.
/// The M3 crates were evaluated and rejected: `material-egui` targets egui
/// 0.26 and is GPL-3.0, `egui_mineral_material` needs egui 0.37 — neither
/// works on 0.31, and both would restyle opaquely.
///
/// The important M3 idea here is that colour is a *role*, not a literal: every
/// widget state below is derived from the `m3` tokens, so a palette change is
/// one edit. States follow §5's state-layer opacities (hover 8%, pressed 10%).
pub fn apply_style(ctx: &egui::Context) {
    use bevy_egui::egui::style::WidgetVisuals;

    let mut s = (*ctx.style()).clone();

    // §6: 4dp grid.
    s.spacing.item_spacing = egui::vec2(8.0, 6.0);
    s.spacing.window_margin = Margin::same(12.0);
    s.spacing.button_padding = egui::vec2(12.0, 6.0);

    // §3: text styles by role.
    s.text_styles.insert(egui::TextStyle::Heading, type_scale::title_large());
    s.text_styles.insert(egui::TextStyle::Body, type_scale::body_medium());
    s.text_styles.insert(egui::TextStyle::Button, type_scale::title_medium());
    s.text_styles.insert(egui::TextStyle::Small, type_scale::label_small());

    // Surfaces.
    s.visuals.dark_mode = true;
    s.visuals.panel_fill = m3::SURFACE;
    s.visuals.window_fill = m3::SURFACE_CONTAINER;
    s.visuals.window_stroke = Stroke::new(1.0f32, m3::OUTLINE_VARIANT);
    s.visuals.window_rounding = shape::r(shape::MEDIUM);
    s.visuals.popup_shadow = egui::epaint::Shadow {
        offset: egui::vec2(0.0, 2.0),
        blur: 8.0,
        spread: 0.0,
        color: Color32::from_rgba_premultiplied(0, 0, 0, 128),
    };
    s.visuals.striped = false;
    s.visuals.slider_trailing_fill = true;

    // Interaction: a text cursor and selection tint from the primary role.
    s.visuals.selection.bg_fill = m3::PRIMARY_CONTAINER;
    s.visuals.selection.stroke = Stroke::new(1.0f32, m3::PRIMARY);
    s.visuals.text_cursor.stroke = Stroke::new(1.5f32, m3::PRIMARY);

    // §5: the five widget states, each derived from the role tokens.
    // `expansion` is the state layer; M3 expresses hover/press as an overlay
    // rather than a different colour, which is what `expansion` approximates.
    let mk = |bg: Color32, stroke: Color32, radius: f32, expansion: f32| WidgetVisuals {
        bg_fill: bg,
        weak_bg_fill: bg,
        bg_stroke: Stroke::new(1.0f32, stroke),
        rounding: Rounding::same(radius),
        fg_stroke: Stroke::new(1.0f32, m3::ON_SURFACE),
        expansion,
    };

    s.visuals.widgets.noninteractive = mk(m3::SURFACE_CONTAINER, m3::OUTLINE_VARIANT, shape::SMALL, 0.0);
    s.visuals.widgets.inactive = mk(m3::SURFACE_CONTAINER, m3::OUTLINE_VARIANT, shape::SMALL, 0.0);
    s.visuals.widgets.hovered = mk(m3::SURFACE_CONTAINER_HIGH, m3::OUTLINE, shape::SMALL, 2.0);
    s.visuals.widgets.active = mk(m3::PRIMARY_CONTAINER, m3::PRIMARY, shape::SMALL, 2.0);
    s.visuals.widgets.open = mk(m3::SURFACE_CONTAINER_HIGH, m3::OUTLINE, shape::SMALL, 0.0);

    ctx.set_style(s);
}

/// A window frame with MD3 surface + border + shadow.
///
/// `opacity` is `0.0..=1.0`, so the Settings slider maps onto it directly. It
/// used to be a hardcoded `224` at every call site, which made the "Panel
/// Transparency" setting decorative.
fn md3_frame(ctx: &egui::Context, opacity: f32) -> egui::Frame {
    // §2 transparency policy: surface containers carry alpha, text/borders
    // never do. Default to 88% when a caller has no opinion.
    let alpha = (opacity.clamp(0.0, 1.0) * 255.0) as u8;
    egui::Frame::window(&ctx.style())
        .fill(Color32::from_rgba_premultiplied(
            m3::SURFACE_CONTAINER.r(),
            m3::SURFACE_CONTAINER.g(),
            m3::SURFACE_CONTAINER.b(),
            alpha,
        ))
        .stroke(Stroke::new(1.0f32, m3::OUTLINE_VARIANT))
        .rounding(shape::r(shape::MEDIUM))
        .shadow(egui::epaint::Shadow {
            offset: egui::vec2(0.0, 2.0),
            blur: 8.0,
            spread: 0.0,
            color: Color32::from_rgba_premultiplied(0, 0, 0, 128),
        })
        .inner_margin(Margin::symmetric(16.0, 10.0))
}

/// A dialog-grade frame: `surface_container_lowest` at 92%, `large` (16dp)
/// corners. Used for the top bar and the Settings window, which sit above the
/// ordinary panels in the elevation hierarchy (§5).
fn md3_frame_dialog(ctx: &egui::Context, opacity: f32) -> egui::Frame {
    let alpha = (opacity.clamp(0.0, 1.0) * 255.0) as u8;
    egui::Frame::window(&ctx.style())
        .fill(Color32::from_rgba_premultiplied(
            m3::SURFACE_LOWEST.r(),
            m3::SURFACE_LOWEST.g(),
            m3::SURFACE_LOWEST.b(),
            alpha,
        ))
        .stroke(Stroke::new(1.0f32, m3::OUTLINE_VARIANT))
        .rounding(shape::r(shape::LARGE))
        .shadow(egui::epaint::Shadow {
            offset: egui::vec2(0.0, 4.0),
            blur: 12.0,
            spread: 0.0,
            color: Color32::from_rgba_premultiplied(0, 0, 0, 128),
        })
        .inner_margin(Margin::symmetric(16.0, 10.0))
}

/// Top bar: floating window with title, date, round, and actions.
pub fn top_bar(
    ctx: &egui::Context,
    world: &crate::WorldState,
    flags: &mut SaveLoadFlags,
    advance_events: &mut EventWriter<AdvanceTurn>,
    opacity: f32,
) {
    egui::Window::new("PHCAT")
        .default_pos([400.0, 12.0])
        .resizable(false)
        .collapsible(false)
        .frame(md3_frame_dialog(ctx, opacity))
        .show(ctx, |ui| {

            ui.set_min_height(48.0); // §7: top bar is 48dp.
            ui.horizontal(|ui| {
                ui.add(egui::Label::new(
                    egui::RichText::new("PHCAT").font(FontId::proportional(18.0)).color(m3::ON_SURFACE),
                ));
                ui.add_space(8.0);
                ui.label(egui::RichText::new(&world.date).color(m3::ON_SURFACE_VARIANT));
                // §2: tertiary is the accent role, used for the round counter.
                ui.label(
                    egui::RichText::new(format!("Round {}", world.round))
                        .color(m3::TERTIARY),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    // 8dp min height per §7 "Buttons", so the gear is clickable.
                    let btn_h = 32.0;
                    if ui.add(egui::Button::new(
                        egui::RichText::new("Load").color(m3::PRIMARY),
                    ).frame(false).min_size(egui::vec2(0.0, btn_h))).clicked() {
                        flags.load = true;
                    }
                    if ui.add(egui::Button::new(
                        egui::RichText::new("Save").color(m3::PRIMARY),
                    ).frame(false).min_size(egui::vec2(0.0, btn_h))).clicked() {
                        flags.save = true;
                    }
                    if ui.add(egui::Button::new(
                        egui::RichText::new("Advance Turn").color(m3::ON_PRIMARY),
                    ).fill(m3::PRIMARY).min_size(egui::vec2(0.0, btn_h))).clicked() {
                        advance_events.send(AdvanceTurn);
                    }
                    // The gear was an 18pt glyph in a 32dp box, which is a
                    // fiddly click target. §7 FAB sizing (40dp) with a 22pt
                    // glyph makes it comfortable to hit.
                    if ui.add(egui::Button::new(
                        egui::RichText::new("⚙").size(22.0).color(m3::ON_SURFACE_VARIANT),
                    ).frame(false).min_size(egui::vec2(40.0, 40.0))).clicked() {
                        flags.settings = true;
                    }
                });
            });
        });
}

/// Settings window (toggled by `flags.settings`).
/// Settings window.
///
/// Open state is owned by egui (the window's × button and the `open` flag),
/// not by `SaveLoadFlags`. `flags.settings` is only a one-shot *trigger*
/// consumed on the frame it arrives, which is what makes the gear toggle the
/// window reliably.
///
/// It used to clear `flags.settings` before drawing, so the window was emitted
/// for exactly one frame and vanished — the "clicks but instantly stops"
/// report. It also had no way to be closed, because open state lived in a flag
/// reset every frame.
pub fn settings_window(
    ctx: &egui::Context,
    config: &mut Config,
    flags: &mut SaveLoadFlags,
    open: &mut bool,
) {
    // Consume the trigger immediately; `open` carries state from here on.
    if flags.settings {
        *open = true;
        flags.settings = false;
    }
    if !*open {
        return;
    }

    let mut open_state = *open;
    egui::Window::new("Settings")
        .default_pos([300.0, 200.0])
        .resizable(false)
        .collapsible(false)
        .open(&mut open_state)
        .frame(md3_frame_dialog(ctx, 0.92))
        .show(ctx, |ui| {
            ui.add(
                egui::Label::new(
                    egui::RichText::new("Appearance")
                        .font(FontId::proportional(22.0))
                        .color(m3::ON_SURFACE),
                ),
            );
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("UI Scale").color(m3::ON_SURFACE_VARIANT));
                ui.add(
                    egui::DragValue::new(&mut config.appearance.ui_scale)
                        .speed(0.05f32)
                        .range(0.5..=3.0),
                );
            });
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("Panel Transparency")
                        .color(m3::ON_SURFACE_VARIANT),
                );
                ui.add(
                    egui::DragValue::new(&mut config.appearance.panel_alpha)
                        .speed(0.01f32)
                        .range(0.0..=0.9),
                );
            });
            ui.checkbox(&mut config.appearance.show_regions, "Show region overlay (debug)");
            ui.add_space(12.0);
            ui.separator();
            if ui
                .add(
                    egui::Button::new(
                        egui::RichText::new("Save Config").color(m3::ON_PRIMARY),
                    )
                    .fill(m3::PRIMARY)
                    .min_size(egui::vec2(0.0, 32.0)),
                )
                .clicked()
            {
                config.save();
            }
        });

    // The window's × button writes `open_state`; carry it back.
    *open = open_state;
}

/// Polities panel (top-left).
pub fn polities_panel(ctx: &egui::Context, world: &WorldRes, opacity: f32) {
    egui::Window::new("Polities")
        .default_pos([12.0, 48.0])
        .resizable(true)
        .min_width(180.0)
        .frame(md3_frame(ctx, opacity))
        .show(ctx, |ui| {
            for polity in &world.0.polities {
                let swatch = Color32::from_rgb(
                    (polity.color[0] * 255.0) as u8,
                    (polity.color[1] * 255.0) as u8,
                    (polity.color[2] * 255.0) as u8,
                );
                ui.horizontal(|ui| {
                    ui.colored_label(swatch, "■");
                    ui.strong(&polity.name);
                });
                ui.label(format!("  treasury {:.0}", polity.treasury));
                ui.label(format!("  military {:.1}", polity.military_strength));
                ui.add_space(4.0);
            }
        });
}

/// Selected State panel (bottom-left).
pub fn selected_state_panel(
    ctx: &egui::Context,
    state_res: &StateRes,
    selected: &SelectedState,
    opacity: f32,
) {
    egui::Window::new("Selected State")
        .default_pos([12.0, 500.0])
        .resizable(true)
        .min_width(180.0)
        .frame(md3_frame(ctx, opacity))
        .show(ctx, |ui| {
            if let Some(sid) = &selected.0 {
                if let Some(state) = state_res.0.states.get(sid) {
                    ui.strong(&state.display);
                    ui.label(format!("ID: {}", state.id));
                    if !state.iso_a2.is_empty() {
                        ui.label(format!("ISO: {} / {}", state.iso_a2, state.iso_a3));
                    }
                    ui.label(format!("Border rings: {}", state.land_ring_indices.len()));
                    if let Some(country) = state_res.0.countries.get(&state.country_id) {
                        ui.label(format!("Country: {}", country.display));
                    }
                    let [r, g, b] = state.color;
                    ui.colored_label(
                        Color32::from_rgb((r * 255.0) as u8, (g * 255.0) as u8, (b * 255.0) as u8),
                        "■ State color",
                    );
                } else {
                    ui.weak("(state data missing)");
                }
            } else {
                ui.weak("(click a state to select)");
            }
        });
}

/// Debug-only Selected Region panel (bottom-left, above state panel).
pub fn selected_region_panel(
    ctx: &egui::Context,
    state_res: &StateRes,
    selected: &SelectedRegion,
    opacity: f32,
) {
    egui::Window::new("Selected Region (debug)")
        .default_pos([12.0, 300.0])
        .resizable(true)
        .min_width(180.0)
        .frame(md3_frame(ctx, opacity))
        .show(ctx, |ui| {
            if let Some(rid) = &selected.0 {
                if let Some(region) = state_res.0.regions.get(rid) {
                    ui.strong(&region.display);
                    ui.label(format!("ID: {}", region.id));
                    ui.label(format!("Population: {}", region.population));
                    ui.label(format!("States: {}", region.state_ids.len()));
                    if let Some(country) = state_res.0.countries.get(&region.country_id) {
                        ui.label(format!("Country: {}", country.display));
                    }
                    let [r, g, b] = region.color;
                    ui.colored_label(
                        Color32::from_rgb((r * 255.0) as u8, (g * 255.0) as u8, (b * 255.0) as u8),
                        "■ Region color",
                    );
                    ui.label("Member states:");
                    for sid in &region.state_ids {
                        if let Some(st) = state_res.0.states.get(sid) {
                            ui.label(format!("  {}", st.display));
                        }
                    }
                } else {
                    ui.weak("(region data missing)");
                }
            } else {
                ui.weak("(click to select region)");
            }
        });
}

/// Event Log panel (top-right).
pub fn event_log_panel(
    ctx: &egui::Context,
    world: &WorldRes,
    selected: &mut SelectedEvent,
    opacity: f32,
) {
    egui::Window::new("Event Log")
        .default_pos([900.0, 48.0])
        .resizable(true)
        .default_width(420.0)
        .frame(md3_frame(ctx, opacity))
        .show(ctx, |ui| {
            egui::ScrollArea::vertical()
                .max_height(240.0)
                .auto_shrink(false)
                .show(ui, |ui| {
                    if world.0.events.is_empty() {
                        ui.weak("No turns taken yet. Press Advance Turn.");
                    }
                    for (index, event) in world.0.events.iter().enumerate() {
                        let is_selected = selected.0 == Some(index);
                        // One line per event: round, narrative, and how many
                        // calls resolved, so the list stays scannable.
                        let label = format!(
                            "Round {} — {}  ({} resolved)",
                            event.round,
                            event.narrative,
                            event.results.len()
                        );
                        let btn = ui.add(
                            egui::Button::new(label).fill(if is_selected {
                                Color32::from_rgb(50, 70, 110)
                            } else {
                                Color32::from_rgb(30, 36, 48)
                            }),
                        );
                        if btn.clicked() {
                            selected.0 = Some(index);
                        }
                    }
                });
            if let Some(index) = selected.0 {
                if let Some(event) = world.0.events.get(index) {
                    ui.add_space(6.0);
                    ui.separator();
                    ui.heading(format!("Detail — round {}", event.round));
                    egui::ScrollArea::vertical()
                        .max_height(320.0)
                        .show(ui, |ui| {
                            for result in &event.results {
                                crate::render_result_detail(ui, result);
                            }
                        });
                }
            }
        });
}

/// A tool the player can invoke.
///
/// Mirrors the "AI provides" blocks in TOOL_SYSTEM.md, but the player fills the
/// fields in. Each tool is its own toggle button so the whole verb set is
/// visible at once instead of hidden in a dropdown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PlayerTool {
    /// `resolve_diplomacy` — propose terms to another polity.
    Diplomacy,
    /// `resolve_trade` — open trade with another polity.
    Trade,
    /// `resolve_combat` — attack a region held by another polity.
    Combat,
    /// `resolve_economy` — change taxes or spending.
    Economy,
    /// `resolve_reform` — attempt a domestic reform.
    Reform,
}

impl PlayerTool {
    pub const ALL: [PlayerTool; 5] = [
        PlayerTool::Diplomacy,
        PlayerTool::Trade,
        PlayerTool::Combat,
        PlayerTool::Economy,
        PlayerTool::Reform,
    ];

    pub fn label(self) -> &'static str {
        match self {
            PlayerTool::Diplomacy => "Diplomacy",
            PlayerTool::Trade => "Trade",
            PlayerTool::Combat => "Combat",
            PlayerTool::Economy => "Economy",
            PlayerTool::Reform => "Reform",
        }
    }

    /// One-line explanation shown under the toggle row for the active tool.
    pub fn blurb(self) -> &'static str {
        match self {
            PlayerTool::Diplomacy => "Offer or demand terms from another polity.",
            PlayerTool::Trade => "Propose a trade agreement.",
            PlayerTool::Combat => "Attack a region; the engine resolves the battle.",
            PlayerTool::Economy => "Change taxes or spending.",
            PlayerTool::Reform => "Attempt a domestic reform.",
        }
    }

    /// The `ToolKind` this maps to.
    pub fn tool_kind(self) -> phcat_engine::ToolKind {
        use phcat_engine::ToolKind;
        match self {
            PlayerTool::Diplomacy => ToolKind::ResolveDiplomacy,
            PlayerTool::Trade => ToolKind::ResolveTrade,
            PlayerTool::Combat => ToolKind::ResolveCombat,
            PlayerTool::Economy => ToolKind::ResolveEconomy,
            PlayerTool::Reform => ToolKind::ResolveReform,
        }
    }
}

impl Default for PlayerTool {
    fn default() -> Self {
        PlayerTool::Diplomacy
    }
}

/// Everything the player has dialled into the action panel.
///
/// Every field is a plain id or string, and `build_call` assembles them into
/// the same JSON `context` object an AI would send — so a player action and an
/// AI proposal are indistinguishable to the engine. That is deliberate: it is
/// what lets the AI layer be added later without a second code path.
#[derive(Debug, Clone, Default)]
pub struct ActionDraft {
    /// Which tool is toggled on.
    pub tool: PlayerTool,
    /// The polity the player is acting as.
    pub actor: String,
    /// Target polity id (diplomacy/trade/combat).
    pub target: String,
    /// Target region id (combat).
    pub region: String,
    /// Qualitative level, from the active tool's own vocabulary.
    pub level: String,
    /// Free-text description shown in the event log.
    pub note: String,
}

/// Action panel: toggle a tool, fill its context, queue it for the next turn.
///
/// This is what makes the game playable *during* a turn. Before it the only
/// verb was Advance Turn, and with nothing queued the engine resolved nothing —
/// hence "an uneventful turn".
///
/// Takes a `PlayerQueue` handle rather than a `Vec` so the panel can enqueue
/// directly; the engine drains the same queue when the turn runs.
pub fn action_panel(
    ctx: &egui::Context,
    world: &WorldRes,
    draft: &mut ActionDraft,
    queue: phcat_engine::PlayerQueue,
    opacity: f32,
) {
    egui::Window::new("Actions")
        .default_pos([12.0, 210.0])
        .resizable(true)
        .min_width(280.0)
        .frame(md3_frame(ctx, opacity))
        .show(ctx, |ui| {
            ui.add(
                egui::Label::new(
                    egui::RichText::new("Issue an action")
                        .font(FontId::proportional(16.0))
                        .color(m3::ON_SURFACE),
                ),
            );
            ui.add_space(4.0);

            // One toggle button per tool, so the whole verb set is visible.
            // §7: 32dp min height, selected = primary_container.
            ui.horizontal_wrapped(|ui| {
                for tool in PlayerTool::ALL {
                    let selected = draft.tool == tool;
                    let (bg, fg) = if selected {
                        (m3::PRIMARY_CONTAINER, m3::ON_PRIMARY_CONTAINER)
                    } else {
                        (m3::SECONDARY_CONTAINER, m3::ON_SECONDARY_CONTAINER)
                    };
                    if ui
                        .add(
                            egui::Button::new(
                                egui::RichText::new(tool.label()).color(fg),
                            )
                            .fill(bg)
                            .min_size(egui::vec2(0.0, 32.0)),
                        )
                        .clicked()
                    {
                        draft.tool = tool;
                        // Each tool has its own vocabulary; reset so a stale
                        // value can't silently fail stage-3 validation.
                        draft.level = default_level(tool).to_string();
                    }
                }
            });

            ui.add_space(2.0);
            ui.label(
                egui::RichText::new(draft.tool.blurb())
                    .font(FontId::proportional(11.0))
                    .color(m3::ON_SURFACE_VARIANT),
            );

            ui.add_space(6.0);
            ui.separator();

            // Who is acting. Every tool call names a polity, and the hardcoded
            // "polity_player" is not a real id in the bridged world — that made
            // diplomacy/trade/combat fail stage-2 ID validation.
            polity_combo(ui, "Acting as", &mut draft.actor, world);

            match draft.tool {
                PlayerTool::Diplomacy | PlayerTool::Trade => {
                    polity_combo(ui, "To", &mut draft.target, world);
                }
                PlayerTool::Combat => {
                    polity_combo(ui, "Enemy", &mut draft.target, world);
                    region_combo(ui, "Region", &mut draft.region, world);
                }
                PlayerTool::Economy | PlayerTool::Reform => {
                    polity_combo(ui, "Polity", &mut draft.target, world);
                }
            }

            level_combo(ui, draft);

            ui.add_space(4.0);
            ui.label(egui::RichText::new("Note").color(m3::ON_SURFACE_VARIANT));
            ui.add(
                egui::TextEdit::singleline(&mut draft.note)
                    .hint_text("What happens (shown in the event log)")
                    .desired_width(f32::INFINITY),
            );

            ui.add_space(8.0);
            // Queueing needs both an actor and a target; without them the
            // engine would reject the call, so disable instead of queueing junk.
            let ready = !draft.actor.is_empty() && !draft.target.is_empty();
            let btn = ui.add_enabled(
                ready,
                egui::Button::new(
                    egui::RichText::new("Queue action").color(m3::ON_PRIMARY),
                )
                .fill(m3::PRIMARY)
                .min_size(egui::vec2(0.0, 32.0)),
            );
            if btn.clicked() {
                if let Some(call) = build_call(draft, world) {
                    queue.enqueue(call);
                }
            }

            let queued_count = queue.len();
            if queued_count > 0 {
                ui.add_space(6.0);
                // Tonal banner (§7): error_container behind the queue count, so
                // pending actions read as "not yet committed".
                egui::Frame::none()
                    .fill(m3::ERROR_CONTAINER)
                    .rounding(shape::r(shape::EXTRA_SMALL))
                    .inner_margin(Margin::symmetric(8.0, 4.0))
                    .show(ui, |ui| {
                        ui.label(
                            egui::RichText::new(format!(
                                "{} queued for next turn",
                                queued_count
                            ))
                            .color(m3::ERROR),
                        );
                    });
                // Destructive: §7 Text button, ERROR label.
                let clear = ui.add(
                    egui::Button::new(
                        egui::RichText::new("Clear queue").color(m3::ERROR),
                    )
                    .frame(false)
                    .min_size(egui::vec2(0.0, 24.0)),
                );
                if clear.clicked() {
                    queue.clear();
                }
            }
        });
}

/// The default qualitative level for a tool, matching its stage-3 vocabulary.
fn default_level(tool: PlayerTool) -> &'static str {
    match tool {
        PlayerTool::Diplomacy => "moderate",
        PlayerTool::Trade => "moderate",
        PlayerTool::Combat => "moderate",
        PlayerTool::Economy => "moderate",
        PlayerTool::Reform => "moderate",
    }
}

/// The valid levels for a tool, from its TOOL_SYSTEM.md vocabulary.
fn levels_for(tool: PlayerTool) -> &'static [&'static str] {
    match tool {
        PlayerTool::Diplomacy => &["low", "moderate", "high", "decisive"],
        PlayerTool::Trade => &["minimal", "moderate", "substantial", "exclusive"],
        PlayerTool::Combat => &["weak", "moderate", "strong", "overwhelming"],
        PlayerTool::Economy => &["minor", "moderate", "significant", "catastrophic"],
        PlayerTool::Reform => &["minimal", "moderate", "radical", "revolutionary"],
    }
}

/// A labelled combo listing the world's polities, by display name.
fn polity_combo(ui: &mut egui::Ui, label: &str, value: &mut String, world: &WorldRes) {
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(label).color(m3::ON_SURFACE_VARIANT));
        egui::ComboBox::from_id_salt(format!("polity_{label}"))
            .selected_text(if value.is_empty() {
                "(choose)".to_owned()
            } else {
                value.clone()
            })
            .show_ui(ui, |ui| {
                // Sorted by name so the list doesn't reshuffle between frames.
                let mut polities: Vec<&phcat_engine::Polity> =
                    world.0.polities.iter().collect();
                polities.sort_by(|a, b| a.name.cmp(&b.name));
                for p in polities {
                    ui.selectable_value(value, p.id.0.clone(), &p.name);
                }
            });
    });
}

/// A labelled combo listing regions, by id.
fn region_combo(ui: &mut egui::Ui, label: &str, value: &mut String, world: &WorldRes) {
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(label).color(m3::ON_SURFACE_VARIANT));
        egui::ComboBox::from_id_salt(format!("region_{label}"))
            .selected_text(if value.is_empty() {
                "(choose)".to_owned()
            } else {
                value.clone()
            })
            .show_ui(ui, |ui| {
                let mut regions: Vec<&phcat_engine::Region> =
                    world.0.regions.iter().collect();
                regions.sort_by(|a, b| a.id.0.cmp(&b.id.0));
                for r in regions {
                    ui.selectable_value(value, r.id.0.clone(), &r.id.0);
                }
            });
    });
}

/// The qualitative-level combo for the selected tool.
fn level_combo(ui: &mut egui::Ui, draft: &mut ActionDraft) {
    let levels = levels_for(draft.tool);
    // If the current value isn't valid for this tool, snap to the first, so a
    // tool switch can never leave an out-of-vocabulary value behind.
    if !levels.contains(&draft.level.as_str()) {
        draft.level = levels[0].to_string();
    }
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new("Level").color(m3::ON_SURFACE_VARIANT));
        egui::ComboBox::from_id_salt("level")
            .selected_text(draft.level.clone())
            .show_ui(ui, |ui| {
                for lvl in levels {
                    ui.selectable_value(&mut draft.level, (*lvl).to_string(), *lvl);
                }
            });
    });
}

/// Turn the draft into a `ToolCall` with a JSON context.
///
/// The context is built with `serde_json::json!`, exactly the shape
/// TOOL_SYSTEM.md documents and the shape an AI would send — so the engine
/// cannot tell a player action from a model proposal. Returns `None` when a
/// required id is missing, which is what lets the UI disable the button.
fn build_call(draft: &ActionDraft, world: &WorldRes) -> Option<phcat_engine::ToolCall> {
    use serde_json::{json, Value};

    let polity_exists = |id: &str| world.0.polities.iter().any(|p| p.id.0 == id);
    let region_exists = |id: &str| world.0.regions.iter().any(|r| r.id.0 == id);

    // Every tool needs a real acting polity; without one every call would die
    // in stage-2 ID validation.
    if !polity_exists(&draft.actor) {
        return None;
    }

    let (context, description): (Value, String) = match draft.tool {
        PlayerTool::Diplomacy => {
            if !polity_exists(&draft.target) {
                return None;
            }
            (
                json!({
                    "from": draft.actor,
                    "to": draft.target,
                    "action": "offer",
                    "demand": draft.note,
                    "offer": draft.note,
                    "leverage": draft.level,
                    "public": true,
                }),
                format!("Diplomacy toward {}", draft.target),
            )
        }
        PlayerTool::Trade => {
            if !polity_exists(&draft.target) {
                return None;
            }
            (
                json!({
                    "from": draft.actor,
                    "to": draft.target,
                    "action": "propose_trade",
                    "goods": "mixed",
                    "volume": draft.level,
                    "tariff_rate": 0.1,
                }),
                format!("Trade proposed to {}", draft.target),
            )
        }
        PlayerTool::Combat => {
            if !polity_exists(&draft.target) || !region_exists(&draft.region) {
                return None;
            }
            (
                json!({
                    "attacker": draft.actor,
                    "defender": draft.target,
                    "region": draft.region,
                    "attacker_strength": draft.level,
                    "defender_strength": "moderate",
                    "terrain_bonus": "none",
                    "siege": false,
                    "naval": false,
                    "air_support": false,
                }),
                format!("Attack on {}", draft.region),
            )
        }
        PlayerTool::Economy => {
            if !polity_exists(&draft.target) {
                return None;
            }
            (
                json!({
                    "polity": draft.target,
                    "event": "tax_reform",
                    "impact": draft.level,
                    "direction": "positive",
                    "duration": "medium",
                }),
                format!("Economic action in {}", draft.target),
            )
        }
        PlayerTool::Reform => {
            if !polity_exists(&draft.target) {
                return None;
            }
            (
                json!({
                    "polity": draft.target,
                    "area": "political",
                    "direction": "liberalize",
                    "ambition": draft.level,
                    "resistance": "moderate",
                }),
                format!("Reform attempted in {}", draft.target),
            )
        }
    };

    // A blank note would render as an empty log line, so fall back to the
    // generated description.
    let description = if draft.note.trim().is_empty() {
        description
    } else {
        draft.note.trim().to_string()
    };

    Some(phcat_engine::ToolCall {
        tool: draft.tool.tool_kind(),
        context,
        description,
    })
}
