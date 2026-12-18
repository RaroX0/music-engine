//! The scrolling list every library screen uses: sections, songs, and
//! playlists or albums, drawn only for the rows on screen.

use std::collections::{HashMap, HashSet};

use makepad_widgets::*;

live_design! {
    use link::widgets::*;
    use link::theme::*;
    use link::shaders::*;
    use crate::ui::theme::*;
    use crate::ui::parts::*;

    pub Feed = {{Feed}} {
        width: Fill, height: Fill,
        list = <PortalList> {
            width: Fill, height: Fill,
            capture_overload: true,
            max_pull_down: 0.0,
            scroll_bar: {bar_size: 0.0}

            Section = <View> {
                width: Fill, height: 38,
                padding: {left: (GUTTER), right: (GUTTER), top: 10},
                align: {y: 0.5},
                title = <Kicker> {}
                <Filler> {}
                right = <Mono> {draw_text: {color: (FAINT)}}
            }

            Track = <View> {
                width: Fill, height: 60,
                padding: {left: (GUTTER), right: 4},
                spacing: 12,
                align: {y: 0.5},
                cursor: Hand,
                num_box = <View> {
                    width: 20, height: Fit,
                    num = <Mono> {draw_text: {color: (FAINT)}}
                }
                art = <View> {
                    width: 44, height: 44,
                    flow: Overlay,
                    blank = <CoverBlank> {width: Fill, height: Fill}
                    cover = <CutImage> {width: Fill, height: Fill, visible: false}
                }
                <View> {
                    width: Fill, height: Fit,
                    flow: Down, spacing: -6,
                    title = <TxtBold> {
                        draw_text: {
                            instance hot: 0.0
                            fn get_color(self) -> vec4 {
                                return mix((TEXT), (RUST_HOT), self.hot);
                            }
                        }
                    }
                    sub = <TxtMuted> {}
                }
                dur = <Mono> {}
                more = <IconBtn> {width: 40, height: 52, draw_bg: {icon: 12.0, tint: (FAINT)}}
            }

            Item = <View> {
                width: Fill, height: 68,
                padding: {left: (GUTTER), right: 4},
                spacing: 12,
                align: {y: 0.5},
                cursor: Hand,
                art = <View> {
                    width: 50, height: 50,
                    flow: Overlay,
                    blank = <CoverBlank> {width: Fill, height: Fill}
                    cover = <CutImage> {width: Fill, height: Fill, visible: false}
                }
                <View> {
                    width: Fill, height: Fit,
                    flow: Down, spacing: -6,
                    title = <TxtBold> {draw_text: {text_style: {font_size: 11.5}}}
                    sub = <TxtMuted> {}
                }
                more = <IconBtn> {width: 40, height: 52, draw_bg: {icon: 12.0, tint: (FAINT)}}
            }

            Note = <View> {
                width: Fill, height: Fit,
                padding: {left: (GUTTER), right: (GUTTER), top: 28, bottom: 28},
                text = <Label> {
                    width: Fill,
                    draw_text: {
                        color: (MUTED),
                        text_style: <THEME_FONT_REGULAR> {font_size: 10.5, line_spacing: 1.4}
                    }
                }
            }

            Space = <View> {width: Fill, height: 24}
        }
    }
}

/// One row of a [`Feed`].
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Row {
    /// A heading with an optional count on the right.
    Section { title: String, right: String },
    /// A song.
    Track {
        /// Position shown before the cover; empty hides it.
        num: String,
        title: String,
        sub: String,
        duration: String,
        cover: Option<String>,
        /// The song that is playing: its title glows.
        playing: bool,
    },
    /// A playlist, album or other thing to open.
    Item {
        title: String,
        sub: String,
        cover: Option<String>,
        /// Shows a pin instead of the "more" dots: `Some(pinned)`.
        pin: Option<bool>,
        /// Whether the row has a button on the right at all.
        more: bool,
    },
    /// A message (empty list, loading, error).
    Note(String),
    /// Breathing room at the end of a list.
    #[default]
    Space,
}

/// What the user did to a row.
#[derive(Clone, Debug, DefaultNone)]
pub enum FeedAction {
    /// Tapped the row.
    Tap(usize),
    /// Tapped the button on the row's right.
    More(usize),
    None,
}

/// Small cover textures shared by every list, and the covers still wanted.
#[derive(Default)]
pub struct Thumbs {
    pub textures: HashMap<String, Texture>,
    pub wanted: Vec<String>,
    pub asked: HashSet<String>,
}

impl Thumbs {
    /// The texture for `url`, asking for it to be fetched on first use.
    pub fn get(&mut self, url: &str) -> Option<Texture> {
        if let Some(texture) = self.textures.get(url) {
            return Some(texture.clone());
        }
        if self.asked.insert(url.to_owned()) {
            self.wanted.push(url.to_owned());
        }
        None
    }
}

#[derive(Live, LiveHook, Widget)]
pub struct Feed {
    #[deref]
    view: View,
    #[rust]
    rows: Vec<Row>,
    /// Characters a title may take before it is cut with an ellipsis.
    #[rust(34usize)]
    title_chars: usize,
}

impl Widget for Feed {
    fn draw_walk(&mut self, cx: &mut Cx2d, scope: &mut Scope, walk: Walk) -> DrawStep {
        while let Some(item) = self.view.draw_walk(cx, scope, walk).step() {
            let list_ref = item.as_portal_list();
            let Some(mut list) = list_ref.borrow_mut() else {
                continue;
            };
            list.set_item_range(cx, 0, self.rows.len());
            while let Some(index) = list.next_visible_item(cx) {
                let Some(row) = self.rows.get(index) else {
                    list.item(cx, index, live_id!(Space))
                        .draw_all(cx, &mut Scope::empty());
                    continue;
                };
                let item = match row {
                    Row::Section { title, right } => {
                        let item = list.item(cx, index, live_id!(Section));
                        item.label(id!(title)).set_text(cx, title);
                        item.label(id!(right)).set_text(cx, right);
                        item
                    }
                    Row::Track {
                        num,
                        title,
                        sub,
                        duration,
                        cover,
                        playing,
                    } => {
                        let item = list.item(cx, index, live_id!(Track));
                        let room =
                            self.title_chars
                                .saturating_sub(if num.is_empty() { 0 } else { 4 });
                        item.label(id!(num)).set_text(cx, num);
                        item.view(id!(num_box)).set_visible(cx, !num.is_empty());
                        item.label(id!(title)).set_text(cx, &ellipsize(title, room));
                        item.label(id!(sub)).set_text(cx, &ellipsize(sub, room + 5));
                        item.label(id!(dur)).set_text(cx, duration);
                        let hot = if *playing { 1.0 } else { 0.0 };
                        item.label(id!(title))
                            .apply_over(cx, live! {draw_text: {hot: (hot)}});
                        set_cover(cx, &item, cover.as_deref());
                        item
                    }
                    Row::Item {
                        title,
                        sub,
                        cover,
                        pin,
                        more,
                    } => {
                        let item = list.item(cx, index, live_id!(Item));
                        item.label(id!(title))
                            .set_text(cx, &ellipsize(title, self.title_chars));
                        item.label(id!(sub))
                            .set_text(cx, &ellipsize(sub, self.title_chars + 5));
                        let (icon, active) = match pin {
                            Some(pinned) => (14.0, if *pinned { 1.0 } else { 0.0 }),
                            None => (12.0, 0.0),
                        };
                        let button = item.view(id!(more));
                        button.set_visible(cx, *more);
                        button.apply_over(cx, live! {draw_bg: {icon: (icon), active: (active)}});
                        set_cover(cx, &item, cover.as_deref());
                        item
                    }
                    Row::Note(text) => {
                        let item = list.item(cx, index, live_id!(Note));
                        item.label(id!(text)).set_text(cx, text);
                        item
                    }
                    Row::Space => list.item(cx, index, live_id!(Space)),
                };
                item.draw_all(cx, &mut Scope::empty());
            }
        }
        DrawStep::done()
    }

    fn handle_event(&mut self, cx: &mut Cx, event: &Event, scope: &mut Scope) {
        let uid = self.widget_uid();
        let actions = cx.capture_actions(|cx| self.view.handle_event(cx, event, scope));
        if actions.is_empty() {
            return;
        }
        let list = self.view.portal_list(id!(list));
        for (index, item) in list.items_with_actions(&actions).iter() {
            if index >= &self.rows.len() {
                continue;
            }
            if tapped(&item.view(id!(more)), &actions) {
                cx.widget_action(uid, &scope.path, FeedAction::More(*index));
            } else if tapped(&item.as_view(), &actions) {
                cx.widget_action(uid, &scope.path, FeedAction::Tap(*index));
            }
        }
    }
}

impl FeedRef {
    /// Replaces the rows. `reset` scrolls back to the top (a new screen);
    /// leave it off to refresh rows in place.
    pub fn set_rows(&self, cx: &mut Cx, rows: Vec<Row>, reset: bool) {
        if let Some(mut inner) = self.borrow_mut() {
            if inner.rows == rows && !reset {
                return;
            }
            inner.rows = rows;
            if reset {
                inner
                    .view
                    .portal_list(id!(list))
                    .set_first_id_and_scroll(0, 0.0);
            }
            inner.redraw(cx);
        }
    }

    /// Sets how many characters fit on a title line at this window width.
    pub fn set_title_chars(&self, chars: usize) {
        if let Some(mut inner) = self.borrow_mut() {
            inner.title_chars = chars;
        }
    }

    /// The action this list raised, if any.
    pub fn action(&self, actions: &Actions) -> FeedAction {
        actions.find_widget_action_cast(self.widget_uid())
    }
}

/// Whether a tappable view was tapped (pressed and released in place).
pub fn tapped(view: &ViewRef, actions: &Actions) -> bool {
    view.finger_up(actions)
        .is_some_and(|up| up.is_over && up.was_tap())
}

fn set_cover(cx: &mut Cx2d, item: &WidgetRef, url: Option<&str>) {
    let texture = url.and_then(|url| {
        if !cx.has_global::<Thumbs>() {
            cx.set_global(Thumbs::default());
        }
        cx.get_global::<Thumbs>().get(url)
    });
    let image = item.image(id!(cover));
    image.set_visible(cx, texture.is_some());
    if texture.is_some() {
        image.set_texture(cx, texture);
    }
}

/// Cuts `text` to about `max` character cells, ending with an ellipsis.
/// Wide (CJK) characters count double.
pub fn ellipsize(text: &str, max: usize) -> String {
    let mut used = 0usize;
    for (at, ch) in text.char_indices() {
        used += if (ch as u32) >= 0x1100 { 2 } else { 1 };
        if used > max {
            let mut cut = text[..at].trim_end().to_owned();
            cut.push('…');
            return cut;
        }
    }
    text.to_owned()
}

#[cfg(test)]
mod tests {
    use super::ellipsize;

    #[test]
    fn long_titles_are_cut_with_an_ellipsis() {
        assert_eq!(ellipsize("Short", 10), "Short");
        assert_eq!(
            ellipsize("Copper Rain on the Boiler Deck", 11),
            "Copper Rain…"
        );
        assert_eq!(ellipsize("蒸気機関車の歌", 6), "蒸気機…");
    }
}
