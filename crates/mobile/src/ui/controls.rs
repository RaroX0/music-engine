//! Buttons, the text field and the small pieces screens are assembled from.

use makepad_widgets::*;

live_design! {
    use link::widgets::*;
    use link::theme::*;
    use link::shaders::*;
    use crate::ui::theme::*;
    use crate::ui::parts::*;

    // The main action on a screen: a brass plate with dark lettering.
    pub BrassBtn = <View> {
        width: Fit, height: 42,
        padding: {left: 20, right: 20},
        align: {x: 0.5, y: 0.5},
        cursor: Hand,
        show_bg: true,
        draw_bg: {
            fn pixel(self) -> vec4 {
                let sdf = Sdf2d::viewport(self.pos * self.rect_size);
                let w = self.rect_size.x;
                let h = self.rect_size.y;
                let c = 9.0;
                sdf.move_to(c, 0.5);
                sdf.line_to(w - 0.5, 0.5);
                sdf.line_to(w - 0.5, h - c);
                sdf.line_to(w - c, h - 0.5);
                sdf.line_to(0.5, h - 0.5);
                sdf.line_to(0.5, c);
                sdf.close_path();
                sdf.fill_keep(mix((BRASS_HI), (BRASS), clamp(self.pos.y * 1.6, 0.0, 1.0)));
                sdf.stroke((BRASS_LO), 1.0);
                return sdf.result;
            }
        }
        label = <TxtBold> {draw_text: {color: #x1a1410}}
    }

    // A quieter action: a seam-outlined plate.
    pub GhostBtn = <View> {
        width: Fit, height: 42,
        padding: {left: 16, right: 16},
        align: {x: 0.5, y: 0.5},
        cursor: Hand,
        show_bg: true,
        draw_bg: {
            instance active: 0.0
            fn pixel(self) -> vec4 {
                let sdf = Sdf2d::viewport(self.pos * self.rect_size);
                let w = self.rect_size.x;
                let h = self.rect_size.y;
                let c = 9.0;
                sdf.move_to(c, 0.5);
                sdf.line_to(w - 0.5, 0.5);
                sdf.line_to(w - 0.5, h - c);
                sdf.line_to(w - c, h - 0.5);
                sdf.line_to(0.5, h - 0.5);
                sdf.line_to(0.5, c);
                sdf.close_path();
                sdf.fill_keep(mix((PANEL2), (RUST_DIM), self.active * 0.6));
                sdf.stroke(mix((LINE2), (RUST_HOT), self.active), 1.0);
                return sdf.result;
            }
        }
        label = <TxtBold> {draw_text: {color: (TEXT), text_style: {font_size: 10.0}}}
    }

    // A tappable line of brass text ("Full queue →").
    pub LinkBtn = <View> {
        width: Fit, height: 36,
        align: {y: 0.5},
        cursor: Hand,
        label = <Txt> {draw_text: {color: (BRASS), text_style: {font_size: 10.0}}}
    }

    // The text field, set into a dark plate.
    pub Field = <TextInput> {
        width: Fill, height: Fit,
        margin: 0,
        padding: {left: 14, right: 14, top: 13, bottom: 13},
        draw_bg: {
            border_radius: 3.0
            border_size: 1.0
            color_dither: 0.0
            color: (PANEL2)
            color_hover: (PANEL2)
            color_focus: (PANEL2)
            color_down: (PANEL2)
            color_empty: (PANEL2)
            color_disabled: (PANEL2)
            border_color_1: (LINE2)
            border_color_1_hover: (LINE2)
            border_color_1_focus: (BRASS)
            border_color_1_down: (BRASS)
            border_color_1_empty: (LINE2)
            border_color_1_disabled: (LINE)
            border_color_2: (LINE2)
            border_color_2_hover: (LINE2)
            border_color_2_focus: (BRASS)
            border_color_2_down: (BRASS)
            border_color_2_empty: (LINE2)
            border_color_2_disabled: (LINE)
        }
        draw_text: {
            color: (TEXT)
            color_hover: (TEXT)
            color_focus: (TEXT)
            color_down: (TEXT)
            color_disabled: (MUTED)
            color_empty: (FAINT)
            color_empty_hover: (FAINT)
            color_empty_focus: (FAINT)
            text_style: {font_size: 11.0}
        }
        draw_cursor: {color: (RUST_HOT)}
        draw_selection: {
            color: (RUST_DIM)
            color_hover: (RUST_DIM)
            color_focus: (RUST_DIM)
            color_down: (RUST_DIM)
            color_empty: (RUST_DIM)
            color_disabled: (RUST_DIM)
        }
    }

    // One choice in a bottom sheet.
    pub SheetRow = <View> {
        width: Fill, height: 50,
        padding: {left: 6, right: 6},
        align: {y: 0.5},
        cursor: Hand,
        label = <Txt> {draw_text: {text_style: {font_size: 11.5}}}
    }

    // One tab of the bottom bar.
    pub NavTab = <View> {
        width: Fill, height: Fill,
        flow: Down,
        align: {x: 0.5, y: 0.5},
        cursor: Hand,
        icon = <Icon> {width: 30, height: 28}
        label = <Txt> {
            draw_text: {
                instance hot: 0.0
                text_style: {font_size: 8.0}
                fn get_color(self) -> vec4 {
                    return mix((MUTED), (RUST_HOT), self.hot);
                }
            }
        }
    }

    // A screen's top bar: back, a small heading, and room for actions.
    pub TopBar = <View> {
        width: Fill, height: 52,
        flow: Right,
        align: {y: 0.5},
        padding: {left: 4, right: 6},
    }
}
