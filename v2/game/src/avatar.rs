//! Captain Emma's painted expressions. Only her own playing audio drives her lips.
//! A blink can overlap a vowel without replacing the rest of the portrait.
use bevy_egui::egui::{
    Color32, ColorImage, Context, Mesh, Painter, Rect, TextureHandle, TextureOptions,
    epaint::Vertex, pos2, vec2,
};
use image::imageops::thumbnail;

#[derive(Default)]
pub struct Avatar {
    art: [Option<Art>; 3],
    motion: Motion,
    brightness: Option<f32>,
}

impl Avatar {
    /// A high first-difference RMS suggests an unrounded sound at the same volume.
    pub fn set_brightness(&mut self, brightness: f32) {
        self.brightness = Some(brightness);
    }

    pub fn paint(&mut self, painter: &Painter, rect: Rect, time: f32, voice: f32, listening: bool) {
        self.floating(painter, rect, time, voice, listening);
    }

    /// Draw the transparent captain and dissolve her shoulders into the projector.
    pub fn floating(
        &mut self,
        painter: &Painter,
        rect: Rect,
        time: f32,
        voice: f32,
        listening: bool,
    ) {
        if !rect.is_positive() || !painter.clip_rect().intersects(rect) {
            return;
        }
        let rect = Rect::from_center_size(rect.center(), vec2(1., 1.) * rect.size().min_elem());
        let blink = self.motion.advance(time, voice, self.brightness, listening);
        // egui has no mipmap support on this renderer. Cache a size suited
        // to the physical dimensions of the projection on each display.
        let pixels = rect.width() * painter.pixels_per_point();
        let lod = if pixels <= 150. {
            2
        } else if pixels <= 300. {
            1
        } else {
            0
        };
        let art = self.art[lod].get_or_insert_with(|| Art::load(painter.ctx(), 1 << lod));
        let face = art.project(painter, rect);
        let patch = |x: f32, y: f32, u: f32, v: f32, w: f32, h: f32| {
            let dest = Rect::from_min_size(
                face.min + face.size() * vec2(x, y) / 576.,
                face.size() * vec2(w, h) / 576.,
            );
            let uv = Rect::from_min_size(pos2(u / 384., v / 124.), vec2(w / 384., h / 124.));
            painter.image(art.features.id(), dest, uv, Color32::WHITE);
        };
        if let Some(eye) = blink {
            patch(196., 184., eye as u8 as f32 * 192., 0., 192., 48.);
        }
        if let Some(mouth) = self.motion.mouth {
            patch(232., 280., mouth as u8 as f32 * 120., 48., 120., 76.);
        }
    }
}

#[derive(Default)]
struct Motion {
    mouth: Option<Mouth>,
    changed_at: f32,
    blink_at: Option<f32>,
    interval: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Eye {
    Half,
    Shut,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mouth {
    Parted,
    Rounded,
    Open,
}

impl Motion {
    fn advance(
        &mut self,
        time: f32,
        voice: f32,
        brightness: Option<f32>,
        listening: bool,
    ) -> Option<Eye> {
        let elapsed = time - self.changed_at;
        if voice <= 0.025 {
            // A stop or barge-in must close the mouth even during a short sound.
            self.mouth = None;
        } else if self.mouth.is_none() || !(0.0..0.055).contains(&elapsed) {
            // Calibrated against the Realtime output meter. Hysteresis prevents
            // a sustained syllable from flickering at the wide vowel threshold.
            let open_at = if self.mouth == Some(Mouth::Open) {
                0.17
            } else {
                0.23
            };
            let next = if voice < 0.105 || brightness.is_some_and(|b| b > 0.4) {
                Mouth::Parted
            } else if brightness.is_some_and(|b| b < 0.12) && voice < 0.45 {
                Mouth::Rounded
            } else if voice > open_at {
                Mouth::Open
            } else {
                Mouth::Parted
            };
            if self.mouth != Some(next) {
                self.mouth = Some(next);
                self.changed_at = time;
            }
        }
        // A shorter downstroke and slower reopening, with longer periods of
        // uninterrupted eye contact while listening. No frame counting.
        const GAPS: [f32; 7] = [3.72, 5.19, 4.28, 6.13, 2.94, 4.63, 5.37];
        let dt = time - self.blink_at.unwrap_or(time - 1.);
        match dt {
            0.0..0.032 | 0.090..0.151 => Some(Eye::Half),
            0.032..0.090 => Some(Eye::Shut),
            -8.0..0.0 => None,
            _ => {
                self.blink_at =
                    Some(time + GAPS[self.interval] + if listening { 0.68 } else { 0. });
                self.interval = (self.interval + 1) % GAPS.len();
                None
            }
        }
    }
}

struct Art {
    bust: TextureHandle,
    portrait: TextureHandle,
    features: TextureHandle,
}

impl Art {
    /// Grid coordinates are source pixels and vertex opacity. The original
    /// face and cutout have different crops (see assets/EMMA.md).
    fn project(&self, painter: &Painter, rect: Rect) -> Rect {
        let layer = |texture: &TextureHandle, bounds: Rect, xs: &[(f32, u8)], ys: &[(f32, u8)]| {
            let mut mesh = Mesh::with_texture(texture.id());
            mesh.reserve_vertices(xs.len() * ys.len());
            mesh.reserve_triangles((xs.len() - 1) * (ys.len() - 1) * 2);
            let stride = xs.len() as u32;
            for &(y, ay) in ys {
                for &(x, ax) in xs {
                    let uv = pos2(x / 576., y / 576.);
                    mesh.vertices.push(Vertex {
                        uv,
                        pos: bounds.min + bounds.size() * uv.to_vec2(),
                        color: Color32::from_white_alpha(ax.min(ay)),
                    });
                    let i = mesh.vertices.len() as u32 - 1;
                    if i >= stride && !i.is_multiple_of(stride) {
                        mesh.add_triangle(i - stride - 1, i - stride, i - 1);
                        mesh.add_triangle(i - 1, i - stride, i);
                    }
                }
            }
            painter.add(mesh);
        };
        layer(
            &self.bust,
            rect,
            &[(0., 255), (576., 255)],
            &[(0., 255), (474., 255), (499., 225), (552., 32), (576., 0)],
        );
        // Keep Emma's actual face under all expressions. Feather its perimeter
        // into the cutout, keeping the fine hair and shoulder edges intact.
        let face = Rect::from_min_size(
            rect.min + rect.size() * vec2(11., 18.5) / 576.,
            rect.size() * vec2(559., 545.) / 576.,
        );
        layer(
            &self.portrait,
            face,
            &[(178., 0), (206., 255), (375., 255), (402., 0)],
            &[(108., 0), (152., 255), (335., 255), (367., 0)],
        );
        face
    }

    fn load(ctx: &Context, divisor: u32) -> Self {
        let face = image::load_from_memory(include_bytes!("../assets/emma.jpg"))
            .expect("embedded portrait")
            .into_rgb8();
        let side = 576 / divisor;
        let bust = image::load_from_memory(include_bytes!("../assets/emma-floating.png"))
            .expect("embedded captain cutout")
            .into_rgba8();
        let bust = if divisor == 1 {
            bust
        } else {
            thumbnail(&bust, side, side)
        };
        let face = if divisor == 1 {
            face
        } else {
            thumbnail(&face, side, side)
        };
        let mut features =
            image::load_from_memory(include_bytes!("../assets/expression/atlas.png"))
                .expect("embedded expression atlas")
                .into_rgba8();
        // Bleed the edge of each painted cell into Emma's original skin, keeping
        // all landmarks in the exact same coordinates on every frame.
        for (x, y, pixel) in features.enumerate_pixels_mut() {
            let (x, y, w, h) = if y < 48 {
                (x % 192, y, 192, 48)
            } else {
                (x % 120, y - 48, 120, 76)
            };
            let edge = x.min(w - 1 - x).min(y).min(h - 1 - y);
            pixel[3] = pixel[3].min((edge * 32).min(255) as u8);
        }
        let (w, h) = (384 / divisor, 124 / divisor);
        let features = if divisor == 1 {
            features
        } else {
            thumbnail(&features, w, h)
        };
        Self {
            bust: ctx.load_texture(
                "Captain Emma projection",
                ColorImage::from_rgba_unmultiplied([side as usize; 2], &bust),
                TextureOptions::LINEAR,
            ),
            portrait: ctx.load_texture(
                "Captain Emma",
                ColorImage::from_rgb([side as usize; 2], &face),
                TextureOptions::LINEAR,
            ),
            features: ctx.load_texture(
                "Emma expressions",
                ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &features),
                TextureOptions::LINEAR,
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expression_sheets_match_the_embedded_portrait_at_all_three_resolutions() {
        let ctx = Context::default();
        let mut avatar = Avatar::default();
        for (display, lod, side) in [(135.0, 2, 144), (205.0, 1, 288), (480.0, 0, 576)] {
            let frame = ctx.run(Default::default(), |ctx| {
                avatar.set_brightness(0.1);
                let rect = Rect::from_min_size(pos2(0., 0.), vec2(display, display));
                avatar.floating(&ctx.debug_painter(), rect, 0., 0.32, true);
            });
            let art = avatar.art[lod].as_ref().unwrap();
            assert_eq!(art.bust.size(), [side; 2]);
            assert_eq!(art.portrait.size(), [side; 2]);
            assert_eq!(art.features.size(), [384 >> lod, 124 >> lod]);
            assert_eq!(frame.shapes.len(), 3);
            let bevy_egui::egui::Shape::Mesh(bust) = &frame.shapes[0].shape else {
                panic!("expected the projection mesh");
            };
            assert!(bust.is_valid());
            assert!(bust.vertices.iter().all(|v| {
                (v.uv.y != 1. || v.color.a() == 0) && (v.uv.y >= 0.8 || v.color.a() == 255)
            }));
            let lips = pos2(296., 312.) * (display / 576.);
            assert!(frame.shapes[2].shape.visual_bounding_rect().contains(lips));
        }
    }

    #[test]
    fn speech_uses_timbre_and_volume_and_interrupts_immediately() {
        let mut motion = Motion::default();
        for (time, voice, brightness, mouth) in [
            (0., 0., 0., None),
            (0.01, 0.1, 0.5, Some(Mouth::Parted)),
            (0.08, 0.32, 0.1, Some(Mouth::Rounded)),
            (0.09, 0.32, 0.3, Some(Mouth::Rounded)),
            (0.16, 0.32, 0.3, Some(Mouth::Open)),
            (0.17, 0., 0., None),
        ] {
            motion.advance(time, voice, Some(brightness), false);
            assert_eq!(motion.mouth, mouth);
        }
    }
    #[test]
    fn eyelids_reopen_after_a_blink_during_a_word() {
        let mut motion = Motion::default();
        for (time, eye) in [
            (0., None),
            (3.73, Some(Eye::Half)),
            (3.79, Some(Eye::Shut)),
            (3.83, Some(Eye::Half)),
            (3.89, None),
        ] {
            assert_eq!(motion.advance(time, 0.65, None, false), eye);
            assert_eq!(motion.mouth, Some(Mouth::Open));
        }
        assert_eq!(motion.advance(2700., 0., None, true), None);
        assert_eq!(motion.mouth, None);
    }
}
