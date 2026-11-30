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
pub mod m3 {
    use super::Color32;
    pub const SURFACE: Color32 = Color32::from_rgb(20, 18, 24);
    pub const SURFACE_CONTAINER: Color32 = Color32::from_rgb(33, 31, 38);
    pub const SURFACE_LOWEST: Color32 = Color32::from_rgb(15, 13, 19);
    pub const ON_SURFACE: Color32 = Color32::from_rgb(230, 224, 233);
    pub const ON_SURFACE_VARIANT: Color32 = Color32::from_rgb(202, 196, 208);
    pub const PRIMARY: Color32 = Color32::from_rgb(208, 188, 255);
    pub const ON_PRIMARY: Color32 = Color32::from_rgb(56, 30, 114);
    pub const OUTLINE_VARIANT: Color32 = Color32::from_rgb(73, 69, 79);
}

/// Apply the MD3 base style to the egui context.
pub fn apply_style(ctx: &egui::Context) {
    let mut s = (*ctx.style()).clone();
    s.spacing.item_spacing = egui::vec2(8.0, 6.0);
    s.spacing.window_margin = Margin::same(12.0);
    s.visuals.dark_mode = true;
    s.visuals.panel_fill = m3::SURFACE;
    s.visuals.window_fill = m3::SURFACE_CONTAINER;
    s.visuals.window_stroke = Stroke::new(1.0f32, m3::OUTLINE_VARIANT);
    s.visuals.widgets.inactive.rounding = Rounding::same(8.0);
    ctx.set_style(s);
}

/// A window frame with MD3 surface + border + shadow.
///
/// `alpha` is `0.0..=1.0` opacity, so the Settings slider maps onto it
/// directly. It used to be a hardcoded `224` at every call site, which made
/// the "Panel Transparency" setting decorative.
fn md3_frame(ctx: &egui::Context, opacity: f32) -> egui::Frame {
    let alpha = (opacity.clamp(0.0, 1.0) * 255.0) as u8;
    egui::Frame::window(&ctx.style())
        .fill(Color32::from_rgba_premultiplied(
            m3::SURFACE_CONTAINER.r(),
            m3::SURFACE_CONTAINER.g(),
            m3::SURFACE_CONTAINER.b(),
            alpha,
        ))
        .stroke(Stroke::new(1.0f32, m3::OUTLINE_VARIANT))
        .rounding(Rounding::same(12.0))
        .shadow(egui::epaint::Shadow {
            offset: egui::vec2(0.0, 2.0),
            blur: 8.0,
            spread: 0.0,
            color: Color32::from_rgba_premultiplied(0, 0, 0, 128),
        })
        .inner_margin(Margin::symmetric(16.0, 10.0))
}

/// Top bar: floating centered window with title, date, round, and actions.
pub fn top_bar(
    ctx: &egui::Context,
    world: &crate::WorldState,
    flags: &mut SaveLoadFlags,
    advance_events: &mut EventWriter<AdvanceTurn>,
    opacity: f32,
) {
    egui::Window::new("PHCAT")
        .anchor(egui::Align2::CENTER_TOP, egui::vec2(0.0, 12.0))
        .resizable(false)
        .collapsible(false)
        .frame(md3_frame(ctx, opacity))
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.add(egui::Label::new(
                    egui::RichText::new("PHCAT").font(FontId::proportional(18.0)).color(m3::ON_SURFACE),
                ));
                ui.add_space(8.0);
                ui.label(egui::RichText::new(&world.date).color(m3::ON_SURFACE_VARIANT));
                ui.label(egui::RichText::new(format!("Round {}", world.round)).color(m3::ON_SURFACE_VARIANT));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.add(egui::Button::new(
                        egui::RichText::new("Load").color(m3::PRIMARY),
                    ).frame(false)).clicked() {
                        flags.load = true;
                    }
                    if ui.add(egui::Button::new(
                        egui::RichText::new("Save").color(m3::PRIMARY),
                    ).frame(false)).clicked() {
                        flags.save = true;
                    }
                    if ui.add(egui::Button::new(
                        egui::RichText::new("Advance Turn").color(m3::ON_PRIMARY),
                    ).fill(m3::PRIMARY)).clicked() {
                        advance_events.send(AdvanceTurn);
                    }
                    if ui.add(egui::Button::new(
                        egui::RichText::new("⚙").color(m3::ON_SURFACE_VARIANT),
                    ).frame(false)).clicked() {
                        flags.settings = true;
                    }
                });
            });
        });
}

/// Settings window (toggled by `flags.settings`).
pub fn settings_window(
    ctx: &egui::Context,
    config: &mut Config,
    flags: &mut SaveLoadFlags,
) {
    if !flags.settings {
        return;
    }
    flags.settings = false;
    egui::Window::new("Settings")
        .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
        .resizable(false)
        .collapsible(false)
        .frame(
            egui::Frame::window(&ctx.style())
                .fill(Color32::from_rgba_premultiplied(
                    m3::SURFACE_LOWEST.r(),
                    m3::SURFACE_LOWEST.g(),
                    m3::SURFACE_LOWEST.b(),
                    235,
                ))
                .stroke(Stroke::new(1.0f32, m3::OUTLINE_VARIANT))
                .rounding(Rounding::same(16.0))
                .inner_margin(Margin::same(20.0)),
        )
        .show(ctx, |ui| {
            ui.add(egui::Label::new(
                egui::RichText::new("Appearance").font(FontId::proportional(18.0)).color(m3::ON_SURFACE),
            ));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.label("UI Scale");
                ui.add(egui::DragValue::new(&mut config.appearance.ui_scale).speed(0.05f32).range(0.5..=3.0));
            });
            ui.horizontal(|ui| {
                ui.label("Panel Transparency");
                ui.add(egui::DragValue::new(&mut config.appearance.panel_alpha).speed(0.01f32).range(0.0..=0.9));
            });
            ui.checkbox(&mut config.appearance.show_regions, "Show region overlay (debug)");
            ui.add_space(8.0);
            if ui.button("Save Config").clicked() {
                config.save();
            }
        });
}

/// Polities panel (top-left).
pub fn polities_panel(ctx: &egui::Context, world: &WorldRes, opacity: f32) {
    egui::Window::new("Polities")
        .anchor(egui::Align2::LEFT_TOP, egui::vec2(12.0, 48.0))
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
        .anchor(egui::Align2::LEFT_BOTTOM, egui::vec2(12.0, -12.0))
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
        .anchor(egui::Align2::LEFT_BOTTOM, egui::vec2(12.0, -220.0))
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
        .anchor(egui::Align2::RIGHT_TOP, egui::vec2(-12.0, 48.0))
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