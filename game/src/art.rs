//! Shared drawing language. The scene never supplies graph semantics.
use bevy_egui::egui::{self, *};
use station::Kind;
use std::{cell::OnceCell, f32::consts::TAU};

pub const PANEL: Color32 = Color32::from_rgb(15, 22, 33);
pub const DEEP: Color32 = Color32::from_rgb(9, 15, 24);
pub const RAISED: Color32 = Color32::from_rgb(25, 36, 51);
pub const LINE: Color32 = Color32::from_rgb(43, 58, 76);
pub const FG: Color32 = Color32::from_rgb(228, 236, 246);
pub const MUTED: Color32 = Color32::from_rgb(149, 168, 191);
pub const BLUE: Color32 = Color32::from_rgb(86, 196, 249);
pub const AMBER: Color32 = Color32::from_rgb(255, 181, 72);
pub const MINT: Color32 = Color32::from_rgb(91, 219, 166);
pub const RED: Color32 = Color32::from_rgb(255, 116, 112);
pub const TINTS: [Color32; 7] = [
    BLUE,
    Color32::from_rgb(72, 228, 227),
    MINT,
    AMBER,
    RED,
    Color32::from_rgb(181, 139, 255),
    MUTED,
];

pub fn color(index: u8) -> Color32 {
    TINTS.get(index as usize).copied().unwrap_or(BLUE)
}
pub fn font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("Display".into()))
}
pub fn text(p: &Painter, pos: Pos2, align: Align2, s: impl ToString, size: f32, tint: Color32) {
    p.text(pos, align, s, FontId::proportional(size), tint);
}
pub fn title(p: &Painter, pos: Pos2, align: Align2, s: impl ToString, size: f32, tint: Color32) {
    p.text(pos, align, s, font(size), tint);
}
pub fn line(p: &Painter, a: Pos2, b: Pos2, c: Color32, width: f32) {
    p.line_segment([a, b], Stroke::new(width, c));
}
pub fn outline(p: &Painter, rect: Rect, c: Color32, radius: f32) {
    p.rect_stroke(rect, radius, Stroke::new(1.0_f32, c), StrokeKind::Inside);
}
pub fn shorten(s: &str, limit: usize) -> String {
    let first = s.lines().next().unwrap_or_default();
    if first.chars().count() <= limit {
        first.to_string()
    } else {
        format!(
            "{}…",
            first
                .chars()
                .take(limit.saturating_sub(1))
                .collect::<String>()
        )
    }
}
fn texture(ctx: &Context, name: &str, bytes: &[u8], small: bool) -> TextureHandle {
    let image = image::load_from_memory(bytes).expect("bundled art failed to decode");
    let rgba = if small {
        image.thumbnail(342, 342).to_rgba8()
    } else {
        image.to_rgba8()
    };
    upload(ctx, name, &rgba)
}

fn upload(ctx: &Context, name: &str, rgba: &image::RgbaImage) -> TextureHandle {
    ctx.load_texture(
        name,
        ColorImage::from_rgba_unmultiplied([rgba.width() as _, rgba.height() as _], rgba),
        TextureOptions::LINEAR,
    )
}

/// Sample alpha once on load. Each hull retains a 1 KiB angular profile
/// of the distance to its outer edge in atlas coordinates.
const RAYS: usize = 256;
struct Outline([f32; RAYS]);

impl Outline {
    fn trace(pixels: &image::RgbaImage, uv: Rect) -> Self {
        let side = pixels.width() as f32;
        let center = uv.center().to_vec2() * side;
        let half = uv.size() * (side * 0.5);
        Self(std::array::from_fn(|i| {
            let dir = Vec2::angled(i as f32 * TAU / RAYS as f32);
            let edge = (half / dir.abs()).min_elem() as usize;
            let mut opaque = 0;
            for radius in (1..edge).rev() {
                let q = center + dir * radius as f32;
                if pixels.get_pixel(q.x as u32, q.y as u32)[3] >= 150 {
                    // Ignore isolated sparkles and hairline antennae.
                    opaque += 1;
                    if opaque == 3 {
                        return (radius + 2) as f32 / side;
                    }
                } else {
                    opaque = 0;
                }
            }
            0.
        }))
    }

    fn radius(&self, direction: Vec2) -> f32 {
        let ray = direction.angle().rem_euclid(TAU) * (RAYS as f32 / TAU);
        let i = ray as usize % RAYS;
        let j = (i + 1) % RAYS;
        self.0[i] + (self.0[j] - self.0[i]) * ray.fract()
    }
}

fn specialist(kind: Kind) -> bool {
    matches!(
        kind,
        Kind::Process
            | Kind::Gateway
            | Kind::Model
            | Kind::Bucket
            | Kind::Wallet
            | Kind::Success
            | Kind::Failure
            | Kind::Table
            | Kind::Lifeline
    )
}

fn specialist_atlas() -> image::RgbaImage {
    let mut sheet = image::load_from_memory(include_bytes!("../assets/specialists.png"))
        .expect("bundled specialist fleet failed to decode")
        .into_rgba8();
    // The rescue tug's exhaust sits directly above the archive's left wing.
    // Pack those two silhouettes into separate UVs before downsampling.
    for (y, row) in sheet
        .as_mut()
        .as_chunks_mut::<{ 1254 * 4 }>()
        .0
        .iter_mut()
        .enumerate()
        .skip(803)
    {
        let split = if y < 939 { 450 } else { 386 };
        row.copy_within(split * 4..822 * 4, (split + 20) * 4);
        row.copy_within(26 * 4..split * 4, 0);
        row[(split - 26) * 4..(split + 20) * 4].fill(0);
    }
    sheet
}

pub struct Art {
    pub crest: TextureHandle,
    sky: TextureHandle,
    gravastar: OnceCell<TextureHandle>,
    white_hole: OnceCell<TextureHandle>,
    fleet: TextureHandle,
    thumbs: TextureHandle,
    specialists: TextureHandle,
    specialist_thumbs: TextureHandle,
    outlines: [Option<Box<Outline>>; Kind::ALL.len()],
}
impl Art {
    pub fn init(ctx: &Context) -> Self {
        let mut fonts = FontDefinitions::default();
        fonts.font_data.insert(
            "Chakra".into(),
            FontData::from_static(include_bytes!("../assets/ChakraPetch-SemiBold.ttf")).into(),
        );
        let mut display = vec!["Chakra".into()];
        display.extend(fonts.families[&FontFamily::Proportional].iter().cloned());
        fonts
            .families
            .insert(FontFamily::Name("Display".into()), display);
        ctx.set_fonts(fonts);
        let mut style = (*ctx.style()).clone();
        style.visuals = Visuals::dark();
        style.visuals.panel_fill = PANEL;
        style.visuals.window_fill = PANEL;
        style.visuals.extreme_bg_color = DEEP;
        style.visuals.override_text_color = Some(FG);
        style.visuals.selection.bg_fill = Color32::from_rgb(24, 87, 130);
        style.visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, LINE);
        style.visuals.widgets.inactive.weak_bg_fill = RAISED;
        style.visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, BLUE);
        style.visuals.widgets.hovered.weak_bg_fill = LINE;
        style.visuals.window_stroke = Stroke::new(1.0_f32, LINE);
        style.spacing.button_padding = vec2(9., 6.);
        style.spacing.interact_size.y = 27.;
        style
            .text_styles
            .insert(TextStyle::Body, FontId::proportional(14.));
        style
            .text_styles
            .insert(TextStyle::Button, FontId::proportional(14.));
        ctx.set_style(style);
        let fleet = image::load_from_memory(include_bytes!("../assets/fleet.png"))
            .expect("bundled fleet failed to decode");
        let thumbs = fleet.thumbnail(342, 342).into_rgba8();
        let fleet = fleet.into_rgba8();
        let specialists = specialist_atlas();
        let specialist_thumbs = image::imageops::thumbnail(&specialists, 342, 342);
        let mut outlines = std::array::from_fn(|_| None);
        for k in Kind::ALL {
            if let Some(uv) = Self::ship_uv(k) {
                outlines[k as usize] = Some(Box::new(Outline::trace(
                    if specialist(k) { &specialists } else { &fleet },
                    uv,
                )));
            }
        }
        Self {
            crest: texture(
                ctx,
                "admiralty",
                include_bytes!("../assets/crest.png"),
                true,
            ),
            sky: texture(ctx, "orbit", include_bytes!("../assets/orbit.jpg"), false),
            gravastar: OnceCell::new(),
            white_hole: OnceCell::new(),
            fleet: upload(ctx, "hulls", &fleet),
            thumbs: upload(ctx, "ships", &thumbs),
            specialists: upload(ctx, "specialist hulls", &specialists),
            specialist_thumbs: upload(ctx, "specialist ships", &specialist_thumbs),
            outlines,
        }
    }
    /// Decode alternate skies on first use in the sector or the sky picker.
    pub fn backdrop(
        &self,
        ctx: &Context,
        sky: crate::canvas::Sky,
    ) -> Option<(&TextureHandle, Vec2)> {
        use crate::canvas::Sky;
        match sky {
            Sky::DeepSpace => None,
            Sky::Orbit => Some((&self.sky, vec2(0.851, 0.151))),
            Sky::Gravastar => Some((
                self.gravastar.get_or_init(|| {
                    texture(
                        ctx,
                        "gravastar",
                        include_bytes!("../assets/gravastar.jpg"),
                        false,
                    )
                }),
                vec2(0.849, 0.206),
            )),
            Sky::WhiteHole => Some((
                self.white_hole.get_or_init(|| {
                    texture(
                        ctx,
                        "white hole",
                        include_bytes!("../assets/white-hole.jpg"),
                        false,
                    )
                }),
                vec2(0.837, 0.190),
            )),
        }
    }
    fn ship_uv(k: Kind) -> Option<Rect> {
        // Hand measured atlas boundaries disambiguate the ring and the silo.
        let bounds = match k {
            Kind::User => [14., 38., 397., 370.],
            Kind::App => [428., 0., 816., 350.],
            Kind::Server => [842., 0., 1254., 393.],
            Kind::Database => [50., 427., 352., 810.],
            Kind::Cloud => [407., 424., 837., 804.],
            Kind::External => [849., 440., 1249., 783.],
            Kind::Queue => [10., 885., 423., 1222.],
            Kind::Cache => [452., 835., 789., 1228.],
            Kind::Worker => [836., 853., 1254., 1209.],
            Kind::Process => [21., 13., 430., 397.],
            Kind::Gateway => [431., 10., 821., 408.],
            Kind::Model => [824., 7., 1242., 406.],
            Kind::Bucket => [38., 410., 385., 800.],
            Kind::Wallet => [420., 414., 825., 801.],
            Kind::Success => [827., 411., 1253., 786.],
            Kind::Failure => [0., 807., 409., 1210.],
            Kind::Table => [413., 808., 841., 1212.],
            Kind::Lifeline => [845., 808., 1249., 1212.],
            _ => return None,
        };
        let [x, y, u, v] = bounds;
        Some(Rect::from_min_max(
            pos2(x / 1254., y / 1254.),
            pos2(u / 1254., v / 1254.),
        ))
    }

    pub(crate) fn sprite(&self, p: &Painter, k: Kind, r: Rect) -> Option<(TextureId, Rect, Rect)> {
        let uv = Self::ship_uv(k)?;
        let size = uv.size() * (r.size() / uv.size()).min_elem();
        let rect = Rect::from_center_size(r.center(), size);
        let small = rect.width() * p.pixels_per_point() < 84.;
        let tex = match (specialist(k), small) {
            (false, false) => &self.fleet,
            (false, true) => &self.thumbs,
            (true, false) => &self.specialists,
            (true, true) => &self.specialist_thumbs,
        };
        Some((tex.id(), rect, uv))
    }

    pub fn ship(&self, p: &Painter, k: Kind, r: Rect) {
        if let Some((texture, rect, uv)) = self.sprite(p, k, r) {
            p.image(texture, rect, uv, Color32::WHITE);
        }
    }

    pub(crate) fn hull_edge(&self, k: Kind, frame: Rect, outward: Vec2) -> Option<Pos2> {
        let uv = Self::ship_uv(k)?;
        let scale = (frame.size() / uv.size()).min_elem();
        let radius = self.outlines[k as usize].as_ref()?.radius(outward) * scale;
        Some(frame.center() + outward * radius)
    }
}

#[test]
fn every_ship_has_a_distinct_atlas_slot_and_specialists_have_solid_hulls() {
    let sheet = specialist_atlas();
    assert_eq!(sheet.dimensions(), (1254, 1254));
    let mut slots = vec![];
    for k in Kind::ALL {
        let uv = Art::ship_uv(k);
        assert_eq!(k.ship(), uv.is_some(), "{k:?}");
        if let Some(uv) = uv {
            assert!(!slots.contains(&(specialist(k), uv)));
            slots.push((specialist(k), uv));
            if specialist(k) {
                let outline = Outline::trace(&sheet, uv);
                assert!(
                    outline.0.iter().filter(|r| **r > 0.04).count() > RAYS / 2,
                    "{k:?}"
                );
            }
        }
    }
}

#[test]
fn radial_hull_contacts_follow_solid_parts_and_ignore_detached_glints() {
    let atlas = image::RgbaImage::from_fn(64, 64, |x, y| {
        let solid = (15..42).contains(&x) && (21..54).contains(&y);
        let glint = x == 58;
        image::Rgba([0, 0, 0, if solid || glint { 255 } else { 0 }])
    });
    let uv = Rect::from_min_size(Pos2::ZERO, Vec2::splat(1.));
    let hull = Outline::trace(&atlas, uv);
    assert_eq!(hull.radius(Vec2::RIGHT) * 64., 9.);
    assert_eq!(hull.radius(Vec2::LEFT) * 64., 17.);
    assert_eq!(hull.radius(Vec2::DOWN) * 64., 21.);
    assert_eq!(hull.radius(Vec2::UP) * 64., 11.);
}

pub fn ellipse(p: &Painter, rect: Rect, fill: Color32, stroke: Stroke) {
    p.add(egui::epaint::EllipseShape::filled(
        rect.center(),
        rect.size() * 0.5,
        fill,
    ));
    p.add(egui::epaint::EllipseShape::stroke(
        rect.center(),
        rect.size() * 0.5,
        stroke,
    ));
}

pub fn conventional(p: &Painter, k: Kind, r: Rect, fg: Color32, bg: Color32) {
    let s = Stroke::new(1.5_f32, fg);
    let f = |x: f32, y: f32| r.min + r.size() * vec2(x, y);
    let poly = |points: Vec<Pos2>| {
        p.add(Shape::convex_polygon(points, bg, s));
    };
    match k {
        Kind::Ellipse | Kind::App => ellipse(p, r, bg, s),
        Kind::User => {
            let w = r.width().min(r.height());
            p.circle(f(0.5, 0.22), w * 0.2, bg, s);
            p.add(Shape::line(
                vec![
                    f(0.14, 0.98),
                    f(0.16, 0.76),
                    f(0.24, 0.62),
                    f(0.39, 0.55),
                    f(0.61, 0.55),
                    f(0.76, 0.62),
                    f(0.84, 0.76),
                    f(0.86, 0.98),
                    f(0.14, 0.98),
                ],
                s,
            ));
        }
        Kind::Decision => poly(vec![
            r.center_top(),
            r.right_center(),
            r.center_bottom(),
            r.left_center(),
        ]),
        Kind::Gateway | Kind::Model => poly(vec![
            f(0., 0.5),
            f(0.18, 0.),
            f(0.82, 0.),
            f(1., 0.5),
            f(0.82, 1.),
            f(0.18, 1.),
        ]),
        Kind::Success | Kind::Failure => {
            p.rect(r, (r.height() * 0.46) as u8, bg, s, StrokeKind::Inside);
            if r.height() < 36. {
                if k == Kind::Success {
                    p.add(Shape::line(
                        vec![f(0.30, 0.5), f(0.46, 0.72), f(0.69, 0.26)],
                        s,
                    ));
                } else {
                    p.line_segment([f(0.35, 0.27), f(0.65, 0.73)], s);
                    p.line_segment([f(0.35, 0.73), f(0.65, 0.27)], s);
                }
            }
        }
        Kind::Process => {
            p.rect(r, 2., bg, s, StrokeKind::Inside);
            for x in [0.11, 0.89] {
                p.line_segment([f(x, 0.), f(x, 1.)], s);
            }
        }
        Kind::Table => {
            p.rect(r, 2., bg, s, StrokeKind::Inside);
            for y in [0.25, 0.5, 0.75] {
                p.line_segment([f(0., y), f(1., y)], s);
            }
            p.line_segment([f(0.3, 0.25), f(0.3, 1.)], s);
        }
        Kind::Lifeline => {
            p.rect(
                Rect::from_min_max(f(0.12, 0.), f(0.88, 0.34)),
                2.,
                bg,
                s,
                StrokeKind::Inside,
            );
            p.extend(Shape::dashed_line(&[f(0.5, 0.34), f(0.5, 1.)], s, 4., 2.));
        }
        Kind::Frame | Kind::Phase => {
            p.rect(r, 2., bg, s, StrokeKind::Inside);
            if k == Kind::Frame {
                p.line_segment([f(0., 0.24), f(0.45, 0.24)], s);
            } else {
                p.line_segment([f(0., 0.5), f(1., 0.5)], s);
            }
        }
        Kind::Database | Kind::Bucket | Kind::Wallet => {
            ellipse(p, Rect::from_min_max(f(0., 0.68), r.max), bg, s);
            p.rect_filled(Rect::from_min_max(f(0., 0.16), f(1., 0.84)), 0., bg);
            for x in [0., 1.] {
                p.line_segment([f(x, 0.16), f(x, 0.84)], s);
            }
            ellipse(p, Rect::from_min_max(r.min, f(1., 0.32)), bg, s);
        }
        Kind::Cloud => {
            let parts = [
                (0.21, 0.60, 0.21, 0.30),
                (0.5, 0.40, 0.30, 0.38),
                (0.79, 0.60, 0.21, 0.30),
            ];
            for (x, y, a, b) in parts {
                ellipse(
                    p,
                    Rect::from_min_max(f(x - a, y - b), f(x + a, y + b)),
                    bg,
                    s,
                )
            }
            for (x, y, a, b) in parts {
                p.add(egui::epaint::EllipseShape::filled(
                    f(x, y),
                    r.size() * vec2(a, b) - Vec2::splat(0.78),
                    bg,
                ));
            }
            p.rect_filled(Rect::from_min_max(f(0.21, 0.44), f(0.79, 0.90)), 0., bg);
            p.line_segment([f(0.21, 0.9), f(0.79, 0.9)], s);
        }
        Kind::Text => {
            if r.height() < 38. {
                title(
                    p,
                    r.center(),
                    Align2::CENTER_CENTER,
                    "T",
                    r.height() * 1.12,
                    fg,
                )
            }
        }
        Kind::Note => {
            poly(vec![
                r.min,
                f(0.78, 0.),
                f(1., 0.23),
                r.max,
                r.left_bottom(),
            ]);
            p.add(Shape::line(
                vec![f(0.78, 0.), f(0.78, 0.23), f(1., 0.23)],
                s,
            ));
        }
        _ => {
            p.rect(r, 3., bg, s, StrokeKind::Inside);
            if k == Kind::Server {
                for y in [0.28, 0.5, 0.72] {
                    p.line_segment([f(0.18, y), f(0.59, y)], s);
                    p.circle_filled(f(0.78, y), 1.3, fg);
                }
            }
            if k == Kind::Queue {
                for x in [0.25, 0.5, 0.75] {
                    p.line_segment([f(x, 0.12), f(x, 0.88)], s);
                }
            }
        }
    }
}
pub fn halo(p: &Painter, c: Pos2, r: f32, tint: Color32) {
    for i in 0..8 {
        p.circle_filled(c, r * (1. - i as f32 / 9.), tint.gamma_multiply(0.025));
    }
}
pub fn arrow(p: &Painter, tip: Pos2, dir: Vec2, size: f32, c: Color32) {
    let d = dir.normalized() * size;
    p.add(Shape::convex_polygon(
        vec![tip, tip - d + d.rot90() * 0.52, tip - d - d.rot90() * 0.52],
        c,
        Stroke::NONE,
    ));
}
pub fn logo(p: &Painter, rect: Rect) {
    let c = rect.center();
    let scale = rect.width() / 40.;
    let pt = |a: f32, b: f32| c + vec2(a, b) * scale;
    for side in [-1., 1.] {
        for (y, x) in [(-3., 20.), (4., 15.), (11., 10.)] {
            p.add(Shape::convex_polygon(
                vec![
                    pt(side * 4., y),
                    pt(side * x, y - 5.),
                    pt(side * (x - 4.), y + 1.),
                    pt(side * 3., y + 4.),
                ],
                AMBER,
                Stroke::NONE,
            ));
        }
    }
    p.add(Shape::convex_polygon(
        vec![pt(0., -16.), pt(4., -5.), pt(0., 14.), pt(-4., -5.)],
        FG,
        Stroke::NONE,
    ));
}
pub fn stars(p: &Painter, r: Rect, t: f32) {
    let mut seed = 33277u32;
    let mut rand = || {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        seed as f32 / u32::MAX as f32
    };
    for _ in 0..235 {
        let pt = r.min + r.size() * vec2(rand(), rand());
        let l = 0.55 + 0.32 * (t * 1.1 + rand() * TAU).sin();
        p.circle_filled(
            pt,
            0.35 + rand() * 0.68,
            Color32::from_rgb(154, 207, 255).gamma_multiply(l),
        );
    }
}
