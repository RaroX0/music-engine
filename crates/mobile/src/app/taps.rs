//! What taps, drags and typing do. Every intent goes to a background lane;
//! the screen reacts at once and the result arrives later as a reply.

use std::time::Instant;

use makepad_widgets::*;
use rusty_models::{AlbumId, ArtistId, PlaybackContext, Playlist};

use super::{App, Asking, Choice};
use crate::feed::{FeedAction, FeedWidgetRefExt, tapped};
use crate::model::{Screen, Target};
use crate::worker::{Load, Play};

/// Typing pauses this long before a search is sent, to spare the quota.
const SEARCH_PAUSE: f64 = 0.6;

impl App {
    pub(super) fn play(&self, job: Play) {
        if let Some(workers) = &self.workers {
            workers.play(job);
        }
    }

    pub(super) fn tap(&self, id: &[LiveId], actions: &Actions) -> bool {
        tapped(&self.ui.view(id), actions)
    }

    pub(super) fn on_taps(&mut self, cx: &mut Cx, actions: &Actions) {
        if !self.connected {
            self.on_setup_taps(cx, actions);
            return;
        }
        // Layers on top take the taps first.
        if self.ui.view(id!(dialog)).visible() {
            self.on_dialog_taps(cx, actions);
            return;
        }
        if self.ui.view(id!(sheet)).visible() {
            self.on_sheet_taps(cx, actions);
            return;
        }
        if self.ui.view(id!(picker)).visible() {
            self.on_picker_taps(cx, actions);
            return;
        }
        self.on_nav_taps(cx, actions);
        match self.screen() {
            Screen::Home => self.on_home_taps(cx, actions),
            Screen::Search => self.on_search_taps(cx, actions),
            Screen::Library => self.on_library_taps(cx, actions),
            Screen::List => self.on_list_taps(cx, actions),
            Screen::Queue => self.on_queue_taps(cx, actions),
        }
    }

    pub(super) fn on_nav_taps(&mut self, cx: &mut Cx, actions: &Actions) {
        for (id, screen) in [
            (id!(nav.tab_home), Screen::Home),
            (id!(nav.tab_search), Screen::Search),
            (id!(nav.tab_library), Screen::Library),
        ] {
            if self.tap(id, actions) {
                self.switch_tab(cx, screen);
            }
        }
        if self.tap(id!(mini.toggle), actions) {
            self.toggle_play(cx);
        } else if self.tap(id!(mini.next), actions) {
            self.puff(cx);
            self.play(Play::Next);
        } else if self.tap(id!(mini.open), actions) {
            self.switch_tab(cx, Screen::Home);
        }
    }

    /// Play or pause: the valve turns at once, the engine follows.
    pub(super) fn toggle_play(&mut self, cx: &mut Cx) {
        if self.model.playback.current.is_none() {
            return;
        }
        let playing = !self.shows_playing();
        self.tapped_playing = Some((playing, Instant::now()));
        self.valve_kick = 7.0;
        self.play(Play::Toggle);
        self.sync_state(cx);
        self.wake(cx);
    }

    pub(super) fn on_search_taps(&mut self, cx: &mut Cx, actions: &Actions) {
        let field = self.ui.text_input(id!(search.query));
        if let Some(text) = field.changed(actions) {
            self.model.query = text.trim().to_owned();
            cx.stop_timer(self.search_timer);
            if self.model.query.chars().count() >= 2 {
                self.search_timer = cx.start_timeout(SEARCH_PAUSE);
            } else {
                self.model.results.clear();
                self.model.search_note = None;
                self.sync_search(cx, true);
            }
        }
        if let Some((text, _)) = field.returned(actions) {
            self.model.query = text.trim().to_owned();
            cx.stop_timer(self.search_timer);
            cx.hide_text_ime();
            self.run_search(cx);
        }
        let feed = self.ui.feed(id!(search.feed));
        match feed.action(actions) {
            FeedAction::Tap(index) => {
                if let Some(Target::Track(_, at)) = self.targets.search.get(index).cloned() {
                    cx.hide_text_ime();
                    self.puff(cx);
                    self.play(Play::Tracks(
                        self.model.results.clone(),
                        at,
                        PlaybackContext::Adhoc,
                    ));
                }
            }
            FeedAction::More(index) => {
                if let Some(Target::Track(track, _)) = self.targets.search.get(index).cloned() {
                    cx.hide_text_ime();
                    self.open_track_sheet(cx, track, None);
                }
            }
            FeedAction::None => {}
        }
    }

    pub(super) fn run_search(&mut self, cx: &mut Cx) {
        if self.model.query.is_empty() {
            return;
        }
        self.model.results.clear();
        self.model.search_note = Some("Searching…".into());
        self.sync_search(cx, true);
        self.send(Load::Search(self.model.query.clone()));
    }

    pub(super) fn on_library_taps(&mut self, cx: &mut Cx, actions: &Actions) {
        if self.tap(id!(library.refresh), actions) {
            self.send(Load::Refresh);
            self.toast(cx, "Reading your library again…");
        }
        if self.tap(id!(library.add), actions) {
            self.ask(cx, Asking::NewPlaylist);
        }
        if self.tap(id!(library.menu), actions) {
            self.sheet_track = None;
            self.sheet_playlist = None;
            let account = if self.model.demo {
                "Sample music".to_owned()
            } else {
                format!("Signed in as {}", self.model.account)
            };
            self.open_sheet(
                cx,
                "Library",
                &account,
                vec![
                    (Choice::NewPlaylist, "New playlist".into()),
                    (Choice::Refresh, "Read the library again".into()),
                    (
                        Choice::SignOut,
                        if self.model.demo {
                            "Leave the demo".into()
                        } else {
                            "Sign out".into()
                        },
                    ),
                ],
            );
        }
        match self.ui.feed(id!(library.feed)).action(actions) {
            FeedAction::Tap(index) => {
                if let Some(Target::Playlist(playlist)) = self.targets.library.get(index).cloned() {
                    self.open_playlist_screen(cx, &playlist);
                }
            }
            FeedAction::More(index) => {
                if let Some(Target::Playlist(playlist)) = self.targets.library.get(index).cloned() {
                    self.send(Load::TogglePin(playlist.id));
                }
            }
            FeedAction::None => {}
        }
    }

    pub(super) fn open_playlist_screen(&mut self, cx: &mut Cx, playlist: &Playlist) {
        self.list_key = format!("playlist:{}", playlist.id);
        self.open_list(cx);
        self.send(Load::Playlist(playlist.id.clone()));
    }

    pub(super) fn open_album(&mut self, cx: &mut Cx, album: Option<AlbumId>) {
        let Some(album) = album else {
            self.toast(cx, "This song has no album page.");
            return;
        };
        self.list_key = format!("album:{album}");
        self.open_list(cx);
        self.send(Load::Album(album));
    }

    pub(super) fn open_artist(&mut self, cx: &mut Cx, artist: Option<ArtistId>) {
        let Some(artist) = artist else {
            self.toast(cx, "This song has no artist page.");
            return;
        };
        self.list_key = format!("artist:{artist}");
        self.open_list(cx);
        self.send(Load::Artist(artist));
    }

    pub(super) fn on_list_taps(&mut self, cx: &mut Cx, actions: &Actions) {
        if self.tap(id!(list.back), actions) {
            self.go_back(cx);
            return;
        }
        let playlist = self.model.open_playlist().cloned();
        if self.tap(id!(list.play), actions)
            && let Some((tracks, context)) = self.model.list_tracks()
        {
            self.puff(cx);
            match &playlist {
                // From the top, or a random song when shuffle is on.
                Some(playlist) => self.play(Play::Playlist(playlist.id.clone(), None)),
                None => self.play(Play::Tracks(tracks, 0, context)),
            }
        }
        if self.tap(id!(list.shuffle), actions) {
            self.play(Play::Shuffle);
        }
        if let Some(playlist) = &playlist {
            if self.tap(id!(list.pin), actions) {
                self.send(Load::TogglePin(playlist.id.clone()));
            }
            if self.tap(id!(list.menu), actions) {
                self.sheet_track = None;
                self.sheet_playlist = Some(playlist.clone());
                let pinned = self.model.pinned.contains(&playlist.id);
                let mut choices = vec![(
                    Choice::Pin,
                    if pinned { "Unpin" } else { "Pin to the top" }.to_owned(),
                )];
                if playlist.owned {
                    choices.push((Choice::Rename, "Rename".into()));
                    choices.push((Choice::Delete, "Delete playlist".into()));
                } else {
                    choices.push((Choice::Delete, "Remove from your library".into()));
                }
                let owner = format!("Playlist · {}", playlist.owner);
                self.open_sheet(cx, &playlist.name, &owner, choices);
            }
        }
        match self.ui.feed(id!(list.feed)).action(actions) {
            FeedAction::Tap(index) => match self.targets.list.get(index).cloned() {
                Some(Target::Track(_, at)) => {
                    if let Some((tracks, context)) = self.model.list_tracks() {
                        self.puff(cx);
                        match &playlist {
                            Some(playlist) => {
                                self.play(Play::Playlist(playlist.id.clone(), Some(at)));
                            }
                            None => self.play(Play::Tracks(tracks, at, context)),
                        }
                    }
                }
                Some(Target::Album(album)) => self.open_album(cx, Some(album.id)),
                _ => {}
            },
            FeedAction::More(index) => {
                if let Some(Target::Track(track, _)) = self.targets.list.get(index).cloned() {
                    let editable = playlist.filter(|p| p.owned && !p.id.is_liked_songs());
                    self.open_track_sheet(cx, track, editable);
                }
            }
            FeedAction::None => {}
        }
    }

    pub(super) fn on_queue_taps(&mut self, cx: &mut Cx, actions: &Actions) {
        if self.tap(id!(queue.back), actions) {
            self.go_back(cx);
            return;
        }
        if self.tap(id!(queue.autoplay), actions) {
            self.play(Play::Autoplay);
        }
        if self.tap(id!(queue.clear), actions) {
            self.play(Play::ClearQueue);
        }
        match self.ui.feed(id!(queue.feed)).action(actions) {
            FeedAction::Tap(index) => match self.targets.queue.get(index) {
                Some(Target::Queued(_, at)) => {
                    let job = Play::SkipQueued(*at);
                    self.puff(cx);
                    self.play(job);
                }
                Some(Target::Upcoming(_, position)) => {
                    let job = Play::SkipUpcoming(*position);
                    self.puff(cx);
                    self.play(job);
                }
                _ => {}
            },
            FeedAction::More(index) => match self.targets.queue.get(index).cloned() {
                Some(Target::Queued(track, at)) => {
                    self.open_track_sheet(cx, track, None);
                    self.choices.insert(0, Choice::RemoveFromQueue(at));
                    self.relabel_sheet(cx, 0, "Remove from the queue");
                }
                Some(Target::Upcoming(track, _)) | Some(Target::Passive(track)) => {
                    self.open_track_sheet(cx, track, None);
                }
                _ => {}
            },
            FeedAction::None => {}
        }
    }
}
