//! Album and artist pages, moving between pages ("Back"), and liking songs.

use gpui::{
    Context, FontWeight, IntoElement, MouseButton, SharedString, SharedUri, div, img, prelude::*,
    px,
};
use rusty_models::{
    Album, AlbumDetails, AlbumId, ArtistDetails, ArtistId, PlaybackContext, TrackId,
};

use super::foundry::{self, glyph};
use super::library::{song_menu_button, song_menu_handlers};
use super::track_list::{artist_links, cover, track_row, track_table};
use super::{MainPanel, Page, RootView};
use crate::theme::Theme;

/// Most "Back" steps remembered.
const HISTORY: usize = 30;
/// Popular songs shown on an artist page.
const POPULAR_SHOWN: usize = 10;

impl RootView {
    /// Shows a new panel, remembering the current one for "Back".
    pub(super) fn navigate(&mut self, panel: MainPanel) {
        self.going_back = false;
        let previous = std::mem::replace(&mut self.panel, panel);
        self.history.push(previous);
        if self.history.len() > HISTORY {
            self.history.remove(0);
        }
        self.song_menu = None;
    }

    /// Returns to the previous panel, if there is one.
    pub(super) fn go_back(&mut self, cx: &mut Context<Self>) {
        if let Some(previous) = self.history.pop() {
            self.going_back = true;
            self.panel = previous;
            cx.notify();
        }
    }

    /// Closes the current panel: back to the previous one, else home.
    pub(super) fn leave_panel(&mut self, cx: &mut Context<Self>) {
        self.going_back = true;
        match self.history.pop() {
            Some(previous) => self.panel = previous,
            None => self.panel = MainPanel::Home,
        }
        cx.notify();
    }

    /// Shows home and ends any search.
    pub(super) fn go_home(&mut self, cx: &mut Context<Self>) {
        self.query.clear();
        self.search_generation += 1;
        self.history.clear();
        self.panel = MainPanel::Home;
        self.song_menu = None;
        cx.notify();
    }

    /// Opens an album's page and loads it in the background.
    pub(super) fn open_album(&mut self, id: AlbumId, cx: &mut Context<Self>) {
        if id.as_str().is_empty() {
            return;
        }
        if matches!(&self.panel, MainPanel::Album(page) if page.id == id) {
            return;
        }
        self.navigate(MainPanel::Album(Page {
            id: id.clone(),
            details: None,
            error: None,
        }));
        cx.notify();
        let wanted = id.clone();
        self.in_background(
            cx,
            move |api| api.album(&id),
            move |view, result, _| {
                if let MainPanel::Album(page) = &mut view.panel
                    && page.id == wanted
                {
                    match result {
                        Ok(details) => page.details = Some(details),
                        Err(e) => page.error = Some(e.to_string()),
                    }
                }
            },
        );
    }

    /// Opens an artist's page and loads it in the background.
    pub(super) fn open_artist(&mut self, id: ArtistId, cx: &mut Context<Self>) {
        if id.as_str().is_empty() {
            return;
        }
        if matches!(&self.panel, MainPanel::Artist(page) if page.id == id) {
            return;
        }
        self.navigate(MainPanel::Artist(Page {
            id: id.clone(),
            details: None,
            error: None,
        }));
        cx.notify();
        let wanted = id.clone();
        self.in_background(
            cx,
            move |api| api.artist(&id),
            move |view, result, _| {
                if let MainPanel::Artist(page) = &mut view.panel
                    && page.id == wanted
                {
                    match result {
                        Ok(details) => page.details = Some(details),
                        Err(e) => page.error = Some(e.to_string()),
                    }
                }
            },
        );
    }

    /// Loads which songs are liked (needs the Web API sign-in).
    pub(super) fn load_liked(&mut self, cx: &mut Context<Self>) {
        self.in_background(
            cx,
            |api| api.liked_ids(),
            |view, result, _| {
                // Without the Web API there are no likes to show; say nothing.
                if let Ok(liked) = result {
                    view.liked = liked;
                }
            },
        );
    }

    /// Likes or unlikes a song. The heart changes right away and changes
    /// back if Spotify refuses.
    pub(super) fn toggle_like(&mut self, id: TrackId, cx: &mut Context<Self>) {
        let was_liked = !self.liked.insert(id.clone());
        if was_liked {
            self.liked.remove(&id);
        }
        cx.notify();
        let reverted = id.clone();
        self.in_background(
            cx,
            move |api| api.toggle_like(&id),
            move |view, result, cx| match result {
                Ok(liked) => {
                    view.flash(
                        if liked {
                            "Added to Liked Songs"
                        } else {
                            "Removed from Liked Songs"
                        },
                        cx,
                    );
                    // Keep an open Liked Songs list in step.
                    let showing_liked = matches!(view.panel, MainPanel::Playlist)
                        && view
                            .selected
                            .as_ref()
                            .is_some_and(|s| s.playlist.id.is_liked_songs());
                    if showing_liked
                        && let Some(id) = view.selected.as_ref().map(|s| s.playlist.id.clone())
                    {
                        view.open_playlist(id, cx);
                    }
                }
                Err(e) => {
                    if was_liked {
                        view.liked.insert(reverted);
                    } else {
                        view.liked.remove(&reverted);
                    }
                    view.flash(e.to_string(), cx);
                }
            },
        );
    }
}

/// The "← Back" link above a page, when there is somewhere to go back to.
pub(super) fn back_link(
    view: &RootView,
    theme: &Theme,
    cx: &mut Context<RootView>,
) -> impl IntoElement {
    div().h(px(20.)).when(!view.history.is_empty(), |d| {
        d.child(
            div()
                .id("back")
                .flex()
                .items_center()
                .gap_1()
                .text_xs()
                .text_color(theme.text_muted)
                .cursor_pointer()
                .hover(|d| d.text_color(theme.text))
                .child(foundry::icon(glyph::BACK, 10.))
                .child("Back")
                .on_click(cx.listener(|view, _, _, cx| view.go_back(cx))),
        )
    })
}

fn page_frame() -> gpui::Div {
    div()
        .flex_1()
        .min_w_0()
        .h_full()
        .flex()
        .flex_col()
        .p_6()
        .gap_4()
}

fn play_button(id: &'static str, theme: &Theme) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .px_4()
        .py_1()
        .rounded_full()
        .bg(theme.accent)
        .text_color(theme.background)
        .font_weight(FontWeight::BOLD)
        .text_xs()
        .cursor_pointer()
        .hover(|d| d.opacity(0.85))
        .flex()
        .items_center()
        .gap_1()
        .child(foundry::icon(glyph::PLAY, 10.))
        .child("Play")
}

/// An album page: cover, name, artists, year, and its songs.
pub(super) fn album(
    view: &RootView,
    page: &Page<AlbumId, AlbumDetails>,
    theme: &Theme,
    cx: &mut Context<RootView>,
) -> impl IntoElement {
    let frame = page_frame().child(back_link(view, theme, cx));
    let Some(details) = page.details.as_ref() else {
        return frame.child(
            div().text_color(theme.text_muted).child(
                page.error
                    .clone()
                    .unwrap_or_else(|| "Loading album…".into()),
            ),
        );
    };
    let album = &details.album;
    let mut facts = Vec::new();
    if let Some(year) = album.year {
        facts.push(year.to_string());
    }
    facts.push(format!("{} songs", details.tracks.len()));

    let tracks = details.tracks.clone();
    let context = PlaybackContext::Album(album.id.clone());
    let header = div()
        .flex()
        .items_end()
        .gap_6()
        .child(cover(album.cover.clone(), px(180.), theme))
        .child(
            div()
                .min_w_0()
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    div()
                        .text_xs()
                        .text_color(theme.text_muted)
                        .child(details.kind.to_uppercase()),
                )
                .child(
                    div()
                        .text_3xl()
                        .font_weight(FontWeight::BOLD)
                        .truncate()
                        .child(album.name.clone()),
                )
                .child(
                    div()
                        .flex()
                        .gap_2()
                        .items_center()
                        .child(artist_links("album-artists", &album.artists, theme, cx))
                        .child(
                            div()
                                .text_xs()
                                .text_color(theme.text_muted)
                                .child(format!("· {}", facts.join(" · "))),
                        ),
                )
                .child(
                    div()
                        .pt_2()
                        .flex()
                        .child(play_button("play-album", theme).on_click(cx.listener({
                            let tracks = tracks.clone();
                            let context = context.clone();
                            move |view, _, _, cx| {
                                let (tracks, context) = (tracks.clone(), context.clone());
                                view.change_track(cx, move |api| {
                                    api.play_in_context(tracks, 0, context)
                                });
                            }
                        }))),
                ),
        );

    let rows: Vec<_> = details
        .tracks
        .iter()
        .enumerate()
        .map(|(i, track)| {
            let (tracks, context) = (tracks.clone(), context.clone());
            let row = track_row(view, i, track, theme, cx).on_click(cx.listener(
                move |view, _, _, cx| {
                    let (tracks, context) = (tracks.clone(), context.clone());
                    view.change_track(cx, move |api| api.play_in_context(tracks, i, context));
                },
            ));
            song_menu_handlers(row, track.id.clone(), None, cx).child(song_menu_button(
                i,
                track.id.clone(),
                None,
                theme,
                cx,
            ))
        })
        .collect();

    frame.child(header).child(track_table(theme, rows))
}

/// An artist page: picture, popular songs, albums, singles and EPs.
pub(super) fn artist(
    view: &RootView,
    page: &Page<ArtistId, ArtistDetails>,
    theme: &Theme,
    cx: &mut Context<RootView>,
) -> impl IntoElement {
    let frame = page_frame().child(back_link(view, theme, cx));
    let Some(details) = page.details.as_ref() else {
        return frame.child(
            div().text_color(theme.text_muted).child(
                page.error
                    .clone()
                    .unwrap_or_else(|| "Loading artist…".into()),
            ),
        );
    };

    let popular: Vec<_> = details
        .top_tracks
        .iter()
        .take(POPULAR_SHOWN)
        .cloned()
        .collect();
    let context = PlaybackContext::Artist(details.artist.id.clone());

    let portrait = div()
        .size(px(160.))
        .flex_shrink_0()
        .rounded_full()
        .overflow_hidden()
        .bg(theme.selected)
        .when_some(details.portrait.clone(), |d, url| {
            d.child(
                img(SharedUri::from(url))
                    .size_full()
                    .object_fit(gpui::ObjectFit::Cover),
            )
        });
    let header = div().flex().items_end().gap_6().child(portrait).child(
        div()
            .min_w_0()
            .flex()
            .flex_col()
            .gap_1()
            .child(div().text_xs().text_color(theme.text_muted).child("ARTIST"))
            .child(
                div()
                    .text_3xl()
                    .font_weight(FontWeight::BOLD)
                    .truncate()
                    .child(details.artist.name.clone()),
            )
            .when(!popular.is_empty(), |d| {
                let (tracks, context) = (popular.clone(), context.clone());
                d.child(
                    div()
                        .pt_2()
                        .flex()
                        .child(play_button("play-artist", theme).on_click(cx.listener(
                            move |view, _, _, cx| {
                                let (tracks, context) = (tracks.clone(), context.clone());
                                view.change_track(cx, move |api| {
                                    api.play_in_context(tracks, 0, context)
                                });
                            },
                        ))),
                )
            }),
    );

    let heading = |text: &str| {
        div()
            .pt_4()
            .pb_2()
            .text_lg()
            .font_weight(FontWeight::BOLD)
            .child(text.to_owned())
    };

    let mut body = div()
        .id("artist-scroll")
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .child(header);

    if !popular.is_empty() {
        body = body.child(heading("Popular"));
        for (i, track) in popular.iter().enumerate() {
            let (tracks, context) = (popular.clone(), context.clone());
            let row = track_row(view, i, track, theme, cx).on_click(cx.listener(
                move |view, _, _, cx| {
                    let (tracks, context) = (tracks.clone(), context.clone());
                    view.change_track(cx, move |api| api.play_in_context(tracks, i, context));
                },
            ));
            body = body.child(
                song_menu_handlers(row, track.id.clone(), None, cx).child(song_menu_button(
                    i,
                    track.id.clone(),
                    None,
                    theme,
                    cx,
                )),
            );
        }
    }
    if !details.albums.is_empty() {
        body =
            body.child(heading("Albums"))
                .child(album_grid("albums", &details.albums, theme, cx));
    }
    if !details.singles.is_empty() {
        body = body.child(heading("Singles and EPs")).child(album_grid(
            "singles",
            &details.singles,
            theme,
            cx,
        ));
    }
    frame.child(body)
}

/// Album cards (cover, name, year) that open the album page.
fn album_grid(
    group: &'static str,
    albums: &[Album],
    theme: &Theme,
    cx: &mut Context<RootView>,
) -> impl IntoElement {
    let mut grid = div().flex().flex_wrap().gap_4().pb_4();
    for (n, album) in albums.iter().enumerate() {
        let id = album.id.clone();
        let label: SharedString = album.name.clone().into();
        grid = grid.child(
            div()
                .id((group, n))
                .w(px(156.))
                .p_2()
                .rounded_lg()
                .cursor_pointer()
                .hover(|d| d.bg(theme.hover))
                .flex()
                .flex_col()
                .gap_1()
                .child(cover(album.cover.clone(), px(140.), theme))
                .child(div().pt_1().truncate().child(label))
                .child(
                    div()
                        .text_xs()
                        .text_color(theme.text_muted)
                        .child(album.year.map(|y| y.to_string()).unwrap_or_default()),
                )
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |view, _, _, cx| {
                        cx.stop_propagation();
                        view.open_album(id.clone(), cx);
                    }),
                ),
        );
    }
    grid
}
