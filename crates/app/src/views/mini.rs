//! The mini player: a small always-on-top window with the cover, the song,
//! and play/pause, next, previous and like. Drag it by the cover or the
//! song name. Ctrl+M (here or in the main window) closes it.

use gpui::{
    AnyWindowHandle, App, AppContext, Bounds, Context, Entity, FocusHandle, FontWeight,
    IntoElement, KeyDownEvent, MouseButton, Render, Subscription, Window, WindowBounds, WindowKind,
    WindowOptions, div, point, prelude::*, px, relative, size,
};

use super::RootView;
use super::foundry::{self, ICON_FONT, glyph};
use super::track_list::cover;
use crate::theme::Theme;

/// Window size.
const WIDTH: f32 = 380.;
const HEIGHT: f32 = 108.;
/// Gap from the screen's bottom-right corner.
const MARGIN: f32 = 24.;

/// The mini player window's view. All state lives in the main [`RootView`].
pub struct MiniPlayer {
    root: Entity<RootView>,
    main_window: AnyWindowHandle,
    focus: FocusHandle,
    _redraw: Subscription,
}

impl MiniPlayer {
    fn new(
        root: Entity<RootView>,
        main_window: AnyWindowHandle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        // Redraw whenever the main view changes (it polls playback).
        let redraw = cx.observe(&root, |_, _, cx| cx.notify());
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        Self {
            root,
            main_window,
            focus,
            _redraw: redraw,
        }
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.root.update(cx, |view, cx| {
            view.mini = None;
            cx.notify();
        });
        window.remove_window();
    }

    fn on_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = event.keystroke.key.as_str();
        let m = event.keystroke.modifiers;
        if key == "m" && m.control || key == "escape" {
            self.close(window, cx);
            return;
        }
        let plain = !m.control && !m.alt && !m.shift && !m.platform;
        let ctrl = m.control && !m.alt && !m.shift;
        let shift = m.shift && !m.control && !m.alt;
        let alt_shift = m.alt && m.shift && !m.control;
        self.root.update(cx, |view, cx| {
            view.player_shortcut(key, plain, ctrl, shift, alt_shift, cx);
        });
    }
}

impl RootView {
    /// Opens the mini player, or closes it if it's open.
    pub(super) fn toggle_mini_player(&mut self, window: &Window, cx: &mut Context<Self>) {
        if let Some(handle) = self.mini.take() {
            let _ = handle.update(cx, |_, window, _| window.remove_window());
            cx.notify();
            return;
        }
        let root = cx.entity();
        let main_window = window.window_handle();
        let size = size(px(WIDTH), px(HEIGHT));
        let bounds = match cx.primary_display() {
            Some(display) => {
                let screen = display.visible_bounds();
                Bounds::new(
                    point(
                        screen.right() - size.width - px(MARGIN),
                        screen.bottom() - size.height - px(MARGIN),
                    ),
                    size,
                )
            }
            None => Bounds::centered(None, size, cx),
        };
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: None,
            kind: WindowKind::PopUp,
            is_resizable: false,
            is_minimizable: false,
            focus: true,
            show: true,
            ..Default::default()
        };
        let task = cx.open_window(options, move |window, cx| {
            cx.new(|cx| MiniPlayer::new(root, main_window, window, cx))
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |view, cx| match result {
                Ok(handle) => {
                    view.mini = Some(handle);
                    cx.notify();
                }
                Err(e) => view.flash(format!("couldn't open the mini player: {e}"), cx),
            });
        })
        .detach();
    }

    /// Closes the mini player along with the main window.
    pub(super) fn close_mini_player(&mut self, cx: &mut App) {
        if let Some(handle) = self.mini.take() {
            let _ = handle.update(cx, |_, window, _| window.remove_window());
        }
    }
}

impl Render for MiniPlayer {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let view = self.root.read(cx);
        let state = view.playback.clone();
        let liked = state
            .current
            .as_ref()
            .is_some_and(|t| view.liked.contains(&t.id));
        let (title, artists, art) = match &state.current {
            Some(track) => (
                track.name.clone(),
                track.artist_line(),
                track.album.cover.clone(),
            ),
            None => ("Nothing playing".to_owned(), String::new(), None),
        };

        let root = self.root.clone();
        let button = move |id: &'static str, label: &'static str, active: bool| {
            div()
                .id(id)
                .size(px(26.))
                .flex()
                .items_center()
                .justify_center()
                .rounded_md()
                .cursor_pointer()
                .font_family(ICON_FONT)
                .text_size(px(12.))
                .text_color(if active { theme.accent } else { theme.text })
                .hover(|d| d.bg(theme.hover))
                .child(label)
        };
        let command = |root: &Entity<RootView>,
                       f: fn(&rusty_api::Api) -> rusty_api::ApiResult<()>| {
            let root = root.clone();
            move |_: &gpui::ClickEvent, _: &mut Window, cx: &mut App| {
                root.update(cx, |view, cx| view.command(cx, f));
            }
        };
        let change = |root: &Entity<RootView>,
                      f: fn(&rusty_api::Api) -> rusty_api::ApiResult<()>| {
            let root = root.clone();
            move |_: &gpui::ClickEvent, _: &mut Window, cx: &mut App| {
                root.update(cx, |view, cx| view.change_track(cx, f));
            }
        };
        let like_root = root.clone();
        let like = button("mini-like", foundry::heart(liked), liked).on_click(move |_, _, cx| {
            like_root.update(cx, |view, cx| {
                if let Some(id) = view.playback.current.as_ref().map(|t| t.id.clone()) {
                    view.toggle_like(id, cx);
                }
            });
        });
        let main_window = self.main_window;
        let controls = div()
            .flex()
            .items_center()
            .gap_1()
            .child(like)
            .child(
                button("mini-prev", glyph::PREVIOUS, false)
                    .on_click(change(&root, |api| api.previous())),
            )
            .child(
                button(
                    "mini-play",
                    if state.is_playing {
                        glyph::PAUSE
                    } else {
                        glyph::PLAY
                    },
                    false,
                )
                .on_click(command(&root, |api| api.toggle_play())),
            )
            .child(
                button("mini-next", glyph::NEXT, false).on_click(change(&root, |api| api.next())),
            )
            .child(div().flex_1())
            .child(
                button("mini-open", glyph::OPEN, false).on_click(move |_, _, cx| {
                    let _ = main_window.update(cx, |_, window, _| window.activate_window());
                }),
            )
            .child(
                button("mini-close", glyph::CLOSE, false)
                    .on_click(cx.listener(|this, _, window, cx| this.close(window, cx))),
            );

        // Drag the window by its cover or text (buttons stay clickable).
        let drag = |d: gpui::Div| {
            d.on_mouse_down(MouseButton::Left, |_, window, _| window.start_window_move())
        };

        div()
            .id("mini")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                this.on_key(event, window, cx);
            }))
            .size_full()
            .flex()
            .flex_col()
            .bg(theme.surface)
            .border_1()
            .border_color(theme.border)
            .text_color(theme.text)
            .text_sm()
            .child(
                div()
                    .flex_1()
                    .flex()
                    .items_center()
                    .gap_3()
                    .p_2()
                    .child(drag(cover(art, px(84.), &theme)))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(drag(
                                div()
                                    .flex()
                                    .flex_col()
                                    .child(
                                        div()
                                            .truncate()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .child(title),
                                    )
                                    .child(
                                        div()
                                            .truncate()
                                            .text_xs()
                                            .text_color(theme.text_muted)
                                            .child(artists),
                                    ),
                            ))
                            .child(controls),
                    ),
            )
            .child(
                div().h(px(3.)).w_full().bg(theme.selected).child(
                    div()
                        .h_full()
                        .bg(theme.accent)
                        .w(relative(state.progress())),
                ),
            )
    }
}
