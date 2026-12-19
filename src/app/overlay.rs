//! Overlay mode: the board's images float over other apps, see-through and
//! click-through, until the toggle hotkey brings the board back.
//!
//! Overlay is a session mode, never a saved setting, so a launch never opens
//! as a window that ignores the mouse. Only its opacity persists. While it is
//! on the window shows nothing but images: the title bar hides too, and the
//! sidebar, search, menus and status line keep their state and return as they
//! were when it ends.
//!
//! Hiding the title bar moves and resizes the window's content area, which
//! would shift every image on screen. The canvas is held still instead, so a
//! reference stays exactly over what it was traced against.

use eframe::egui;

use super::SnappyRefApp;
use crate::canvas::{CanvasInputPolicy, CanvasPresentation};
use crate::data::WorkspaceSettings;
use crate::platform::overlay::{OverlayHotkey, window_commands};

/// How long after a toggle the window frame may still be changing. Moves
/// after that are the user's, and the images move with the window as usual.
const FRAME_CHANGE_SECONDS: f64 = 0.5;

/// The canvas centre in desktop coordinates as overlay toggled.
#[derive(Clone, Copy, Debug)]
pub(super) struct CanvasAnchor {
    screen_center: egui::Pos2,
    until: f64,
}

/// The canvas centre in desktop coordinates, or None before the window
/// reports where it is.
fn canvas_screen_center(ctx: &egui::Context) -> Option<egui::Pos2> {
    let inner = ctx.input(|input| input.viewport().inner_rect)?;
    Some(inner.min + ctx.viewport_rect().center().to_vec2())
}

impl SnappyRefApp {
    pub(super) fn canvas_presentation(&self) -> CanvasPresentation {
        if self.overlay_active {
            CanvasPresentation::Overlay {
                opacity: self.settings.overlay_opacity,
            }
        } else {
            CanvasPresentation::Board
        }
    }

    /// Why overlay cannot start now, or None when it can. Overlay never
    /// starts without the hotkey that ends it.
    pub(super) fn overlay_refusal(&self) -> Option<String> {
        if let Some(reason) = self.overlay_host.unavailable_reason() {
            return Some(reason);
        }
        self.modal_open()
            .then(|| "Close the open dialog before turning on overlay".to_owned())
    }

    /// Turns overlay on, or says why it cannot and changes nothing.
    pub(super) fn enter_overlay(&mut self, ctx: &egui::Context) -> Result<(), String> {
        if self.overlay_active {
            return Ok(());
        }
        if let Some(reason) = self.overlay_refusal() {
            return Err(reason);
        }
        self.overlay_active = true;
        // A context menu belongs to the click that opened it.
        self.context_menu_pos = None;
        if let Some(warning) = self.overlay_host.set_active(true) {
            self.status = warning;
        }
        self.apply_overlay_window(ctx);
        Ok(())
    }

    pub(super) fn leave_overlay(&mut self, ctx: &egui::Context) {
        if !self.overlay_active {
            return;
        }
        self.overlay_active = false;
        self.overlay_host.set_active(false);
        self.apply_overlay_window(ctx);
    }

    pub(super) fn toggle_overlay(&mut self, ctx: &egui::Context) {
        if self.overlay_active {
            self.leave_overlay(ctx);
        } else if let Err(reason) = self.enter_overlay(ctx) {
            self.status = reason;
        }
    }

    fn apply_overlay_window(&mut self, ctx: &egui::Context) {
        for command in window_commands(self.overlay_active, self.settings.always_on_top) {
            ctx.send_viewport_cmd(command);
        }
        self.overlay_canvas_anchor = canvas_screen_center(ctx).map(|screen_center| CanvasAnchor {
            screen_center,
            until: ctx.input(|input| input.time) + FRAME_CHANGE_SECONDS,
        });
        self.sync_canvas_settings();
        ctx.request_repaint();
        ctx.request_repaint_after(std::time::Duration::from_secs_f64(FRAME_CHANGE_SECONDS));
    }

    /// Cancels any move of the canvas centre on screen while the title bar
    /// hides or returns, so the images stay where they were.
    pub(super) fn hold_canvas_through_overlay_frame_change(&mut self, ctx: &egui::Context) {
        let Some(anchor) = self.overlay_canvas_anchor else {
            return;
        };
        let Some(screen_center) = canvas_screen_center(ctx) else {
            return;
        };
        self.canvas.pan_by(anchor.screen_center - screen_center);
        self.overlay_canvas_anchor =
            (ctx.input(|input| input.time) < anchor.until).then_some(CanvasAnchor {
                screen_center,
                until: anchor.until,
            });
    }

    /// Steps the saved overlay opacity by one step up (`1`) or down (`-1`).
    pub(super) fn step_overlay_opacity(&mut self, ctx: &egui::Context, direction: f32) {
        let next = WorkspaceSettings::clamp_overlay_opacity(
            self.settings.overlay_opacity + direction * WorkspaceSettings::OVERLAY_OPACITY_STEP,
        );
        if next == self.settings.overlay_opacity {
            return;
        }
        self.settings.overlay_opacity = next;
        self.sync_canvas_settings();
        self.save_user_session();
        ctx.request_repaint();
    }

    /// Applies hotkeys pressed in any app. eframe calls `logic`, and so this,
    /// while the window is unfocused or click-through.
    pub(super) fn drive_overlay(&mut self, ctx: &egui::Context) {
        for hotkey in self.overlay_host.take_hotkeys() {
            match hotkey {
                OverlayHotkey::Toggle => self.toggle_overlay(ctx),
                OverlayHotkey::OpacityUp if self.overlay_active => {
                    self.step_overlay_opacity(ctx, 1.0);
                }
                OverlayHotkey::OpacityDown if self.overlay_active => {
                    self.step_overlay_opacity(ctx, -1.0);
                }
                OverlayHotkey::OpacityUp | OverlayHotkey::OpacityDown => {}
            }
        }
        self.overlay_host.sync_window();
    }

    /// The whole frame while overlay is on: the board's images and nothing
    /// else. Loads, detail upgrades, and AI-control edits keep landing.
    pub(super) fn show_overlay_frame(&mut self, ui: &mut egui::Ui, screen_rect: egui::Rect) {
        self.sync_canvas_settings();
        self.frame_perf.canvas = crate::canvas::show(
            ui,
            screen_rect,
            screen_rect,
            &mut self.canvas,
            self.wgpu_render_state.as_ref(),
            true,
            CanvasInputPolicy::Blocked,
            false,
        );
        if let Some(error) = self.residency.dispatch_pending_lod_requests(
            self.import_worker.as_ref(),
            &mut self.canvas,
            self.active_board_id,
            &self.settings,
            self.max_texture_side,
        ) {
            self.status = error;
        }
        self.persist_canvas_changes_debounced(ui.ctx());
    }
}
