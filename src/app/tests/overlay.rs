//! Overlay mode at the app boundary: global hotkeys in, window commands,
//! clear color, canvas presentation and saved settings out.

use super::*;
use crate::canvas::CanvasPresentation;
use crate::platform::overlay::OverlayHotkey;
use crate::test_support::TempRoot;
use egui::ViewportCommand;
use egui::viewport::WindowLevel;

/// Presses `hotkey` in another app and returns the window commands SnappyRef
/// sends in answer.
fn press(
    app: &mut SnappyRefApp,
    ctx: &egui::Context,
    host: &FakeOverlayHost,
    hotkey: OverlayHotkey,
) -> Vec<ViewportCommand> {
    host.press(hotkey);
    let output =
        crate::ui::test_frame::run_ui(ctx, Default::default(), |ui| app.drive_overlay(ui.ctx()));
    output.viewport_output[&egui::ViewportId::ROOT]
        .commands
        .clone()
}

/// A context past its first frame, whose theme command would otherwise
/// precede the overlay's window commands.
fn settled_ctx() -> egui::Context {
    let ctx = egui::Context::default();
    crate::ui::test_frame::run_ui(&ctx, Default::default(), |_| {});
    ctx
}

fn clear_color(app: &SnappyRefApp) -> [f32; 4] {
    eframe::App::clear_color(app, &egui::Visuals::dark())
}

#[test]
fn toggle_hotkey_enters_overlay_and_restores_the_board_it_left() {
    let ctx = settled_ctx();
    let mut app = test_app(None);
    let host = FakeOverlayHost::install(&mut app);
    app.sidebar_open = true;

    let entered = press(&mut app, &ctx, &host, OverlayHotkey::Toggle);
    assert_eq!(
        entered,
        vec![
            ViewportCommand::MousePassthrough(true),
            ViewportCommand::WindowLevel(WindowLevel::AlwaysOnTop),
            ViewportCommand::Decorations(false),
        ]
    );
    assert!(app.overlay_active);
    assert!(host.active());
    assert_eq!(
        app.canvas.presentation(),
        CanvasPresentation::Overlay { opacity: 0.6 }
    );
    assert_eq!(clear_color(&app), [0.0, 0.0, 0.0, 0.0]);
    // Overlay holds the window on top without changing the user's setting.
    assert!(!app.settings.always_on_top);

    let left = press(&mut app, &ctx, &host, OverlayHotkey::Toggle);
    assert_eq!(
        left,
        vec![
            ViewportCommand::MousePassthrough(false),
            ViewportCommand::WindowLevel(WindowLevel::Normal),
            ViewportCommand::Decorations(true),
        ]
    );
    assert!(!app.overlay_active);
    assert!(!host.active());
    assert!(app.sidebar_open);
    assert_eq!(app.canvas.presentation(), CanvasPresentation::Board);
    assert_eq!(clear_color(&app)[3], 1.0);
}

#[test]
fn leaving_overlay_keeps_the_window_on_top_when_the_user_chose_it() {
    let ctx = settled_ctx();
    let mut app = test_app(None);
    let host = FakeOverlayHost::install(&mut app);
    app.settings.always_on_top = true;

    press(&mut app, &ctx, &host, OverlayHotkey::Toggle);
    let left = press(&mut app, &ctx, &host, OverlayHotkey::Toggle);

    assert_eq!(
        left,
        vec![
            ViewportCommand::MousePassthrough(false),
            ViewportCommand::WindowLevel(WindowLevel::AlwaysOnTop),
            ViewportCommand::Decorations(true),
        ]
    );
    assert!(app.settings.always_on_top);
}

/// One frame on a window whose content area sits at `inner` on the desktop,
/// with `hotkey` pressed in another app first if given.
fn frame_at(
    app: &mut SnappyRefApp,
    ctx: &egui::Context,
    host: &FakeOverlayHost,
    inner: egui::Rect,
    time: f64,
    hotkey: Option<OverlayHotkey>,
) {
    if let Some(hotkey) = hotkey {
        host.press(hotkey);
    }
    let mut input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, inner.size())),
        time: Some(time),
        ..Default::default()
    };
    input
        .viewports
        .entry(egui::ViewportId::ROOT)
        .or_default()
        .inner_rect = Some(inner);
    crate::ui::test_frame::run_ui(ctx, input, |ui| {
        // logic, then the start of ui, as eframe runs them.
        app.drive_overlay(ui.ctx());
        app.hold_canvas_through_overlay_frame_change(ui.ctx());
        app.update_window_state(ui.ctx());
    });
}

fn pan(app: &SnappyRefApp) -> (f32, f32) {
    let view = app.canvas.viewport_state();
    (view.camera_pan_x, view.camera_pan_y)
}

#[test]
fn images_stay_put_on_screen_while_the_title_bar_hides_and_returns() {
    let ctx = settled_ctx();
    let mut app = test_app(None);
    let host = FakeOverlayHost::install(&mut app);
    app.persist_window_state = true;
    // A maximised 1920x1080 window: a 23-point title bar above the board.
    let board = egui::Rect::from_min_size(egui::pos2(0.0, 23.0), egui::vec2(1920.0, 1057.0));
    let frameless = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1920.0, 1080.0));

    frame_at(
        &mut app,
        &ctx,
        &host,
        board,
        0.0,
        Some(OverlayHotkey::Toggle),
    );
    assert!(app.overlay_active);
    assert_eq!(pan(&app), (0.0, 0.0));
    // The content area grows and moves up 23; its centre moves up 11.5.
    frame_at(&mut app, &ctx, &host, frameless, 0.1, None);
    assert_eq!(pan(&app), (0.0, 11.5));
    frame_at(&mut app, &ctx, &host, frameless, 0.2, None);
    assert_eq!(pan(&app), (0.0, 11.5));
    // The frameless size is never saved as the user's window size.
    assert_eq!(app.window_state.inner_height, None);

    frame_at(
        &mut app,
        &ctx,
        &host,
        frameless,
        1.0,
        Some(OverlayHotkey::Toggle),
    );
    assert!(!app.overlay_active);
    frame_at(&mut app, &ctx, &host, board, 1.1, None);
    assert_eq!(pan(&app), (0.0, 0.0));

    // Once the frame has settled, the window size is saved again, and a move
    // is the user's own: the images move with the window.
    frame_at(&mut app, &ctx, &host, board, 2.0, None);
    assert_eq!(app.window_state.inner_height, Some(1057.0));
    let moved = board.translate(egui::vec2(100.0, 100.0));
    frame_at(&mut app, &ctx, &host, moved, 2.1, None);
    assert_eq!(pan(&app), (0.0, 0.0));
}

#[test]
fn overlay_refuses_without_a_way_out_and_changes_nothing() {
    let ctx = settled_ctx();
    let mut app = test_app(None);
    let host = FakeOverlayHost::install(&mut app);
    host.make_unavailable("Overlay needs Ctrl+Shift+O, and another app holds it.");

    // The Settings switch asks the same way the hotkey does.
    let output = crate::ui::test_frame::run_ui(&ctx, Default::default(), |ui| {
        app.toggle_overlay(ui.ctx());
    });

    assert!(
        output.viewport_output[&egui::ViewportId::ROOT]
            .commands
            .is_empty()
    );
    assert!(!app.overlay_active);
    assert!(!host.active());
    assert_eq!(
        app.status,
        "Overlay needs Ctrl+Shift+O, and another app holds it."
    );
    assert_eq!(app.canvas.presentation(), CanvasPresentation::Board);
}

#[test]
fn opacity_hotkeys_step_the_saved_opacity_only_while_overlay_is_on() {
    let root = TempRoot::new("snappyref-overlay-opacity");
    let library = Library::initialize(root.to_path_buf()).unwrap();
    let ctx = settled_ctx();
    let mut app = test_app(Some(library.clone()));
    let host = FakeOverlayHost::install(&mut app);

    press(&mut app, &ctx, &host, OverlayHotkey::OpacityUp);
    assert_eq!(app.settings.overlay_opacity, 0.6);

    press(&mut app, &ctx, &host, OverlayHotkey::Toggle);
    let mut levels = Vec::new();
    for _ in 0..5 {
        press(&mut app, &ctx, &host, OverlayHotkey::OpacityUp);
        levels.push(app.settings.overlay_opacity);
    }
    assert_eq!(levels, vec![0.7, 0.8, 0.9, 1.0, 1.0]);
    assert_eq!(
        app.canvas.presentation(),
        CanvasPresentation::Overlay { opacity: 1.0 }
    );
    for _ in 0..12 {
        press(&mut app, &ctx, &host, OverlayHotkey::OpacityDown);
    }
    assert_eq!(app.settings.overlay_opacity, 0.1);
    assert_eq!(
        app.canvas.presentation(),
        CanvasPresentation::Overlay { opacity: 0.1 }
    );
    app.flush_persistence();

    // A restart keeps the level and opens on the board, never in overlay.
    let mut reopened = test_app(Some(library.clone()));
    reopened.apply_user_session(library.load_user_session());
    assert_eq!(reopened.settings.overlay_opacity, 0.1);
    assert!(!reopened.overlay_active);
    reopened.sync_canvas_settings();
    assert_eq!(reopened.canvas.presentation(), CanvasPresentation::Board);
}

#[test]
fn overlay_frame_shows_no_sidebar_and_the_board_frame_shows_it_again() {
    let mut app = test_app(None);
    let host = FakeOverlayHost::install(&mut app);
    app.sidebar_open = true;
    app.sidebar_tab = SidebarTab::Settings;
    let mut harness = app_full_harness(app);
    harness.run_steps(4);
    assert!(harness.query_by_label("Overlay").is_some());

    host.press(OverlayHotkey::Toggle);
    harness.run_steps(4);
    assert!(harness.state().overlay_active);
    assert!(harness.query_by_label("Overlay").is_none());
    assert!(harness.query_by_label("Settings").is_none());

    host.press(OverlayHotkey::Toggle);
    harness.run_steps(4);
    assert!(!harness.state().overlay_active);
    assert!(harness.query_by_label("Overlay").is_some());
}

#[test]
fn settings_show_overlay_only_where_the_platform_has_it() {
    let mut app = test_app(None);
    app.sidebar_open = true;
    app.sidebar_tab = SidebarTab::Settings;
    let mut harness = app_full_harness(app);
    harness.run_steps(4);
    assert!(harness.query_by_label("Always on top").is_some());
    assert!(harness.query_by_label("Overlay").is_none());
}

/// Alpha of the raw frame at `pos`, before the artifact composites it over
/// the board background.
fn rendered_alpha(harness: &mut egui_kittest::Harness<'_, SnappyRefApp>, pos: egui::Pos2) -> u8 {
    let frame = harness.render().expect("overlay frame should render");
    frame.get_pixel(pos.x as u32, pos.y as u32).0[3]
}

/// Drives overlay through its global hotkeys on a board with an image, an
/// arrow and the Settings sidebar open. The window flags themselves (see-
/// through surface, click-through) need the native Windows check.
#[test]
fn inspect_overlay_mode_writes_artifact() {
    let mut scenario = InspectScenario::new("overlay-mode");
    let mut app = test_app(None);
    let host = FakeOverlayHost::install(&mut app);
    app.sidebar_open = true;
    app.sidebar_tab = SidebarTab::Settings;
    app.canvas
        .add_annotation(test_canvas_annotation(20, egui::pos2(-240.0, 150.0)));
    let mut harness = app_full_harness(app);
    let ctx = harness.ctx.clone();
    add_inspect_compact_image(
        &mut harness,
        &ctx,
        1,
        300,
        200,
        [220, 40, 40, 255],
        egui::pos2(100.0, 0.0),
    );
    harness.run_steps(4);
    let image_center = inspect_world_to_screen(egui::pos2(100.0, 0.0), test_screen_rect());
    let empty_canvas = egui::pos2(1150.0, 760.0);
    scenario.target(
        "canvas.image",
        "image",
        egui::Rect::from_center_size(image_center, egui::vec2(300.0, 200.0)),
    );

    let board = scenario.capture_screen("screen-000-board", &mut harness);
    scenario.fact(
        "board.transparent-pixels",
        serde_json::json!(board.transparent_pixels),
    );
    scenario.assertion(
        "the board paints every pixel and shows the Overlay switch",
        board.transparent_pixels == 0 && harness.query_by_label("Overlay").is_some(),
    );

    scenario.action("press Ctrl+Shift+O in another app", image_center);
    host.press(OverlayHotkey::Toggle);
    harness.run_steps(4);
    let overlay = scenario.capture_screen("screen-001-overlay", &mut harness);
    let image_alpha = rendered_alpha(&mut harness, image_center);
    let empty_alpha = rendered_alpha(&mut harness, empty_canvas);
    scenario.fact(
        "overlay.transparent-pixels",
        serde_json::json!(overlay.transparent_pixels),
    );
    scenario.fact("overlay.image-alpha", serde_json::json!(image_alpha));
    scenario.fact("overlay.empty-canvas-alpha", serde_json::json!(empty_alpha));
    scenario.assertion(
        "overlay clears the canvas and draws the image at 60%",
        empty_alpha == 0 && image_alpha == 153,
    );
    scenario.assertion(
        "overlay hides the sidebar",
        harness.query_by_label("Overlay").is_none() && harness.query_by_label("Settings").is_none(),
    );

    scenario.action("press Ctrl+Shift+Up twice in another app", image_center);
    host.press(OverlayHotkey::OpacityUp);
    host.press(OverlayHotkey::OpacityUp);
    harness.run_steps(4);
    scenario.capture_screen("screen-002-overlay-80", &mut harness);
    let stepped_alpha = rendered_alpha(&mut harness, image_center);
    scenario.fact(
        "overlay.stepped-image-alpha",
        serde_json::json!(stepped_alpha),
    );
    scenario.assertion(
        "two steps up draw the image at 80%",
        stepped_alpha == 204 && harness.state().settings.overlay_opacity == 0.8,
    );

    scenario.action("press Ctrl+Shift+O again", image_center);
    host.press(OverlayHotkey::Toggle);
    harness.run_steps(4);
    let back = scenario.capture_screen("screen-003-board-again", &mut harness);
    scenario.assertion(
        "leaving overlay brings back the opaque board and the sidebar",
        back.transparent_pixels == 0 && harness.query_by_label("Overlay").is_some(),
    );
    scenario.finish();
}
