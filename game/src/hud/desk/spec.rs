//! A continuous, controller-readable view of the live specification.
use super::*;

pub(super) const WIDTH: f32 = 626.;

impl Glass {
    pub(super) fn spec(&self, d: &Desk, x: f32, top: f32, height: f32) {
        let sections = &d.spec.sections;
        let bottom = top + height - 12.;
        let w = WIDTH;
        let mut y = top;
        let pitch = (w - 48.) / sections.len().max(1) as f32;
        for i in 0..sections.len() {
            let color = if i == d.section {
                AMBER
            } else if i < d.section {
                pale(143)
            } else {
                pale(55)
            };
            self.box_at(
                x + 24. + i as f32 * pitch,
                y + 1.,
                (pitch - 2.).max(1.),
                3.,
                color,
            );
        }
        y += 21.;
        'page: for (n, section) in sections.iter().enumerate().skip(d.section) {
            if y + 90. > bottom {
                break;
            }
            let active = n == d.section;
            let tag = format!("{:02}    /    {}", n + 1, section.kind().to_uppercase());
            self.text(
                x + 25.,
                y + 8.,
                A::LEFT_CENTER,
                &tag,
                13.,
                if active { AMBER } else { GREY },
            );
            let count = section.rules.len();
            let position = match count {
                0 => "NO RULES".into(),
                1 => "1 RULE".into(),
                _ if active => format!("RULE {} OF {}", d.row + 1, count),
                _ => format!("{count} RULES"),
            };
            self.text(x + w - 26., y + 8., A::RIGHT_CENTER, &position, 13., GREY);
            self.text(
                x + 24.,
                y + 43.,
                A::LEFT_CENTER,
                &shorten(&section.title, 44),
                24.,
                WHITE,
            );
            y += 66.;
            let from = if active { d.row } else { 0 };
            for i in from..count.max(1) {
                let selected = active && i == from;
                let rule = section.rules.get(i);
                let content = rule.map_or(
                    "Describe what should happen here with Square.",
                    String::as_str,
                );
                let color = if rule.is_none() {
                    GREY
                } else if selected {
                    WHITE
                } else {
                    pale(206)
                };
                let layout = self.p.layout(
                    content.into(),
                    FontId::proportional(18. * self.k),
                    color,
                    (w - 108.) * self.k,
                );
                let h = layout.size().y / self.k + 27.;
                if y + h > bottom && !selected {
                    break 'page;
                }
                if selected {
                    self.box_at(x + 17., y, w - 34., h, ink(179));
                    self.box_at(x + 17., y, 3., h, AMBER);
                }
                let number = if rule.is_some() {
                    format!("{:02}", section.first + i + 1)
                } else {
                    "+".into()
                };
                self.text(
                    x + 34.,
                    y + 24.,
                    A::LEFT_CENTER,
                    &number,
                    14.,
                    if selected { AMBER } else { GREY },
                );
                let rect = self.rect(x + 74., y + 13., w - 103., (bottom - y - 13.).max(1.));
                self.p.with_clip_rect(rect).galley(rect.min, layout, color);
                y += h + 2.;
                if y >= bottom {
                    break 'page;
                }
            }
            y += 22.;
        }
        self.legend(&[
            ("D-PAD", "Rule / tab"),
            ("L1 R1", "Section"),
            ("L3", "Service"),
            ("X", "Edit"),
            ("S", "Add rule"),
            ("R3", "Implement"),
            ("T", "Runs"),
            ("O", "Design"),
        ]);
    }
}
