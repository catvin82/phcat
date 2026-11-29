use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts, EguiPlugin};
use phcat_engine::{
    load_world, run_turn, save_world, Ai, GameEvent, Outcome, Polity, PolityId, Relation, StubAi,
    ToolResult, WorldState,
};

mod ui_support;
mod worldmap;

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

/// A small starting scenario so the polity list is not empty on first launch.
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
    style.visuals.panel_fill = egui::Color32::from_rgb(18, 22, 30);
    style.visuals.window_fill = egui::Color32::from_rgb(18, 22, 30);
    style.visuals.extreme_bg_color = egui::Color32::from_rgb(30, 36, 48);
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

    // Top bar with title, date, round, and controls.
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

    // Fullscreen map as the central panel.
    egui::CentralPanel::default()
        .frame(
            egui::Frame::none()
                .fill(egui::Color32::from_rgb(12, 16, 24))
                .inner_margin(egui::Margin::same(0.0)),
        )
        .show(ctx, |ui| {
            worldmap::draw_fullscreen_map(ui, world);
        });

    // Floating overlay panels (polities, event log) drawn on top of the map.
    egui::Window::new("Polities")
        .anchor(egui::Align2::LEFT_TOP, egui::vec2(12.0, 12.0))
        .resizable(true)
        .min_width(180.0)
        .show(ctx, |ui| {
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

    egui::Window::new("Event Log")
        .anchor(egui::Align2::RIGHT_TOP, egui::vec2(-12.0, 12.0))
        .resizable(true)
        .default_width(360.0)
        .show(ctx, |ui| {
            egui::ScrollArea::vertical()
                .max_height(260.0)
                .auto_shrink(false)
                .show(ui, |ui| {
                    if world.events.is_empty() {
                        ui.weak("No turns taken yet. Press Advance Turn.");
                    }
                    for (index, event) in world.events.iter().enumerate() {
                        let is_selected = selected.0 == Some(index);
                        let label = format!("Round {} — {}", event.round, event.narrative);
                        let btn = ui.add(
                            egui::Button::new(label).fill(if is_selected {
                                egui::Color32::from_rgb(50, 70, 110)
                            } else {
                                egui::Color32::from_rgb(30, 36, 48)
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
                        .max_height(200.0)
                        .show(ui, |ui| {
                            for result in &event.results {
                                render_result_detail(ui, result);
                            }
                        });
                }
            }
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
    fn demo_world_has_polities() {
        let w = demo_world();
        assert_eq!(w.polities.len(), 3);
        assert_eq!(w.relations.len(), 3);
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