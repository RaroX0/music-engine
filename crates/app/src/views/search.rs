//! The search box in the sidebar and the results in the main panel.

use std::time::Duration;

use gpui::{Context, FontWeight, IntoElement, KeyDownEvent, Window, div, prelude::*};

use super::track_list::{track_row, track_table};
use super::{MainPanel, RootView, SearchResults};
use crate::theme::Theme;

/// Pause after the last keystroke before searching.
const DEBOUNCE: Duration = Duration::from_millis(350);

impl RootView {
    fn on_search_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let keystroke = &event.keystroke;
        let mods = keystroke.modifiers;
        match keystroke.key.as_str() {
            "enter" => return self.run_search(cx),
            "escape" => {
                self.query.clear();
                self.search_generation += 1;
                self.panel = MainPanel::Playlist;
                cx.notify();
                return;
            }
            "backspace" if mods.control => {
                // Delete the last word, like most text fields.
                let trimmed = self.query.trim_end().len();
                let cut = self.query[..trimmed].rfind(' ').map_or(0, |i| i + 1);
                self.query.truncate(cut);
            }
            "backspace" => {
                self.query.pop();
            }
            "v" if mods.control || mods.platform => {
                let Some(text) = cx.read_from_clipboard().and_then(|c| c.text()) else {
                    return;
                };
                self.query.push_str(text.lines().next().unwrap_or_default());
            }
            _ if mods.control || mods.platform || mods.function => return,
            _ => match &keystroke.key_char {
                Some(text) => self.query.push_str(text),
                None => return,
            },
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
            self.panel = MainPanel::Playlist;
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
        self.panel = MainPanel::Search(SearchResults {
            query: query.clone(),
            tracks: Vec::new(),
            loading: true,
            error: None,
        });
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

/// The search field. Click it and type; results
/// appear in the main panel. Enter searches now, Esc clears.
pub(super) fn search_box(
    view: &RootView,
    theme: &Theme,
    window: &Window,
    cx: &mut Context<RootView>,
) -> impl IntoElement {
    let focused = view.search_focus.is_focused(window);
    let text = if view.query.is_empty() && !focused {
        div().text_color(theme.text_muted).child("Search songs")
    } else {
        div()
            .flex()
            .min_w_0()
            .child(div().truncate().child(view.query.clone()))
            .when(focused, |d| {
                d.child(div().text_color(theme.accent).child("|"))
            })
    };

    div()
        .id("search-box")
        .track_focus(&view.search_focus)
        .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
            this.on_search_key(event, cx);
        }))
        .on_click(cx.listener(|this, _, window, cx| {
            this.search_focus.focus(window, cx);
            cx.notify();
        }))
        .px_3()
        .py_2()
        .mb_2()
        .rounded_md()
        .border_1()
        .border_color(if focused { theme.accent } else { theme.border })
        .cursor_text()
        .child(text)
}

/// Search results in the main panel. Clicking a track plays the results
/// from that track on.
pub(super) fn results(
    view: &RootView,
    results: &SearchResults,
    theme: &Theme,
    cx: &mut Context<RootView>,
) -> impl IntoElement {
    let playing_id = view.playback.current.as_ref().map(|t| t.id.clone());
    let status = if results.loading {
        "Searching…".to_string()
    } else if let Some(error) = &results.error {
        error.clone()
    } else if results.tracks.is_empty() {
        "No songs found".to_string()
    } else {
        format!("{} songs", results.tracks.len())
    };

    let rows = results.tracks.iter().enumerate().map(|(i, track)| {
        let tracks = results.tracks.clone();
        track_row(i, track, playing_id.as_ref() == Some(&track.id), theme).on_click(cx.listener(
            move |this, _, _, cx| {
                let tracks = tracks.clone();
                this.command(cx, |api| api.play_tracks(tracks, i));
            },
        ))
    });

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
