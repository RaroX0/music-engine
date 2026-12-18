//! Making and managing playlists: create, rename, pin, remove, and the
//! "add to playlist" menu on songs. Every change goes through [`Api`] on a
//! background thread; the library is reloaded from the API afterwards.

use std::time::Duration;

use gpui::{
    Context, FontWeight, IntoElement, KeyDownEvent, MouseButton, Pixels, Point, Window, anchored,
    deferred, div, prelude::*, px,
};
use rusty_api::{Api, ApiResult};
use rusty_models::{Playlist, PlaylistId, TrackId};

use super::RootView;
use super::text_input::{TextKey, apply_key};
use crate::theme::Theme;

/// How long a "click again to delete" stays armed, and a message stays up.
const CONFIRM_WINDOW: Duration = Duration::from_secs(4);

/// A playlist name being edited in place.
pub(super) struct Rename {
    pub(super) id: PlaylistId,
    pub(super) text: String,
    /// The whole name is "selected": the first key replaces it.
    pub(super) replace: bool,
}

/// The song menu (right-click or the ⋯ button on a row).
pub(super) struct SongMenu {
    pub(super) tracks: Vec<TrackId>,
    pub(super) position: Point<Pixels>,
    /// Owned playlists to offer, loaded when the menu opens.
    pub(super) targets: Vec<Playlist>,
    /// The playlist the song was opened from, if the user owns it.
    pub(super) remove_from: Option<PlaylistId>,
}

impl RootView {
    /// Runs `work` against the API off the UI thread, then `done` on it.
    pub(super) fn in_background<T: Send + 'static>(
        &mut self,
        cx: &mut Context<Self>,
        work: impl FnOnce(&Api) -> ApiResult<T> + Send + 'static,
        done: impl FnOnce(&mut Self, ApiResult<T>, &mut Context<Self>) + 'static,
    ) {
        let Some(api) = self.api().cloned() else {
            return;
        };
        let task = cx.background_executor().spawn(async move { work(&api) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |view, cx| {
                done(view, result, cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// Shows a short message above the player bar for a few seconds.
    pub(super) fn flash(&mut self, message: impl Into<String>, cx: &mut Context<Self>) {
        let message = message.into();
        self.message = Some(message.clone());
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(CONFIRM_WINDOW).await;
            let _ = this.update(cx, |view, cx| {
                if view.message.as_deref() == Some(message.as_str()) {
                    view.message = None;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub(super) fn report<T>(&mut self, result: &ApiResult<T>, cx: &mut Context<Self>) -> bool {
        match result {
            Ok(_) => true,
            Err(e) => {
                self.flash(e.to_string(), cx);
                false
            }
        }
    }

    /// Reloads the library list and pins, then shows `select` (or keeps the
    /// current playlist if it still exists).
    pub(super) fn reload_library(&mut self, select: Option<PlaylistId>, cx: &mut Context<Self>) {
        self.in_background(
            cx,
            |api| Ok((api.playlists()?, api.pinned()?)),
            move |view, result, cx| {
                let Ok((playlists, pinned)) = result else {
                    view.report(&result, cx);
                    return;
                };
                view.playlists = playlists;
                view.pinned = pinned;
                let current = view.selected.as_ref().map(|s| s.playlist.id.clone());
                let target = select
                    .or(current)
                    .filter(|id| view.playlists.iter().any(|p| &p.id == id));
                match target {
                    Some(id) => view.select_playlist(id, cx),
                    None => {
                        if let Some(first) = view.playlists.first().map(|p| p.id.clone()) {
                            view.select_playlist(first, cx);
                        }
                    }
                }
            },
        );
    }

    /// "+": creates "My Playlist #n", opens it and starts renaming it.
    pub(super) fn new_playlist(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let focus = self.rename_focus.clone();
        focus.focus(window, cx);
        self.in_background(
            cx,
            |api| api.create_playlist(""),
            move |view, result, cx| {
                if let Ok(playlist) = &result {
                    view.rename = Some(Rename {
                        id: playlist.id.clone(),
                        text: playlist.name.clone(),
                        replace: true,
                    });
                    view.reload_library(Some(playlist.id.clone()), cx);
                } else {
                    view.report(&result, cx);
                }
            },
        );
    }

    pub(super) fn start_rename(
        &mut self,
        playlist: &Playlist,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.rename = Some(Rename {
            id: playlist.id.clone(),
            text: playlist.name.clone(),
            replace: true,
        });
        self.rename_focus.focus(window, cx);
        cx.notify();
    }

    pub(super) fn on_rename_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let Some(rename) = self.rename.as_mut() else {
            return;
        };
        match apply_key(&mut rename.text, &mut rename.replace, event, cx) {
            TextKey::Edited => cx.notify(),
            TextKey::Cancel => {
                self.rename = None;
                cx.notify();
            }
            TextKey::Submit => {
                let Some(rename) = self.rename.take() else {
                    return;
                };
                let (id, name) = (rename.id, rename.text);
                self.in_background(
                    cx,
                    {
                        let id = id.clone();
                        move |api| api.rename_playlist(&id, &name)
                    },
                    move |view, result, cx| {
                        if view.report(&result, cx) {
                            view.reload_library(Some(id), cx);
                        }
                    },
                );
                cx.notify();
            }
            TextKey::Ignored => {}
        }
    }

    pub(super) fn toggle_pin(&mut self, id: PlaylistId, cx: &mut Context<Self>) {
        self.in_background(
            cx,
            {
                let id = id.clone();
                move |api| api.toggle_pin(&id)
            },
            move |view, result, cx| {
                if view.report(&result, cx) {
                    view.reload_library(Some(id), cx);
                }
            },
        );
    }

    /// First click arms the button, a second click within a few seconds
    /// removes the playlist.
    pub(super) fn remove_playlist(&mut self, playlist: &Playlist, cx: &mut Context<Self>) {
        let id = playlist.id.clone();
        if self.confirm_remove.as_ref() != Some(&id) {
            self.confirm_remove = Some(id.clone());
            cx.notify();
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(CONFIRM_WINDOW).await;
                let _ = this.update(cx, |view, cx| {
                    if view.confirm_remove.as_ref() == Some(&id) {
                        view.confirm_remove = None;
                        cx.notify();
                    }
                });
            })
            .detach();
            return;
        }
        self.confirm_remove = None;
        let name = playlist.name.clone();
        let owned = playlist.owned;
        self.in_background(
            cx,
            move |api| api.remove_playlist(&id),
            move |view, result, cx| {
                if view.report(&result, cx) {
                    view.selected = None;
                    view.flash(
                        if owned {
                            format!("Deleted \"{name}\". Spotify can restore it: account page → Recover playlists")
                        } else {
                            format!("Removed \"{name}\" from your library")
                        },
                        cx,
                    );
                    view.reload_library(None, cx);
                }
            },
        );
    }

    /// Opens the song menu at `position`, listing playlists the user owns.
    pub(super) fn open_song_menu(
        &mut self,
        tracks: Vec<TrackId>,
        position: Point<Pixels>,
        remove_from: Option<PlaylistId>,
        cx: &mut Context<Self>,
    ) {
        self.song_menu = Some(SongMenu {
            tracks,
            position,
            targets: Vec::new(),
            remove_from,
        });
        cx.notify();
        self.in_background(
            cx,
            |api| api.editable_playlists(),
            |view, result, cx| match (result, view.song_menu.as_mut()) {
                (Ok(targets), Some(menu)) => menu.targets = targets,
                (Err(e), _) => view.flash(e.to_string(), cx),
                _ => {}
            },
        );
    }

    fn add_to(&mut self, target: Playlist, tracks: Vec<TrackId>, cx: &mut Context<Self>) {
        self.song_menu = None;
        let id = target.id.clone();
        self.in_background(
            cx,
            move |api| api.add_to_playlist(&id, &tracks),
            move |view, result, cx| {
                if let Ok(added) = &result {
                    let name = &target.name;
                    view.flash(
                        match added {
                            0 => format!("Already in \"{name}\""),
                            1 => format!("Added to \"{name}\""),
                            n => format!("Added {n} songs to \"{name}\""),
                        },
                        cx,
                    );
                    let showing = view
                        .selected
                        .as_ref()
                        .is_some_and(|s| s.playlist.id == target.id);
                    if showing {
                        view.reload_library(Some(target.id.clone()), cx);
                    }
                } else {
                    view.report(&result, cx);
                }
            },
        );
    }

    fn queue_songs(&mut self, tracks: Vec<TrackId>, next: bool, cx: &mut Context<Self>) {
        self.song_menu = None;
        self.in_background(
            cx,
            move |api| {
                if next {
                    api.play_next(&tracks)
                } else {
                    api.add_to_queue(&tracks)
                }
            },
            move |view, result, cx| {
                if view.report(&result, cx) {
                    view.flash(
                        if next {
                            "Playing next"
                        } else {
                            "Added to queue"
                        },
                        cx,
                    );
                }
            },
        );
    }

    fn remove_from(&mut self, id: PlaylistId, tracks: Vec<TrackId>, cx: &mut Context<Self>) {
        self.song_menu = None;
        self.in_background(
            cx,
            {
                let id = id.clone();
                move |api| api.remove_from_playlist(&id, &tracks)
            },
            move |view, result, cx| {
                if view.report(&result, cx) {
                    view.flash("Removed from this playlist", cx);
                    view.reload_library(Some(id), cx);
                }
            },
        );
    }
}

/// The song menu as a floating overlay, or nothing.
pub(super) fn song_menu(
    view: &RootView,
    theme: &Theme,
    cx: &mut Context<RootView>,
) -> Option<impl IntoElement> {
    let menu = view.song_menu.as_ref()?;
    let item = |id: (&'static str, usize), label: String| {
        div()
            .id(id)
            .px_3()
            .py_1p5()
            .rounded_md()
            .truncate()
            .cursor_pointer()
            .hover(|d| d.bg(theme.hover))
            .child(label)
    };

    let mut list = div()
        .w(px(240.))
        .max_h(px(360.))
        .p_1()
        .flex()
        .flex_col()
        .rounded_lg()
        .border_1()
        .border_color(theme.border)
        .bg(theme.surface)
        .shadow_lg()
        .occlude()
        .on_mouse_down_out(cx.listener(|view, _, _, cx| {
            view.song_menu = None;
            cx.notify();
        }));

    let tracks = menu.tracks.clone();
    list =
        list.child(item(("menu-play-next", 0), "Play next".into()).on_click(
            cx.listener(move |view, _, _, cx| view.queue_songs(tracks.clone(), true, cx)),
        ));
    let tracks = menu.tracks.clone();
    list = list
        .child(item(("menu-add-queue", 0), "Add to queue".into()).on_click(
            cx.listener(move |view, _, _, cx| view.queue_songs(tracks.clone(), false, cx)),
        ))
        .child(div().my_1().h(px(1.)).bg(theme.border));

    if let Some(from) = menu.remove_from.clone() {
        let tracks = menu.tracks.clone();
        list = list
            .child(
                item(("menu-remove", 0), "Remove from this playlist".into()).on_click(cx.listener(
                    move |view, _, _, cx| view.remove_from(from.clone(), tracks.clone(), cx),
                )),
            )
            .child(div().my_1().h(px(1.)).bg(theme.border));
    }

    list = list.child(
        div()
            .px_3()
            .py_1()
            .text_xs()
            .font_weight(FontWeight::BOLD)
            .text_color(theme.text_muted)
            .child("ADD TO PLAYLIST"),
    );
    if menu.targets.is_empty() {
        list = list.child(
            div()
                .px_3()
                .py_1p5()
                .text_color(theme.text_muted)
                .child("Loading your playlists…"),
        );
    }
    let rows = menu.targets.iter().enumerate().map(|(i, target)| {
        let target = target.clone();
        let tracks = menu.tracks.clone();
        item(("menu-add", i), target.name.clone()).on_click(
            cx.listener(move |view, _, _, cx| view.add_to(target.clone(), tracks.clone(), cx)),
        )
    });
    list = list.child(
        div()
            .id("menu-scroll")
            .flex()
            .flex_col()
            .overflow_y_scroll()
            .children(rows),
    );

    Some(deferred(
        anchored()
            .position(menu.position)
            .snap_to_window_with_margin(px(8.))
            .child(list),
    ))
}

/// Opens the song menu from a mouse event on a track row.
pub(super) fn song_menu_handlers<E: InteractiveElement>(
    row: E,
    track: TrackId,
    remove_from: Option<PlaylistId>,
    cx: &mut Context<RootView>,
) -> E {
    row.on_mouse_down(
        MouseButton::Right,
        cx.listener(move |view, event: &gpui::MouseDownEvent, _, cx| {
            view.open_song_menu(vec![track.clone()], event.position, remove_from.clone(), cx);
        }),
    )
}

/// The ⋯ button at the end of a track row; opens the same menu.
pub(super) fn song_menu_button(
    i: usize,
    track: TrackId,
    remove_from: Option<PlaylistId>,
    theme: &Theme,
    cx: &mut Context<RootView>,
) -> impl IntoElement {
    div()
        .id(("song-menu", i))
        .w(px(28.))
        .text_center()
        .rounded_md()
        .cursor_pointer()
        .text_color(theme.text_muted)
        .hover(|d| d.bg(theme.selected).text_color(theme.text))
        .child("⋯")
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |view, event: &gpui::MouseDownEvent, _, cx| {
                // Don't let the row underneath start playing.
                cx.stop_propagation();
                view.open_song_menu(vec![track.clone()], event.position, remove_from.clone(), cx);
            }),
        )
}
