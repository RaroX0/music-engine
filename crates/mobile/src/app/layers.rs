//! Taps on the layers above the screens: the sign-in card, the bottom
//! sheet, the playlist picker and the dialog.

use makepad_widgets::*;
use rusty_models::{Playlist, Track};

use super::{App, Asking, Choice};
use crate::feed::{FeedAction, FeedWidgetRefExt, tapped};
use crate::model::links;
use crate::worker::{Load, Play};

/// The row ids of the bottom sheet, top to bottom.
const SHEET_ROWS: [&[LiveId]; 8] = [
    id!(s0),
    id!(s1),
    id!(s2),
    id!(s3),
    id!(s4),
    id!(s5),
    id!(s6),
    id!(s7),
];

impl App {
    pub(super) fn on_setup_taps(&mut self, cx: &mut Cx, actions: &Actions) {
        let field = self.ui.text_input(id!(setup.client_id));
        if self.tap(id!(setup.sign_in), actions) || field.returned(actions).is_some() {
            let client_id = field.text().trim().to_owned();
            if client_id.is_empty() {
                self.ui
                    .label(id!(setup.status))
                    .set_text(cx, "Paste your Spotify app's Client ID first.");
            } else {
                cx.hide_text_ime();
                self.begin_sign_in(cx, client_id);
            }
            self.ui.redraw(cx);
        }
        if self.tap(id!(setup.demo), actions) {
            cx.hide_text_ime();
            self.send(Load::Demo);
        }
    }

    /// Opens the sheet of things to do with a song. `playlist` is the
    /// user's own playlist it is shown in, if any.
    pub(super) fn open_track_sheet(
        &mut self,
        cx: &mut Cx,
        track: Track,
        playlist: Option<Playlist>,
    ) {
        let liked = self.model.liked.contains(&track.id);
        let (artist, album) = links(&track);
        let mut choices = vec![
            (Choice::PlayNext, "Play next".to_owned()),
            (Choice::AddToQueue, "Add to the queue".to_owned()),
            (
                Choice::Like,
                if liked {
                    "Remove from Liked Songs"
                } else {
                    "Save to Liked Songs"
                }
                .to_owned(),
            ),
            (Choice::AddToPlaylist, "Add to a playlist…".to_owned()),
        ];
        if playlist.is_some() {
            choices.push((
                Choice::RemoveFromPlaylist,
                "Remove from this playlist".to_owned(),
            ));
        }
        if album.is_some() {
            choices.push((Choice::GoToAlbum, "Go to the album".to_owned()));
        }
        if artist.is_some() {
            choices.push((Choice::GoToArtist, "Go to the artist".to_owned()));
        }
        let (title, sub) = (track.name.clone(), track.artist_line());
        self.sheet_track = Some(track);
        self.sheet_playlist = playlist;
        self.open_sheet(cx, &title, &sub, choices);
    }

    pub(super) fn open_sheet(
        &mut self,
        cx: &mut Cx,
        title: &str,
        sub: &str,
        choices: Vec<(Choice, String)>,
    ) {
        let sheet = self.ui.view(id!(sheet));
        sheet
            .label(id!(title))
            .set_text(cx, &crate::feed::ellipsize(title, 40));
        sheet
            .label(id!(sub))
            .set_text(cx, &crate::feed::ellipsize(sub, 48));
        self.choices = choices.iter().map(|(choice, _)| choice.clone()).collect();
        for (index, id) in SHEET_ROWS.into_iter().enumerate() {
            let row = sheet.view(id);
            match choices.get(index) {
                Some((_, label)) => {
                    row.label(id!(label)).set_text(cx, label);
                    row.set_visible(cx, true);
                }
                None => row.set_visible(cx, false),
            }
        }
        sheet.set_visible(cx, true);
        self.ui.redraw(cx);
    }

    /// Re-labels the sheet after a choice was put in front at `index`.
    pub(super) fn relabel_sheet(&mut self, cx: &mut Cx, index: usize, first: &str) {
        let sheet = self.ui.view(id!(sheet));
        let mut labels: Vec<String> = SHEET_ROWS
            .iter()
            .map(|id| sheet.view(id).label(id!(label)).text())
            .collect();
        labels.insert(index, first.to_owned());
        for (at, id) in SHEET_ROWS.into_iter().enumerate() {
            let row = sheet.view(id);
            row.label(id!(label)).set_text(cx, &labels[at]);
            row.set_visible(cx, at < self.choices.len());
        }
        self.ui.redraw(cx);
    }

    pub(super) fn on_sheet_taps(&mut self, cx: &mut Cx, actions: &Actions) {
        let sheet = self.ui.view(id!(sheet));
        let mut chosen = None;
        for (index, id) in SHEET_ROWS.into_iter().enumerate() {
            if tapped(&sheet.view(id), actions) {
                chosen = self.choices.get(index).cloned();
            }
        }
        if chosen.is_none() && !tapped(&sheet.view(id!(scrim)), actions) {
            return;
        }
        sheet.set_visible(cx, false);
        self.ui.redraw(cx);
        let Some(choice) = chosen else { return };
        let track = self.sheet_track.clone();
        let playlist = self.sheet_playlist.clone();
        match (choice, track, playlist) {
            (Choice::PlayNext, Some(track), _) => {
                self.play(Play::QueueFirst(vec![track.id]));
                self.toast(cx, "Playing next");
            }
            (Choice::AddToQueue, Some(track), _) => {
                self.play(Play::AddToQueue(vec![track.id]));
                self.toast(cx, "Added to the queue");
            }
            (Choice::Like, Some(track), _) => self.play(Play::Like(track.id)),
            (Choice::AddToPlaylist, Some(track), _) => {
                self.picking = vec![track.id];
                self.sync_picker(cx);
                self.ui.view(id!(picker)).set_visible(cx, true);
                self.ui.redraw(cx);
            }
            (Choice::RemoveFromPlaylist, Some(track), Some(playlist)) => {
                self.send(Load::RemoveFrom(playlist.id, vec![track.id]));
            }
            (Choice::RemoveFromQueue(at), _, _) => self.play(Play::RemoveQueued(at)),
            (Choice::GoToAlbum, Some(track), _) => self.open_album(cx, links(&track).1),
            (Choice::GoToArtist, Some(track), _) => self.open_artist(cx, links(&track).0),
            (Choice::Pin, _, Some(playlist)) => self.send(Load::TogglePin(playlist.id)),
            (Choice::Rename, _, Some(playlist)) => self.ask(cx, Asking::Rename(playlist)),
            (Choice::Delete, _, Some(playlist)) => self.ask(cx, Asking::Delete(playlist)),
            (Choice::NewPlaylist, _, _) => self.ask(cx, Asking::NewPlaylist),
            (Choice::Refresh, _, _) => {
                self.send(Load::Refresh);
                self.toast(cx, "Reading your library again…");
            }
            (Choice::SignOut, _, _) => {
                if self.model.demo {
                    self.send(Load::SignOut(self.data_dir.clone()));
                } else {
                    self.ask(cx, Asking::SignOut);
                }
            }
            _ => {}
        }
    }

    pub(super) fn on_picker_taps(&mut self, cx: &mut Cx, actions: &Actions) {
        let picker = self.ui.view(id!(picker));
        if tapped(&picker.view(id!(close)), actions) {
            picker.set_visible(cx, false);
            self.ui.redraw(cx);
            return;
        }
        if let FeedAction::Tap(index) = self.ui.feed(id!(picker.feed)).action(actions)
            && let Some(playlist) = self.targets.picker.get(index).cloned()
        {
            let tracks = std::mem::take(&mut self.picking);
            self.send(Load::AddTo(playlist.id, tracks));
            picker.set_visible(cx, false);
            self.ui.redraw(cx);
        }
    }

    /// Opens the dialog for a question.
    pub(super) fn ask(&mut self, cx: &mut Cx, asking: Asking) {
        let dialog = self.ui.view(id!(dialog));
        let input = dialog.text_input(id!(input));
        let (title, body, text, ok) = match &asking {
            Asking::NewPlaylist => (
                "New playlist".to_owned(),
                "Give it a name, or leave it blank for “My Playlist”.".to_owned(),
                Some(String::new()),
                "Create",
            ),
            Asking::Rename(playlist) => (
                "Rename playlist".to_owned(),
                String::new(),
                Some(playlist.name.clone()),
                "Save",
            ),
            Asking::Delete(playlist) => (
                if playlist.owned {
                    format!("Delete “{}”?", playlist.name)
                } else {
                    format!("Remove “{}”?", playlist.name)
                },
                if playlist.owned {
                    "Spotify removes it from your library. This can't be undone from here."
                        .to_owned()
                } else {
                    "It leaves your library; the playlist itself stays on Spotify.".to_owned()
                },
                None,
                if playlist.owned { "Delete" } else { "Remove" },
            ),
            Asking::SignOut => (
                "Sign out?".to_owned(),
                "This phone forgets your Spotify sign-in. Your pins stay.".to_owned(),
                None,
                "Sign out",
            ),
        };
        dialog.label(id!(title)).set_text(cx, &title);
        dialog.label(id!(body)).set_text(cx, &body);
        dialog.widget(id!(body)).set_visible(cx, !body.is_empty());
        dialog.widget(id!(input)).set_visible(cx, text.is_some());
        input.set_text(cx, text.as_deref().unwrap_or_default());
        dialog.label(id!(ok.label)).set_text(cx, ok);
        dialog.set_visible(cx, true);
        if text.is_some() {
            self.focus_timer = cx.start_timeout(0.08);
        }
        self.asking = Some(asking);
        self.ui.redraw(cx);
    }

    pub(super) fn on_dialog_taps(&mut self, cx: &mut Cx, actions: &Actions) {
        let dialog = self.ui.view(id!(dialog));
        let input = dialog.text_input(id!(input));
        let confirmed = tapped(&dialog.view(id!(ok)), actions) || input.returned(actions).is_some();
        let dismissed =
            tapped(&dialog.view(id!(cancel)), actions) || tapped(&dialog.view(id!(scrim)), actions);
        if !confirmed && !dismissed {
            return;
        }
        cx.hide_text_ime();
        dialog.set_visible(cx, false);
        self.ui.redraw(cx);
        let Some(asking) = self.asking.take() else {
            return;
        };
        if !confirmed {
            return;
        }
        let name = input.text().trim().to_owned();
        match asking {
            Asking::NewPlaylist => self.send(Load::Create(name)),
            Asking::Rename(playlist) => {
                if name.is_empty() {
                    self.toast(cx, "A playlist needs a name.");
                } else if name != playlist.name {
                    self.send(Load::Rename(playlist.id, name));
                }
            }
            Asking::Delete(playlist) => self.send(Load::Delete(playlist.id)),
            Asking::SignOut => self.send(Load::SignOut(self.data_dir.clone())),
        }
    }
}
