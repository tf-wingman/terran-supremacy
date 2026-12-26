//! A controller-only keyboard. Painting instead of creating focusable buttons
//! keeps the user's caret, text selection, undo history and IME in TextEdit.
use super::*;
use egui::{Align2, FontId, Id, StrokeKind};

const LETTERS: [&[u8; 10]; 4] = [b"1234567890", b"qwertyuiop", b"asdfghjkl ", b"zxcvbnm-._"];
const SYMBOLS: [&[u8; 10]; 4] = [b"!@#$%^&*()", b"[]{}<>+=/?", b"~`|\\;:'\", ", b"-._:!?/<>+"];

pub(super) struct Keyboard {
    target: Id,
    key: IVec2,
    shift: bool,
    symbols: bool,
    navigation: Repeat,
    editing: Repeat,
}

impl Keyboard {
    pub(super) fn open(ctx: &egui::Context) -> Option<Self> {
        let target = ctx.memory(|memory| memory.focused())?;
        egui::TextEdit::load_state(ctx, target)?;
        Some(Self {
            target,
            key: IVec2::new(0, 1),
            shift: false,
            symbols: false,
            navigation: Repeat::default(),
            editing: Repeat::default(),
        })
    }

    fn letter(&self, pos: IVec2) -> char {
        let rows = if self.symbols { SYMBOLS } else { LETTERS };
        let letter = rows[pos.y as usize][pos.x as usize] as char;
        if self.shift {
            letter.to_ascii_uppercase()
        } else {
            letter
        }
    }

    pub(super) fn update(
        &mut self,
        ctx: &egui::Context,
        p: &Gamepad,
        input: &mut RawInput,
        dt: f32,
    ) -> bool {
        use Button::*;
        if !ctx.memory(|m| m.has_focus(self.target)) || p.any_just_pressed([East, North]) {
            return false;
        }
        let mut direction = dpad(p);
        if direction == IVec2::ZERO {
            let left = p.left_stick();
            direction = IVec2::new(left.x.round() as i32, -left.y.round() as i32);
        }
        self.key =
            (self.key + self.navigation.step(direction, dt, 0.11)).rem_euclid(IVec2::new(10, 4));
        if p.just_pressed(LeftTrigger) {
            self.shift = !self.shift;
        }
        if p.just_pressed(RightTrigger) {
            self.symbols = !self.symbols;
        }
        if p.just_pressed(South) {
            input
                .events
                .push(Event::Text(self.letter(self.key).to_string()));
        }
        let delete = p.pressed(West) || p.just_pressed(West);
        let movement = IVec2::new(zoom(p).round() as i32, i32::from(delete));
        let step = self.editing.step(movement, dt, 0.08);
        if step.y > 0 {
            tap(input, Key::Backspace);
        } else if step.x != 0 {
            tap(
                input,
                if step.x > 0 {
                    Key::ArrowRight
                } else {
                    Key::ArrowLeft
                },
            );
        }
        if p.just_pressed(Start) {
            tap(input, Key::Enter);
            return false;
        }
        true
    }

    pub(super) fn draw(&self, ctx: &egui::Context) {
        let painter = ctx.layer_painter(egui::LayerId::new(
            egui::Order::Tooltip,
            Id::new("pad.keyboard"),
        ));
        let screen = ctx.content_rect().shrink(10.);
        let focus = ctx
            .read_response(self.target)
            .map_or(screen.center(), |r| r.rect.center());
        let scale = (screen.width() / 504.)
            .min(screen.height() / 246.)
            .clamp(0.3, 1.);
        let size = vec2(504., 246.) * scale;
        let y = if focus.y >= screen.center().y {
            screen.top()
        } else {
            screen.bottom() - size.y
        };
        let area = Rect::from_min_size(egui::pos2(screen.center().x - size.x / 2., y), size);
        let cyan = Color32::from_rgb(123, 226, 249);
        let dark = Color32::from_rgb(9, 18, 31);
        let white = Color32::from_rgb(225, 236, 245);
        painter.rect(
            area,
            8,
            dark,
            Stroke::new(1_f32, Color32::from_rgb(70, 96, 119)),
            StrokeKind::Inside,
        );
        for row in 0..4 {
            for col in 0..10 {
                let at = IVec2::new(col, row);
                let letter = self.letter(at);
                let selected = self.key == at;
                let center =
                    area.min + vec2(36. + col as f32 * 48., 32. + row as f32 * 43.) * scale;
                let key = Rect::from_center_size(center, vec2(44., 39.) * scale);
                let fill = if selected {
                    cyan
                } else {
                    Color32::from_rgb(26, 45, 64)
                };
                painter.rect_filled(key, 4, fill);
                let (text, font_size) = if letter == ' ' {
                    ("Space".into(), 12.)
                } else {
                    (letter.to_string(), 18.)
                };
                painter.text(
                    center,
                    Align2::CENTER_CENTER,
                    text,
                    FontId::proportional(font_size * scale),
                    if selected { dark } else { white },
                );
            }
        }
        let page = if self.symbols { "ABC" } else { "#+=" };
        let shift = if self.shift { "Lower" } else { "Upper" };
        for (y, text) in [
            (
                198.,
                format!("L1  {shift}       R1  {page}       L2 / R2  Cursor       Options  Enter"),
            ),
            (
                222.,
                "Cross  Type        Square  Delete        Circle  Close".into(),
            ),
        ] {
            painter.text(
                area.min + vec2(252., y) * scale,
                Align2::CENTER_CENTER,
                text,
                FontId::proportional(14. * scale),
                white,
            );
        }
    }
}
