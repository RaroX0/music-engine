//! The search box in the sidebar and the results in the main panel.

use std::time::Duration;

use gpui::{Context, FontWeight, IntoElement, KeyDownEvent, Window, div, prelude::*, px};

use super::browse::back_link;

use super::library::{song_menu_button, song_menu_handlers};
use super::text_input::{TextKey, apply_key};
use super::track_list::{track_row, track_table};
use super::{MainPanel, RootView, SearchResults, foundry};
use crate::theme::Theme;

/// Pause after the last keystroke before searching.
const DEBOUNCE: Duration = Duration::from_millis(350);

impl RootView {
    pub(super) fn on_search_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut replace = false;
        match apply_key(&mut self.query, &mut replace, event, cx) {
            TextKey::Submit => return self.run_search(cx),
            TextKey::Cancel => {
                // Esc closes the search: clear it and go back (usually home).
                self.query.clear();
                self.search_generation += 1;
                if matches!(self.panel, MainPanel::Search(_)) {
                    self.leave_panel(cx);
                }
                self.root_focus.focus(window, cx);
                cx.notify();
                return;
            }
            TextKey::Ignored => return,
            TextKey::Edited => {}
        }
        self.search_generation += 1;
        let generation = self.search_generation;
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(DEBOUNCE).await;
            let _ = this.update(cx, |view, cx| {
                if view.search_generation == generation {
                    view.run_search(cx);
                }
            });
        })
        .detach();
    }

    /// Searches for the text in the box and shows the results.
    fn run_search(&mut self, cx: &mut Context<Self>) {
        let query = self.query.trim().to_owned();
        if query.is_empty() {
            if matches!(self.panel, MainPanel::Search(_)) {
                self.leave_panel(cx);
            }
            cx.notify();
            return;
        }
        // Enter right after the debounced search: don't search twice.
        if let MainPanel::Search(results) = &self.panel
            && results.query == query
            && (results.loading || results.error.is_none())
        {
            return;
        }
        let Some(api) = self.api().cloned() else {
            return;
        };
        self.search_generation += 1;
        let generation = self.search_generation;
        let results = MainPanel::Search(SearchResults {
            query: query.clone(),
            tracks: Vec::new(),
            loading: true,
            error: None,
        });
        // A new search from elsewhere (usually home) can be closed with Back.
        if matches!(self.panel, MainPanel::Search(_)) {
            self.panel = results;
        } else {
            self.navigate(results);
        }
        cx.notify();

        let task = cx
            .background_executor()
            .spawn(async move { api.search(&query) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |view, cx| {
                // Drop results for a query the user has since changed.
                if view.search_generation != generation {
                    return;
                }
                if let MainPanel::Search(results) = &mut view.panel {
                    results.loading = false;
                    match result {
                        Ok(tracks) => results.tracks = tracks,
                        Err(err) => results.error = Some(err.to_string()),
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }
}

/// The search field, shown at the top of home and of the results (large
/// on the welcome screen). Click it and type; results appear below. Enter
/// searches now, Esc closes the search.
/// The search box. `large` is Home's welcome size; `wide` fills the row
/// and shows the Ctrl F hint (Home while playing).
pub(super) fn search_field(
    view: &RootView,
    large: bool,
    wide: bool,
    theme: &Theme,
    window: &Window,
    cx: &mut Context<RootView>,
) -> impl IntoElement {
    let focused = view.search_focus.is_focused(window);
    let line = if large { 26. } else { 20. };
    // A thin caret bar, the height of the text, right after what's typed.
    let caret = div()
        .flex_shrink_0()
        .w(px(2.))
        .h(px(line - 6.))
        .rounded_full()
        .bg(theme.accent);
    let text = div()
        .flex_1()
        .min_w_0()
        .h(px(line))
        .flex()
        .items_center()
        .when(!view.query.is_empty(), |d| {
            d.child(div().truncate().child(view.query.clone()))
        })
        .when(focused, |d| d.child(caret))
        .when(view.query.is_empty(), |d| {
            d.child(
                div()
                    .truncate()
                    .ml(px(if focused { 4. } else { 0. }))
                    .text_color(theme.text_muted)
                    .child("What do you want to listen to?"),
            )
        });

    div()
        .id("search-box")
        .track_focus(&view.search_focus)
        .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
            // Typing here must not trigger the player's shortcuts.
            cx.stop_propagation();
            this.on_search_key(event, window, cx);
        }))
        .on_click(cx.listener(|this, _, window, cx| {
            this.search_focus.focus(window, cx);
            cx.notify();
        }))
        .w_full()
        .when(!wide, |d| d.max_w(px(560.)))
        .flex()
        .items_center()
        .gap_3()
        .rounded_full()
        .border_1()
        .border_color(if focused { theme.accent } else { theme.border })
        .bg(theme.surface)
        .cursor_text()
        .when(large, |d| d.px_5().py_3().text_lg())
        .when(!large, |d| d.px_4().py_2())
        .child(
            foundry::icon(foundry::glyph::SEARCH, if large { 16. } else { 13. })
                .text_color(theme.text_muted),
        )
        .child(text)
        .when(wide && !focused, |d| {
            d.child(
                div()
                    .flex_shrink_0()
                    .px_1p5()
                    .rounded_sm()
                    .border_1()
                    .border_color(theme.border)
                    .font_family(super::home::MONO)
                    .text_xs()
                    .text_color(theme.text_muted)
                    .child("Ctrl F"),
            )
        })
}

/// Search results in the main panel. Clicking a track plays the results
/// from that track on.
pub(super) fn results(
    view: &RootView,
    results: &SearchResults,
    theme: &Theme,
    window: &Window,
    cx: &mut Context<RootView>,
) -> impl IntoElement {
    let status = if results.loading {
        "Searching…".to_string()
    } else if let Some(error) = &results.error {
        error.clone()
    } else if results.tracks.is_empty() {
        "No songs found".to_string()
    } else {
        format!("{} songs", results.tracks.len())
    };

    let rows: Vec<_> = results
        .tracks
        .iter()
        .enumerate()
        .map(|(i, track)| {
            let tracks = results.tracks.clone();
            let row = track_row(view, i, track, theme, cx).on_click(cx.listener(
                move |this, _, _, cx| {
                    let tracks = tracks.clone();
                    this.change_track(cx, move |api| api.play_tracks(tracks, i));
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

    div()
        .flex_1()
        .min_w_0()
        .h_full()
        .flex()
        .flex_col()
        .p_6()
        .gap_4()
        .child(
            div()
                .flex()
                .items_center()
                .gap_4()
                .child(back_link(view, theme, cx))
                .child(search_field(view, false, false, theme, window, cx)),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .child(div().text_xs().text_color(theme.text_muted).child("SEARCH"))
                .child(
                    div()
                        .text_3xl()
                        .font_weight(FontWeight::BOLD)
                        .truncate()
                        .child(format!("“{}”", results.query)),
                )
                .child(
                    div()
                        .when(results.error.is_some(), |d| d.text_color(theme.accent))
                        .when(results.error.is_none(), |d| d.text_color(theme.text_muted))
                        .child(status),
                ),
        )
        .child(track_table(theme, rows))
}
