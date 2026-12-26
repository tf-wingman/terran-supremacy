//! Line icons in a common 24-unit grid. Painter paths avoid font-specific
//! symbols on the web and make disabled actions legible on both clients.
use crate::art::{BLUE, FG, LINE, MUTED, RAISED};
use bevy_egui::egui::*;
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Icon {
    Select,
    Hand,
    Link,
    Text,
    Note,
    Undo,
    Redo,
    Copy,
    Paste,
    Delete,
    Lock,
    Unlock,
    Plus,
    Minus,
    Fit,
    Grid,
    Orbit,
    Gear,
    Play,
    Pause,
    Stop,
    Check,
    Chevron,
    Right,
    Close,
    Folder,
    Pages,
    Page,
    Master,
    Save,
    Search,
    Mic,
    Headset,
    Send,
    Volume,
    Mute,
    Help,
    Library,
    Inspector,
    Connect,
    Layout,
    Align,
    More,
    Fleet,
    Arrow,
    Pen,
    External,
    Import,
    Export,
    Eye,
    Code,
    Controller,
    Route,
    Plan,
    Refresh,
    Chat,
    Star,
    Left,
}

pub fn glyph(p: &Painter, icon: Icon, center: Pos2, size: f32, c: Color32) {
    let scale = size / 24.;
    let pt = |x: f32, y: f32| center + vec2(x - 12., y - 12.) * scale;
    let s = Stroke::new((scale * 1.85).max(1.15), c);
    let path = |pts: &[(f32, f32)]| {
        p.add(Shape::line(pts.iter().map(|&(x, y)| pt(x, y)).collect(), s));
    };
    let segment = |a: f32, b: f32, x: f32, y: f32| {
        p.line_segment([pt(a, b), pt(x, y)], s);
    };
    let poly = |pts: &[(f32, f32)]| {
        p.add(Shape::convex_polygon(
            pts.iter().map(|&(x, y)| pt(x, y)).collect(),
            c,
            Stroke::NONE,
        ));
    };
    let circle = |x, y, r: f32| {
        p.circle_stroke(pt(x, y), scale * r, s);
    };
    let dot = |x, y, r: f32| {
        p.circle_filled(pt(x, y), scale * r, c);
    };
    let outline = |x, y, u, v, r: f32| {
        p.rect_stroke(
            Rect::from_min_max(pt(x, y), pt(u, v)),
            r * scale,
            s,
            StrokeKind::Middle,
        );
    };
    let arc = |x: f32, y: f32, r: f32, a: f32, b: f32| {
        p.add(Shape::line(
            (0..=24)
                .map(|i| {
                    let theta = a + (b - a) * i as f32 / 24.;
                    pt(x + theta.cos() * r, y + theta.sin() * r)
                })
                .collect(),
            s,
        ));
    };
    use Icon::*;
    match icon {
        Select => path(&[(4., 2.), (20., 11.), (13., 13.), (10., 20.), (4., 2.)]),
        Hand => path(&[
            (6., 13.),
            (6., 6.),
            (8., 5.),
            (9., 6.),
            (9., 11.),
            (9., 3.),
            (11., 2.),
            (12., 3.),
            (12., 11.),
            (12., 4.),
            (14., 3.),
            (15., 4.),
            (15., 11.),
            (15., 7.),
            (17., 6.),
            (18., 7.),
            (18., 15.),
            (16., 20.),
            (10., 21.),
            (3., 14.),
            (3., 12.),
            (6., 13.),
        ]),
        Link => {
            circle(4., 18., 2.);
            circle(20., 6., 2.);
            path(&[(6., 18.), (12., 18.), (12., 6.), (18., 6.)]);
        }
        Connect => {
            path(&[
                (9., 14.),
                (6., 14.),
                (3., 11.),
                (3., 8.),
                (6., 5.),
                (12., 5.),
                (15., 8.),
            ]);
            path(&[
                (15., 10.),
                (18., 10.),
                (21., 13.),
                (21., 16.),
                (18., 19.),
                (12., 19.),
                (9., 16.),
            ]);
            segment(8., 9., 16., 15.);
        }
        Text => {
            path(&[(4., 8.), (4., 4.), (20., 4.), (20., 8.)]);
            segment(12., 4., 12., 20.);
            segment(8., 20., 16., 20.);
        }
        Note => {
            path(&[
                (3., 4.),
                (21., 4.),
                (21., 14.),
                (14., 21.),
                (3., 21.),
                (3., 4.),
            ]);
            path(&[(14., 21.), (14., 14.), (21., 14.)]);
            segment(7., 9., 16., 9.);
        }
        Undo | Redo => {
            let d = if icon == Undo { 1. } else { -1. };
            let x = |u: f32| 12. + u * d;
            path(&[(x(-3.), 4.), (x(-9.), 10.), (x(-3.), 16.)]);
            path(&[
                (x(-9.), 10.),
                (x(2.), 10.),
                (x(6.), 11.),
                (x(8.), 13.),
                (x(9.), 18.),
            ]);
        }
        Copy => {
            outline(8., 8., 21., 21., 2.);
            path(&[(5., 16.), (3., 16.), (3., 3.), (16., 3.), (16., 5.)]);
        }
        Paste | Plan => {
            outline(5., 5., 19., 21., 2.);
            outline(9., 2., 15., 6., 1.);
            if icon == Plan {
                segment(8., 11., 16., 11.);
                segment(8., 15., 14., 15.);
            }
        }
        Delete => {
            segment(3., 6., 21., 6.);
            segment(9., 3., 15., 3.);
            path(&[(5., 6.), (6., 21.), (18., 21.), (19., 6.)]);
            segment(10., 10., 10., 17.);
            segment(14., 10., 14., 17.);
        }
        Lock | Unlock => {
            outline(4., 10., 20., 21., 2.);
            arc(
                12.,
                7.,
                5.,
                std::f32::consts::PI - 0.01,
                if icon == Lock {
                    std::f32::consts::TAU
                } else {
                    5.85
                },
            );
            segment(7., 7., 7., 10.);
            if icon == Lock {
                segment(17., 7., 17., 10.)
            }
            dot(12., 15., 1.35);
            segment(12., 15., 12., 17.);
        }
        Plus | Minus => {
            segment(4., 12., 20., 12.);
            if icon == Plus {
                segment(12., 4., 12., 20.)
            }
        }
        Fit => {
            for i in [-1., 1.] {
                for j in [-1., 1.] {
                    path(&[
                        (12. + 4. * i, 12. + 9. * j),
                        (12. + 9. * i, 12. + 9. * j),
                        (12. + 9. * i, 12. + 4. * j),
                    ])
                }
            }
            outline(8., 9., 16., 15., 1.)
        }
        Grid => {
            for x in [3., 14.] {
                for y in [3., 14.] {
                    outline(x, y, x + 7., y + 7., 1.)
                }
            }
        }
        Orbit => {
            circle(12., 12., 6.);
            let pts = (0..=40)
                .map(|i| {
                    let a = i as f32 * std::f32::consts::TAU / 40.;
                    (12. + 10. * a.cos(), 12. + 4.4 * a.cos() + 2.65 * a.sin())
                })
                .collect::<Vec<_>>();
            path(&pts);
            dot(19., 5., 1.4);
        }
        Gear => {
            circle(12., 12., 3.);
            circle(12., 12., 7.5);
            for i in 0..8 {
                let a = i as f32 * std::f32::consts::FRAC_PI_4;
                let d = Vec2::angled(a) * scale;
                p.line_segment(
                    [center + d * 7.5, center + d * 10.],
                    Stroke::new(scale * 3., c),
                );
            }
        }
        Play => poly(&[(6., 3.), (21., 12.), (6., 21.)]),
        Stop => {
            p.rect_filled(Rect::from_min_max(pt(5., 5.), pt(19., 19.)), 2., c);
        }
        Pause => {
            segment(8., 4., 8., 20.);
            segment(16., 4., 16., 20.);
        }
        Check => path(&[(3., 12.), (9., 18.), (21., 6.)]),
        Chevron => path(&[(5., 9.), (12., 16.), (19., 9.)]),
        Right => path(&[(9., 5.), (16., 12.), (9., 19.)]),
        Left => path(&[(15., 5.), (8., 12.), (15., 19.)]),
        Close => {
            segment(5., 5., 19., 19.);
            segment(5., 19., 19., 5.);
        }
        Folder => path(&[
            (2., 5.),
            (9., 5.),
            (12., 8.),
            (22., 8.),
            (22., 20.),
            (2., 20.),
            (2., 5.),
        ]),
        Pages | Page => {
            path(&[
                (6., 2.),
                (15., 2.),
                (21., 8.),
                (21., 19.),
                (6., 19.),
                (6., 2.),
            ]);
            path(&[(15., 2.), (15., 8.), (21., 8.)]);
            if icon == Pages {
                path(&[(3., 6.), (3., 22.), (17., 22.)])
            }
        }
        Master | Layout => {
            outline(8., 2., 16., 8., 1.);
            outline(2., 16., 9., 22., 1.);
            outline(15., 16., 22., 22., 1.);
            path(&[(5., 16.), (5., 12.), (19., 12.), (19., 16.)]);
            segment(12., 8., 12., 12.);
        }
        Save => {
            outline(3., 3., 21., 21., 2.);
            outline(7., 13., 17., 21., 1.);
            segment(9., 3., 9., 8.);
            segment(9., 8., 16., 8.);
        }
        Search => {
            circle(10., 10., 7.);
            segment(15., 15., 21., 21.);
        }
        Mic => {
            outline(8.5, 2., 15.5, 14., 4.);
            arc(12., 10., 7.5, 0., std::f32::consts::PI);
            segment(12., 18., 12., 22.);
        }
        Headset => {
            arc(12., 12., 9., std::f32::consts::PI, std::f32::consts::TAU);
            outline(3., 11., 7., 18., 1.);
            outline(17., 11., 21., 18., 1.);
            path(&[(21., 18.), (19., 21.), (13., 21.)]);
        }
        Send => {
            path(&[(2., 3.), (22., 12.), (2., 21.), (5., 12.), (2., 3.)]);
            segment(5., 12., 14., 12.);
        }
        Volume | Mute => {
            path(&[
                (2., 9.),
                (6., 9.),
                (12., 4.),
                (12., 20.),
                (6., 15.),
                (2., 15.),
                (2., 9.),
            ]);
            if icon == Mute {
                segment(16., 9., 22., 15.);
                segment(16., 15., 22., 9.)
            } else {
                arc(12., 12., 5., -0.78, 0.78);
                arc(12., 12., 9., -0.83, 0.83);
            }
        }
        Help => {
            circle(12., 12., 10.);
            arc(12., 9., 3., -3., 1.57);
            segment(12., 12., 12., 14.);
            dot(12., 17., 1.);
        }
        Library => {
            // Engineering hammer and open-ended wrench.
            poly(&[(2., 6.), (6., 2.), (11., 7.), (9., 9.), (8., 8.), (6., 10.)]);
            segment(6., 6., 20., 20.);
            path(&[
                (15., 9.),
                (15., 5.),
                (18., 2.),
                (18., 6.),
                (21., 6.),
                (22., 5.),
                (22., 8.),
                (19., 10.),
                (16., 10.),
            ]);
            segment(15., 9., 13., 11.);
            segment(10., 14., 5., 19.);
            circle(4.5, 19.5, 1.8);
        }
        Inspector => {
            for (x, y, u, v) in [
                (3., 4., 1., 1.),
                (21., 4., -1., 1.),
                (3., 20., 1., -1.),
                (21., 20., -1., -1.),
            ] {
                path(&[(x + 4. * u, y), (x, y), (x, y + 4. * v)]);
            }
            dot(12., 7.5, 1.4);
            segment(12., 11., 12., 17.);
            segment(10., 11., 12., 11.);
            segment(10., 17., 14., 17.);
        }
        Align => {
            segment(3., 3., 3., 21.);
            for (y, x) in [(5., 19.), (12., 13.), (19., 21.)] {
                segment(7., y, x, y)
            }
        }
        More => {
            for x in [5., 12., 19.] {
                dot(x, 12., 1.8)
            }
        }
        Fleet => {
            path(&[(2., 8.), (12., 3.), (22., 8.), (12., 13.), (2., 8.)]);
            for y in [12., 16.] {
                path(&[(2., y), (12., y + 5.), (22., y)])
            }
        }
        Arrow => {
            segment(2., 12., 21., 12.);
            path(&[(14., 5.), (21., 12.), (14., 19.)]);
        }
        Pen => {
            path(&[
                (3., 21.),
                (4., 16.),
                (17., 3.),
                (21., 7.),
                (8., 20.),
                (3., 21.),
            ]);
            segment(14., 6., 18., 10.);
        }
        External => {
            path(&[(10., 4.), (4., 4.), (4., 20.), (20., 20.), (20., 14.)]);
            segment(11., 13., 21., 3.);
            path(&[(14., 3.), (21., 3.), (21., 10.)]);
        }
        Import | Export => {
            let (a, b) = if icon == Import { (3., 15.) } else { (15., 3.) };
            let y = (a + b) / 2.;
            segment(12., a, 12., b);
            path(&[(6., y), (12., b), (18., y)]);
            path(&[(3., 15.), (3., 21.), (21., 21.), (21., 15.)]);
        }
        Eye => {
            path(&[
                (2., 12.),
                (6., 7.),
                (12., 5.),
                (18., 7.),
                (22., 12.),
                (18., 17.),
                (12., 19.),
                (6., 17.),
                (2., 12.),
            ]);
            circle(12., 12., 3.)
        }
        Code => {
            path(&[(7., 6.), (2., 12.), (7., 18.)]);
            path(&[(17., 6.), (22., 12.), (17., 18.)]);
            segment(14., 4., 10., 20.);
        }
        Controller => {
            path(&[
                (2., 18.),
                (4., 7.),
                (7., 5.),
                (17., 5.),
                (20., 7.),
                (22., 18.),
                (19., 19.),
                (15., 15.),
                (9., 15.),
                (5., 19.),
                (2., 18.),
            ]);
            segment(6., 10., 10., 10.);
            segment(8., 8., 8., 12.);
            dot(15., 11., 1.);
            dot(18., 9., 1.);
        }
        Route => {
            circle(5., 5., 2.);
            circle(19., 19., 2.);
            path(&[
                (7., 5.),
                (18., 5.),
                (21., 8.),
                (18., 12.),
                (6., 12.),
                (3., 15.),
                (6., 19.),
                (17., 19.),
            ]);
        }
        Refresh => {
            arc(12., 12., 8., -2.1, 3.4);
            path(&[(11., 2.), (7., 5.), (10., 9.)]);
        }
        Chat => path(&[
            (3., 4.),
            (21., 4.),
            (21., 17.),
            (10., 17.),
            (4., 21.),
            (4., 17.),
            (3., 17.),
            (3., 4.),
        ]),
        Star => poly(&[
            (12., 1.),
            (15., 9.),
            (23., 12.),
            (15., 15.),
            (12., 23.),
            (9., 15.),
            (1., 12.),
            (9., 9.),
        ]),
    }
}

pub fn icon_button(
    ui: &mut Ui,
    r: Rect,
    icon: Icon,
    tip: &str,
    active: bool,
    enabled: bool,
) -> Response {
    let mut resp = ui.interact(
        r,
        ui.make_persistent_id((icon, tip, r.min.x as i32, r.min.y as i32)),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    if enabled {
        resp = resp.on_hover_cursor(CursorIcon::PointingHand)
    }
    if active || resp.hovered() && enabled {
        ui.painter().rect_filled(
            r,
            5.,
            if active {
                Color32::from_rgb(27, 62, 86)
            } else {
                LINE
            },
        );
    }
    glyph(
        ui.painter(),
        icon,
        r.center(),
        19.,
        if !enabled {
            MUTED.gamma_multiply(0.4)
        } else if active {
            BLUE
        } else if resp.hovered() {
            FG
        } else {
            Color32::from_rgb(190, 204, 222)
        },
    );
    resp.on_hover_text(tip)
}
pub fn action_button(
    ui: &mut Ui,
    r: Rect,
    label: &str,
    icon: Icon,
    accent: Option<Color32>,
) -> Response {
    let resp = ui
        .interact(
            r,
            ui.make_persistent_id((label, icon, r.min.x as i32, r.min.y as i32)),
            Sense::click(),
        )
        .on_hover_cursor(CursorIcon::PointingHand);
    let p = ui.painter();
    let fill = accent.unwrap_or(RAISED);
    let c = if accent.is_some() {
        Color32::from_rgb(12, 22, 34)
    } else {
        FG
    };
    p.rect_filled(
        r,
        6.,
        if resp.hovered() {
            fill.lerp_to_gamma(Color32::WHITE, 0.12)
        } else {
            fill
        },
    );
    if accent.is_none() {
        p.rect_stroke(r, 6., Stroke::new(1.0_f32, LINE), StrokeKind::Inside);
    }
    let g = p.layout_no_wrap(label.to_owned(), crate::art::font(14.), c);
    let mid = r.center();
    glyph(p, icon, mid - vec2((g.size().x + 7.) * 0.5, 0.), 17., c);
    p.galley(mid - g.size() * 0.5 + vec2(12., 0.), g, c);
    resp
}
