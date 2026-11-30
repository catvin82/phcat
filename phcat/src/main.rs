use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts, EguiPlugin};
use bevy::input::mouse::{MouseMotion, MouseWheel};
use phcat_engine::{
    load_world, run_turn, save_world, Ai, GameEvent, Outcome, Polity, PolityId, Relation, StubAi,
    ToolResult, WorldState,
};

use std::sync::OnceLock;

static DEBUG_ENABLED: OnceLock<bool> = OnceLock::new();

/// True when `--debug` was passed on the CLI.
fn is_debug() -> bool {
    *DEBUG_ENABLED.get_or_init(|| std::env::args().any(|a| a == "--debug"))
}

/// Print a debug line only when `--debug` is active. Writes to stderr AND
/// a debug log file so it survives Bevy's console capture.
macro_rules! debug_log {
    ($($arg:tt)*) => {
        if is_debug() {
            let msg = format!("[phcat] {}", format!($($arg)*));
            eprintln!("{}", msg);
            if let Ok(mut f) = std::fs::OpenOptions::new()
                .create(true).append(true).open("phcat_debug.log") {
                use std::io::Write;
                let _ = writeln!(f, "{}", msg);
            }
        }
    };
}

mod ui_support;
mod worldmap;
mod states;
mod overlay;
mod vector_borders;
mod config;
mod hud;

/// Resource wrapping the world state.
#[derive(Resource)]
struct WorldRes(WorldState);

/// Resource wrapping the AI.
#[derive(Resource)]
struct AiRes(Box<dyn Ai>);

/// Resource tracking which event in the log is currently selected for detail.
#[derive(Resource, Default)]
struct SelectedEvent(Option<usize>);

/// Currently selected state id (set by clicking the map).
#[derive(Resource, Default)]
struct SelectedState(Option<String>);

/// Currently selected region id (debug mode only).
#[derive(Resource, Default)]
struct SelectedRegion(Option<String>);

/// Persistent app configuration.
#[derive(Resource)]
struct ConfigRes(config::Config);

/// Event for advancing one turn.
#[derive(Event)]
struct AdvanceTurn;

/// Local flags set by ui_system's Save/Load buttons, consumed by save_load_system.
#[derive(Resource, Default)]
struct SaveLoadFlags {
    save: bool,
    load: bool,
    settings: bool,
}

/// Camera pan/zoom state.
#[derive(Resource)]
struct CameraView {
    /// World-space center (lon, lat).
    center: Vec2,
    /// Zoom: world units per screen pixel.
    scale: f32,
}

impl Default for CameraView {
    fn default() -> Self {
        Self {
            center: Vec2::ZERO,
            scale: 0.3,
        }
    }
}

fn main() {
    debug_log!("phcat starting, debug={}", is_debug());
    App::new()
        .add_plugins(DefaultPlugins)
        .add_plugins(EguiPlugin)
        .insert_resource(WorldRes(demo_world()))
        .insert_resource(AiRes(Box::new(StubAi)))
        .insert_resource(SelectedEvent::default())
        .insert_resource(SelectedState::default())
        .insert_resource(SelectedRegion::default())
        .insert_resource(ConfigRes(config::Config::load()))
        .insert_resource(SaveLoadFlags::default())
        .insert_resource(CameraView::default())
        .insert_resource(states::StateRes::default())
        .add_event::<AdvanceTurn>()
        .add_systems(Startup, setup_world)
        .add_systems(
            Update,
            (
                camera_pan_zoom_system,
                drag_pan_system,
                click_select_system,
                debug_overlay_system,
                ui_system,
                label_system,
                advance_turn_system,
                save_load_system,
            ),
        )
        .run();
}

/// Spawn the camera and the land sprite.
fn setup_world(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<ColorMaterial>>,
    state_res: Res<states::StateRes>,
) {
    debug_log!("setup_world: building land image...");
    let img = worldmap::land_image().clone();
    let handle = images.add(img);

    // Overlay image (country/state tint + borders).
    let overlay_img = overlay::overlay_image(&state_res).clone();
    let overlay_handle = images.add(overlay_img);

    commands.spawn(Camera2d);

    // Land sprite at z=0.
    commands.spawn((
        Sprite {
            image: handle,
            custom_size: Some(Vec2::new(worldmap::TEX_W as f32, worldmap::TEX_H as f32)),
            color: Color::WHITE,
            ..Default::default()
        },
        Transform::from_xyz(0.0, 0.0, 0.0),
    ));

    // Raster overlay sprite at z=1.0.
    commands.spawn((
        Sprite {
            image: overlay_handle,
            custom_size: Some(Vec2::new(worldmap::TEX_W as f32, worldmap::TEX_H as f32)),
            color: Color::WHITE,
            ..Default::default()
        },
        Transform::from_xyz(0.0, 0.0, 1.0),
    ));

    // Debug-only region overlay sprite at z=2.0.
    if is_debug() {
        let region_img = overlay::region_overlay_image(&state_res).clone();
        let region_handle = images.add(region_img);
        commands.spawn((
            Sprite {
                image: region_handle,
                custom_size: Some(Vec2::new(worldmap::TEX_W as f32, worldmap::TEX_H as f32)),
                color: Color::WHITE,
                ..Default::default()
            },
            Transform::from_xyz(0.0, 0.0, 2.0),
        ));
    }

    // Vector fill mesh at z=1.5 (crisp state colors when zoomed).
    {
        let mesh = vector_borders::build_fill_mesh(&state_res);
        let handle = meshes.add(mesh);
        let mat_handle = materials.add(ColorMaterial::from(Color::WHITE));
        commands.spawn((
            Mesh2d(handle),
            MeshMaterial2d(mat_handle),
            Transform::from_xyz(0.0, 0.0, 1.5),
        ));
    }

    // Vector border mesh at z=3.0 (crisp borders at any zoom).
    {
        let mesh = vector_borders::build_border_mesh(&state_res);
        let handle = meshes.add(mesh);
        let mat_handle = materials.add(ColorMaterial::from(Color::WHITE));
        commands.spawn((
            Mesh2d(handle),
            MeshMaterial2d(mat_handle),
            Transform::from_xyz(0.0, 0.0, 3.0),
        ));
    }

    debug_log!("setup_world: camera + sprites spawned");
}

/// Pan (arrow keys / WASD) and zoom (scroll) the camera.
fn camera_pan_zoom_system(
    mut camera_q: Query<&mut Transform, With<Camera2d>>,
    keys: Res<ButtonInput<KeyCode>>,
    mut scroll_ev: EventReader<MouseWheel>,
    mut view: ResMut<CameraView>,
) {
    let mut cam = match camera_q.get_single_mut() {
        Ok(t) => t,
        Err(_) => return,
    };
    let mut center = view.center;
    let mut scale = view.scale;

    for ev in scroll_ev.read() {
        let factor = (ev.y * 0.025).exp();
        scale = (scale / factor).clamp(0.01, 5.0);
    }

    let pan_speed = 60.0 * scale;
    if keys.pressed(KeyCode::ArrowLeft) || keys.pressed(KeyCode::KeyA) {
        center.x -= pan_speed;
    }
    if keys.pressed(KeyCode::ArrowRight) || keys.pressed(KeyCode::KeyD) {
        center.x += pan_speed;
    }
    if keys.pressed(KeyCode::ArrowUp) || keys.pressed(KeyCode::KeyW) {
        center.y += pan_speed;
    }
    if keys.pressed(KeyCode::ArrowDown) || keys.pressed(KeyCode::KeyS) {
        center.y -= pan_speed;
    }

    view.center = center;
    view.scale = scale;
    cam.translation = Vec3::new(center.x, center.y, 1.0);
    cam.scale = Vec3::new(scale, scale, 1.0);
}

/// Drag-to-pan while either mouse button is held.
fn drag_pan_system(
    mut motion_ev: EventReader<MouseMotion>,
    mouse: Res<ButtonInput<MouseButton>>,
    mut view: ResMut<CameraView>,
) {
    let dragging = mouse.pressed(MouseButton::Left) || mouse.pressed(MouseButton::Right);
    if !dragging {
        for _ in motion_ev.read() {}
        return;
    }
    let scale = view.scale;
    let mut center = view.center;
    for ev in motion_ev.read() {
        center.x -= ev.delta.x * scale * 0.4;
        center.y += ev.delta.y * scale * 0.4;
    }
    view.center = center;
}

/// Click-to-select: left click picks the state (and region, in debug).
fn click_select_system(
    mut selected: ResMut<SelectedState>,
    mut selected_region: ResMut<SelectedRegion>,
    state_res: Res<states::StateRes>,
    view: Res<CameraView>,
    mouse: Res<ButtonInput<MouseButton>>,
    windows: Query<&Window, With<bevy::window::PrimaryWindow>>,
) {
    if !mouse.just_pressed(MouseButton::Left) {
        return;
    }
    let win = match windows.get_single() {
        Ok(w) => w,
        Err(_) => return,
    };
    let cursor = match win.cursor_position() {
        Some(c) => c,
        None => return,
    };
    let vp_w = win.width();
    let vp_h = win.height();
    let wx = (cursor.x - vp_w * 0.5) * view.scale + view.center.x;
    let wy = -(cursor.y - vp_h * 0.5) * view.scale + view.center.y;
    let tex_x = ((wx / (worldmap::TEX_W as f32 / 360.0) + 180.0) / 360.0
        * worldmap::TEX_W as f32) as u32;
    let tex_y = ((90.0 - wy / (worldmap::TEX_H as f32 / 180.0)) / 180.0
        * worldmap::TEX_H as f32) as u32;
    selected.0 = overlay::pick_state(&state_res, tex_x, tex_y);
    if is_debug() {
        selected_region.0 = selected.0.as_ref().and_then(|sid| {
            state_res.0.regions.values()
                .find(|r| r.state_ids.iter().any(|s| s == sid))
                .map(|r| r.id.clone())
        });
    }
}

/// Debug overlay (only with --debug).
fn debug_overlay_system(
    mut contexts: EguiContexts,
    camera_q: Query<&Transform, With<Camera2d>>,
    sprite_q: Query<&Sprite>,
    view: Res<CameraView>,
    images: Res<Assets<Image>>,
) {
    if !is_debug() {
        return;
    }
    let ctx = contexts.ctx_mut();
    egui::Window::new("Debug")
        .anchor(egui::Align2::LEFT_BOTTOM, egui::vec2(8.0, -8.0))
        .resizable(false)
        .show(ctx, |ui| {
            let cam = camera_q.get_single().ok();
            let spr = sprite_q.get_single().ok();
            ui.label(format!("view.scale: {:.4}", view.scale));
            ui.label(format!("view.center: {:?}", view.center));
            if let Some(c) = cam {
                ui.label(format!("cam.translation: {:?}", c.translation));
                ui.label(format!("cam.scale: {:?}", c.scale));
            }
            if let Some(s) = spr {
                ui.label(format!("sprite.custom_size: {:?}", s.custom_size));
                if let Some(img) = images.get(&s.image) {
                    ui.label(format!("image: {}x{}", img.width(), img.height()));
                } else {
                    ui.label("image: NOT FOUND in Assets");
                }
            }
            ui.label(format!("images loaded: {}", images.len()));
        });
}

/// A small starting scenario.
fn demo_world() -> WorldState {
    let mut w = WorldState::new(0);
    w.date = "Spring 2020".to_string();

    let france = PolityId("polity_france".into());
    let england = PolityId("polity_england".into());
    let dutch = PolityId("polity_dutch".into());

    w.polities = vec![
        Polity { id: france.clone(), name: "France".into(), color: [0.29, 0.47, 0.80], treasury: 480_000.0, tax_rate: 0.22, military_strength: 7.5 },
        Polity { id: england.clone(), name: "England".into(), color: [0.80, 0.29, 0.33], treasury: 310_000.0, tax_rate: 0.25, military_strength: 5.0 },
        Polity { id: dutch.clone(), name: "Dutch Republic".into(), color: [0.95, 0.65, 0.20], treasury: 265_000.0, tax_rate: 0.18, military_strength: 2.5 },
    ];
    w.relations = vec![
        Relation { a: france.clone(), b: england.clone(), score: -45 },
        Relation { a: france.clone(), b: dutch.clone(), score: -20 },
        Relation { a: england.clone(), b: dutch.clone(), score: 35 },
    ];
    w
}

/// Thin dispatcher: applies style + scale, then calls each HUD element.
fn ui_system(
    world_res: Res<WorldRes>,
    state_res: Res<states::StateRes>,
    selected_state: Res<SelectedState>,
    selected_region: Res<SelectedRegion>,
    mut config_res: ResMut<ConfigRes>,
    mut contexts: EguiContexts,
    mut selected: ResMut<SelectedEvent>,
    mut flags: ResMut<SaveLoadFlags>,
    mut advance_events: EventWriter<AdvanceTurn>,
) {
    let scale = config_res.0.appearance.ui_scale;
    let ctx = contexts.ctx_mut();
    if (ctx.pixels_per_point() - scale).abs() > 0.001 {
        ctx.set_pixels_per_point(scale);
    }
    hud::apply_style(ctx);

    hud::top_bar(ctx, &world_res.0, &mut flags, &mut advance_events);
    hud::polities_panel(ctx, &world_res);
    hud::event_log_panel(ctx, &world_res, &mut selected);
    hud::selected_state_panel(ctx, &state_res, &selected_state);
    if is_debug() {
        hud::selected_region_panel(ctx, &state_res, &selected_region);
    }
    hud::settings_window(ctx, &mut config_res.0, &mut flags);
}

/// Handles Save/Load button flags.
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

/// Draw labels when zoomed in (view.scale >= 2.0).
fn label_system(
    mut contexts: EguiContexts,
    state_res: Res<states::StateRes>,
    view: Res<CameraView>,
) {
    if view.scale < 2.0 {
        return;
    }
    let ctx = contexts.ctx_mut();
    let screen = ctx.screen_rect();
    let vp_w = screen.width();
    let vp_h = screen.height();
    let cx = view.center.x;
    let cy = view.center.y;
    let scale = view.scale;
    let painter = ctx.layer_painter(egui::LayerId::background());
    let text_color = egui::Color32::from_rgba_premultiplied(230, 230, 210, 220);

    for country in state_res.0.countries.values() {
        let w = world_to_screen(country.centroid_lon, country.centroid_lat, cx, cy, scale, vp_w, vp_h);
        if w.x < -50.0 || w.x > vp_w + 50.0 || w.y < -20.0 || w.y > vp_h + 20.0 {
            continue;
        }
        painter.text(w, egui::Align2::CENTER_CENTER, &country.display, egui::FontId::proportional(15.0), text_color);
    }
    for state in state_res.0.states.values() {
        let w = world_to_screen(state.centroid_lon, state.centroid_lat, cx, cy, scale, vp_w, vp_h);
        if w.x < -30.0 || w.x > vp_w + 30.0 || w.y < -15.0 || w.y > vp_h + 15.0 {
            continue;
        }
        if let Some(c) = state_res.0.countries.get(&state.country_id) {
            if state.display == c.display {
                continue;
            }
        }
        painter.text(w, egui::Align2::CENTER_CENTER, &state.display, egui::FontId::proportional(11.0), egui::Color32::from_rgba_premultiplied(200, 200, 180, 180));
    }
}

fn world_to_screen(lon: f32, lat: f32, cx: f32, cy: f32, scale: f32, vp_w: f32, vp_h: f32) -> egui::Pos2 {
    let wx = lon * (worldmap::TEX_W as f32 / 360.0);
    let wy = lat * (worldmap::TEX_H as f32 / 180.0);
    let sx = (wx - cx) / scale + vp_w * 0.5;
    let sy = -(wy - cy) / scale + vp_h * 0.5;
    egui::Pos2::new(sx, sy)
}

/// Advances the turn when the button is pressed.
fn advance_turn_system(
    mut world_res: ResMut<WorldRes>,
    ai_res: Res<AiRes>,
    mut advance_events: EventReader<AdvanceTurn>,
) {
    for _ in advance_events.read() {
        let _event: GameEvent = run_turn(&mut world_res.0, &*ai_res.0);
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
                errors: vec![FieldError { field: "attacker".into(), error: "x".into() }],
            }),
            narrative_hint: "The banners never moved.".into(),
        };
        let rendered = render_event_details(&[result]);
        assert!(rendered.contains("attacker: x"), "got {rendered:?}");
        assert!(rendered.contains("The banners never moved."), "got {rendered:?}");
    }
}