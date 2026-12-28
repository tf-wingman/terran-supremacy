//! Miniature views of the actual sector skies in the command deck.
use super::*;

/// The subject in each sky is close to a corner. Fit a rectangular crop
/// around it without stretching the lens or sampling outside the texture.
fn frame(subject: Vec2, texture: Vec2, size: Vec2) -> Rect {
    let uv = size / texture;
    let span = uv * (0.39 / uv.max_elem());
    let at = (subject - span * vec2(0.5, 0.45)).clamp(Vec2::ZERO, Vec2::splat(1.) - span);
    Rect::from_min_size(at.to_pos2(), span)
}

impl Desk {
    pub(super) fn skies(&mut self, ui: &mut Ui) {
        ui.label(
            RichText::new("Orbital sky")
                .font(font(16.))
                .color(skin::ICE),
        );
        ui.horizontal_wrapped(|ui| {
            let count = if ui.available_width() < 376. { 2. } else { 4. };
            let w = ((ui.available_width() - ui.spacing().item_spacing.x * (count - 1.)) / count)
                .floor();
            for (sky, name) in [
                (Sky::Orbit, "Black hole"),
                (Sky::WhiteHole, "White hole"),
                (Sky::Gravastar, "Gravastar"),
                (Sky::DeepSpace, "Stars"),
            ] {
                let (r, hit) = ui.allocate_exact_size(vec2(w, 83.), Sense::click());
                let hit = hit.on_hover_cursor(CursorIcon::PointingHand);
                if hit.clicked() {
                    self.view.sky = sky;
                    self.view.flat = false;
                    self.audio.cue(Cue::Servo);
                }
                let active = !self.view.flat && self.view.sky == sky;
                hit.widget_info(|| {
                    WidgetInfo::selected(WidgetType::RadioButton, ui.is_enabled(), active, name)
                });
                let hot = hit.hovered() || hit.has_focus();
                let tint = if active {
                    skin::GOLD
                } else if hot {
                    skin::ICE
                } else {
                    skin::STEEL
                };
                let p = ui.painter();
                let panel = r.shrink(1.);
                let image =
                    Rect::from_min_size(panel.min, vec2(panel.width(), panel.height() - 23.));
                if let Some((texture, subject)) =
                    self.art.as_ref().and_then(|a| a.backdrop(ui.ctx(), sky))
                {
                    let uv = frame(subject, texture.size_vec2(), image.size());
                    p.image(texture.id(), image, sky.texture_uv(uv), C::WHITE);
                } else {
                    p.rect_filled(image, 0., DEEP);
                    stars(
                        p,
                        image,
                        if self.view.motion {
                            self.time as f32
                        } else {
                            0.
                        },
                    );
                }
                let tab = Rect::from_min_max(image.left_bottom(), panel.max);
                skin::blade(p, tab, 0., active, hot);
                title(
                    p,
                    tab.center(),
                    A::CENTER_CENTER,
                    name,
                    14.,
                    if active || hot {
                        skin::WHITE
                    } else {
                        skin::ICE
                    },
                );
                outline(p, panel, tint, 0.);
                if active {
                    line(p, panel.left_top(), panel.right_top(), tint, 2.);
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn thumbnails_preserve_circular_lenses_and_the_actual_focal_points() {
        let texture = vec2(1672., 941.);
        for subject in [vec2(0.851, 0.151), vec2(0.849, 0.206), vec2(0.837, 0.190)] {
            for w in [86., 108., 174.] {
                let size = vec2(w, 58.);
                let region = frame(subject, texture, size);
                assert!(Rect::from_min_size(Pos2::ZERO, Vec2::splat(1.)).contains_rect(region));
                assert!(region.contains(subject.to_pos2()));
                let scale = region.size() * texture / size;
                assert!((scale.x - scale.y).abs() < 1e-4);
            }
        }
    }
}
