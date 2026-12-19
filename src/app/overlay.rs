//! Overlay mode: the board's images float over other apps, see-through and
//! click-through, until the toggle hotkey brings the board back.
//!
//! Overlay is a session mode, never a saved setting, so a launch never opens
//! as a window that ignores the mouse. Only its opacity persists. While it is
//! on the window shows nothing but images: the sidebar, search, menus and
//! status line keep their state and return as they were when it ends.

use eframe::egui;

use super::SnappyRefApp;
use crate::canvas::{CanvasInputPolicy, CanvasPresentation};
use crate::data::WorkspaceSettings;
use crate::platform::overlay::{OverlayHotkey, window_commands};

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
        self.sync_canvas_settings();
        ctx.request_repaint();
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
