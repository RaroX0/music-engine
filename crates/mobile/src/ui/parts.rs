//! Brass and iron parts drawn in shaders: icons, the valve play button, the
//! volume dial, the scrub bar, the cover bezel, pipes, gears and steam.
//!
//! Anything that moves takes its clock from an instance value the app sets
//! each frame, so motion can stop completely when nothing is playing.

use makepad_widgets::*;

live_design! {
    use link::widgets::*;
    use link::theme::*;
    use link::shaders::*;
    use crate::ui::theme::*;

    // A tappable 24 px line icon. `icon` picks the glyph.
    pub Icon = <View> {
        width: 44, height: 44,
        show_bg: true,
        draw_bg: {
            instance icon: 0.0
            instance tint: (MUTED)
            instance active: 0.0
            fn pixel(self) -> vec4 {
                let sdf = Sdf2d::viewport(self.pos * self.rect_size);
                let ox = (self.rect_size.x - 24.0) * 0.5;
                let oy = (self.rect_size.y - 24.0) * 0.5;
                let col = mix(self.tint, (RUST_HOT), self.active);
                let i = self.icon;
                if i < 0.5 {
                    return vec4(0.0, 0.0, 0.0, 0.0);
                }
                if i < 1.5 { // play
                    sdf.move_to(ox + 8.0, oy + 5.0);
                    sdf.line_to(ox + 19.0, oy + 12.0);
                    sdf.line_to(ox + 8.0, oy + 19.0);
                    sdf.close_path();
                    sdf.fill(col);
                } else if i < 2.5 { // pause
                    sdf.box(ox + 6.5, oy + 5.0, 4.0, 14.0, 1.0);
                    sdf.box(ox + 13.5, oy + 5.0, 4.0, 14.0, 1.0);
                    sdf.fill(col);
                } else if i < 3.5 { // previous
                    sdf.box(ox + 5.0, oy + 6.0, 2.4, 12.0, 0.8);
                    sdf.fill(col);
                    sdf.move_to(ox + 19.0, oy + 6.0);
                    sdf.line_to(ox + 19.0, oy + 18.0);
                    sdf.line_to(ox + 9.0, oy + 12.0);
                    sdf.close_path();
                    sdf.fill(col);
                } else if i < 4.5 { // next
                    sdf.box(ox + 16.6, oy + 6.0, 2.4, 12.0, 0.8);
                    sdf.fill(col);
                    sdf.move_to(ox + 5.0, oy + 6.0);
                    sdf.line_to(ox + 15.0, oy + 12.0);
                    sdf.line_to(ox + 5.0, oy + 18.0);
                    sdf.close_path();
                    sdf.fill(col);
                } else if i < 5.5 { // shuffle
                    sdf.move_to(ox + 3.5, oy + 8.0);
                    sdf.line_to(ox + 8.0, oy + 8.0);
                    sdf.line_to(ox + 15.0, oy + 16.0);
                    sdf.line_to(ox + 20.0, oy + 16.0);
                    sdf.stroke(col, 1.7);
                    sdf.move_to(ox + 3.5, oy + 16.0);
                    sdf.line_to(ox + 8.0, oy + 16.0);
                    sdf.line_to(ox + 15.0, oy + 8.0);
                    sdf.line_to(ox + 20.0, oy + 8.0);
                    sdf.stroke(col, 1.7);
                    sdf.move_to(ox + 17.5, oy + 5.5);
                    sdf.line_to(ox + 20.2, oy + 8.0);
                    sdf.line_to(ox + 17.5, oy + 10.5);
                    sdf.stroke(col, 1.7);
                    sdf.move_to(ox + 17.5, oy + 13.5);
                    sdf.line_to(ox + 20.2, oy + 16.0);
                    sdf.line_to(ox + 17.5, oy + 18.5);
                    sdf.stroke(col, 1.7);
                } else if i < 6.5 || (i > 17.5 && i < 18.5) { // repeat, repeat one
                    // A loop with an arrow head on its top edge.
                    sdf.box(ox + 3.0, oy + 6.5, 18.0, 12.0, 4.0);
                    sdf.stroke(col, 1.6);
                    sdf.move_to(ox + 13.6, oy + 3.2);
                    sdf.line_to(ox + 17.8, oy + 6.5);
                    sdf.line_to(ox + 13.6, oy + 9.8);
                    sdf.close_path();
                    sdf.fill(col);
                    if i > 17.5 {
                        // A small "1" inside the loop, clear of the arrow.
                        sdf.move_to(ox + 9.4, oy + 11.6);
                        sdf.line_to(ox + 10.8, oy + 10.6);
                        sdf.line_to(ox + 10.8, oy + 15.4);
                        sdf.stroke(col, 1.3);
                    }
                } else if i < 7.5 { // heart
                    sdf.circle(ox + 8.4, oy + 9.4, 4.1);
                    sdf.circle(ox + 15.6, oy + 9.4, 4.1);
                    sdf.union();
                    sdf.move_to(ox + 4.9, oy + 11.6);
                    sdf.line_to(ox + 19.1, oy + 11.6);
                    sdf.line_to(ox + 12.0, oy + 19.8);
                    sdf.close_path();
                    sdf.union();
                    sdf.fill(mix((LINE2), (RUST_HOT), self.active));
                } else if i < 8.5 { // search
                    sdf.circle(ox + 10.5, oy + 10.5, 5.6);
                    sdf.stroke(col, 1.7);
                    sdf.move_to(ox + 14.7, oy + 14.7);
                    sdf.line_to(ox + 19.8, oy + 19.8);
                    sdf.stroke(col, 1.9);
                } else if i < 9.5 { // home
                    sdf.move_to(ox + 12.0, oy + 4.0);
                    sdf.line_to(ox + 20.0, oy + 11.2);
                    sdf.line_to(ox + 18.0, oy + 11.2);
                    sdf.line_to(ox + 18.0, oy + 19.5);
                    sdf.line_to(ox + 6.0, oy + 19.5);
                    sdf.line_to(ox + 6.0, oy + 11.2);
                    sdf.line_to(ox + 4.0, oy + 11.2);
                    sdf.close_path();
                    sdf.fill_keep(mix(vec4(0.0, 0.0, 0.0, 0.0), col, self.active * 0.25));
                    sdf.stroke(col, 1.6);
                } else if i < 10.5 { // library
                    sdf.box(ox + 4.5, oy + 5.0, 3.0, 14.5, 0.8);
                    sdf.box(ox + 10.0, oy + 5.0, 3.0, 14.5, 0.8);
                    sdf.fill(col);
                    sdf.move_to(ox + 15.6, oy + 6.0);
                    sdf.line_to(ox + 19.0, oy + 19.0);
                    sdf.stroke(col, 2.6);
                } else if i < 11.5 { // back
                    sdf.move_to(ox + 14.5, oy + 5.0);
                    sdf.line_to(ox + 7.5, oy + 12.0);
                    sdf.line_to(ox + 14.5, oy + 19.0);
                    sdf.stroke(col, 2.0);
                } else if i < 12.5 { // more
                    sdf.circle(ox + 12.0, oy + 5.5, 1.7);
                    sdf.circle(ox + 12.0, oy + 12.0, 1.7);
                    sdf.circle(ox + 12.0, oy + 18.5, 1.7);
                    sdf.fill(col);
                } else if i < 13.5 { // plus
                    sdf.move_to(ox + 12.0, oy + 5.0);
                    sdf.line_to(ox + 12.0, oy + 19.0);
                    sdf.stroke(col, 1.9);
                    sdf.move_to(ox + 5.0, oy + 12.0);
                    sdf.line_to(ox + 19.0, oy + 12.0);
                    sdf.stroke(col, 1.9);
                } else if i < 14.5 { // pin
                    sdf.circle(ox + 12.0, oy + 8.5, 4.0);
                    sdf.fill_keep(mix(vec4(0.0, 0.0, 0.0, 0.0), col, self.active));
                    sdf.stroke(col, 1.6);
                    sdf.move_to(ox + 12.0, oy + 12.5);
                    sdf.line_to(ox + 12.0, oy + 20.0);
                    sdf.stroke(col, 1.7);
                } else if i < 15.5 { // queue
                    sdf.move_to(ox + 4.0, oy + 7.0);
                    sdf.line_to(ox + 20.0, oy + 7.0);
                    sdf.stroke(col, 1.7);
                    sdf.move_to(ox + 4.0, oy + 12.0);
                    sdf.line_to(ox + 13.0, oy + 12.0);
                    sdf.stroke(col, 1.7);
                    sdf.move_to(ox + 4.0, oy + 17.0);
                    sdf.line_to(ox + 13.0, oy + 17.0);
                    sdf.stroke(col, 1.7);
                    sdf.move_to(ox + 16.0, oy + 11.0);
                    sdf.line_to(ox + 21.0, oy + 14.5);
                    sdf.line_to(ox + 16.0, oy + 18.0);
                    sdf.close_path();
                    sdf.fill(col);
                } else if i < 16.5 { // close
                    sdf.move_to(ox + 6.0, oy + 6.0);
                    sdf.line_to(ox + 18.0, oy + 18.0);
                    sdf.stroke(col, 1.9);
                    sdf.move_to(ox + 18.0, oy + 6.0);
                    sdf.line_to(ox + 6.0, oy + 18.0);
                    sdf.stroke(col, 1.9);
                } else { // refresh (17): an open ring with an arrow head
                    let q = self.pos * self.rect_size - vec2(ox + 12.0, oy + 12.0);
                    let turn = atan(q.y, q.x);
                    let gap = step(-1.35, turn) * step(turn, 0.15);
                    let ring = (1.0 - smoothstep(0.55, 1.15, abs(length(q) - 6.6))) * (1.0 - gap);
                    sdf.clear(vec4(col.xyz * ring, ring) * col.w);
                    sdf.move_to(ox + 12.6, oy + 1.9);
                    sdf.line_to(ox + 18.2, oy + 5.9);
                    sdf.line_to(ox + 12.6, oy + 9.3);
                    sdf.close_path();
                    sdf.fill(col);
                }
                return sdf.result;
            }
        }
    }

    // An icon that takes taps on its own.
    pub IconBtn = <Icon> {cursor: Hand}

    // The play button: a brass valve wheel. `angle` turns it.
    pub Valve = <View> {
        width: 84, height: 84,
        cursor: Hand,
        show_bg: true,
        draw_bg: {
            instance angle: 0.0
            instance playing: 0.0
            instance down: 0.0
            fn pixel(self) -> vec4 {
                let size = min(self.rect_size.x, self.rect_size.y);
                let p = self.pos * self.rect_size - self.rect_size * 0.5;
                let d = length(p);
                let r = size * 0.5 - 2.0;
                let ang = atan(p.y, p.x) + self.angle;
                let shade = clamp(0.5 + p.y / size, 0.0, 1.0);
                let brass = mix((BRASS_HI), (BRASS_LO), shade);
                let dark = mix(#x241b15, #x120d0a, shade);

                let disc = 1.0 - smoothstep(r - 1.0, r, d);
                let ring = smoothstep(r * 0.78 - 1.0, r * 0.78, d);
                let spoke_d = d * abs(sin(ang * 2.0)) * 0.5;
                let spokes = (1.0 - smoothstep(r * 0.075, r * 0.075 + 1.0, spoke_d))
                    * (1.0 - smoothstep(r * 0.8, r * 0.8 + 1.0, d));
                let hub = 1.0 - smoothstep(r * 0.44 - 1.0, r * 0.44, d);
                let studs = smoothstep(0.86, 0.94, cos(ang * 8.0))
                    * (1.0 - smoothstep(r * 0.045, r * 0.045 + 1.0, abs(d - r * 0.89)));

                let metal = max(ring, max(spokes, hub));
                let face = mix(dark, brass, metal);
                let lit = mix(face, (BRASS_HI), studs * ring * 0.8);
                // A darker seam around the hub and inside the ring.
                let seam = (1.0 - smoothstep(0.0, 1.6, abs(d - r * 0.44)))
                    + (1.0 - smoothstep(0.0, 1.6, abs(d - r * 0.78)));
                let body = mix(lit, (BRASS_LO), clamp(seam, 0.0, 1.0) * 0.7);
                let pressed = mix(body, #x000000, self.down * 0.18);

                let sdf = Sdf2d::viewport(self.pos * self.rect_size);
                sdf.clear(vec4(pressed.xyz * disc, disc));
                let cx = self.rect_size.x * 0.5;
                let cy = self.rect_size.y * 0.5;
                let k = r * 0.2;
                if self.playing > 0.5 {
                    sdf.box(cx - k * 0.95, cy - k, k * 0.62, k * 2.0, 1.0);
                    sdf.box(cx + k * 0.33, cy - k, k * 0.62, k * 2.0, 1.0);
                    sdf.fill(#x1a1410);
                } else {
                    sdf.move_to(cx - k * 0.7, cy - k);
                    sdf.line_to(cx + k * 1.05, cy);
                    sdf.line_to(cx - k * 0.7, cy + k);
                    sdf.close_path();
                    sdf.fill(#x1a1410);
                }
                return sdf.result;
            }
        }
    }

    // The volume dial: a gauge with a rust needle. `value` is 0 to 1.
    pub Dial = <View> {
        width: 64, height: 64,
        cursor: Hand,
        show_bg: true,
        draw_bg: {
            instance value: 0.6
            fn pixel(self) -> vec4 {
                let size = min(self.rect_size.x, self.rect_size.y);
                let p = self.pos * self.rect_size - self.rect_size * 0.5;
                let d = length(p);
                let r = size * 0.5 - 1.5;
                // 0 at the lower left stop, 1 at the lower right stop.
                let turn = (atan(p.x, -p.y) / 3.14159265 + 1.0) * 0.5;
                let sweep = (turn - 0.125) / 0.75;
                let shade = clamp(0.5 + p.y / size, 0.0, 1.0);

                let disc = 1.0 - smoothstep(r - 1.0, r, d);
                let rim = smoothstep(r - 3.4, r - 2.4, d);
                let in_sweep = step(0.0, sweep) * step(sweep, 1.0);
                let tick = smoothstep(0.80, 0.95, cos(sweep * 6.2831853 * 10.0))
                    * smoothstep(r * 0.66, r * 0.66 + 1.0, d)
                    * (1.0 - smoothstep(r * 0.82, r * 0.82 + 1.0, d))
                    * in_sweep;
                let passed = step(sweep, self.value);

                let face = mix(#x1d1511, #x100b09, shade);
                let ticks = mix(face, mix((LINE2), (BRASS), passed), tick);
                let ringed = mix(ticks, mix((BRASS_HI), (BRASS_LO), shade), rim);

                let sdf = Sdf2d::viewport(self.pos * self.rect_size);
                sdf.clear(vec4(ringed.xyz * disc, disc));
                let cx = self.rect_size.x * 0.5;
                let cy = self.rect_size.y * 0.5;
                let a = (0.125 + self.value * 0.75) * 6.2831853;
                let nx = cx - sin(a) * r * 0.62;
                let ny = cy + cos(a) * r * 0.62;
                sdf.move_to(cx, cy);
                sdf.line_to(nx, ny);
                sdf.stroke((RUST_HOT), 2.2);
                sdf.circle(cx, cy, r * 0.16);
                sdf.fill((BRASS));
                return sdf.result;
            }
        }
    }

    // The scrub bar: a row of ticks that fill with rust as the song plays.
    pub Scrub = <View> {
        width: Fill, height: 34,
        cursor: Hand,
        show_bg: true,
        draw_bg: {
            instance progress: 0.0
            fn pixel(self) -> vec4 {
                let x = self.pos.x * self.rect_size.x;
                let y = self.pos.y * self.rect_size.y;
                let cell = fract(x / 5.0) * 5.0;
                let bar = step(1.2, cell) * step(cell, 3.4);
                let played = step(self.pos.x, self.progress);
                let half = mix(5.0, 8.0, played);
                let tall = 1.0 - smoothstep(half - 0.5, half + 0.5, abs(y - self.rect_size.y * 0.5));
                let col = mix((LINE2), (RUST_HOT), played);
                let a = bar * tall;
                return vec4(col.xyz * a, a);
            }
        }
    }

    // The brass bezel around the cover, with a gear peeking out behind it.
    pub CoverFrame = <View> {
        show_bg: true,
        draw_bg: {
            instance spin: 0.0
            instance inset: 22.0
            instance shake_x: 0.0
            instance shake_y: 0.0
            fn gear(self, p: vec2, r: float, teeth: float, a: float) -> float {
                let d = length(p);
                let ang = atan(p.y, p.x) + a;
                let tooth = smoothstep(-0.25, 0.25, cos(ang * teeth));
                let outer = r + tooth * r * 0.13;
                let body = 1.0 - smoothstep(outer - 1.0, outer + 1.0, d);
                let rim = smoothstep(r * 0.74 - 1.0, r * 0.74 + 1.0, d);
                let spoke = 1.0 - smoothstep(r * 0.07, r * 0.07 + 1.5, d * abs(sin(ang * 3.0)) / 3.0);
                let hub = 1.0 - smoothstep(r * 0.26 - 1.0, r * 0.26 + 1.0, d);
                let hole = smoothstep(r * 0.1 - 1.0, r * 0.1 + 1.0, d);
                return body * max(rim, max(spoke, hub)) * hole;
            }
            fn pixel(self) -> vec4 {
                let px = self.pos * self.rect_size + vec2(self.shake_x, self.shake_y);
                let m = self.inset;
                // Sized so the teeth stay inside the view while it turns.
                let g = self.gear(px - vec2(m + 20.0, m + 20.0), (m + 18.0) / 1.13, 12.0, self.spin);
                let gear_col = mix((BRASS_LO), (BRASS), clamp(px.y / (m * 4.0), 0.0, 1.0));

                let sdf = Sdf2d::viewport(px);
                sdf.clear(vec4(gear_col.xyz * g * 0.9, g * 0.9));
                let w = self.rect_size.x;
                let h = self.rect_size.y;
                let c = 20.0;
                sdf.move_to(m + c, m);
                sdf.line_to(w - 1.0, m);
                sdf.line_to(w - 1.0, h - c);
                sdf.line_to(w - c, h - 1.0);
                sdf.line_to(m, h - 1.0);
                sdf.line_to(m, m + c);
                sdf.close_path();
                let t = clamp((px.x + px.y - m * 2.0) / (w + h - m * 2.0), 0.0, 1.0);
                let sheen = 0.5 + 0.5 * cos(t * 9.4);
                sdf.fill_keep(mix((BRASS_LO), (BRASS_HI), sheen * 0.85 + 0.1));
                sdf.stroke(#x3a2a14, 1.0);
                // The dark well the cover sits in.
                let b = 7.0;
                sdf.move_to(m + c + b * 0.6, m + b);
                sdf.line_to(w - 1.0 - b, m + b);
                sdf.line_to(w - 1.0 - b, h - c - b * 0.6);
                sdf.line_to(w - c - b * 0.6, h - 1.0 - b);
                sdf.line_to(m + b, h - 1.0 - b);
                sdf.line_to(m + b, m + c + b * 0.6);
                sdf.close_path();
                sdf.fill(#x120d0a);
                // Rivets on the two square corners.
                sdf.circle(w - 1.0 - b * 0.5, m + b * 0.5, 1.6);
                sdf.circle(m + b * 0.5, h - 1.0 - b * 0.5, 1.6);
                sdf.fill((BRASS_HI));
                return sdf.result;
            }
        }
    }

    // Album art, clipped to the same cut corners as the plates.
    pub CutImage = <Image> {
        fit: Biggest,
        draw_bg: {
            instance cut: 8.0
            fn pixel(self) -> vec4 {
                let sdf = Sdf2d::viewport(self.pos * self.rect_size);
                let w = self.rect_size.x;
                let h = self.rect_size.y;
                let c = self.cut;
                sdf.move_to(c, 0.0);
                sdf.line_to(w, 0.0);
                sdf.line_to(w, h - c);
                sdf.line_to(w - c, h);
                sdf.line_to(0.0, h);
                sdf.line_to(0.0, c);
                sdf.close_path();
                sdf.fill(self.get_color());
                return sdf.result;
            }
        }
    }

    // What shows where art is missing or still loading: a dark iron tile.
    pub CoverBlank = <View> {
        show_bg: true,
        draw_bg: {
            instance cut: 8.0
            fn pixel(self) -> vec4 {
                let sdf = Sdf2d::viewport(self.pos * self.rect_size);
                let w = self.rect_size.x;
                let h = self.rect_size.y;
                let c = self.cut;
                sdf.move_to(c, 0.0);
                sdf.line_to(w, 0.0);
                sdf.line_to(w, h - c);
                sdf.line_to(w - c, h);
                sdf.line_to(0.0, h);
                sdf.line_to(0.0, c);
                sdf.close_path();
                sdf.fill(mix((PANEL2), (RUST_DIM), self.pos.y * 0.5));
                sdf.circle(w * 0.5, h * 0.5, min(w, h) * 0.2);
                sdf.stroke((LINE2), 1.5);
                sdf.circle(w * 0.5, h * 0.5, min(w, h) * 0.05);
                sdf.fill((LINE2));
                return sdf.result;
            }
        }
    }

    // The window background: soot, a warm glow and faint slow gears.
    pub Backdrop = <View> {
        width: Fill, height: Fill,
        show_bg: true,
        draw_bg: {
            instance spin: 0.0
            instance shake_x: 0.0
            instance shake_y: 0.0
            fn gear(self, p: vec2, r: float, teeth: float, a: float) -> float {
                let d = length(p);
                let ang = atan(p.y, p.x) + a;
                let tooth = smoothstep(-0.25, 0.25, cos(ang * teeth));
                let outer = r + tooth * r * 0.12;
                let body = 1.0 - smoothstep(outer - 1.0, outer + 1.0, d);
                let rim = smoothstep(r * 0.74 - 1.0, r * 0.74 + 1.0, d);
                let spoke = 1.0 - smoothstep(r * 0.06, r * 0.06 + 1.5, d * abs(sin(ang * 3.0)) / 3.0);
                let hub = 1.0 - smoothstep(r * 0.24 - 1.0, r * 0.24 + 1.0, d);
                let hole = smoothstep(r * 0.09 - 1.0, r * 0.09 + 1.0, d);
                return body * max(rim, max(spoke, hub)) * hole;
            }
            fn pixel(self) -> vec4 {
                let w = self.rect_size.x;
                let h = self.rect_size.y;
                let px = self.pos * self.rect_size + vec2(self.shake_x, self.shake_y);
                let glow = 1.0 - clamp(length((px - vec2(w * 0.5, h * 0.2)) / vec2(w, h * 0.8)), 0.0, 1.0);
                let base = mix((BG), #x1f1610, glow * glow);
                // Three meshing gears: neighbours turn opposite ways.
                let g1 = self.gear(px - vec2(w * 0.92, h * 0.16), w * 0.30, 18.0, self.spin);
                let g2 = self.gear(px - vec2(w * 0.50, h * 0.33), w * 0.15, 9.0, -self.spin * 2.0 + 0.2);
                let g3 = self.gear(px - vec2(w * 0.06, h * 0.72), w * 0.36, 22.0, self.spin * 0.8 + 0.5);
                let g4 = self.gear(px - vec2(w * 0.80, h * 0.93), w * 0.20, 12.0, -self.spin * 1.5);
                let gears = clamp(g1 + g2 + g3 + g4, 0.0, 1.0);
                let col = mix(base, (BRASS_LO), gears * 0.16);
                return vec4(col.xyz, 1.0);
            }
        }
    }

    // A brass pipe across the screen. Steady dark wisps rise off its joints
    // while music plays.
    pub Pipe = <View> {
        width: Fill, height: 34,
        show_bg: true,
        draw_bg: {
            instance t: 0.0
            instance steam: 0.0
            fn hash(self, p: vec2) -> float {
                let p3 = fract(vec3(p.x, p.y, p.x) * 0.1031);
                let p4 = p3 + dot(p3, p3.yzx + 33.33);
                return fract((p4.x + p4.y) * p4.z);
            }
            fn noise(self, p: vec2) -> float {
                let i = floor(p);
                let f = fract(p);
                let u = f * f * (3.0 - 2.0 * f);
                let a = self.hash(i);
                let b = self.hash(i + vec2(1.0, 0.0));
                let c = self.hash(i + vec2(0.0, 1.0));
                let d = self.hash(i + vec2(1.0, 1.0));
                return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
            }
            fn pixel(self) -> vec4 {
                let w = self.rect_size.x;
                let h = self.rect_size.y;
                let x = self.pos.x * w;
                let y = self.pos.y * h;
                let pipe_h = 9.0;
                let top = h - pipe_h - 2.0;
                // Joints at a quarter and three quarters of the width.
                let j1 = abs(x - w * 0.27);
                let j2 = abs(x - w * 0.73);
                let joint = min(j1, j2);
                let collar = 1.0 - smoothstep(7.0, 8.0, joint);
                let grow = collar * 3.0;
                let v = (y - (top - grow)) / (pipe_h + grow * 2.0);
                let inside = step(0.0, v) * step(v, 1.0);
                let round = 0.5 + 0.5 * cos((v - 0.32) * 4.6);
                let metal = mix((BRASS_LO), (BRASS_HI), clamp(round, 0.0, 1.0));
                let seam = 1.0 - smoothstep(0.0, 1.2, abs(joint - 7.5));
                let pipe = mix(metal, #x3a2a14, seam * 0.6);

                // Wisps: noise drifting up from each joint, fading with height.
                let rise = clamp((top - y) / top, 0.0, 1.0);
                let spread = 6.0 + rise * 22.0;
                let near = 1.0 - smoothstep(0.0, spread, joint);
                let n = self.noise(vec2(x * 0.11, y * 0.16 + self.t * 1.7))
                    * 0.6 + self.noise(vec2(x * 0.23 + 9.0, y * 0.3 + self.t * 2.6)) * 0.4;
                let wisp = near * (1.0 - rise) * smoothstep(0.35, 0.8, n) * self.steam * 0.55
                    * step(y, top);
                let smoke = mix(#x2a221d, #x4a3f37, n);

                let a = max(inside, wisp);
                let col = mix(smoke, pipe, inside);
                return vec4(col.xyz * a, a);
            }
        }
    }

    // Dark, sooty steam that covers the whole window while a song changes.
    pub Steam = <View> {
        width: Fill, height: Fill,
        show_bg: true,
        draw_bg: {
            instance t: 0.0
            instance amount: 0.0
            fn hash(self, p: vec2) -> float {
                let p3 = fract(vec3(p.x, p.y, p.x) * 0.1031);
                let p4 = p3 + dot(p3, p3.yzx + 33.33);
                return fract((p4.x + p4.y) * p4.z);
            }
            fn noise(self, p: vec2) -> float {
                let i = floor(p);
                let f = fract(p);
                let u = f * f * (3.0 - 2.0 * f);
                let a = self.hash(i);
                let b = self.hash(i + vec2(1.0, 0.0));
                let c = self.hash(i + vec2(0.0, 1.0));
                let d = self.hash(i + vec2(1.0, 1.0));
                return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
            }
            fn fbm(self, p: vec2) -> float {
                let n1 = self.noise(p);
                let n2 = self.noise(p * 2.03 + vec2(11.3, 7.1));
                let n3 = self.noise(p * 4.01 + vec2(3.7, 19.9));
                let n4 = self.noise(p * 8.07 + vec2(27.1, 2.3));
                return n1 * 0.5 + n2 * 0.25 + n3 * 0.125 + n4 * 0.0625;
            }
            fn pixel(self) -> vec4 {
                if self.amount < 0.004 {
                    return vec4(0.0, 0.0, 0.0, 0.0);
                }
                let uv = self.pos * self.rect_size / 150.0;
                let warp = self.fbm(uv * 0.7 + vec2(-self.t * 0.25, self.t * 0.2));
                let n = self.fbm(uv + vec2(warp * 1.6, warp * 1.2 - self.t * 0.9));
                // Lit from above: brighter where the cloud thins upward.
                let above = self.fbm(uv + vec2(warp * 1.6, warp * 1.2 - self.t * 0.9 - 0.12));
                let light = clamp((n - above) * 3.0 + 0.5, 0.0, 1.0);
                // Rises from the bottom: the lower part fills first.
                let front = self.amount * 2.4 - (1.0 - self.pos.y) * 0.5;
                let cover = clamp((front - (0.95 - n)) * 2.2, 0.0, 1.0);
                let col = mix((SOOT), #x2c231d, n * 0.7 + light * 0.3);
                return vec4(col.xyz * cover, cover);
            }
        }
    }
}
