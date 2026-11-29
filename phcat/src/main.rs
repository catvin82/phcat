use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts, EguiPlugin};
use phcat_engine::{
    load_world, run_turn, save_world, Ai, GameEvent, Outcome, Polity, PolityId, Region, RegionId,
    Relation, StubAi, Terrain, ToolResult, WorldState,
};

mod ui_support;

/// Resource wrapping the world state.
#[derive(Resource)]
struct WorldRes(WorldState);

/// Resource wrapping the AI.
#[derive(Resource)]
struct AiRes(Box<dyn Ai>);

/// Resource tracking which event in the log is currently selected for detail.
#[derive(Resource, Default)]
struct SelectedEvent(Option<usize>);

/// Event for advancing one turn.
#[derive(Event)]
struct AdvanceTurn;

/// Local flags set by ui_system's Save/Load buttons, consumed by save_load_system.
#[derive(Resource, Default)]
struct SaveLoadFlags {
    save: bool,
    load: bool,
}

fn main() {
    App::new()
        .add_plugins(DefaultPlugins)
        .add_plugins(EguiPlugin)
        .insert_resource(WorldRes(demo_world()))
        .insert_resource(AiRes(Box::new(StubAi)))
        .insert_resource(SelectedEvent::default())
        .insert_resource(SaveLoadFlags::default())
        .add_event::<AdvanceTurn>()
        .add_systems(Update, (ui_system, advance_turn_system, save_load_system))
        .run();
}

/// A small starting scenario so the map is not empty on first launch.
fn demo_world() -> WorldState {
    let mut w = WorldState::new(0);
    w.date = "Spring 1444".to_string();

    let france = PolityId("polity_france".into());
    let england = PolityId("polity_england".into());
    let dutch = PolityId("polity_dutch".into());

    w.polities = vec![
        Polity {
            id: france.clone(),
            name: "France".into(),
            color: [0.29, 0.47, 0.80],
            treasury: 480_000.0,
            tax_rate: 0.22,
            military_strength: 7.5,
        },
        Polity {
            id: england.clone(),
            name: "England".into(),
            color: [0.80, 0.29, 0.33],
            treasury: 310_000.0,
            tax_rate: 0.25,
            military_strength: 5.0,
        },
        Polity {
            id: dutch.clone(),
            name: "Dutch Republic".into(),
            color: [0.95, 0.65, 0.20],
            treasury: 265_000.0,
            tax_rate: 0.18,
            military_strength: 2.5,
        },
    ];

    // A 6x4 grid of regions, each assigned to a polity or left unowned.
    let rows = 4;
    let cols = 6;
    let terrain_cycle = [
        Terrain::Plains,
        Terrain::Forest,
        Terrain::Hills,
        Terrain::Urban,
        Terrain::Mountains,
        Terrain::Plains,
    ];
    let owners = [
        Some(france.clone()),
        Some(france.clone()),
        Some(france.clone()),
        Some(england.clone()),
        None,
        None,
        Some(france.clone()),
        Some(dutch.clone()),
        Some(dutch.clone()),
        Some(england.clone()),
        Some(england.clone()),
        None,
        Some(dutch.clone()),
        Some(dutch.clone()),
        None,
        None,
        Some(england.clone()),
        None,
        None,
        None,
        None,
        None,
        None,
        None,
    ];

    let mut regions = Vec::new();
    for r in 0..rows {
        for c in 0..cols {
            let idx = r * cols + c;
            regions.push(Region {
                id: RegionId(format!("region_{}_{}", r, c)),
                owner: owners[idx].clone(),
                terrain: terrain_cycle[idx % terrain_cycle.len()].clone(),
                population: 40_000 + (idx as u32 * 7_919) % 260_000,
                fortification: if idx % 5 == 0 { 2 } else { 0 },
            });
        }
    }
    w.regions = regions;

    w.relations = vec![
        Relation {
            a: france.clone(),
            b: england.clone(),
            score: -45,
        },
        Relation {
            a: france.clone(),
            b: dutch.clone(),
            score: -20,
        },
        Relation {
            a: england.clone(),
            b: dutch.clone(),
            score: 35,
        },
    ];

    w
}

fn main_ui_style(ctx: &egui::Context) {
    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = egui::vec2(8.0, 6.0);
    style.spacing.window_margin = egui::Margin::same(12.0);
    style.visuals = egui::Visuals::dark();
    style.visuals.panel_fill = egui::Color32::from_rgb(24, 26, 33);
    style.visuals.window_fill = egui::Color32::from_rgb(24, 26, 33);
    style.visuals.extreme_bg_color = egui::Color32::from_rgb(38, 41, 51);
    style.visuals.selection.bg_fill = egui::Color32::from_rgb(70, 110, 180);
    style.visuals.hyperlink_color = egui::Color32::from_rgb(120, 170, 255);
    ctx.set_style(style);
}

/// System that draws the UI and handles button clicks.
fn ui_system(
    world_res: Res<WorldRes>,
    mut contexts: EguiContexts,
    mut selected: ResMut<SelectedEvent>,
    mut flags: ResMut<SaveLoadFlags>,
    mut advance_events: EventWriter<AdvanceTurn>,
) {
    main_ui_style(contexts.ctx_mut());
    let world = &world_res.0;
    let ctx = contexts.ctx_mut();

    egui::TopBottomPanel::top("top_bar").show(ctx, |ui| {
        ui.horizontal(|ui| {
            ui.heading("PHCAT");
            ui.label("|");
            ui.label(&world.date);
            ui.label("|");
            ui.label(format!("Round {}", world.round));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Load").clicked() {
                    flags.load = true;
                }
                if ui.button("Save").clicked() {
                    flags.save = true;
                }
                if ui
                    .add(egui::Button::new("Advance Turn").fill(egui::Color32::from_rgb(70, 110, 180)))
                    .clicked()
                {
                    advance_events.send(AdvanceTurn);
                }
            });
        });
    });

    egui::CentralPanel::default().show(ctx, |ui| {
        ui.horizontal(|ui| {
            // ---- Map panel ----
            egui::Frame::group(ui.style()).show(ui, |ui| {
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    draw_map(ui, world);
                    ui.add_space(8.0);
                    draw_legend(ui, world);
                });
            });

            ui.add_space(8.0);

            // ---- Polity list ----
            egui::Frame::group(ui.style()).show(ui, |ui| {
                ui.set_width(200.0);
                ui.heading("Polities");
                ui.separator();
                egui::ScrollArea::vertical().max_height(420.0).show(ui, |ui| {
                    for polity in &world.polities {
                        let swatch = egui::Color32::from_rgb(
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
            });

            ui.add_space(8.0);

            // ---- Event log ----
            egui::Frame::group(ui.style()).show(ui, |ui| {
                ui.set_width(360.0);
                ui.heading("Event Log");
                ui.separator();
                egui::ScrollArea::vertical()
                    .max_height(300.0)
                    .auto_shrink(false)
                    .show(ui, |ui| {
                        if world.events.is_empty() {
                            ui.weak("No turns taken yet. Press Advance Turn.");
                        }
                        for (index, event) in world.events.iter().enumerate() {
                            let is_selected = selected.0 == Some(index);
                            let label = format!("Round {} — {}", event.round, event.narrative);
                            let btn = ui.add(
                                egui::Button::new(label)
                                    .fill(if is_selected {
                                        egui::Color32::from_rgb(50, 70, 110)
                                    } else {
                                        egui::Color32::from_rgb(38, 41, 51)
                                    }),
                            );
                            if btn.clicked() {
                                selected.0 = Some(index);
                            }
                        }
                    });

                if let Some(index) = selected.0 {
                    if let Some(event) = world.events.get(index) {
                        ui.add_space(6.0);
                        ui.separator();
                        ui.heading(format!("Detail — round {}", event.round));
                        egui::ScrollArea::vertical()
                            .max_height(220.0)
                            .show(ui, |ui| {
                                for result in &event.results {
                                    render_result_detail(ui, result);
                                }
                            });
                    }
                }
            });
        });
    });
}

/// Draw the region grid as colored cells with borders and region labels.
fn draw_map(ui: &mut egui::Ui, world: &WorldState) {
    const CELL: f32 = 68.0;
    const GAP: f32 = 3.0;

    let cols = if world.regions.is_empty() {
        0
    } else {
        6
    };
    let rows = if cols == 0 {
        0
    } else {
        world.regions.len().div_ceil(cols)
    };

    ui.vertical(|ui| {
        ui.heading("Map");
        ui.add_space(4.0);

        if world.regions.is_empty() {
            ui.weak("No regions in this world.");
            return;
        }

        let grid_width = cols as f32 * (CELL + GAP) - GAP;
        let grid_height = rows as f32 * (CELL + GAP) - GAP;

        let (rect, _response) =
            ui.allocate_exact_size(egui::vec2(grid_width, grid_height), egui::Sense::hover());
        let painter = ui.painter().clone();

        let origin = rect.min;

        for (idx, region) in world.regions.iter().enumerate() {
            let r = (idx / cols) as f32;
            let c = (idx % cols) as f32;
            let cell = egui::Rect::from_min_size(
                origin + egui::vec2(c * (CELL + GAP), r * (CELL + GAP)),
                egui::vec2(CELL, CELL),
            );

            let (fill, border) = if let Some(owner_id) = &region.owner {
                match world.polities.iter().find(|p| &p.id == owner_id) {
                    Some(p) => {
                        let c32 = egui::Color32::from_rgb(
                            (p.color[0] * 255.0) as u8,
                            (p.color[1] * 255.0) as u8,
                            (p.color[2] * 255.0) as u8,
                        );
                        (c32, egui::Color32::from_rgb(
                            (p.color[0] * 200.0) as u8,
                            (p.color[1] * 200.0) as u8,
                            (p.color[2] * 200.0) as u8,
                        ))
                    }
                    None => (egui::Color32::from_rgb(90, 90, 100), egui::Color32::GRAY),
                }
            } else {
                (egui::Color32::from_rgb(70, 72, 82), egui::Color32::from_rgb(110, 112, 122))
            };

            painter.rect_filled(cell, egui::Rounding::same(4.0), fill);
            painter.rect_stroke(
                cell,
                egui::Rounding::same(4.0),
                egui::Stroke::new(1.5_f32, border),
            );

            // Region label: short id + terrain initial.
            let short = region
                .id
                .0
                .strip_prefix("region_")
                .unwrap_or(&region.id.0)
                .to_string();
            let terrain_mark = match region.terrain {
                Terrain::Plains => "·",
                Terrain::Forest => "♠",
                Terrain::Hills => "⌃",
                Terrain::Mountains => "▲",
                Terrain::Urban => "◆",
                Terrain::Naval => "≈",
            };
            painter.text(
                cell.center(),
                egui::Align2::CENTER_CENTER,
                format!("{}\n{}", short, terrain_mark),
                egui::FontId::proportional(13.0),
                egui::Color32::WHITE,
            );
        }
    });
}

fn draw_legend(ui: &mut egui::Ui, world: &WorldState) {
    ui.vertical(|ui| {
        ui.add_space(4.0);
        ui.heading("Legend");
        ui.separator();
        for polity in &world.polities {
            let c32 = egui::Color32::from_rgb(
                (polity.color[0] * 255.0) as u8,
                (polity.color[1] * 255.0) as u8,
                (polity.color[2] * 255.0) as u8,
            );
            ui.horizontal(|ui| {
                ui.colored_label(c32, "■");
                ui.label(&polity.name);
            });
        }
        ui.horizontal(|ui| {
            ui.colored_label(egui::Color32::from_rgb(70, 72, 82), "■");
            ui.label("Unowned");
        });
        ui.add_space(6.0);
        ui.weak("Symbols: · plains  ♠ forest  ⌃ hills\n▲ mountains  ◆ urban  ≈ naval");
    });
}

/// System that handles Save/Load button flags by calling the engine's
/// save_world/load_world against phcat_save.json.
fn save_load_system(
    mut world_res: ResMut<WorldRes>,
    mut flags: ResMut<SaveLoadFlags>,
    mut selected: ResMut<SelectedEvent>,
) {
    if flags.save {
        flags.save = false;
        if let Ok(json) = save_world(&world_res.0) {
            let _ = std::fs::write("phcat_save.json", &json);
        }
    }
    if flags.load {
        flags.load = false;
        if let Ok(contents) = std::fs::read_to_string("phcat_save.json") {
            if let Ok(loaded) = load_world(&contents) {
                world_res.0 = loaded;
                selected.0 = None;
            }
        }
    }
}

/// Pure rendering helper for a detail panel: renders each ToolResult's
/// description, outcome, narrative_hint, and every error field.
///
/// Failed calls render every `field: error` pair so the panel is never blank.
pub fn render_event_details(results: &[ToolResult]) -> String {
    let mut out = String::new();
    for result in results {
        out.push_str(&result.description);
        out.push('\n');
        match &result.outcome {
            Outcome::Error(ve) => {
                for err in &ve.errors {
                    out.push_str(&format!("{}: {}", err.field, err.error));
                    out.push('\n');
                }
            }
            other => {
                out.push_str(&format!("{:?}", other));
                out.push('\n');
            }
        }
        out.push_str(&result.narrative_hint);
        out.push('\n');
    }
    out
}

/// Draw one ToolResult's detail inside an egui ui. Errors render in red.
fn render_result_detail(ui: &mut egui::Ui, result: &ToolResult) {
    ui.label(&result.description);
    match &result.outcome {
        Outcome::Error(ve) => {
            for err in &ve.errors {
                ui.colored_label(egui::Color32::RED, format!("{}: {}", err.field, err.error));
            }
        }
        other => {
            ui.label(format!("{:?}", other));
        }
    }
    ui.label(&result.narrative_hint);
    ui.separator();
}

/// System that advances the turn when the button is pressed.
fn advance_turn_system(
    mut world_res: ResMut<WorldRes>,
    ai_res: Res<AiRes>,
    mut advance_events: EventReader<AdvanceTurn>,
) {
    for _ in advance_events.read() {
        let _event: GameEvent = run_turn(&mut world_res.0, &*ai_res.0);
        // run_turn appends the event to world.events and increments world.round.
    }
}

#[cfg(test)]
use phcat_engine::{FieldError, ValidationError};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_builds_and_runs_one_turn() {
        let mut w = WorldState::new(1);
        let e = run_turn(&mut w, &StubAi);
        assert_eq!(e.round, 1);
    }

    #[test]
    fn demo_world_has_regions_and_polities() {
        let w = demo_world();
        assert_eq!(w.polities.len(), 3);
        assert_eq!(w.regions.len(), 24);
        assert!(w.regions.iter().any(|r| r.owner.is_some()));
        assert!(w.regions.iter().any(|r| r.owner.is_none()));
    }

    #[test]
    fn failed_tool_call_surfaces_error_in_event() {
        let result = ToolResult {
            tool: phcat_engine::ToolKind::ResolveCombat,
            description: "attacker strikes".into(),
            outcome: Outcome::Error(ValidationError {
                valid: false,
                errors: vec![FieldError {
                    field: "attacker".into(),
                    error: "x".into(),
                }],
            }),
            narrative_hint: "The banners never moved.".into(),
        };

        let rendered = render_event_details(&[result]);

        assert!(
            rendered.contains("attacker: x"),
            "expected field: error pair, got {rendered:?}"
        );
        assert!(
            rendered.contains("The banners never moved."),
            "narrative hint missing: {rendered:?}"
        );
    }
}
