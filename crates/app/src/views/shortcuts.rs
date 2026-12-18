//! Keyboard shortcuts, and the overlay that lists them (F1 or Ctrl+/).
//!
//! Keys reach the root view only when no text field has focus: the search
//! box and the rename field stop them.

use std::time::Duration;

use gpui::{Context, FontWeight, IntoElement, KeyDownEvent, Window, div, prelude::*, px};

use super::{MainPanel, RootView};
use crate::theme::Theme;

/// How far Shift+Left/Right seeks.
const SEEK_STEP: Duration = Duration::from_secs(10);
/// How much Ctrl+Up/Down changes the volume.
const VOLUME_STEP: f32 = 0.05;

/// (keys, what they do), as listed in the overlay.
const SHORTCUTS: &[(&str, &str)] = &[
    ("Space", "Play / pause"),
    ("Ctrl + →  /  Ctrl + ←", "Next / previous song"),
    ("Shift + →  /  Shift + ←", "Forward / back 10 seconds"),
    ("Ctrl + ↑  /  Ctrl + ↓", "Volume up / down"),
    ("Ctrl + S", "Shuffle on / off"),
    ("Ctrl + R", "Repeat: off → all → one"),
    ("Alt + Shift + B", "Like / unlike the current song"),
    ("Alt + Shift + Q", "Show / hide the queue"),
    (
        "Ctrl + F  or  Ctrl + K",
        "Search (on home, just start typing)",
    ),
    ("Ctrl + M", "Mini player"),
    ("Alt + ←  or  Backspace", "Back"),
    ("Esc", "Close menu or this list"),
    ("F1  or  Ctrl + /", "Show this list"),
];

impl RootView {
    /// Handles a key pressed while no text field has focus.
    pub(super) fn on_shortcut(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = event.keystroke.key.as_str();
        let m = event.keystroke.modifiers;
        let plain = !m.control && !m.alt && !m.shift && !m.platform;
        let ctrl = m.control && !m.alt && !m.shift;
        let shift = m.shift && !m.control && !m.alt;
        let alt_shift = m.alt && m.shift && !m.control;
        match key {
            "f1" => self.toggle_shortcut_list(cx),
            "/" if ctrl => self.toggle_shortcut_list(cx),
            "escape" => {
                if self.show_shortcuts || self.song_menu.is_some() {
                    self.show_shortcuts = false;
                    self.song_menu = None;
                    cx.notify();
                } else {
                    self.go_back(cx);
                }
            }
            "f" | "k" if ctrl => self.focus_search(window, cx),
            "m" if ctrl => self.toggle_mini_player(window, cx),
            "left" if m.alt && !m.control && !m.shift => self.go_back(cx),
            "backspace" if plain => self.go_back(cx),
            _ => {
                if self.player_shortcut(key, plain, ctrl, shift, alt_shift, cx) {
                } else if matches!(self.panel, MainPanel::Home)
                    && !m.control
                    && !m.alt
                    && event.keystroke.key_char.as_ref().is_some_and(|c| {
                        c.chars().all(|ch| !ch.is_control()) && !c.trim().is_empty()
                    })
                {
                    // On home, just start typing to search.
                    self.search_focus.focus(window, cx);
                    self.on_search_key(event, window, cx);
                } else {
                    return;
                }
            }
        }
        cx.stop_propagation();
    }

    /// Transport, volume and like keys; shared with the mini player.
    /// Returns whether the key was one of them.
    pub(super) fn player_shortcut(
        &mut self,
        key: &str,
        plain: bool,
        ctrl: bool,
        shift: bool,
        alt_shift: bool,
        cx: &mut Context<Self>,
    ) -> bool {
        match key {
            "space" if plain => {
                self.motion.kick_valve();
                self.command_in_background(cx, |api| api.toggle_play());
            }
            "right" if ctrl => self.change_track(cx, move |api| api.next()),
            "left" if ctrl => self.change_track(cx, move |api| api.previous()),
            "right" if shift => self.seek_by(SEEK_STEP.as_secs_f32(), cx),
            "left" if shift => self.seek_by(-SEEK_STEP.as_secs_f32(), cx),
            "up" if ctrl => {
                let volume = self.playback.volume + VOLUME_STEP;
                self.command(cx, |api| api.set_volume(volume));
            }
            "down" if ctrl => {
                let volume = self.playback.volume - VOLUME_STEP;
                self.command(cx, |api| api.set_volume(volume));
            }
            "s" if ctrl => self.command(cx, |api| api.toggle_shuffle()),
            "r" if ctrl => self.command(cx, |api| api.cycle_repeat()),
            "b" if alt_shift => {
                if let Some(id) = self.playback.current.as_ref().map(|t| t.id.clone()) {
                    self.toggle_like(id, cx);
                }
            }
            "q" if alt_shift => self.toggle_queue(cx),
            _ => return false,
        }
        true
    }

    /// Shows the queue, or closes it if it's showing.
    pub(super) fn toggle_queue(&mut self, cx: &mut Context<Self>) {
        if matches!(self.panel, MainPanel::Queue) {
            self.leave_panel(cx);
        } else {
            self.navigate(MainPanel::Queue);
        }
        cx.notify();
    }

    /// Puts the cursor in the search box (going home if it isn't showing).
    pub(super) fn focus_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !matches!(self.panel, MainPanel::Home | MainPanel::Search(_)) {
            self.navigate(MainPanel::Home);
        }
        self.search_focus.focus(window, cx);
        cx.notify();
    }

    fn seek_by(&mut self, seconds: f32, cx: &mut Context<Self>) {
        let Some(duration) = self.playback.current.as_ref().map(|t| t.duration) else {
            return;
        };
        if duration.is_zero() {
            return;
        }
        let target = self.playback.position.as_secs_f32() + seconds;
        let fraction = target / duration.as_secs_f32();
        self.command(cx, |api| api.seek(fraction));
    }

    fn toggle_shortcut_list(&mut self, cx: &mut Context<Self>) {
        self.show_shortcuts = !self.show_shortcuts;
        cx.notify();
    }
}

/// The shortcut list, shown over everything while open.
pub(super) fn overlay(
    view: &RootView,
    theme: &Theme,
    cx: &mut Context<RootView>,
) -> Option<impl IntoElement> {
    if !view.show_shortcuts {
        return None;
    }
    let mut list = div().flex().flex_col().gap_1();
    for (keys, action) in SHORTCUTS {
        list = list.child(
            div()
                .flex()
                .gap_4()
                .child(div().w(px(200.)).text_color(theme.accent).child(*keys))
                .child(div().child(*action)),
        );
    }
    Some(
        div()
            .absolute()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .bg(gpui::hsla(0., 0., 0., 0.6))
            .child(
                div()
                    .id("shortcut-list")
                    .p_6()
                    .rounded_lg()
                    .bg(theme.surface)
                    .border_1()
                    .border_color(theme.border)
                    .flex()
                    .flex_col()
                    .gap_3()
                    .occlude()
                    .on_mouse_down_out(cx.listener(|view, _, _, cx| {
                        view.show_shortcuts = false;
                        cx.notify();
                    }))
                    .child(
                        div()
                            .text_lg()
                            .font_weight(FontWeight::BOLD)
                            .child("Keyboard shortcuts"),
                    )
                    .child(list)
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme.text_muted)
                            .child("They work when you're not typing in the search box."),
                    ),
            ),
    )
}
