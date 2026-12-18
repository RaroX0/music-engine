//! Foundry theme: colours, fonts and the text and panel styles every screen
//! shares. Views read these instead of hardcoding values.

use makepad_widgets::*;

live_design! {
    use link::widgets::*;
    use link::theme::*;
    use link::shaders::*;

    // Warm iron browns, rust and brass.
    pub BG = #14100d
    pub PANEL = #211914
    pub PANEL2 = #2a2019
    pub LINE = #40302a
    pub LINE2 = #5a4334
    pub TEXT = #f0e6d8
    pub MUTED = #ab9b8b
    pub FAINT = #75675b
    pub RUST = #c4622d
    pub RUST_HOT = #e58444
    pub RUST_DIM = #6d3a1f
    pub BRASS = #c9a45c
    pub BRASS_HI = #ecd398
    pub BRASS_LO = #7d5f2a
    pub SOOT = #0c0907

    // Side padding of every screen.
    pub GUTTER = 16.0

    pub FONT_SERIF = {
        font_family: {
            latin = font("crate://self/resources/DMSerifDisplay-Regular.ttf", 0.0, 0.0),
            chinese = font(
                "crate://makepad_fonts_chinese_bold/resources/LXGWWenKaiBold.ttf",
                "crate://makepad_fonts_chinese_bold_2/resources/LXGWWenKaiBold.ttf.2",
                0.0,
                0.0)
            emoji = font("crate://makepad_fonts_emoji/resources/NotoColorEmoji.ttf", 0.0, 0.0)
        },
        line_spacing: 1.12
    }

    // Body text.
    pub Txt = <Label> {
        width: Fit, height: Fit,
        flow: Right,
        draw_text: {
            color: (TEXT),
            text_style: <THEME_FONT_REGULAR> {font_size: 11.0}
        }
    }
    pub TxtBold = <Txt> {
        draw_text: {text_style: <THEME_FONT_BOLD> {font_size: 11.0}}
    }
    // Secondary line (artists, owners).
    pub TxtMuted = <Txt> {
        draw_text: {color: (MUTED), text_style: {font_size: 9.5}}
    }
    // Small spaced capitals over a section.
    pub Kicker = <Txt> {
        draw_text: {
            color: (FAINT),
            text_style: <THEME_FONT_BOLD> {font_size: 8.0}
        }
    }
    // Times and counts.
    pub Mono = <Txt> {
        draw_text: {
            color: (MUTED),
            text_style: <THEME_FONT_CODE> {font_size: 8.5}
        }
    }
    // Screen and song titles.
    pub Title = <Label> {
        width: Fill, height: Fit,
        flow: RightWrap,
        draw_text: {
            color: (TEXT),
            text_style: <FONT_SERIF> {font_size: 22.0}
        }
    }

    // A flat iron panel with two cut corners and a thin seam.
    pub Plate = <View> {
        width: Fill, height: Fit,
        show_bg: true,
        draw_bg: {
            instance cut: 14.0
            instance plate_color: (PANEL)
            instance seam_color: (LINE)
            fn pixel(self) -> vec4 {
                let sdf = Sdf2d::viewport(self.pos * self.rect_size);
                let w = self.rect_size.x;
                let h = self.rect_size.y;
                let c = self.cut;
                sdf.move_to(c, 0.5);
                sdf.line_to(w - 0.5, 0.5);
                sdf.line_to(w - 0.5, h - c);
                sdf.line_to(w - c, h - 0.5);
                sdf.line_to(0.5, h - 0.5);
                sdf.line_to(0.5, c);
                sdf.close_path();
                sdf.fill_keep(self.plate_color);
                sdf.stroke(self.seam_color, 1.0);
                return sdf.result;
            }
        }
    }

    // A hairline between rows.
    pub Seam = <View> {
        width: Fill, height: 1,
        show_bg: true,
        draw_bg: {color: (LINE)}
    }
}
