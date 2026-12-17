//! Minimal single-line text editing shared by the search box and the
//! playlist rename field. GPUI has no stock text input, so keys are applied
//! by hand: typing, Backspace, Ctrl+Backspace, Ctrl+V, Enter and Esc.

use gpui::{App, KeyDownEvent};

/// What a key press did to the text.
pub(super) enum TextKey {
    /// The text changed.
    Edited,
    /// Enter was pressed.
    Submit,
    /// Esc was pressed.
    Cancel,
    /// Nothing to do with the text.
    Ignored,
}

/// Applies one key press to `text`. When `replace` is set (the whole text is
/// "selected", e.g. right after starting a rename), the first edit replaces
/// it instead of appending.
pub(super) fn apply_key(
    text: &mut String,
    replace: &mut bool,
    event: &KeyDownEvent,
    cx: &App,
) -> TextKey {
    let keystroke = &event.keystroke;
    let mods = keystroke.modifiers;
    let typed: Option<String> = match keystroke.key.as_str() {
        "enter" => return TextKey::Submit,
        "escape" => return TextKey::Cancel,
        "backspace" => {
            if std::mem::take(replace) {
                text.clear();
            } else if mods.control {
                // Delete the last word, like most text fields.
                let trimmed = text.trim_end().len();
                let cut = text[..trimmed].rfind(' ').map_or(0, |i| i + 1);
                text.truncate(cut);
            } else {
                text.pop();
            }
            return TextKey::Edited;
        }
        "v" if mods.control || mods.platform => cx
            .read_from_clipboard()
            .and_then(|c| c.text())
            .map(|t| t.lines().next().unwrap_or_default().to_owned()),
        _ if mods.control || mods.platform || mods.function => None,
        _ => keystroke.key_char.clone(),
    };
    match typed {
        Some(typed) => {
            if std::mem::take(replace) {
                text.clear();
            }
            text.push_str(&typed);
            TextKey::Edited
        }
        None => TextKey::Ignored,
    }
}
