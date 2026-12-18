//! Pushing state into widgets: which screen shows, and what each one says.

use makepad_widgets::*;
use rusty_models::{RepeatMode, Track};

use super::App;
use crate::feed::{FeedWidgetRefExt, Row, Thumbs, ellipsize};
use crate::model::{ListData, Screen, release_sub};

/// Songs previewed under "up next" on the home screen.
const NEXT_ROWS: usize = 4;
/// Releases in the "more by" strip.
const MORE_TILES: usize = 6;

impl App {
    pub(super) fn screen(&self) -> Screen {
        self.nav.last().cloned().unwrap_or(Screen::Home)
    }

    /// Shows the top screen of the stack and hides the rest.
    pub(super) fn show_screen(&mut self, cx: &mut Cx) {
        let screen = self.screen();
        for (id, this) in [
            (id!(home), Screen::Home),
            (id!(search), Screen::Search),
            (id!(library), Screen::Library),
            (id!(list), Screen::List),
            (id!(queue), Screen::Queue),
        ] {
            self.ui.widget(id).set_visible(cx, screen == this);
        }
        // The tab stays lit for the screens opened from it.
        let root = self.nav.first().cloned().unwrap_or(Screen::Home);
        for (id, this) in [
            (id!(nav.tab_home), Screen::Home),
            (id!(nav.tab_search), Screen::Search),
            (id!(nav.tab_library), Screen::Library),
        ] {
            let hot = if root == this { 1.0 } else { 0.0 };
            let tab = self.ui.view(id);
            tab.view(id!(icon))
                .apply_over(cx, live! {draw_bg: {active: (hot)}});
            tab.label(id!(label))
                .apply_over(cx, live! {draw_text: {hot: (hot)}});
        }
        if screen != Screen::Search {
            cx.hide_text_ime();
            cx.set_key_focus(Area::Empty);
        }
        self.sync_mini(cx);
        self.ui.redraw(cx);
    }

    pub(super) fn push(&mut self, cx: &mut Cx, screen: Screen) {
        if self.screen() != screen {
            self.nav.push(screen);
        }
        self.show_screen(cx);
    }

    /// Switches tab: the stack starts over from that tab's screen.
    pub(super) fn switch_tab(&mut self, cx: &mut Cx, screen: Screen) {
        self.nav = vec![screen];
        self.show_screen(cx);
    }

    /// Closes the top layer or screen. `false` when there was nothing to
    /// close, so Android's back button can leave the app.
    pub(super) fn go_back(&mut self, cx: &mut Cx) -> bool {
        for id in [id!(dialog), id!(sheet), id!(picker)] {
            let layer = self.ui.view(id);
            if layer.visible() {
                layer.set_visible(cx, false);
                cx.hide_text_ime();
                self.ui.redraw(cx);
                return true;
            }
        }
        if self.nav.len() > 1 {
            self.nav.pop();
            self.show_screen(cx);
            return true;
        }
        if self.screen() != Screen::Home {
            self.switch_tab(cx, Screen::Home);
            return true;
        }
        false
    }

    pub(super) fn sync_everything(&mut self, cx: &mut Cx) {
        self.sync_playing(cx);
        self.sync_state(cx);
        self.sync_progress(cx, true);
        self.sync_next(cx);
        self.sync_more_by(cx);
        self.sync_library(cx);
        self.sync_list(cx, true);
        self.sync_search(cx, true);
        self.sync_queue(cx);
    }

    /// How many title characters fit a list row at this window width.
    fn title_chars(&self) -> usize {
        // Row width minus cover, gaps, duration and the "more" button, over
        // the average width of a bold 11 pt character.
        (((self.width - 178.0) / 7.7).max(12.0)) as usize
    }

    pub(super) fn sync_widths(&mut self, cx: &mut Cx) {
        let chars = self.title_chars();
        for id in [
            id!(library.feed),
            id!(list.feed),
            id!(queue.feed),
            id!(search.feed),
            id!(picker.feed),
        ] {
            self.ui.feed(id).set_title_chars(chars);
        }
        // The cover bezel is square and never wider than the plate.
        let edge = (self.width - 60.0).clamp(200.0, 330.0);
        self.ui
            .view(id!(home.playing.frame))
            .apply_over(cx, live! {width: (edge), height: (edge)});
        self.sync_next(cx);
        self.sync_mini(cx);
        self.ui.redraw(cx);
    }

    /// The song on the home screen: text, cover and like state.
    pub(super) fn sync_playing(&mut self, cx: &mut Cx) {
        let home = self.ui.view(id!(home.playing));
        let kicker = self.model.kicker();
        home.label(id!(kicker)).set_text(cx, &kicker);
        match self.shown.clone() {
            Some(track) => {
                home.label(id!(title))
                    .set_text(cx, &ellipsize(&track.name, 90));
                home.label(id!(artist.label))
                    .set_text(cx, &ellipsize(&track.artist_line(), 120));
                let album = match track.album.year {
                    Some(year) => format!("{} · {year}", track.album.name),
                    None => track.album.name.clone(),
                };
                home.label(id!(album.label))
                    .set_text(cx, &ellipsize(&album, 120));
                let liked = self.model.liked.contains(&track.id);
                home.view(id!(like.heart)).apply_over(
                    cx,
                    live! {draw_bg: {active: (if liked { 1.0 } else { 0.0 })}},
                );
                home.label(id!(like.label))
                    .set_text(cx, if liked { "Liked" } else { "Like" });
                home.label(id!(length))
                    .set_text(cx, &track.duration_label());

                let cover = self.model.cover(&track.album);
                if cover != self.cover_shown {
                    home.image(id!(frame.cover)).set_visible(cx, false);
                    self.cover_shown = None;
                    if let (Some(url), Some(workers)) = (cover, &self.workers) {
                        workers.art(url, true);
                    }
                }
            }
            None => {
                home.label(id!(title))
                    .set_text(cx, "Pick a song to fire up the engine");
                home.label(id!(artist.label)).set_text(cx, "");
                home.label(id!(album.label))
                    .set_text(cx, "Your library is one tab away.");
                home.view(id!(like.heart))
                    .apply_over(cx, live! {draw_bg: {active: 0.0}});
                home.label(id!(like.label)).set_text(cx, "Like");
                home.label(id!(length)).set_text(cx, "0:00");
                home.image(id!(frame.cover)).set_visible(cx, false);
                self.cover_shown = None;
            }
        }
        self.sync_mini(cx);
        self.ui.view(id!(home)).redraw(cx);
    }

    /// Controls that follow the engine: play, shuffle, repeat, volume, notice.
    pub(super) fn sync_state(&mut self, cx: &mut Cx) {
        let state = self.model.playback.clone();
        let playing = if self.shows_playing() { 1.0 } else { 0.0 };
        let home = self.ui.view(id!(home));
        home.view(id!(playing.valve))
            .apply_over(cx, live! {draw_bg: {playing: (playing)}});
        home.view(id!(playing.shuffle)).apply_over(
            cx,
            live! {draw_bg: {active: (if state.shuffle { 1.0 } else { 0.0 })}},
        );
        let (icon, active) = match state.repeat {
            RepeatMode::Off => (6.0, 0.0),
            RepeatMode::All => (6.0, 1.0),
            RepeatMode::One => (18.0, 1.0),
        };
        home.view(id!(playing.repeat))
            .apply_over(cx, live! {draw_bg: {icon: (icon), active: (active)}});
        if self.dialing.is_none() {
            self.show_volume(cx, state.volume);
        }
        let notice = home.view(id!(notice));
        match &state.notice {
            Some(text) => {
                notice.label(id!(notice_text)).set_text(cx, text);
                notice.set_visible(cx, true);
            }
            None => notice.set_visible(cx, false),
        }
        self.ui.view(id!(mini.toggle)).apply_over(
            cx,
            live! {draw_bg: {icon: (if playing > 0.5 { 2.0 } else { 1.0 })}},
        );
        self.ui.view(id!(queue.autoplay)).apply_over(
            cx,
            live! {draw_bg: {active: (if state.autoplay { 1.0 } else { 0.0 })}},
        );
        home.redraw(cx);
        self.ui.view(id!(mini)).redraw(cx);
    }

    pub(super) fn show_volume(&mut self, cx: &mut Cx, volume: f32) {
        let home = self.ui.view(id!(home.playing));
        home.view(id!(dial))
            .apply_over(cx, live! {draw_bg: {value: (volume)}});
        home.label(id!(volume))
            .set_text(cx, &format!("{:.0}", volume * 100.0));
        home.view(id!(dial)).redraw(cx);
    }

    /// The scrub bar and clocks. `force` redraws even within the same second.
    pub(super) fn sync_progress(&mut self, cx: &mut Cx, force: bool) {
        let position = self.position();
        let seconds = position.as_secs();
        if !force && seconds == self.last_second && self.scrubbing.is_none() {
            return;
        }
        self.last_second = seconds;
        let length = self
            .shown
            .as_ref()
            .map(|t| t.duration)
            .filter(|d| !d.is_zero());
        let live = length.map_or(0.0, |d| {
            (position.as_secs_f32() / d.as_secs_f32()).clamp(0.0, 1.0)
        });
        // While a finger drags the bar it shows the finger, not the song.
        let progress = self.scrubbing.unwrap_or(live);
        let shown_at = match (self.scrubbing, length) {
            (Some(fraction), Some(length)) => length.mul_f32(fraction).as_secs(),
            _ => seconds,
        };
        let home = self.ui.view(id!(home.playing));
        home.view(id!(scrub))
            .apply_over(cx, live! {draw_bg: {progress: (progress)}});
        home.view(id!(scrub)).redraw(cx);
        home.label(id!(position))
            .set_text(cx, &format!("{}:{:02}", shown_at / 60, shown_at % 60));
        let mini = self.ui.view(id!(mini.progress));
        mini.apply_over(cx, live! {draw_bg: {progress: (live)}});
        mini.redraw(cx);
    }

    fn set_thumb(&self, cx: &mut Cx, slot: &WidgetRef, url: Option<&str>) {
        let texture = url.and_then(|url| cx.get_global::<Thumbs>().get(url));
        let image = slot.image(id!(art.cover));
        image.set_visible(cx, texture.is_some());
        if texture.is_some() {
            image.set_texture(cx, texture);
        }
    }

    /// The "up next" preview on the home screen.
    pub(super) fn sync_next(&mut self, cx: &mut Cx) {
        let coming = self.model.coming_up(NEXT_ROWS);
        let plate = self.ui.view(id!(home.next_up));
        plate.set_visible(cx, !coming.is_empty());
        plate
            .label(id!(next_count))
            .set_text(cx, &self.model.coming_up_count().to_string());
        let chars = self.title_chars();
        for (index, id) in [id!(n0), id!(n1), id!(n2), id!(n3)].into_iter().enumerate() {
            let row = plate.view(id);
            let Some(track) = coming.get(index) else {
                row.set_visible(cx, false);
                continue;
            };
            row.set_visible(cx, true);
            row.label(id!(num)).set_text(cx, &(index + 1).to_string());
            row.label(id!(title))
                .set_text(cx, &ellipsize(&track.name, chars.saturating_sub(3)));
            row.label(id!(sub))
                .set_text(cx, &ellipsize(&track.artist_line(), chars + 2));
            row.label(id!(dur)).set_text(cx, &track.duration_label());
            let cover = self.model.cover(&track.album);
            self.set_thumb(cx, &row, cover.as_deref());
        }
        plate.redraw(cx);
    }

    /// The strip of releases by the playing artist.
    pub(super) fn sync_more_by(&mut self, cx: &mut Cx) {
        let plate = self.ui.view(id!(home.more_by));
        let Some(details) = self.model.more_by.clone() else {
            plate.set_visible(cx, false);
            return;
        };
        let releases: Vec<_> = details
            .albums
            .iter()
            .map(|a| ("Album", a))
            .chain(details.singles.iter().map(|a| ("Single", a)))
            .take(MORE_TILES)
            .collect();
        plate.set_visible(cx, !releases.is_empty());
        plate.label(id!(more_title)).set_text(
            cx,
            &ellipsize(
                &format!("MORE BY {}", details.artist.name.to_uppercase()),
                30,
            ),
        );
        for (index, id) in [id!(a0), id!(a1), id!(a2), id!(a3), id!(a4), id!(a5)]
            .into_iter()
            .enumerate()
        {
            let tile = plate.view(id);
            let Some((kind, album)) = releases.get(index) else {
                tile.set_visible(cx, false);
                continue;
            };
            tile.set_visible(cx, true);
            tile.label(id!(title))
                .set_text(cx, &ellipsize(&album.name, 15));
            tile.label(id!(sub)).set_text(cx, &release_sub(kind, album));
            let cover = self.model.cover(album);
            self.set_thumb(cx, &tile, cover.as_deref());
        }
        plate.redraw(cx);
    }

    /// The mini player: shown on every screen but home once a song is loaded.
    pub(super) fn sync_mini(&mut self, cx: &mut Cx) {
        let mini = self.ui.view(id!(mini));
        let track: Option<Track> = self.shown.clone();
        let visible = track.is_some() && self.screen() != Screen::Home;
        mini.set_visible(cx, visible);
        if let Some(track) = track {
            let chars = self.title_chars();
            mini.label(id!(title))
                .set_text(cx, &ellipsize(&track.name, chars.saturating_sub(4)));
            mini.label(id!(sub))
                .set_text(cx, &ellipsize(&track.artist_line(), chars));
            let cover = self.model.cover(&track.album);
            let slot = self.ui.widget(id!(mini.open));
            self.set_thumb(cx, &slot, cover.as_deref());
        }
        mini.redraw(cx);
    }

    pub(super) fn sync_library(&mut self, cx: &mut Cx) {
        let (rows, targets) = self.model.library_rows();
        self.targets.library = targets;
        self.ui.feed(id!(library.feed)).set_rows(cx, rows, false);
        if self.ui.view(id!(picker)).visible() {
            self.sync_picker(cx);
        }
    }

    /// The playlists a song can be added to.
    pub(super) fn sync_picker(&mut self, cx: &mut Cx) {
        let playlists: Vec<_> = self
            .model
            .playlists
            .iter()
            .filter(|p| p.owned && !p.id.is_liked_songs())
            .cloned()
            .collect();
        let mut rows: Vec<Row> = playlists
            .iter()
            .map(|p| Row::Item {
                title: p.name.clone(),
                sub: format!("Playlist · {}", p.owner),
                cover: self.model.demo.then(|| format!("demo:{}", p.id)),
                pin: None,
                more: false,
            })
            .collect();
        if rows.is_empty() {
            rows.push(Row::Note(
                "You have no playlists of your own yet. Make one from the Library tab.".into(),
            ));
        }
        self.targets.picker = playlists;
        self.ui.feed(id!(picker.feed)).set_rows(cx, rows, true);
    }

    pub(super) fn sync_list_heading(&mut self, cx: &mut Cx) {
        let (kicker, title, sub) = self.model.list_heading();
        let page = self.ui.view(id!(list));
        page.label(id!(kicker))
            .set_text(cx, &ellipsize(&kicker, 30));
        page.label(id!(title)).set_text(cx, &ellipsize(&title, 60));
        page.label(id!(sub)).set_text(cx, &ellipsize(&sub, 48));
        let playlist = self.model.open_playlist().cloned();
        let pinnable = playlist.as_ref().is_some_and(|p| !p.id.is_liked_songs());
        let pinned = playlist
            .as_ref()
            .is_some_and(|p| self.model.pinned.contains(&p.id));
        page.view(id!(pin)).set_visible(cx, pinnable);
        page.view(id!(pin)).apply_over(
            cx,
            live! {draw_bg: {active: (if pinned { 1.0 } else { 0.0 })}},
        );
        page.view(id!(menu)).set_visible(cx, pinnable);
        let playable = self
            .model
            .list_tracks()
            .is_some_and(|(tracks, _)| !tracks.is_empty());
        page.view(id!(play)).set_visible(cx, playable);
        page.view(id!(shuffle)).set_visible(cx, playable);
        page.view(id!(shuffle)).apply_over(
            cx,
            live! {draw_bg: {active: (if self.model.playback.shuffle { 1.0 } else { 0.0 })}},
        );
        page.redraw(cx);
    }

    /// The list screen. `reset` scrolls to the top (a different list).
    pub(super) fn sync_list(&mut self, cx: &mut Cx, reset: bool) {
        let (rows, targets) = self.model.list_rows();
        self.targets.list = targets;
        self.ui.feed(id!(list.feed)).set_rows(cx, rows, reset);
        self.sync_list_heading(cx);
    }

    pub(super) fn sync_search(&mut self, cx: &mut Cx, reset: bool) {
        let (rows, targets) = self.model.search_rows();
        self.targets.search = targets;
        self.ui.feed(id!(search.feed)).set_rows(cx, rows, reset);
    }

    pub(super) fn sync_queue(&mut self, cx: &mut Cx) {
        let (rows, targets) = self.model.queue_rows();
        self.targets.queue = targets;
        self.ui.feed(id!(queue.feed)).set_rows(cx, rows, false);
    }

    /// Opens the list screen in its loading state.
    pub(super) fn open_list(&mut self, cx: &mut Cx) {
        self.model.list = Some(ListData::Loading);
        self.sync_list(cx, true);
        self.push(cx, Screen::List);
    }
}
