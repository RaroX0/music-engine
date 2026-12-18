//! The screens: now playing (home), search, library, a list (playlist, album
//! or artist), the queue, plus the mini player and bottom bar around them.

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

    LOGO_SPOTIFY = dep("crate://self/resources/spotify-full-logo-white.png")

    // One song of the "up next" preview on the home screen.
    NextRow = <View> {
        width: Fill, height: 54,
        spacing: 12,
        align: {y: 0.5},
        cursor: Hand,
        num = <Mono> {width: 14, draw_text: {color: (FAINT)}}
        art = <View> {
            width: 40, height: 40,
            flow: Overlay,
            blank = <CoverBlank> {width: Fill, height: Fill}
            cover = <CutImage> {width: Fill, height: Fill, visible: false}
        }
        <View> {
            width: Fill, height: Fit,
            flow: Down, spacing: -6,
            title = <TxtBold> {}
            sub = <TxtMuted> {}
        }
        dur = <Mono> {}
    }

    // One release in the "more by" strip.
    AlbumTile = <View> {
        width: 112, height: Fit,
        flow: Down, spacing: 6,
        cursor: Hand,
        art = <View> {
            width: 112, height: 112,
            flow: Overlay,
            blank = <CoverBlank> {width: Fill, height: Fill, draw_bg: {cut: 12.0}}
            cover = <CutImage> {width: Fill, height: Fill, visible: false, draw_bg: {cut: 12.0}}
        }
        title = <TxtBold> {draw_text: {text_style: {font_size: 9.5}}}
        sub = <TxtMuted> {draw_text: {text_style: {font_size: 8.5}}}
    }

    pub HomePage = <DragY> {
        spacing: 14,
        padding: {left: (GUTTER), right: (GUTTER), top: 14, bottom: 28},

        <View> {
            width: Fill, height: 30,
            align: {y: 0.5},
            <Kicker> {text: "MUSIC ENGINE", draw_text: {color: (BRASS)}}
            <Filler> {}
            account = <TxtMuted> {draw_text: {text_style: {font_size: 9.0}}}
        }

        notice = <Plate> {
            visible: false,
            flow: Down, spacing: 10,
            padding: 14,
            draw_bg: {seam_color: (RUST_DIM)}
            notice_text = <Label> {
                width: Fill,
                draw_text: {
                    color: (TEXT),
                    text_style: <THEME_FONT_REGULAR> {font_size: 10.5, line_spacing: 1.4}
                }
            }
            open_spotify = <GhostBtn> {label = {text: "Open Spotify"}}
        }

        playing = <Plate> {
            flow: Down, spacing: 12,
            padding: {left: 14, right: 14, top: 14, bottom: 16},

            <View> {
                width: Fill, height: Fit,
                align: {x: 0.5},
                frame = <CoverFrame> {
                    width: 286, height: 286,
                    flow: Overlay,
                    padding: {left: 30, top: 30, right: 9, bottom: 9},
                    blank = <CoverBlank> {width: Fill, height: Fill, draw_bg: {cut: 14.0}}
                    cover = <CutImage> {width: Fill, height: Fill, visible: false, draw_bg: {cut: 14.0}}
                }
            }

            kicker = <Label> {
                width: Fill,
                draw_text: {
                    color: (BRASS),
                    text_style: <THEME_FONT_BOLD> {font_size: 8.0, line_spacing: 1.4}
                }
                text: "NOTHING PLAYING"
            }
            title = <Title> {text: "Pick a song to fire up the engine"}
            artist = <View> {
                width: Fill, height: Fit,
                cursor: Hand,
                label = <Label> {
                    width: Fill,
                    draw_text: {
                        color: (TEXT),
                        text_style: <THEME_FONT_BOLD> {font_size: 11.0, line_spacing: 1.3}
                    }
                }
            }
            album = <View> {
                width: Fill, height: Fit,
                cursor: Hand,
                label = <Label> {
                    width: Fill,
                    draw_text: {
                        color: (MUTED),
                        text_style: <THEME_FONT_REGULAR> {font_size: 10.0, line_spacing: 1.3}
                    }
                    text: "Your library is one tab away."
                }
            }

            like = <View> {
                width: Fit, height: 36,
                align: {y: 0.5},
                cursor: Hand,
                heart = <Icon> {width: 28, height: 32, draw_bg: {icon: 7.0}}
                label = <Txt> {draw_text: {color: (MUTED), text_style: {font_size: 10.0}}, text: "Like"}
            }

            <View> {
                width: Fill, height: Fit,
                flow: Down,
                scrub = <Scrub> {}
                <View> {
                    width: Fill, height: Fit,
                    position = <Mono> {text: "0:00"}
                    <Filler> {}
                    length = <Mono> {text: "0:00"}
                }
            }

            <Seam> {}

            <View> {
                width: Fill, height: 88,
                align: {x: 0.5, y: 0.5},
                spacing: 6,
                shuffle = <IconBtn> {draw_bg: {icon: 5.0}}
                previous = <IconBtn> {draw_bg: {icon: 3.0, tint: (TEXT)}}
                valve = <Valve> {margin: {left: 6, right: 6}}
                next = <IconBtn> {draw_bg: {icon: 4.0, tint: (TEXT)}}
                repeat = <IconBtn> {draw_bg: {icon: 6.0}}
            }

            <View> {
                width: Fill, height: 68,
                align: {y: 0.5},
                spacing: 12,
                <Txt> {draw_text: {color: (MUTED), text_style: {font_size: 10.0}}, text: "Volume"}
                dial = <Dial> {}
                volume = <Mono> {text: "70"}
                <Filler> {}
                open_queue = <LinkBtn> {label = {text: "Queue →"}}
            }
        }

        next_up = <Plate> {
            visible: false,
            flow: Down,
            padding: {left: 14, right: 12, top: 12, bottom: 6},
            <View> {
                width: Fill, height: 24,
                align: {y: 0.5},
                next_title = <Kicker> {text: "UP NEXT"}
                <Filler> {}
                next_count = <Mono> {draw_text: {color: (FAINT)}}
            }
            n0 = <NextRow> {}
            n1 = <NextRow> {}
            n2 = <NextRow> {}
            n3 = <NextRow> {}
            <View> {
                width: Fill, height: Fit,
                align: {x: 1.0},
                full_queue = <LinkBtn> {label = {text: "Full queue →"}}
            }
        }

        more_by = <Plate> {
            visible: false,
            flow: Down, spacing: 8,
            padding: {left: 14, right: 0, top: 12, bottom: 14},
            <View> {
                width: Fill, height: 28,
                align: {y: 0.5},
                padding: {right: 12},
                more_title = <Kicker> {text: "MORE BY THE ARTIST"}
                <Filler> {}
                open_artist = <LinkBtn> {height: 28, label = {text: "Open artist →"}}
            }
            <DragX> {
                spacing: 12,
                padding: {right: 14},
                a0 = <AlbumTile> {}
                a1 = <AlbumTile> {}
                a2 = <AlbumTile> {}
                a3 = <AlbumTile> {}
                a4 = <AlbumTile> {}
                a5 = <AlbumTile> {}
            }
        }

        <View> {
            width: Fill, height: 30,
            align: {x: 0.5, y: 0.5},
            spacing: 8,
            <Txt> {draw_text: {color: (FAINT), text_style: {font_size: 9.0}}, text: "Content from"}
            <Image> {width: 66, height: 18, source: (LOGO_SPOTIFY), fit: Smallest}
        }
    }

    pub SearchPage = <View> {
        width: Fill, height: Fill,
        flow: Down,
        <View> {
            width: Fill, height: Fit,
            flow: Down, spacing: 12,
            padding: {left: (GUTTER), right: (GUTTER), top: 18, bottom: 8},
            <Title> {text: "Search"}
            query = <Field> {empty_text: "Songs, artists, albums"}
        }
        feed = <Feed> {}
    }

    pub LibraryPage = <View> {
        width: Fill, height: Fill,
        flow: Down,
        <View> {
            width: Fill, height: Fit,
            padding: {left: (GUTTER), right: 6, top: 18, bottom: 12},
            align: {y: 0.5},
            <View> {
                width: Fill, height: Fit,
                flow: Down, spacing: 4,
                <Title> {text: "Library"}
                account = <TxtMuted> {}
            }
            refresh = <IconBtn> {draw_bg: {icon: 17.0}}
            add = <IconBtn> {draw_bg: {icon: 13.0, tint: (BRASS)}}
            menu = <IconBtn> {draw_bg: {icon: 12.0}}
        }
        feed = <Feed> {}
    }

    pub ListPage = <View> {
        width: Fill, height: Fill,
        flow: Down,
        <TopBar> {
            back = <IconBtn> {draw_bg: {icon: 11.0, tint: (TEXT)}}
            kicker = <Kicker> {draw_text: {color: (BRASS)}}
            <Filler> {}
            pin = <IconBtn> {draw_bg: {icon: 14.0}}
            menu = <IconBtn> {draw_bg: {icon: 12.0}}
        }
        <View> {
            width: Fill, height: Fit,
            flow: Down, spacing: 8,
            padding: {left: (GUTTER), right: (GUTTER), bottom: 10},
            title = <Title> {draw_text: {text_style: {font_size: 20.0}}}
            sub = <TxtMuted> {}
            <View> {
                width: Fill, height: Fit,
                spacing: 10,
                margin: {top: 6},
                align: {y: 0.5},
                play = <BrassBtn> {label = {text: "Play"}}
                shuffle = <GhostBtn> {label = {text: "Shuffle"}}
            }
        }
        <Seam> {}
        feed = <Feed> {}
    }

    pub QueuePage = <View> {
        width: Fill, height: Fill,
        flow: Down,
        <TopBar> {
            back = <IconBtn> {draw_bg: {icon: 11.0, tint: (TEXT)}}
            <Kicker> {text: "QUEUE", draw_text: {color: (BRASS)}}
            <Filler> {}
            autoplay = <GhostBtn> {height: 34, label = {text: "Autoplay"}}
            clear = <LinkBtn> {padding: {left: 14, right: 8}, label = {text: "Clear"}}
        }
        <Seam> {}
        feed = <Feed> {}
    }

    // What's playing, shown above the bottom bar on every screen but home.
    pub MiniPlayer = <View> {
        width: Fill, height: 62,
        flow: Overlay,
        show_bg: true,
        draw_bg: {color: (PANEL)}
        open = <View> {
            width: Fill, height: Fill,
            padding: {left: 12, right: 4},
            spacing: 12,
            align: {y: 0.5},
            cursor: Hand,
            art = <View> {
                width: 42, height: 42,
                flow: Overlay,
                blank = <CoverBlank> {width: Fill, height: Fill}
                cover = <CutImage> {width: Fill, height: Fill, visible: false}
            }
            <View> {
                width: Fill, height: Fit,
                flow: Down, spacing: -6,
                title = <TxtBold> {}
                sub = <TxtMuted> {}
            }
            toggle = <IconBtn> {draw_bg: {icon: 1.0, tint: (BRASS_HI)}}
            next = <IconBtn> {draw_bg: {icon: 4.0, tint: (TEXT)}}
        }
        // A hairline of progress along the top edge.
        progress = <View> {
            width: Fill, height: 2,
            show_bg: true,
            draw_bg: {
                instance progress: 0.0
                fn pixel(self) -> vec4 {
                    return mix((LINE), (RUST_HOT), step(self.pos.x, self.progress));
                }
            }
        }
    }

    pub NavBar = <View> {
        width: Fill, height: 60,
        show_bg: true,
        draw_bg: {color: #x100c0a}
        padding: {bottom: 4},
        tab_home = <NavTab> {icon = {draw_bg: {icon: 9.0}}, label = {text: "Home"}}
        tab_search = <NavTab> {icon = {draw_bg: {icon: 8.0}}, label = {text: "Search"}}
        tab_library = <NavTab> {icon = {draw_bg: {icon: 10.0}}, label = {text: "Library"}}
    }
}
