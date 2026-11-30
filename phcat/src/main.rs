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
            // 1 world unit = 1 pixel at zoom 1.0. The 4096px texture
            // spans 4096px; we scale the camera to fit ~1200px viewport.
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
    debug_log!(
        "setup_world: image {}x{}, {} bytes",
        img.width(),
        img.height(),
        img.data.len()
    );
    let handle = images.add(img);
    debug_log!("setup_world: image handle added, images.len()={}", images.len());

    // Overlay image (country/state tint + borders).
    let overlay_img = overlay::overlay_image(&state_res).clone();
    let overlay_handle = images.add(overlay_img);

    // Camera: centered on (0,0).
    commands.spawn(Camera2d);

    // Sprite at world origin. custom_size = texture size (1:1 world units).
    // Pan/zoom is done by moving/scaling the camera, not the sprite.
    commands.spawn((
        Sprite {
            image: handle,
            custom_size: Some(Vec2::new(
                worldmap::TEX_W as f32,
                worldmap::TEX_H as f32,
            )),
            color: Color::WHITE,
            ..Default::default()
        },
        Transform::from_xyz(0.0, 0.0, 0.0),
    ));

    // Overlay sprite above land (z=1.0).
    commands.spawn((
        Sprite {
            image: overlay_handle,
            custom_size: Some(Vec2::new(
                worldmap::TEX_W as f32,
                worldmap::TEX_H as f32,
            )),
            color: Color::WHITE,
            ..Default::default()
        },
        Transform::from_xyz(0.0, 0.0, 1.0),
    ));

    // Debug-only region overlay sprite (z=2.0, above state overlay).
    if is_debug() {
        let region_img = overlay::region_overlay_image(&state_res).clone();
        let region_handle = images.add(region_img);
        commands.spawn((
            Sprite {
                image: region_handle,
                custom_size: Some(Vec2::new(
                    worldmap::TEX_W as f32,
                    worldmap::TEX_H as f32,
                )),
                color: Color::WHITE,
                ..Default::default()
            },
            Transform::from_xyz(0.0, 0.0, 2.0),
        ));
    }

    // Vector fill mesh (crisp state colors at any zoom). Rendered above the
    // raster overlay (z=1.5) so zoomed-in fills are vector geometry.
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

    // Vector border mesh (crisp at any zoom). Rendered above the raster
    // overlay so borders stay sharp when zoomed in.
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

    // Zoom via scroll.
    for ev in scroll_ev.read() {
        let factor = (ev.y * 0.025).exp();
        scale = (scale / factor).clamp(0.01, 5.0);
    }

    // Keyboard pan, speed proportional to scale.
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

    // Move camera; scale = world units per pixel.
    // At scale 0.3, 1 world unit = 0.3px, so 4096 units = 1229px.
    cam.translation = Vec3::new(center.x, center.y, 1.0);
    cam.scale = Vec3::new(scale, scale, 1.0);
}

/// Drag-to-pan: while either mouse button is held, mouse motion pans the
/// camera. Left button also selects on click (short press without drag).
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

/// Click-to-select: a left click picks the state (and region, in debug)
/// under the cursor via the per-pixel maps. Clicking ocean clears selection.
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
    // Screen -> world.
    let wx = (cursor.x - vp_w * 0.5) * view.scale + view.center.x;
    let wy = -(cursor.y - vp_h * 0.5) * view.scale + view.center.y;
    // World -> texture pixel.
    let tex_x = ((wx / (worldmap::TEX_W as f32 / 360.0) + 180.0) / 360.0
        * worldmap::TEX_W as f32) as u32;
    let tex_y = ((90.0 - wy / (worldmap::TEX_H as f32 / 180.0)) / 180.0
        * worldmap::TEX_H as f32) as u32;
    selected.0 = overlay::pick_state(&state_res, tex_x, tex_y);
    if is_debug() {
        // Derive the region from the selected state (not the cursor), so the
        // panel always shows the region that actually contains the state.
        selected_region.0 = selected.0.as_ref().and_then(|sid| {
            state_res.0.states.get(sid).and_then(|_st| {
                state_res.0.regions.values()
                    .find(|r| r.state_ids.iter().any(|s| s == sid))
                    .map(|r| r.id.clone())
            })
        });
    }

    debug_log!("setup_world: camera + sprites spawned");
}

/// Debug overlay: shows camera/sprite state and image stats in a corner.
/// Only runs when `--debug` is passed.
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
                    ui.label(format!(
                        "image: {}x{}",
                        img.width(),
                        img.height()
                    ));
                    let data = &img.data;
                    let non_zero = data.iter().filter(|&&b| b != 0).count();
                    ui.label(format!(
                        "image bytes: {} (non-zero: {})",
                        data.len(),
                        non_zero
                    ));
                } else {
                    ui.label("image: NOT FOUND in Assets");
                }
            }
            ui.label(format!("images loaded: {}", images.len()));
        });
}

/// A small starting scenario so the polity list is not empty on first launch.
fn demo_world() -> WorldState {
    let mut w = WorldState::new(0);
    w.date = "Spring 2020".to_string();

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
    ctx.set_style(style);
}

/// System that draws the UI overlay and handles button clicks.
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
    // Apply UI scale from config (only when changed).
    let scale = config_res.0.appearance.ui_scale;
    if (contexts.ctx_mut().pixels_per_point() - scale).abs() > 0.001 {
        contexts.ctx_mut().set_pixels_per_point(scale);
    }
    main_ui_style(contexts.ctx_mut());
    let world = &world_res.0;
    let ctx = contexts.ctx_mut();

    egui::Window::new("PHCAT")
        .anchor(egui::Align2::CENTER_TOP, egui::vec2(0.0, 12.0))
        .resizable(false)
        .collapsible(false)
        .frame(
            egui::Frame::window(&ctx.style())
                .fill(egui::Color32::from_rgba_premultiplied(33, 31, 38, 224))
                .stroke(egui::Stroke::new(1.0, egui::Color32::from_rgba_premultiplied(73, 69, 79, 255)))
                .rounding(egui::Rounding::same(12.0))
                .shadow(egui::epaint::Shadow {
                    offset: egui::vec2(0.0, 2.0),
                    blur: 8.0,
                    spread: 0.0,
                    color: egui::Color32::from_rgba_premultiplied(0, 0, 0, 128),
                })
                .inner_margin(egui::Margin::symmetric(16.0, 10.0)),
        )
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.add(egui::Label::new(
                    egui::RichText::new("PHCAT").font(egui::FontId::proportional(18.0)).color(egui::Color32::from_rgb(230, 224, 233)),
                ));
                ui.add_space(8.0);
                ui.label(egui::RichText::new(&world.date).color(egui::Color32::from_rgb(202, 196, 208)));
                ui.label(egui::RichText::new(format!("Round {}", world.round)).color(egui::Color32::from_rgb(202, 196, 208)));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.add(egui::Button::new(
                        egui::RichText::new("Load").color(egui::Color32::from_rgb(208, 188, 255)),
                    ).frame(false)).clicked() {
                        flags.load = true;
                    }
                    if ui.add(egui::Button::new(
                        egui::RichText::new("Save").color(egui::Color32::from_rgb(208, 188, 255)),
                    ).frame(false)).clicked() {
                        flags.save = true;
                    }
                    if ui.add(egui::Button::new(
                        egui::RichText::new("Advance Turn").color(egui::Color32::from_rgb(56, 30, 114)),
                    ).fill(egui::Color32::from_rgb(208, 188, 255))).clicked() {
                        advance_events.send(AdvanceTurn);
                    }
                    if ui.add(egui::Button::new(
                        egui::RichText::new("⚙").color(egui::Color32::from_rgb(202, 196, 208)),
                    ).frame(false)).clicked() {
                        flags.settings = true;
                    }
                });
            });
        });

    egui::Window::new("Polities")
        .anchor(egui::Align2::LEFT_TOP, egui::vec2(12.0, 48.0))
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

    // Selected State panel (bottom-left).
    egui::Window::new("Selected State")
        .anchor(egui::Align2::LEFT_BOTTOM, egui::vec2(12.0, -12.0))
        .resizable(true)
        .min_width(180.0)
        .show(ctx, |ui| {
            if let Some(sid) = &selected_state.0 {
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
                        egui::Color32::from_rgb(
                            (r * 255.0) as u8,
                            (g * 255.0) as u8,
                            (b * 255.0) as u8,
                        ),
                        "■ State color",
                    );
                } else {
                    ui.weak("(state data missing)");
                }
            } else {
                ui.weak("(click a state to select)");
            }
        });

    // Debug-only Selected Region panel.
    if is_debug() {
        egui::Window::new("Selected Region (debug)")
            .anchor(egui::Align2::LEFT_BOTTOM, egui::vec2(12.0, -220.0))
            .resizable(true)
            .min_width(180.0)
            .show(ctx, |ui| {
                if let Some(rid) = &selected_region.0 {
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
                            egui::Color32::from_rgb(
                                (r * 255.0) as u8,
                                (g * 255.0) as u8,
                                (b * 255.0) as u8,
                            ),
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

    egui::Window::new("Event Log")
        .anchor(egui::Align2::RIGHT_TOP, egui::vec2(-12.0, 48.0))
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

    // Settings window (toggled by the gear button).
    if flags.settings {
        flags.settings = false;
        egui::Window::new("Settings")
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .resizable(false)
            .frame(
                egui::Frame::window(&ctx.style())
                    .fill(egui::Color32::from_rgba_premultiplied(15, 13, 19, 235))
                    .stroke(egui::Stroke::new(1.0, egui::Color32::from_rgb(73, 69, 79)))
                    .rounding(egui::Rounding::same(16.0))
                    .inner_margin(egui::Margin::same(20.0)),
            )
            .show(ctx, |ui| {
                ui.add(egui::Label::new(
                    egui::RichText::new("Appearance").font(egui::FontId::proportional(18.0)).color(egui::Color32::from_rgb(230, 224, 233)),
                ));
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.label("UI Scale");
                    ui.add(egui::DragValue::new(&mut config_res.0.appearance.ui_scale).speed(0.05).clamp_range(0.5..=3.0));
                });
                ui.horizontal(|ui| {
                    ui.label("Panel Transparency");
                    ui.add(egui::DragValue::new(&mut config_res.0.appearance.panel_alpha).speed(0.01).clamp_range(0.0..=0.9));
                });
                ui.checkbox(&mut config_res.0.appearance.show_regions, "Show region overlay (debug)");
                ui.add_space(8.0);
                if ui.button("Save Config").clicked() {
                    config_res.0.save();
                }
            });
    }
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

/// Draw state/country labels when zoomed in (view.scale >= 2.0).
///
/// World→screen transform: the land sprite is centered at origin with size
/// TEX_W×TEX_H world units. Texture pixel (px,py) maps to world
/// (px - TEX_W/2, TEX_H/2 - py). A world point w appears on screen at
/// ((w - center)/scale) + viewport_center, with y negated (screen y is down).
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

    // Draw country labels (larger) and state labels (smaller).
    // Only draw states whose seed is on-screen.
    let text_color = egui::Color32::from_rgba_premultiplied(230, 230, 210, 220);

    for country in state_res.0.countries.values() {
        let w = world_to_screen(country.centroid_lon, country.centroid_lat, cx, cy, scale, vp_w, vp_h);
        if w.x < -50.0 || w.x > vp_w + 50.0 || w.y < -20.0 || w.y > vp_h + 20.0 {
            continue;
        }
        painter.text(
            w,
            egui::Align2::CENTER_CENTER,
            &country.display,
            egui::FontId::proportional(15.0),
            text_color,
        );
    }

    for state in state_res.0.states.values() {
        let w = world_to_screen(state.centroid_lon, state.centroid_lat, cx, cy, scale, vp_w, vp_h);
        if w.x < -30.0 || w.x > vp_w + 30.0 || w.y < -15.0 || w.y > vp_h + 15.0 {
            continue;
        }
        // Skip if state name equals country name (avoid clutter).
        if let Some(c) = state_res.0.countries.get(&state.country_id) {
            if state.display == c.display {
                continue;
            }
        }
        painter.text(
            w,
            egui::Align2::CENTER_CENTER,
            &state.display,
            egui::FontId::proportional(11.0),
            egui::Color32::from_rgba_premultiplied(200, 200, 180, 180),
        );
    }
}

/// Project (lon, lat) to screen coordinates given camera state.
fn world_to_screen(
    lon: f32,
    lat: f32,
    cx: f32,
    cy: f32,
    scale: f32,
    vp_w: f32,
    vp_h: f32,
) -> egui::Pos2 {
    // World position of (lon,lat): sprite centered at origin, size TEX_W×TEX_H.
    let wx = lon * (worldmap::TEX_W as f32 / 360.0);
    let wy = lat * (worldmap::TEX_H as f32 / 180.0);
    // Camera: screen = (world - center)/scale + viewport_center, y negated.
    let sx = (wx - cx) / scale + vp_w * 0.5;
    let sy = -(wy - cy) / scale + vp_h * 0.5;
    egui::Pos2::new(sx, sy)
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