//! Layers above the screens: the action sheet, the playlist picker, the name
//! dialog, the sign-in screen and the message strip.

use makepad_widgets::*;

live_design! {
    use link::widgets::*;
    use link::theme::*;
    use link::shaders::*;
    use crate::ui::theme::*;
    use crate::ui::parts::*;
    use crate::ui::controls::*;
    use crate::drag::*;
    use crate::feed::*;

    // Dims the screen behind a sheet or dialog and swallows taps.
    Scrim = <View> {
        width: Fill, height: Fill,
        cursor: Default,
        show_bg: true,
        draw_bg: {color: #x000000b0}
    }

    pub Sheet = <View> {
        width: Fill, height: Fill,
        flow: Overlay,
        scrim = <Scrim> {}
        <View> {
            width: Fill, height: Fill,
            flow: Down,
            <Filler> {}
            panel = <Plate> {
                flow: Down,
                padding: {left: 14, right: 14, top: 16, bottom: 22},
                cursor: Default,
                draw_bg: {plate_color: (PANEL2), seam_color: (LINE2), cut: 18.0}
                title = <TxtBold> {draw_text: {text_style: {font_size: 12.0}}}
                sub = <TxtMuted> {margin: {top: 4, bottom: 10}}
                <Seam> {}
                s0 = <SheetRow> {}
                s1 = <SheetRow> {}
                s2 = <SheetRow> {}
                s3 = <SheetRow> {}
                s4 = <SheetRow> {}
                s5 = <SheetRow> {}
                s6 = <SheetRow> {}
                s7 = <SheetRow> {}
            }
        }
    }

    pub Picker = <View> {
        width: Fill, height: Fill,
        flow: Down,
        show_bg: true,
        draw_bg: {color: (BG)}
        cursor: Default,
        <TopBar> {
            close = <IconBtn> {draw_bg: {icon: 16.0, tint: (TEXT)}}
            <Kicker> {text: "ADD TO PLAYLIST", draw_text: {color: (BRASS)}}
        }
        <Seam> {}
        feed = <Feed> {}
    }

    pub Dialog = <View> {
        width: Fill, height: Fill,
        flow: Overlay,
        scrim = <Scrim> {}
        <View> {
            width: Fill, height: Fill,
            flow: Down,
            padding: {left: 22, right: 22, top: 110},
            panel = <Plate> {
                flow: Down, spacing: 14,
                padding: 18,
                cursor: Default,
                draw_bg: {plate_color: (PANEL2), seam_color: (LINE2), cut: 16.0}
                title = <TxtBold> {draw_text: {text_style: {font_size: 12.0}}}
                body = <Label> {
                    width: Fill,
                    draw_text: {
                        color: (MUTED),
                        text_style: <THEME_FONT_REGULAR> {font_size: 10.0, line_spacing: 1.4}
                    }
                }
                input = <Field> {empty_text: "Playlist name"}
                <View> {
                    width: Fill, height: Fit,
                    spacing: 10,
                    align: {x: 1.0},
                    cancel = <GhostBtn> {label = {text: "Cancel"}}
                    ok = <BrassBtn> {label = {text: "Save"}}
                }
            }
        }
    }

    pub Setup = <View> {
        width: Fill, height: Fill,
        flow: Overlay,
        cursor: Default,
        <Backdrop> {draw_bg: {spin: 0.6}}
        <DragY> {
            spacing: 14,
            padding: {left: 22, right: 22, top: 56, bottom: 30},
            <View> {
                width: Fill, height: Fit,
                align: {x: 0.5},
                <Valve> {width: 96, height: 96, cursor: Default, draw_bg: {angle: 0.5}}
            }
            <Label> {
                width: Fill, align: {x: 0.5},
                draw_text: {color: (TEXT), text_style: <FONT_SERIF> {font_size: 28.0}}
                text: "Music Engine"
            }
            <Label> {
                width: Fill, align: {x: 0.5},
                margin: {bottom: 10},
                draw_text: {color: (BRASS), text_style: <THEME_FONT_BOLD> {font_size: 8.5}}
                text: "FOR SPOTIFY"
            }
            card = <Plate> {
                flow: Down, spacing: 12,
                padding: 16,
                <Kicker> {text: "YOUR SPOTIFY APP'S CLIENT ID"}
                client_id = <Field> {empty_text: "32 letters and numbers"}
                help = <Label> {
                    width: Fill,
                    draw_text: {
                        color: (MUTED),
                        text_style: <THEME_FONT_REGULAR> {font_size: 9.5, line_spacing: 1.45}
                    }
                    text: "From developer.spotify.com/dashboard, the same app as on your PC. Its Redirect URIs must include http://127.0.0.1:8898/login. Music plays through the Spotify app on this phone, which needs Premium."
                }
                sign_in = <BrassBtn> {width: Fill, label = {text: "Sign in with Spotify"}}
                status = <Label> {
                    width: Fill,
                    draw_text: {
                        color: (RUST_HOT),
                        text_style: <THEME_FONT_REGULAR> {font_size: 9.5, line_spacing: 1.4}
                    }
                }
            }
            <View> {
                width: Fill, height: Fit,
                align: {x: 0.5},
                demo = <LinkBtn> {label = {text: "Look around with sample music"}}
            }
        }
    }

    // A message that slides out of the way by itself.
    pub Toast = <View> {
        width: Fill, height: Fill,
        flow: Down,
        padding: {left: 14, right: 14, bottom: 138},
        <Filler> {}
        panel = <Plate> {
            padding: {left: 14, right: 14, top: 12, bottom: 12},
            draw_bg: {plate_color: #x33261d, seam_color: (RUST), cut: 10.0}
            text = <Label> {
                width: Fill,
                draw_text: {
                    color: (TEXT),
                    text_style: <THEME_FONT_REGULAR> {font_size: 10.0, line_spacing: 1.35}
                }
            }
        }
    }
}
