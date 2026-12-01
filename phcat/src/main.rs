use bevy::prelude::*;
use bevy_egui::{
    egui, egui::Color32, EguiContexts, EguiPlugin, EguiPreUpdateSet, EguiPrimaryContextPass,
};
use bevy::input::mouse::{MouseMotion, MouseWheel};
use phcat_engine::{
    load_world, run_turn, save_world, Ai, GameEvent, LlmAi, LlmProvider, PlayerAi, PlayerQueue,
    RuleBasedAi, ScriptedAi, ToolResult, WorldState,
};

use std::sync::OnceLock;

static DEBUG_ENABLED: OnceLock<bool> = OnceLock::new();

/// True when `--debug` was passed on the CLI.
fn is_debug() -> bool {
    *DEBUG_ENABLED.get_or_init(|| std::env::args().any(|a| a == "--debug"))
}

/// True when `--debug-ai` was passed on the CLI.
fn is_debug_ai() -> bool {
    *DEBUG_AI_ENABLED.get_or_init(|| std::env::args().any(|a| a == "--debug-ai"))
}

static DEBUG_AI_ENABLED: OnceLock<bool> = OnceLock::new();

/// System sets for ordering UI-related systems in 0.17.
#[derive(SystemSet, Clone, Hash, Debug, Eq, PartialEq)]
struct UiSystemSet;
#[derive(SystemSet, Clone, Hash, Debug, Eq, PartialEq)]
struct LabelSystemSet;
#[derive(SystemSet, Clone, Hash, Debug, Eq, PartialEq)]
struct DebugOverlaySystemSet;
#[derive(SystemSet, Clone, Hash, Debug, Eq, PartialEq)]
struct AdvanceTurnSystemSet;
#[derive(SystemSet, Clone, Hash, Debug, Eq, PartialEq)]
struct SaveLoadSystemSet;
#[derive(SystemSet, Clone, Hash, Debug, Eq, PartialEq)]
struct RegionOverlayVisibilitySystemSet;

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

mod worldmap;
mod states;
mod overlay;
mod vector_borders;
mod config;
mod hud;
mod world_bridge;

/// Resource wrapping the world state.
#[derive(Resource)]
struct WorldRes(WorldState);

/// Resource wrapping the AI.
#[derive(Resource)]
struct AiRes(Box<dyn Ai>);

/// The player's in-progress action, edited in the Actions panel.
#[derive(Resource, Default)]
struct DraftRes(hud::ActionDraft);

/// Handle to the `PlayerAi` pending-action queue, so the UI can enqueue
/// without downcasting the boxed `dyn Ai` resource.
#[derive(Resource, Clone)]
struct QueueRes(PlayerQueue);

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

/// Marks the region-overlay sprite so a system can toggle its visibility.
#[derive(Component)]
struct RegionOverlay;

/// Message for advancing one turn.
#[derive(Message)]
struct AdvanceTurn;

/// Local flags set by ui_system's Save/Load buttons, consumed by save_load_system.
#[derive(Resource, Default)]
struct SaveLoadFlags {
    save: bool,
    load: bool,
    settings: bool,
}

/// Whether the Settings window is open.
///
/// egui owns this in practice (the window's × button writes it); it lives here
/// so it survives the frame. `SaveLoadFlags.settings` is only the one-shot
/// trigger that opens it.
#[derive(Resource, Default)]
struct SettingsOpen(bool);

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
    // Built first: the engine's starting world is generated from the map, so
    // the map data has to exist before any resource is inserted.
    let states = states::StateRes::default();

    let config = config::Config::load();
    let mode = std::env::args()
        .find_map(|a| a.strip_prefix("--ai=").map(|s| s.to_string()))
        .unwrap_or_else(|| config.ai.mode.clone());

    // Build the selected Ai. The PlayerAi queue handle is handed to the UI so
    // it can enqueue without downcasting the boxed `dyn Ai` resource.
    let (ai, queue): (Box<dyn Ai>, Option<QueueRes>) = match mode.as_str() {
        "llm" => {
            let provider = LlmProvider {
                base_url: config.ai.base_url.clone(),
                model: config.ai.model.clone(),
                api_key: config.ai.api_key.clone(),
                timeout_secs: config.ai.timeout_secs,
            };
            (Box::new(LlmAi::new(provider)), None)
        }
        "scripted" => (Box::new(ScriptedAi), None),
        "rule" => (Box::new(RuleBasedAi), None),
        _ => {
            let player_ai = PlayerAi::new();
            let q = QueueRes(player_ai.queue_handle());
            (Box::new(player_ai), Some(q))
        }
    };

    App::new()
        .add_plugins(DefaultPlugins)
        .add_plugins(EguiPlugin::default())
        .insert_resource(WorldRes(demo_world(&states.0)))
        .insert_resource(AiRes(ai))
        .insert_resource(queue.unwrap_or_else(|| QueueRes(PlayerQueue::default())))
        .insert_resource(DraftRes::default())
        .insert_resource(SelectedEvent::default())
        .insert_resource(SelectedState::default())
        .insert_resource(SelectedRegion::default())
        .insert_resource(ConfigRes(config))
        .insert_resource(SaveLoadFlags::default())
        .insert_resource(SettingsOpen::default())
        .insert_resource(CameraView::default())
        .insert_resource(states)
        .add_message::<AdvanceTurn>()
        .add_systems(Startup, setup_world)
        // Input sampling reads egui's pointer state to decide whether a
        // drag/click/scroll belongs to the map or to a panel.
        //
        // The order matters: `drag_pan_system` accumulates into `CameraView`,
        // then `camera_pan_zoom_system` is the single writer of the camera
        // Transform. When both wrote the view and only one wrote the Transform,
        // the camera alternated between two positions each frame — the flicker.
        .add_systems(
            Update,
            (
                drag_pan_system,
                camera_pan_zoom_system,
                map_tile_snap_system,
                map_tile_snap_system,
                click_select_system,
            )
                .chain()
                .after(EguiPreUpdateSet::BeginPass),
        )
        // All egui *drawing* must live in `EguiPrimaryContextPass`, not `Update`.
        //
        // bevy_egui 0.35+ runs egui in multi-pass mode: `begin_pass` happens in
        // PreUpdate and `end_pass` in PostUpdate, and a pass may be discarded and
        // re-run. Drawing from bare `Update` breaks that contract — on the first
        // frame the context has no fonts yet, which is the
        // "No fonts available until first call to Context::run()" panic.
        .add_systems(
            EguiPrimaryContextPass,
            (
                ui_system.in_set(UiSystemSet),
                label_system.in_set(LabelSystemSet),
                debug_overlay_system.in_set(DebugOverlaySystemSet),
            )
                .chain(),
        )
        // Non-egui game logic stays in Update.
        .add_systems(
            Update,
            (
                advance_turn_system.in_set(AdvanceTurnSystemSet),
                save_load_system.in_set(SaveLoadSystemSet),
                region_overlay_visibility_system
                    .in_set(RegionOverlayVisibilitySystemSet),
            )
                .chain(),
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

    // Land sprite at z=0 — a strip of mirror-tiled copies that
    // `map_tile_snap_system` slides and flips as the camera moves, so the
    // map has no visible edge in either direction.
    for offset in -TILE_RADIUS..=TILE_RADIUS {
        commands.spawn((
            Sprite {
                image: handle.clone(),
                custom_size: Some(Vec2::new(worldmap::TEX_W as f32, worldmap::TEX_H as f32)),
                color: Color::WHITE,
                ..Default::default()
            },
            Transform::from_xyz(offset as f32 * worldmap::TEX_W as f32, 0.0, 0.0),
            MapTile { offset },
        ));
    }

    // Raster overlay sprite at z=1.0.
    for offset in -TILE_RADIUS..=TILE_RADIUS {
        commands.spawn((
            Sprite {
                image: overlay_handle.clone(),
                custom_size: Some(Vec2::new(worldmap::TEX_W as f32, worldmap::TEX_H as f32)),
                color: Color::WHITE,
                ..Default::default()
            },
            Transform::from_xyz(offset as f32 * worldmap::TEX_W as f32, 0.0, 1.0),
            MapTile { offset },
        ));
    }

    // Region overlay sprite at z=2.0.
    //
    // Built only in debug runs (the region map is expensive and nothing else
    // uses it), but *shown* per the `show_regions` config toggle. It used to be
    // gated on `--debug` alone, which made the Settings checkbox decorative.
    if is_debug() {
        let region_handle = images.add(overlay::region_overlay_image(&state_res).clone());
        for offset in -TILE_RADIUS..=TILE_RADIUS {
            commands.spawn((
                Sprite {
                    image: region_handle.clone(),
                    custom_size: Some(Vec2::new(worldmap::TEX_W as f32, worldmap::TEX_H as f32)),
                    color: Color::WHITE,
                    ..Default::default()
                },
                Transform::from_xyz(offset as f32 * worldmap::TEX_W as f32, 0.0, 2.0),
                RegionOverlay,
                MapTile { offset },
            ));
        }
    }

    // Vector fill mesh at z=1.5 (crisp state colors when zoomed).
    {
        let mesh = vector_borders::build_fill_mesh(&state_res);
        let handle = meshes.add(mesh);
        for offset in -TILE_RADIUS..=TILE_RADIUS {
            let mat_handle = materials.add(ColorMaterial::from(Color::WHITE));
            commands.spawn((
                Mesh2d(handle.clone()),
                MeshMaterial2d(mat_handle),
                Transform::from_xyz(offset as f32 * worldmap::TEX_W as f32, 0.0, 1.5),
                MapTile { offset },
            ));
        }
    }

    // Vector border mesh at z=3.0 (crisp borders at any zoom).
    {
        let mesh = vector_borders::build_border_mesh(&state_res);
        let handle = meshes.add(mesh);
        for offset in -TILE_RADIUS..=TILE_RADIUS {
            let mat_handle = materials.add(ColorMaterial::from(Color::WHITE));
            commands.spawn((
                Mesh2d(handle.clone()),
                MeshMaterial2d(mat_handle),
                Transform::from_xyz(offset as f32 * worldmap::TEX_W as f32, 0.0, 3.0),
                MapTile { offset },
            ));
        }
    }

    debug_log!("setup_world: camera + sprites spawned");
}

/// Pan (arrow keys / WASD) and zoom (scroll) the camera.
///
/// Both are skipped while egui owns the pointer or a text field has focus, so
/// scrolling inside the event log zooms the log instead of the map.
fn camera_pan_zoom_system(
    mut camera_q: Query<&mut Transform, With<Camera2d>>,
    keys: Res<ButtonInput<KeyCode>>,
    mut scroll_ev: MessageReader<MouseWheel>,
    mut view: ResMut<CameraView>,
    windows: Query<&Window, With<bevy::window::PrimaryWindow>>,
    mut contexts: EguiContexts,
) {
    let mut cam = match camera_q.single_mut() {
        Ok(t) => t,
        Err(_) => return,
    };
    let mut center = view.center;
    let mut scale = view.scale;

    let ctx = match contexts.ctx_mut() {
        Ok(ctx) => ctx,
        Err(_) => return,
    };
    let over_ui = ctx.egui_is_using_pointer() || ctx.is_pointer_over_egui();

    // Drain the queue either way, or a later frame replays stale scroll.
    let events: Vec<bevy::input::mouse::MouseWheel> = scroll_ev.read().cloned().collect();
    if !over_ui {
        for ev in events {
            let factor = (ev.y * 0.025).exp();
            scale = scale / factor;
        }
    }

    // Keyboard panning must not fire while typing in a text field.
    let typing = ctx.egui_wants_keyboard_input();
    let pan_speed = 60.0 * scale;
    if !typing {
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
    }

    // Clamp scale so the map always covers the viewport.
    //
    // Two constraints, and BOTH matter:
    //   - vertically:   map is TEX_H tall, so scale <= TEX_H / screen_h
    //   - horizontally: the map repeats every TEX_W, and a single tile must
    //     cover the screen width, so scale <= TEX_W / screen_w
    // Without the horizontal bound an ultrawide window at max zoom-out would
    // see past the edge of the tile and show the gray background.
    let (win_w, win_h) = match windows.single() {
        Ok(window) => (window.width(), window.height()),
        Err(_) => (1920.0, 1080.0),
    };
    let min_scale = 0.01;
    let max_scale = ((worldmap::TEX_H as f32 / win_h)
        .min(worldmap::TEX_W as f32 / win_w))
        .max(min_scale);
    scale = scale.clamp(min_scale, max_scale);

    // Clamp Y so the gray void above/below is never visible.
    // Visible half-height in world units = screen_h * scale / 2.
    // Map spans y in [-TEX_H/2, +TEX_H/2].
    let half_screen_h = win_h * scale / 2.0;
    let max_y = (worldmap::TEX_H as f32 / 2.0 - half_screen_h).max(0.0);
    center.y = center.y.clamp(-max_y, max_y);

    // X is deliberately NOT wrapped or clamped.
    //
    // Wrapping camera.x with rem_euclid() teleported the camera to the far
    // end of the map at the seam; because the wrap boundary is a floating
    // point knife-edge, the camera flipped between the two ends on alternate
    // frames — that was the "flickering between two map states". Endless
    // horizontal scroll instead comes from `map_tile_snap_system`, which
    // slides the map layers in whole TEX_W steps so the repetition is
    // invisible.

    view.center = center;
    view.scale = scale;
    cam.translation = Vec3::new(center.x, center.y, 1.0);
    cam.scale = Vec3::new(scale, scale, 1.0);
}

/// Marks a map layer that repeats horizontally as the camera scrolls.
///
/// The map is an endless strip built from mirror-tiled copies: tile *n* is
/// flipped when *n* is odd. Because a mirrored tile's edge pixels are the
// same as its neighbour's, the seam is invisible — the world reads as one
/// continuous strip rather than a hard reset every `TEX_W` units.
#[derive(Component)]
struct MapTile {
    /// This tile's index relative to the camera's current tile.
    offset: i32,
}

/// How many tiles each layer keeps alive either side of the camera.
///
/// One tile spans `TEX_W` world units; the widest view (max zoom-out on a
/// 4K window) is under two tiles across, so ±1 is ample and costs 3 sprites
/// per layer.
const TILE_RADIUS: i32 = 1;

/// Slide the map layers in whole `TEX_W` steps.
///
/// Each layer keeps `2*TILE_RADIUS+1` copies, all facing the same way. This is
/// seamless *without* mirroring because an equirectangular map is naturally
/// periodic: lon −180 and lon +180 are the same meridian, so the right edge of
/// one tile continues into the left edge of the next. Mirroring alternate tiles
/// (an earlier approach) was seamless too, but it flipped the world's
/// direction every tile, which read as the map changing orientation.
///
/// The camera itself is never wrapped, so there is no floating-point
/// knife-edge to flicker on.
///
/// Runs after `camera_pan_zoom_system` so it reads the final camera position.
fn map_tile_snap_system(
    camera_q: Query<&Transform, With<Camera2d>>,
    mut tiles: Query<(&mut Transform, &MapTile), Without<Camera2d>>,
) {
    let cam_x = match camera_q.single() {
        Ok(t) => t.translation.x,
        Err(_) => return,
    };
    let period = worldmap::TEX_W as f32;
    let base = (cam_x / period).round() as i32;

    for (mut transform, tile) in tiles.iter_mut() {
        let index = base + tile.offset;
        transform.translation.x = index as f32 * period;
        // Always face the same direction: the map is periodic, not mirrored.
        transform.scale.x = 1.0;
    }
}

/// Drag-to-pan while either mouse button is held.
///
/// Drag-to-pan while either mouse button is held.
///
/// Only *accumulates* a pending pan into `CameraView`; applying it to the
/// camera Transform is `camera_pan_zoom_system`'s job. Two systems both writing
/// `view.center` and only one of them touching the Transform made the camera
/// flip between two positions every frame — that was the flicker.
///
/// A drag that egui has claimed (window move/resize, scrollbar, slider) must
/// not also pan the map.
fn drag_pan_system(
    mut motion_ev: MessageReader<MouseMotion>,
    mouse: Res<ButtonInput<MouseButton>>,
    mut view: ResMut<CameraView>,
    mut contexts: EguiContexts,
) {
    let dragging = mouse.pressed(MouseButton::Left) || mouse.pressed(MouseButton::Right);
    if !dragging {
        for _ in motion_ev.read() {}
        return;
    }
    // `egui_is_using_pointer` is true while egui is actively dragging something.
    if contexts.ctx_mut().map(|ctx| ctx.egui_is_using_pointer()).unwrap_or(false) {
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
///
/// Clicks that land on a UI panel are ignored, so clicking a window does not
/// also select whatever map feature happens to sit behind it.
fn click_select_system(
    mut selected: ResMut<SelectedState>,
    mut selected_region: ResMut<SelectedRegion>,
    state_res: Res<states::StateRes>,
    view: Res<CameraView>,
    mouse: Res<ButtonInput<MouseButton>>,
    windows: Query<&Window, With<bevy::window::PrimaryWindow>>,
    mut contexts: EguiContexts,
) {
    if !mouse.just_pressed(MouseButton::Left) {
        return;
    }
    // Either condition means egui consumed this click.
    if contexts.ctx_mut().map(|ctx| ctx.egui_is_using_pointer() || ctx.is_pointer_over_egui()).unwrap_or(false) {
        return;
    }
    let win = match windows.single() {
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
    let ctx = match contexts.ctx_mut() {
        Ok(ctx) => ctx,
        Err(_) => return,
    };
    egui::Window::new("Debug")
        .anchor(egui::Align2::LEFT_BOTTOM, egui::vec2(8.0, -8.0))
        .resizable(false)
        .show(ctx, |ui| {
            let cam = camera_q.single().ok();
            let spr = sprite_q.single().ok();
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

/// The starting scenario: the real map, bridged into the engine.
///
/// Replaces the old hardcoded 3-polity stub, which had no regions at all and
/// therefore made every `resolve_combat` / `resolve_diplomacy` /
/// `resolve_economy` call fail stage-2 ID validation.
///
/// `states` is passed in rather than read from the `StateRes` resource so this
/// stays a plain function the tests can call directly.
fn demo_world(states: &states::States) -> WorldState {
    world_bridge::world_from_states(states, 0)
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
    mut advance_events: MessageWriter<AdvanceTurn>,
    mut draft: ResMut<DraftRes>,
    queue: Res<QueueRes>,
    mut settings_open: ResMut<SettingsOpen>,
) {
    let scale = config_res.0.appearance.ui_scale;
    // Panel opacity comes from config rather than a hardcoded 224, so the
    // Settings slider now actually changes the panels.
    let opacity = 1.0 - config_res.0.appearance.panel_alpha;
    let ctx = match contexts.ctx_mut() {
        Ok(ctx) => ctx,
        Err(_) => return,
    };
    if (ctx.pixels_per_point() - scale).abs() > 0.001 {
        ctx.set_pixels_per_point(scale);
    }
    hud::apply_style(ctx);

    hud::top_bar(ctx, &world_res.0, &mut flags, &mut advance_events, opacity);
    hud::polities_panel(ctx, &world_res, opacity);
    // The action panel is the player's verb set; without it the only control
    // was Advance Turn and turns resolved nothing.
    hud::action_panel(ctx, &world_res, &mut draft.0, queue.0.clone(), opacity);
    hud::event_log_panel(ctx, &world_res, &mut selected, opacity);
    hud::selected_state_panel(ctx, &state_res, &selected_state, opacity);
    if is_debug() {
        hud::selected_region_panel(ctx, &state_res, &selected_region, opacity);
    }
    hud::settings_window(ctx, &mut config_res.0, &mut flags, &mut settings_open.0);
}
/// Show or hide the region overlay to match the `show_regions` setting.
///
/// Only meaningful in debug runs, since that is the only time the sprite is
/// spawned; in a normal run this is a no-op.
fn region_overlay_visibility_system(
    mut query: Query<&mut Visibility, With<RegionOverlay>>,
    config: Res<ConfigRes>,
) {
    let visible = config.0.appearance.show_regions;
    for mut vis in query.iter_mut() {
        *vis = if visible { Visibility::Visible } else { Visibility::Hidden };
    }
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

/// Plain-text rendering of an event's resolved calls.
///
/// Shares the engine's detail renderer with the on-screen panel so the two
/// cannot drift apart.
pub fn render_event_details(results: &[ToolResult]) -> String {
    phcat_engine::render_event(results)
}

/// Render one resolved tool call for the event detail panel.
///
/// Delegates to the engine's detail layer, which writes a per-category
/// narrative from the resolved numbers. This used to print `{:?}` of the
/// outcome, which was accurate but unreadable.
fn render_result_detail(ui: &mut egui::Ui, result: &ToolResult) {
    let rendered = phcat_engine::render_detail(result);
    for line in rendered.lines() {
        if line.starts_with("  • ") {
            ui.colored_label(hud::m3::ERROR, line.trim_start());
        } else {
            ui.label(line);
        }
    }
    ui.add_space(4.0);
    ui.separator();
}

/// Draw labels when zoomed in.
///
/// Three things this must get right:
///
/// * **A stable frame.** `ctx.layer_painter` allocates on the *foreground*
///   layer, which egui clears and re-emits every frame. Painting there from a
///   system that runs at a different point in the frame than the panels makes
///   text shimmer. The background layer is persistent, so labels are stable.
/// * **Hysteresis.** A hard `scale >= 2.0` threshold makes every label pop in
///   and out as the zoom hovers on the boundary. Labels fade in over a band
///   instead.
/// * **Mirrored tiles.** The map is mirror-tiled, so a label's screen position
///   depends on which tile it lands in. Each label is drawn once per visible
///   tile, reflected when that tile is odd — otherwise labels would drift off
///   their regions as you scroll.
///
/// City labels are a separate, much higher zoom band: the populated-places
/// dataset has ~7,300 entries, so drawing them at country zoom would be both
/// unreadable and slow. They fade in from 4.0x.
fn label_system(
    mut contexts: EguiContexts,
    state_res: Res<states::StateRes>,
    view: Res<CameraView>,
) {
    // Country/state labels: fade in between 1.6x and 2.4x.
    let alpha = ((view.scale - 1.6) / 0.8).clamp(0.0, 1.0);
    // City labels: a much higher band, since there are ~7,300 of them.
    let city_alpha = ((view.scale - 4.0) / 1.5).clamp(0.0, 1.0);
    if alpha <= 0.0 && city_alpha <= 0.0 {
        return;
    }
    let ctx = match contexts.ctx_mut() {
        Ok(ctx) => ctx,
        Err(_) => return,
    };
    let screen = ctx.content_rect();
    let vp_w = screen.width();
    let vp_h = screen.height();
    let cx = view.center.x;
    let cy = view.center.y;
    let scale = view.scale;
    // Background layer: persistent across frames, unlike the foreground layer
    // `layer_painter` would pick by default.
    let painter = ctx.layer_painter(egui::LayerId::background());

    // Which tiles are currently visible. The camera sits in tile
    // `round(cx / TEX_W)`; ±TILE_RADIUS covers the viewport at max zoom-out.
    let period = worldmap::TEX_W as f32;
    let base_tile = (cx / period).round() as i32;
    let tiles: Vec<i32> = (-TILE_RADIUS..=TILE_RADIUS)
        .map(|o| base_tile + o)
        .collect();

    let country_color = Color32::from_rgba_premultiplied(230, 230, 210, (220.0 * alpha) as u8);
    let state_color = Color32::from_rgba_premultiplied(200, 200, 180, (180.0 * alpha) as u8);
    let city_color = Color32::from_rgba_premultiplied(235, 225, 200, (200.0 * city_alpha) as u8);

    // Draw one label into every visible tile it lands in.
    //
    // Each tile is a copy of the world offset by `index * TEX_W`, so a label's
    // screen position must include that offset — without it every label would
    // be pinned to tile 0's coordinates and appear frozen while the map
    // scrolls underneath.
    let draw = |lon: f32, lat: f32, text: &str, size: f32, color: Color32| {
        for &tile in &tiles {
            let tile_offset = tile as f32 * period;
            let w = world_to_screen_offset(lon, lat, cx, cy, scale, vp_w, vp_h, tile_offset);
            if w.x < -80.0 || w.x > vp_w + 80.0 || w.y < -30.0 || w.y > vp_h + 30.0 {
                continue;
            }
            painter.text(
                w,
                egui::Align2::CENTER_CENTER,
                text,
                egui::FontId::proportional(size),
                color,
            );
        }
    };

    if alpha > 0.0 {
        for country in state_res.0.countries.values() {
            draw(
                country.centroid_lon,
                country.centroid_lat,
                &country.display,
                15.0,
                country_color,
            );
        }
        for state in state_res.0.states.values() {
            if let Some(c) = state_res.0.countries.get(&state.country_id) {
                if state.display == c.display {
                    continue;
                }
            }
            draw(
                state.centroid_lon,
                state.centroid_lat,
                &state.display,
                11.0,
                state_color,
            );
        }
    }

    // Cities: only the largest, and only when zoomed in far enough that they
    // don't collide into an unreadable mass.
    if city_alpha > 0.0 {
        for state in state_res.0.states.values() {
            if state.population < 500_000 {
                continue;
            }
            draw(
                state.centroid_lon,
                state.centroid_lat,
                &state.seed_name,
                10.0,
                city_color,
            );
        }
    }
}


/// As [`world_to_screen`], but for a copy of the map shifted by `tile_offset`
/// world units. The map repeats every `TEX_W`, so tile *n* is the same world
/// drawn `n * TEX_W` further along.
fn world_to_screen_offset(
    lon: f32,
    lat: f32,
    cx: f32,
    cy: f32,
    scale: f32,
    vp_w: f32,
    vp_h: f32,
    tile_offset: f32,
) -> egui::Pos2 {
    let wx = lon * (worldmap::TEX_W as f32 / 360.0) + tile_offset;
    let wy = lat * (worldmap::TEX_H as f32 / 180.0);
    let sx = (wx - cx) / scale + vp_w * 0.5;
    let sy = -(wy - cy) / scale + vp_h * 0.5;
    egui::Pos2::new(sx, sy)
}

/// Advances the turn when the button is pressed.
fn advance_turn_system(
    mut world_res: ResMut<WorldRes>,
    ai_res: Res<AiRes>,
    mut advance_events: MessageReader<AdvanceTurn>,
) {
    for _ in advance_events.read() {
        let _event: GameEvent = run_turn(&mut world_res.0, &*ai_res.0);
        
        // Debug AI: log the raw response
        if is_debug_ai() {
            if let Some(raw) = ai_res.0.last_raw_response() {
                debug_log!("=== LLM RAW RESPONSE ===\n{}\n=== END ===", raw);
            }
        }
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
        let e = run_turn(&mut w, &PlayerAi::new());
        assert_eq!(e.round, 1);
    }

    #[test]
    fn demo_world_has_polities() {
        // The bridge builds one polity per country; the map has ~250. The
        // exact count is asserted in states.rs tests (slow, ~40s), so here we
        // only pin the shape the HUD depends on.
        let w = demo_world(&mini_states());
        assert_eq!(w.polities.len(), 2);
        assert_eq!(w.regions.len(), 4);
    }

    /// Minimal map for the app-level tests, so they stay fast.
    fn mini_states() -> states::States {
        use std::collections::HashMap;
        let mut s = states::States {
            states: HashMap::new(),
            countries: HashMap::new(),
            regions: HashMap::new(),
            region_list: Vec::new(),
            region_map: Vec::new(),
            rmap_w: 0,
            rmap_h: 0,
            state_map: Vec::new(),
            map_w: 0,
            map_h: 0,
            state_list: Vec::new(),
        };
        for (cid, name) in [("country_france", "France"), ("country_england", "England")] {
            s.countries.insert(
                cid.to_string(),
                states::Country {
                    id: cid.to_string(),
                    display: name.to_string(),
                    iso_a2: String::new(),
                    iso_a3: String::new(),
                    color: [0.5, 0.5, 0.8],
                    centroid_lon: 0.0,
                    centroid_lat: 0.0,
                    state_ids: Vec::new(),
                },
            );
        }
        for (rid, cid) in [
            ("region_0", "country_france"),
            ("region_1", "country_france"),
            ("region_2", "country_england"),
            ("region_3", "country_england"),
        ] {
            s.regions.insert(
                rid.to_string(),
                states::Region {
                    id: rid.to_string(),
                    display: rid.to_string(),
                    country_id: cid.to_string(),
                    state_ids: Vec::new(),
                    color: [0.5, 0.5, 0.5],
                    centroid_lon: 0.0,
                    centroid_lat: 0.0,
                    population: 1_000,
                },
            );
        }
        s
    }

    #[test]
    fn failed_tool_call_surfaces_error_in_event() {
        let result = ToolResult {
            tool: phcat_engine::ToolKind::ResolveCombat,
            description: "attacker strikes".into(),
            outcome: phcat_engine::Outcome::Error(ValidationError {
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
