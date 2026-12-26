//! Resolution-independent flight instrumentation and controller menus.
mod desk;
mod jobs;
mod review;
mod teams;
use crate::{
    deck::{Deck, Page},
    flight::{Flight, Pad},
    link::SyncState,
    scene::{City, Preview},
};
use bevy::prelude::*;
use bevy_egui::{
    EguiContexts, EguiPlugin, EguiPrimaryContextPass,
    egui::{self, Align2 as A, Color32 as C, FontId, Pos2, Rect, Shape, Stroke, pos2, vec2},
};
use station::{
    Kind, Station, Structure,
    brief::{Action, Runtime},
};
use std::{
    borrow::Cow,
    f32::consts::{FRAC_PI_2, TAU},
};

const WHITE: C = C::from_rgb(237, 248, 255);
const AMBER: C = C::from_rgb(255, 212, 101);
const GREY: C = C::from_rgb(156, 183, 206);
const GOLD: C = C::from_rgb(255, 177, 67);
const MINT: C = C::from_rgb(94, 255, 190);
const BASE: C = C::from_rgb(6, 17, 32);
const ROSE: C = C::from_rgb(255, 136, 161);

/// Keep display aliases separate from player names and report context.
fn name_tag(node: &Structure) -> Cow<'_, str> {
    let alias = match (node.name.as_str(), node.specialization.as_str()) {
        ("Harbor Core", "Rust") => "Backend",
        ("Arrivals", "TypeScript") => "Frontend",
        ("Berth Registry", "PostgreSQL") => "Postgres",
        ("Dock Control", "Scheduling") => "API",
        ("Relay", "Notifications") => "Notifications",
        ("Crew Access", "Authentication") => "Auth",
        ("Telemetry", "Monitoring") => "Monitoring",
        ("Vessel Index", "SQLite") => "SQLite",
        ("Dispatch", "Messaging") => "Queue",
        (name, tech) => {
            // Keep the number on automatically named structures so duplicate
            // technologies remain distinguishable during construction.
            let (prefix, role) = match (node.kind, tech) {
                (Kind::Database, "PostgreSQL") => ("Database", "Postgres"),
                (Kind::Database, "SQLite") => ("Database", "SQLite"),
                (Kind::Database, "Redis") => ("Database", "Redis"),
                _ => return Cow::Borrowed(name),
            };
            if name == format!("{prefix} {:02}", node.id) {
                return Cow::Owned(format!("{role} {:02}", node.id));
            }
            name
        }
    };
    Cow::Borrowed(alias)
}

/// Keep the label under the projected silhouette as a service expands. Sample
/// the swept ring instead of following one moving fitting around the rim.
fn label_point(camera: &Camera, view: &GlobalTransform, node: &Structure) -> Option<Vec2> {
    let p = Vec3::from(node.position);
    let mut point = camera.world_to_viewport(view, p).ok()?;
    let mut include = |v: Vec3| {
        if let Ok(screen) = camera.world_to_viewport(view, p + v) {
            point.y = point.y.max(screen.y);
        }
    };
    let count = node.modules.len();
    match node.kind {
        Kind::Backend => {
            let tilt = Quat::from_rotation_x(station::RING_TILT);
            let r = station::ring_radius(count) + 0.88;
            for i in 0..16 {
                let a = i as f32 * TAU / 16.;
                let edge = Vec3::new(r * a.sin(), 0., r * a.cos());
                include(tilt * (edge - Vec3::Y * 1.02));
                include(tilt * (edge + Vec3::Y * if count > 0 { 2.08 } else { 0.81 }));
            }
        }
        Kind::Frontend => {
            let half = count as f32 * station::WING_PITCH * 0.5;
            for side in [-1., 1.] {
                // Bound both extremes of the solar drive, plus the airlocks.
                let axis = crate::shipyard::power_axis(count, side);
                let wing = crate::shipyard::power_length(count == 0);
                for angle in [-0.74, -1.] {
                    let tip = Quat::from_rotation_x(angle) * Vec3::Y * wing;
                    let edge = axis + Vec3::X * side * 1.73;
                    include(edge + tip);
                    include(edge - tip);
                }
                include(Vec3::new(side * (half + 0.95), -0.46, 2.28));
                include(Vec3::new(side * (half + 0.95), -1.17, -0.32));
                if count > 0 {
                    include(Vec3::new(side * half, 2.14, 1.84));
                }
            }
        }
        Kind::Database => {
            for i in 0..count {
                let bay = crate::shipyard::vault_socket(count, i);
                include(bay.transform_point(Vec3::Y * 1.5) - Vec3::Y * 0.81);
            }
            for x in [-1., 1.] {
                for z in [-1., 1.] {
                    include(Vec3::new(x * 1.63, -node.clearance()[1] + 0.31, z * 0.83));
                }
            }
        }
    }
    Some(point)
}

fn ink(alpha: u8) -> C {
    C::from_rgba_unmultiplied(3, 9, 20, alpha)
}
fn pale(alpha: u8) -> C {
    C::from_rgba_unmultiplied(229, 222, 196, alpha)
}
fn shorten(text: &str, max: usize) -> String {
    if text.chars().count() > max {
        format!("{}…", text.chars().take(max - 1).collect::<String>())
    } else {
        text.into()
    }
}
/// Prefer a short leader, then place the label just outside an obstacle.
/// All coordinates here use logical HUD units, including reserved areas.
fn marker_slot(anchor: Pos2, width: f32, screen: egui::Vec2, taken: &[Rect]) -> Option<Rect> {
    let x = anchor.x - width / 2.;
    let offsets = [0., 32., -32., 64., -64., 104., -104.]
        .into_iter()
        .map(|dx| x + dx);
    let edges = taken
        .iter()
        .flat_map(|r| [r.right() + 7., r.left() - width - 7.])
        .filter(|l| (l - x).abs() <= 224.);
    for dy in [20., 49., -44., -73.] {
        let top = anchor.y + dy;
        if top < 90. || top + 24. >= screen.y - 69. {
            continue;
        }
        let free = offsets.clone().chain(edges.clone()).filter_map(|left| {
            let l = left.clamp(8., screen.x - width - 8.);
            let rect = Rect::from_min_size(pos2(l, top), vec2(width, 24.));
            (!taken
                .iter()
                .any(|r| rect.expand2(vec2(5., 2.)).intersects(*r)))
            .then_some(rect)
        });
        if let Some(slot) =
            free.min_by(|a, b| (a.left() - x).abs().total_cmp(&(b.left() - x).abs()))
        {
            return Some(slot);
        }
    }
    None
}

struct Glass {
    p: egui::Painter,
    w: f32,
    h: f32,
    k: f32,
}

impl Glass {
    fn at(&self, x: f32, y: f32) -> Pos2 {
        pos2(x * self.k, y * self.k)
    }
    fn rect(&self, x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect::from_min_size(self.at(x, y), vec2(w, h) * self.k)
    }
    fn box_at(&self, x: f32, y: f32, w: f32, h: f32, c: C) {
        self.p.rect_filled(self.rect(x, y, w, h), 2., c);
    }
    fn line(&self, a: [f32; 2], b: [f32; 2], width: f32, c: C) {
        self.p.line_segment(
            [self.at(a[0], a[1]), self.at(b[0], b[1])],
            Stroke::new((width * self.k).max(0.7), c),
        );
    }
    fn path(&self, points: &[[f32; 2]], c: C, width: f32) {
        self.p.add(Shape::line(
            points.iter().map(|v| self.at(v[0], v[1])).collect(),
            Stroke::new(width * self.k, c),
        ));
    }
    fn circle(&self, x: f32, y: f32, r: f32, c: C) {
        self.p.circle_filled(self.at(x, y), r * self.k, c);
    }
    fn ring(&self, x: f32, y: f32, r: f32, c: C, width: f32) {
        self.p
            .circle_stroke(self.at(x, y), r * self.k, Stroke::new(width * self.k, c));
    }
    fn poly(&self, pts: &[[f32; 2]], c: C) {
        self.p.add(Shape::convex_polygon(
            pts.iter().map(|v| self.at(v[0], v[1])).collect(),
            c,
            Stroke::NONE,
        ));
    }
    fn text(&self, x: f32, y: f32, a: A, s: &str, size: f32, c: C) {
        let font = if size <= 13. {
            FontId::monospace(size * self.k)
        } else {
            FontId::proportional(size * self.k)
        };
        self.p.text(self.at(x, y), a, s, font, c);
    }
    fn paragraph(&self, rect: Rect, s: &str, size: f32, c: C, scroll: f32) -> f32 {
        let layout = self.p.layout(
            s.into(),
            FontId::proportional(size * self.k),
            c,
            rect.width(),
        );
        let h = layout.size().y / self.k;
        self.p
            .with_clip_rect(rect)
            .galley(rect.min - vec2(0., scroll) * self.k, layout, c);
        h
    }
    fn fade(&self, y: f32, h: f32, a: C, b: C) {
        let mut mesh = egui::Mesh::default();
        for (x, y, color) in [
            (0., y, a),
            (self.w, y, a),
            (self.w, y + h, b),
            (0., y + h, b),
        ] {
            mesh.colored_vertex(self.at(x, y), color);
        }
        mesh.add_triangle(0, 1, 2);
        mesh.add_triangle(0, 2, 3);
        self.p.add(Shape::mesh(mesh));
    }
    fn logo(&self, x: f32, y: f32) {
        for (pts, c) in [
            ([[0., 17.], [24., -22.], [14., 6.]], WHITE),
            ([[8., 19.], [14., 10.], [22., 15.]], AMBER),
            ([[24., -22.], [21., 6.], [39., 19.]], WHITE),
            ([[22., 10.], [28., 19.], [38., 19.]], AMBER),
        ] {
            self.poly(&pts.map(|p| [x + p[0], y + p[1]]), c);
        }
    }
    fn ps(&self, x: f32, y: f32, key: &str) {
        let (r, s) = (7., 2.);
        match key {
            "X" => {
                for sign in [-1., 1.] {
                    self.line(
                        [x - r, y - sign * r],
                        [x + r, y + sign * r],
                        s,
                        C::from_rgb(133, 193, 255),
                    )
                }
            }
            "O" => self.ring(x, y, r + 1., ROSE, s),
            "T" => self.path(
                &[[x, y - 9.], [x + 9., y + 7.], [x - 9., y + 7.], [x, y - 9.]],
                MINT,
                s,
            ),
            "S" => self.path(
                &[
                    [x - r, y - r],
                    [x + r, y - r],
                    [x + r, y + r],
                    [x - r, y + r],
                    [x - r, y - r],
                ],
                C::from_rgb(241, 150, 229),
                s,
            ),
            _ => {
                let width = (key.len() as f32 * 7.5 + 10.).max(25.);
                self.p.rect_stroke(
                    self.rect(x - width / 2., y - 10., width, 20.),
                    4.,
                    Stroke::new(self.k, GREY),
                    egui::StrokeKind::Inside,
                );
                self.text(x, y, A::CENTER_CENTER, key, 12., WHITE)
            }
        }
    }
    fn legend(&self, items: &[(&str, &str)]) {
        let spacing = |key: &str, caption: &str| {
            caption.len() as f32 * 8.1 + 56. + (key.len() as f32 - 1.) * 6.
        };
        let w = items.iter().map(|(a, b)| spacing(a, b)).sum::<f32>();
        let mut x = (self.w - w) * 0.5 + 12.;
        let y = self.h - 33.;
        for (key, caption) in items {
            let extra = (key.len() as f32 - 2.).max(0.) * 3.75;
            self.ps(x + extra, y, key);
            self.text(x + 19. + 2. * extra, y, A::LEFT_CENTER, caption, 16., WHITE);
            x += spacing(key, caption);
        }
    }
    fn header(
        &self,
        city: &Station,
        rig: &Flight,
        sync: &SyncState,
        preview: &Preview,
        connected: bool,
    ) {
        self.fade(0., 144., ink(225), C::TRANSPARENT);
        self.logo(34., 45.);
        self.text(88., 38., A::LEFT_CENTER, "TERRAN SUPREMACY", 23., WHITE);
        self.text(
            89.,
            62.,
            A::LEFT_CENTER,
            &format!(
                "{}   /   {:02} SERVICES   {:02} ROUTES",
                city.name.to_uppercase(),
                city.structures.len(),
                city.links.len()
            ),
            12.,
            GREY,
        );
        if !connected {
            self.text(
                self.w / 2.,
                44.,
                A::CENTER_CENTER,
                "CONNECT A CONTROLLER  /  PRESS ANY BUTTON",
                14.,
                GOLD,
            );
        } else if let Some(w) = &preview.workshop
            && let Some(node) = city.get(w.owner)
        {
            let before = node.modules.len();
            let after = w.modules.len();
            let count = if before == after {
                format!("{after:02}")
            } else {
                format!("{before:02} → {after:02}")
            };
            let text = format!(
                "{}    /    {count} MODULES",
                node.kind.name().to_uppercase()
            );
            self.text(self.w / 2., 44., A::CENTER_CENTER, &text, 15., AMBER);
        } else if self.w > 940. {
            let mid = self.w / 2.;
            let orientation = (-rig.yaw.to_degrees()).rem_euclid(360.);
            for tick in -13..=13 {
                let yaw = (orientation / 5.).floor() * 5. + tick as f32 * 5.;
                let x = mid + (yaw - orientation) * 2.78;
                if (x - mid).abs() > 171. {
                    continue;
                }
                let degree = yaw.rem_euclid(360.) as i32;
                let major = degree % 30 == 0;
                self.line(
                    [x, 27.],
                    [x, if major { 38. } else { 32. }],
                    1.,
                    pale(if major { 210 } else { 110 }),
                );
                if major {
                    self.text(x, 50., A::CENTER_CENTER, &format!("{degree:03}"), 11., GREY)
                }
            }
            self.poly(&[[mid - 4., 18.], [mid + 4., 18.], [mid, 24.]], AMBER);
        }
        let right = self.w - 35.;
        self.circle(right - 9., 39., 4., if sync.online { MINT } else { GOLD });
        self.text(
            right - 23.,
            39.,
            A::RIGHT_CENTER,
            &format!("{}   /   R{:03}", sync.describe(), city.revision),
            12.,
            WHITE,
        );
        let sky = preview.sky.unwrap_or(city.sky).name().to_uppercase();
        self.text(
            right - 1.,
            62.,
            A::RIGHT_CENTER,
            &format!("{sky}   //   ORBIT"),
            12.,
            GREY,
        );
    }
    fn marker(
        &self,
        x: f32,
        y: f32,
        title: &str,
        selected: bool,
        counts: (usize, usize),
        taken: &mut Vec<Rect>,
    ) {
        let c = if selected { AMBER } else { WHITE };
        let r = if selected { 8. } else { 5. };
        let mut caption = egui::text::LayoutJob::default();
        caption.append(
            &shorten(title, 21),
            0.,
            egui::TextFormat::simple(FontId::proportional(15. * self.k), c),
        );
        for (n, tag, color) in [(counts.0, "ACTIVE", MINT), (counts.1, "REVIEW", GOLD)] {
            if n > 0 {
                caption.append(
                    &format!("   {n} {tag}"),
                    0.,
                    egui::TextFormat::simple(FontId::proportional(13. * self.k), color),
                );
            }
        }
        let label = self.p.layout_job(caption);
        let w = (label.size().x / self.k + 18.).max(62.);
        let Some(slot) = marker_slot(pos2(x, y), w, vec2(self.w, self.h), taken) else {
            return;
        };
        let (l, top) = (slot.left(), slot.top());
        taken.push(slot.expand2(vec2(5., 2.)));
        self.circle(x, y, r + 1., ink(205));
        self.path(
            &[[x, y - r], [x + r, y], [x, y + r], [x - r, y], [x, y - r]],
            c,
            1.45,
        );
        self.circle(x, y, 1.8, c);
        let above = top < y;
        self.line(
            [x, y + if above { -r - 2. } else { r + 2. }],
            [
                x.clamp(l + 5., l + w - 5.),
                if above { slot.bottom() } else { top },
            ],
            1.,
            pale(190),
        );
        self.box_at(l, top, w, 24., ink(218));
        if selected {
            self.box_at(l, top, w, 1.5, AMBER)
        }
        self.p.galley(
            self.at(l + w / 2., top + 12.) - label.size() * 0.5,
            label,
            c,
        );
    }
    fn module_marker(
        &self,
        x: f32,
        y: f32,
        index: usize,
        section: &station::Module,
        distance: f32,
        panel_edge: f32,
    ) {
        // Reserve one projected equipment radius and leave the menu unobstructed.
        let radius = (self.h * 1.32 / distance.max(1.)).max(78.);
        let space_right = self.w - x - 210.;
        let space_left = x - panel_edge - 210.;
        let right = space_right >= radius || space_right >= space_left;
        let side = if right { 1. } else { -1. };
        let end = x + side * radius.min(space_left.max(space_right).max(27.));
        let rise = radius * 0.81;
        let line_y = (y + if y > self.h * 0.51 { rise } else { -rise }).clamp(112., self.h - 115.);
        let left = if right { end } else { end - 190. };
        let path = [[x, y], [x + 27. * side, y], [end, line_y]];
        self.path(&path, ink(195), 3.9);
        self.path(&path, AMBER, 1.3);
        self.circle(x, y, 6.5, ink(215));
        self.ring(x, y, 6.5, AMBER, 1.45);
        self.circle(x, y, 2.5, AMBER);
        self.box_at(left, line_y - 26., 190., 52., ink(235));
        self.box_at(left, line_y - 26., 190., 1.6, AMBER);
        self.text(
            left + 12.,
            line_y - 7.,
            A::LEFT_CENTER,
            &shorten(&section.name, 18),
            18.,
            WHITE,
        );
        self.text(
            left + 12.,
            line_y + 11.,
            A::LEFT_CENTER,
            &format!(
                "{:02}  /  {}",
                index + 1,
                section.equipment.name().to_uppercase()
            ),
            11.,
            AMBER,
        );
    }
    fn compass(&self, city: &Station, f: &Flight) {
        let x = self.w - 93.;
        let y = self.h - 140.;
        self.circle(x, y, 57., ink(157));
        self.ring(x, y, 57., pale(132), 1.);
        self.ring(x, y, 31., pale(89), 1.);
        for i in 0..32 {
            let a = i as f32 * TAU / 32.;
            let radius = if i % 8 == 0 { 50. } else { 54. };
            self.line(
                [x + a.sin() * 57., y + a.cos() * 57.],
                [x + a.sin() * radius, y + a.cos() * radius],
                1.,
                pale(164),
            );
        }
        let rot = Quat::from_rotation_y(-f.yaw);
        let extent = city
            .structures
            .iter()
            .map(|s| Vec3::from(s.position).length())
            .fold(14., f32::max);
        let point = |id| {
            let pos = rot * Vec3::from(city.get(id)?.position);
            Some([x + pos.x * 47. / extent, y + pos.z * 47. / extent])
        };
        for l in &city.links {
            if let (Some(a), Some(b)) = (point(l.from), point(l.to)) {
                self.line(a, b, 1., pale(166))
            }
        }
        for n in &city.structures {
            if let Some([u, v]) = point(n.id) {
                self.circle(u, v, 2.6, AMBER);
                if Some(n.id) == f.selected {
                    self.ring(u, v, 6., WHITE, 1.2)
                }
            }
        }
        self.poly(&[[x - 4., y + 52.], [x + 4., y + 52.], [x, y + 43.]], WHITE);
    }
}
impl Glass {
    fn instruments(&self, s: &Station, f: &Flight) {
        self.fade(self.h - 174., 174., C::TRANSPARENT, ink(244));
        self.line(
            [32., self.h - 66.],
            [self.w - 32., self.h - 66.],
            1.,
            pale(67),
        );
        let y = self.h - 125.;
        let node = f.selected.and_then(|id| s.get(id));
        let (tag, name, description) = if let Some(n) = node {
            (
                format!("TARGET  {:02}  /  {}", n.id, n.kind.name().to_uppercase()),
                n.name.as_str(),
                format!(
                    "{}   /   {} MODULES   /   {} ROUTES",
                    n.specialization.to_uppercase(),
                    n.modules.len(),
                    s.touching(n.id).count()
                ),
            )
        } else {
            (
                if s.project.is_some() {
                    "PROJECT  /  DOCKER"
                } else {
                    "FREE FLIGHT"
                }
                .into(),
                s.name.as_str(),
                if s.project.is_some() && s.structures.is_empty() {
                    "SQUARE   /   DOCK A SERVICE"
                } else {
                    "L1 / R1    ACQUIRE TARGET"
                }
                .into(),
            )
        };
        self.box_at(35., y - 35., 2., 73., AMBER);
        self.text(51., y - 31., A::LEFT_CENTER, &tag, 12., AMBER);
        self.text(49., y - 1., A::LEFT_CENTER, &shorten(name, 26), 32., WHITE);
        self.text(51., y + 29., A::LEFT_CENTER, &description, 12., GREY);
        if !f.locked {
            let (x, y) = (self.w / 2., self.h / 2.);
            self.ring(x, y, 9., pale(200), 1.);
            self.circle(x, y, 1.7, WHITE);
        }
        self.compass(s, f);
        if s.project.is_some() && s.structures.is_empty() {
            let y = self.h * 0.48;
            self.box_at(39., y - 69., 451., 146., ink(206));
            self.box_at(39., y - 69., 3., 146., GOLD);
            self.text(
                64.,
                y - 43.,
                A::LEFT_CENTER,
                "01    /    SOFTWARE ARCHITECTURE",
                13.,
                AMBER,
            );
            self.text(
                63.,
                y - 5.,
                A::LEFT_CENTER,
                "Dock your first service",
                32.,
                WHITE,
            );
            self.ps(75., y + 39., "S");
            self.text(
                98.,
                y + 39.,
                A::LEFT_CENTER,
                "Choose Web, API, Postgres, Redis or Worker",
                17.,
                WHITE,
            );
        }
        self.legend(&[
            ("L1 R1", "Target"),
            ("X", "Inspect"),
            ("S", "Build"),
            (
                "T",
                if s.project.is_some() {
                    "Workbench"
                } else {
                    "Agent"
                },
            ),
            ("O", "Overview"),
            ("OPTIONS", "Settings"),
        ]);
    }

    fn wheel(&self, d: &Deck, s: &Station, f: &Flight) {
        let mid = vec2(self.w, self.h) * 0.5;
        let k = (self.h / 740.).min(1.);
        self.box_at(0., 0., self.w, self.h, ink(125));
        self.circle(mid.x, mid.y, 230. * k, ink(233));
        self.ring(mid.x, mid.y, 239. * k, pale(92), 1.);
        let n = Action::ALL.len() as f32;
        for (i, action) in Action::ALL.into_iter().enumerate() {
            let a = i as f32 * TAU / n - FRAC_PI_2;
            let selected = i == d.index;
            let c = if selected { AMBER } else { WHITE };
            let delta = TAU / n - 0.035;
            let point = |j: f32, r: f32| {
                let v = a + delta * (j / 30. - 0.5);
                let pos = mid + vec2(v.cos(), v.sin()) * r * k;
                [pos.x, pos.y]
            };
            for j in 0..30 {
                let t = j as f32;
                self.poly(
                    &[
                        point(t, 109.),
                        point(t, 223.),
                        point(t + 1., 223.),
                        point(t + 1., 109.),
                    ],
                    if selected {
                        C::from_rgb(102, 67, 17)
                    } else {
                        C::from_rgb(12, 29, 48)
                    },
                );
            }
            self.path(
                &(0..=30).map(|j| point(j as f32, 224.)).collect::<Vec<_>>(),
                if selected { AMBER } else { pale(108) },
                if selected { 3. } else { 1. },
            );
            let [u, v] = point(15., 165.);
            self.text(
                u,
                v - 11. * k,
                A::CENTER_CENTER,
                &format!("0{}", i + 1),
                12. * k,
                if selected { AMBER } else { GREY },
            );
            self.text(u, v + 11. * k, A::CENTER_CENTER, action.name(), 19. * k, c);
        }
        self.ring(mid.x, mid.y, 103. * k, AMBER, 1.);
        self.ps(mid.x, mid.y - 29. * k, "T");
        self.text(
            mid.x,
            mid.y + 2. * k,
            A::CENTER_CENTER,
            &shorten(d.scope(s, f), 15),
            18. * k,
            WHITE,
        );
        self.text(
            mid.x,
            mid.y + 29. * k,
            A::CENTER_CENTER,
            "AGENT ACTIONS",
            11. * k,
            GREY,
        );
        self.legend(&[("RS", "Choose"), ("X", "Select"), ("O", "Cancel")]);
    }

    fn pane(&self, x: f32, y: f32, w: f32, h: f32) {
        self.poly(
            &[
                [x, y],
                [x + w - 21., y],
                [x + w, y + 21.],
                [x + w, y + h],
                [x + 15., y + h],
                [x, y + h - 15.],
            ],
            ink(245),
        );
        self.path(
            &[
                [x, y + h - 15.],
                [x, y],
                [x + w - 21., y],
                [x + w, y + 21.],
                [x + w, y + h],
            ],
            pale(98),
            1.,
        );
        self.line([x, y], [x + 74., y], 2.5, AMBER);
        for i in 0..3 {
            let a = x + w - 68. + (i as f32) * 9.;
            self.line([a, y + 25.], [a + 5., y + 16.], 3., pale(135));
        }
    }

    fn list(&self, d: &Deck, s: &Station, f: &Flight, saving_module: bool) {
        let (x, w) = (34., 405.);
        let rows = d.rows(s, f);
        let selected = f.selected.and_then(|id| s.get(id));
        let note=match d.page{
            _ if saving_module => "Saving module changes…".into(),
            Page::Inspect=>selected.map(|n|if n.notes.is_empty(){format!("{}   /   {}",n.kind.name(),n.specialization)}else{n.notes.join(" ")}).unwrap_or_else(||"Select a service to see its routes and requirements.".into()),
            Page::Modules => selected.map(|n|format!("{}   /   {}\nSelect a module to change equipment or remove it.",n.kind.name(),n.specialization)).unwrap_or_default(),
            Page::NewModule => format!("{}   /   L1 or R1 to change equipment", d.equipment().name()),
            Page::Refit(i) => selected.and_then(|n|n.modules.get(i)).map(|m|format!("{}   /   Equipment only", m.name)).unwrap_or_default(),
            Page::RemoveModule(i) => selected.and_then(|n|n.modules.get(i)).map(|m|format!("Remove {} from this service? Its routes and other modules stay in place.", m.name)).unwrap_or_default(),
            Page::Remove=>"This removes the service, its modules and routes from the diagram. Project files and databases are untouched.".into(),
            Page::Confirm(a)=>format!("{}\n{}",a.instruction(),match d.runtime{
                Runtime::Local=>"Built-in outline. No AI service or external research.",
                Runtime::Codex=>"Send the design to Codex in a read-only project session.",
                Runtime::OpenCode=>"Send the design to your configured OpenCode service. Its local permissions apply.",
            }),
            Page::Runtime=>"Codex and OpenCode use the configured project. Pick Local outline for a diagram-only draft.".into(),
            Page::Archive if rows.is_empty()=>if d.pending{"Loading reports…".into()}else{"No reports yet. Choose an agent action to generate one.".into()},
            Page::Destination=>"Choose the other end of the outgoing route.".into(),
            Page::Relation(id)=>format!("{}   >   {}",d.scope(s,f),s.get(id).map_or("Unavailable",|n|&n.name)),
            _=>String::new(),
        };
        let note_h = if note.is_empty() {
            0.
        } else {
            (self
                .p
                .layout(
                    note.clone(),
                    FontId::proportional(16. * self.k),
                    GREY,
                    (w - 48.) * self.k,
                )
                .size()
                .y
                / self.k
                + 18.)
                .min(146.)
        };
        let available = ((self.h - 258. - note_h) / 44.).floor().max(2.) as usize;
        let count = rows.len().min(available);
        let h = 123. + note_h + 44. * count as f32;
        let y = ((self.h - h) * 0.5).max(92.);
        self.pane(x, y, w, h);
        self.text(
            x + 23.,
            y + 27.,
            A::LEFT_CENTER,
            &shorten(d.scope(s, f), 30).to_uppercase(),
            12.,
            AMBER,
        );
        self.text(x + 22., y + 60., A::LEFT_CENTER, d.title(), 27., WHITE);
        if note_h > 0. {
            self.paragraph(
                self.rect(x + 24., y + 88., w - 48., note_h - 8.),
                &note,
                16.,
                GREY,
                0.,
            );
        }
        let first = (d.index + 1).saturating_sub(count);
        for (i, row) in rows.iter().enumerate().skip(first).take(count) {
            let top = y + 89. + note_h + 44. * (i - first) as f32;
            let focus = i == d.index;
            let color = if focus { BASE } else { WHITE };
            if focus {
                self.box_at(
                    x + 13.,
                    top,
                    w - 26.,
                    39.,
                    if matches!(d.page, Page::Remove | Page::RemoveModule(_)) && i == 1 {
                        ROSE
                    } else {
                        AMBER
                    },
                );
            } else {
                self.line([x + 22., top + 39.], [x + w - 22., top + 39.], 1., pale(43));
            }
            let limit = if row.1.is_empty() { 39 } else { 21 };
            self.text(
                x + 25.,
                top + 19.,
                A::LEFT_CENTER,
                &shorten(&row.0, limit),
                17.,
                color,
            );
            self.text(
                x + w - 26.,
                top + 19.,
                A::RIGHT_CENTER,
                &shorten(&row.1, 18),
                12.,
                if focus { BASE } else { GREY },
            );
        }
        let status = if d.pending {
            "WORKING…".into()
        } else if rows.is_empty() {
            "".into()
        } else {
            format!("{:02}  /  {:02}", d.index + 1, rows.len())
        };
        self.text(
            x + w - 26.,
            y + h - 17.,
            A::RIGHT_CENTER,
            &status,
            11.,
            GREY,
        );
        self.fade(self.h - 75., 75., C::TRANSPARENT, ink(240));
        if saving_module {
            self.legend(&[("RS", "Orbit"), ("R2", "Zoom"), ("O", "Back")]);
        } else if d.page == Page::NewModule {
            self.legend(&[
                ("D-PAD", "Module"),
                ("L1 R1", "Equipment"),
                ("RS", "Orbit"),
                ("R2", "Zoom"),
                ("X", "Install"),
                ("O", "Back"),
            ]);
        } else if d.page.is_workshop() {
            self.legend(&[
                ("D-PAD", "Navigate"),
                ("RS", "Orbit"),
                ("R2", "Zoom"),
                ("X", "Confirm"),
                ("O", "Back"),
            ]);
        } else {
            self.legend(&[("D-PAD", "Navigate"), ("X", "Confirm"), ("O", "Back")]);
        }
    }
    fn reader(&self, d: &mut Deck, project: bool) {
        let w = self.w.min(840.) - 80.;
        let x = (self.w - w) / 2.;
        let y = 91.;
        let h = self.h - y - 80.;
        self.pane(x, y, w, h);
        let summary;
        let (label, text) = if d.page == Page::Help {
            if project {
                (
                    "WORKBENCH GUIDE".into(),
                    include_str!("hud/project-guide.txt"),
                )
            } else {
                ("FLIGHT MANUAL".into(), HELP)
            }
        } else if let Some((_, r)) = &d.reading {
            summary = r.summary();
            (
                format!(
                    "{}   /   {}   /   R{:03}",
                    r.request.action.name(),
                    r.request.runtime.name(),
                    r.request.revision
                )
                .to_uppercase(),
                summary.as_str(),
            )
        } else {
            return;
        };
        self.text(x + 30., y + 34., A::LEFT_CENTER, &label, 13., AMBER);
        let viewport = self.rect(x + 30., y + 65., w - 70., h - 94.);
        let content = self.paragraph(viewport, text, 19., WHITE, d.scroll);
        let height = viewport.height() / self.k;
        d.scroll_max = (content - height).max(0.);
        if d.scroll_max > 0. {
            self.box_at(x + w - 17., y + 65., 3., height, pale(86));
            self.box_at(
                x + w - 17.,
                y + 65. + height * d.scroll / content,
                3.,
                height * height / content,
                AMBER,
            );
        }
        if d.page == Page::Read {
            self.legend(&[
                ("LS", "Scroll"),
                ("S", "Export report"),
                ("T", "Agent"),
                ("O", "Back"),
            ]);
        } else {
            self.legend(&[("D-PAD", "Page"), ("LS", "Scroll"), ("O", "Back")])
        }
    }
}

const HELP: &str = "Flight\n\nLeft stick    Fly forward, backward or sideways\nRight stick    Orbit a target or look around in free flight\nL2 / R2    Descend / ascend\nL1 / R1    Focus the previous / next structure\nL3    Center on the structure in the reticle\nD-pad left / right    Zoom out / in\nD-pad down    Show or hide names\nCircle    Return to overview\nR3    Hide or show the HUD. A face button also restores it.\nDesktop fullscreen    Options, D-pad up twice, Cross.\nBrowser fullscreen    F11 in Chromium on Linux.\n\nConstruction\n\nSquare opens construction. Choose Add service and a technology, position it with the sticks and triggers, then press Cross to confirm. L1 / R1 cycle open docks on the selected structure along all three axes. While adding a service, Triangle cycles relationships including no route. Square reverses the direction. Use the D-pad for precise adjustments in free space. For routes, select the source, choose Draw route, then pick the destination and relationship.\n\nModules\n\nOpen Modules from Construction or Inspect. Choose Add module, select a responsibility and use L1 / R1 to change the equipment. Hold R2 to zoom in on a bay and use the right stick to orbit it. Cross installs it. Select an installed module to refit it or confirm removal. Modules stay inside their service and appear in its reports.\n\nDesign\n\nCross inspects a target. Triangle opens agent actions. Use the right stick or D-pad to choose an action. Change scope to include the entire station. Local outlines use only diagram data. The service saves reports to the archive. Square exports the open report into DIRECTIVES.\n\nOptions opens backgrounds, runtimes, recent reports and view settings.";

pub struct HudPlugin;
impl Plugin for HudPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(EguiPlugin::default())
            .add_systems(EguiPrimaryContextPass, draw);
    }
}

#[derive(bevy::ecs::system::SystemParam)]
struct Readout<'w, 's> {
    flight: Res<'w, Flight>,
    city: Res<'w, City>,
    pad: Res<'w, Pad>,
    sync: Res<'w, SyncState>,
    preview: Res<'w, Preview>,
    camera: Single<'w, 's, (&'static Camera, &'static GlobalTransform), With<Camera3d>>,
    sockets: Query<
        'w,
        's,
        (
            &'static crate::scene::Socket,
            &'static GlobalTransform,
            &'static InheritedVisibility,
        ),
    >,
}

fn draw(
    mut contexts: EguiContexts,
    mut deck: ResMut<Deck>,
    data: Readout,
    mut ready: Local<bool>,
) -> Result {
    let ctx = contexts.ctx_mut()?;
    if !*ready {
        let mut fonts = egui::FontDefinitions::default();
        fonts.font_data.insert(
            "Chakra".into(),
            egui::FontData::from_static(include_bytes!("assets/ChakraPetch-SemiBold.ttf")).into(),
        );
        fonts
            .families
            .get_mut(&egui::FontFamily::Proportional)
            .unwrap()
            .insert(0, "Chakra".into());
        ctx.set_fonts(fonts);
        *ready = true;
    }
    if deck.hidden {
        return Ok(());
    }
    let size = ctx.content_rect().size();
    if size.x < 20. || size.y < 20. {
        return Ok(());
    }
    let k = (size.x / 1180.)
        .min(size.y / 740.)
        .min((size.y / 930.).max(1.));
    let ui = Glass {
        p: ctx.layer_painter(egui::LayerId::background()),
        w: size.x / k,
        h: size.y / k,
        k,
    };
    let city = &data.city.0;
    let f = &data.flight;
    ui.header(city, f, &data.sync, &data.preview, data.pad.connected);
    match deck.page {
        Page::Flight => {
            if f.labels {
                let mut taken = vec![
                    Rect::from_min_size(pos2(0., ui.h - 190.), vec2(320., 130.)),
                    Rect::from_min_size(pos2(ui.w - 192., ui.h - 212.), vec2(192., 145.)),
                ];
                if city.project.is_some() && !deck.desk.panel.board.runs.is_empty() {
                    let (x, y, w) = ui.activity_origin();
                    taken.push(Rect::from_min_size(pos2(x - 3., y - 3.), vec2(w + 6., 81.)));
                }
                for n in city
                    .structures
                    .iter()
                    .filter(|n| Some(n.id) == f.selected)
                    .chain(city.structures.iter().filter(|n| Some(n.id) != f.selected))
                {
                    let Some(v) = label_point(data.camera.0, data.camera.1, n) else {
                        continue;
                    };
                    let (x, y) = (v.x / k, v.y / k + 9.);
                    if x < 40.
                        || x > ui.w - 40.
                        || y < 96.
                        || y > ui.h - 115.
                        || (y > ui.h - 212. && (x < 320. || x > ui.w - 192.))
                    {
                        continue;
                    }
                    ui.marker(
                        x,
                        y,
                        &name_tag(n),
                        Some(n.id) == f.selected,
                        deck.desk.panel.counts_for(Some(n.id)),
                        &mut taken,
                    );
                }
            }
            ui.instruments(city, f);
            if city.project.is_some() {
                ui.activity(&deck.desk.panel);
            }
        }
        Page::Desk => {
            ui.diagram(&deck.desk, &data);
            ui.desk(&deck.desk, city);
        }
        Page::Wheel => ui.wheel(&deck, city, f),
        Page::Read | Page::Help => ui.reader(&mut deck, city.project.is_some()),
        Page::Place => {
            if let Some(g) = data.preview.placement {
                let msg = if g.valid {
                    if g.anchor
                        .and_then(|id| city.ports(id, g.kind, g.moving))
                        .is_some_and(|ps| ps.contains(&g.position.into()))
                    {
                        "DOCK ALIGNED"
                    } else {
                        "FREE SPACE"
                    }
                } else {
                    "BLOCKED  /  MOVE CLEAR"
                };
                ui.fade(ui.h - 237., 100., C::TRANSPARENT, ink(218));
                ui.fade(ui.h - 137., 137., ink(218), ink(250));
                let new = g.kind.name();
                let relation = if let Some(id) = g.moving {
                    let n = city.touching(id).count();
                    let routes = if n == 1 { "route" } else { "routes" };
                    format!(
                        "Moving {}   /   {n} {routes} retained",
                        city.get(id).map_or(new, |n| &n.name)
                    )
                } else if let Some(a) = g.attachment {
                    let existing = city.get(a.anchor).map_or("Missing structure", |n| &n.name);
                    let (from, to) = if a.from_new {
                        (new, existing)
                    } else {
                        (existing, new)
                    };
                    format!("{from}  {}  {to}", a.relation.name().to_lowercase())
                } else {
                    "No route".into()
                };
                ui.text(
                    ui.w / 2.,
                    ui.h - 150.,
                    A::CENTER_CENTER,
                    &relation,
                    24.,
                    WHITE,
                );
                ui.text(
                    ui.w / 2.,
                    ui.h - 117.,
                    A::CENTER_CENTER,
                    &format!("{}    /    {msg}", g.kind.name().to_uppercase()),
                    17.,
                    if g.valid { AMBER } else { ROSE },
                );
                ui.text(
                    ui.w / 2.,
                    ui.h - 89.,
                    A::CENTER_CENTER,
                    &format!(
                        "X {:.2}    Y {:.2}    Z {:.2}",
                        g.position.x, g.position.y, g.position.z
                    ),
                    13.,
                    WHITE,
                );
                let mut buttons = vec![
                    ("LS", "Move"),
                    ("RS", "Orbit"),
                    ("L2 R2", "Height"),
                    ("L1 R1", "Dock"),
                ];
                if g.moving.is_none() && g.anchor.is_some() {
                    buttons.extend([("T", "Route"), ("S", "Reverse")]);
                } else {
                    buttons.push(("D-PAD", "Nudge"));
                }
                buttons.extend([("X", "Place"), ("O", "Back")]);
                ui.legend(&buttons);
            }
        }
        _ => ui.list(&deck, city, f, deck.page.is_workshop() && data.sync.busy),
    }
    if let Some(view) = &data.preview.workshop
        && let Some(index) = view.selected
        && let Some(m) = view.modules.get(index)
        && let Some((_, pose, _)) = data
            .sockets
            .iter()
            .find(|(socket, _, visible)| socket.0 == index && socket.1.is_none() && visible.get())
        && let Ok(v) = data
            .camera
            .0
            .world_to_viewport(data.camera.1, pose.transform_point(Vec3::Y * 0.75))
        && v.x / k > 455.
        && v.x / k < ui.w - 16.
        && v.y / k > 75.
        && v.y / k < ui.h - 70.
    {
        let distance = pose.translation().distance(data.camera.1.translation());
        ui.module_marker(v.x / k, v.y / k, index, m, distance, 440.);
    }
    let notice = data
        .sync
        .notice
        .as_ref()
        .map(|(s, _)| s.as_str())
        .or_else(|| deck.pending.then_some("Waiting for station service…"));
    if let Some(message) = notice {
        let w = (message.chars().count() as f32 * 8.9 + 46.).min(ui.w - 90.);
        ui.box_at((ui.w - w) / 2., 79., w, 35., ink(242));
        ui.text(
            ui.w / 2.,
            96.,
            A::CENTER_CENTER,
            &shorten(message, 98),
            16.,
            WHITE,
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn numbered_databases_keep_their_number_and_custom_name() {
        let mut s = Station::default();
        s.apply(station::Command {
            revision: 0,
            edit: station::Edit::Add(Kind::Database, "PostgreSQL".into(), [25.; 3]),
        })
        .unwrap();
        let n = s.structures.last_mut().unwrap();
        assert_eq!(name_tag(n), format!("Postgres {:02}", n.id));
        assert_eq!(n.name, format!("Database {:02}", n.id));
        n.name = "Receipts".into();
        assert_eq!(name_tag(n), "Receipts");
    }
    #[test]
    fn marker_can_sit_above_the_browser_verdict_when_both_sides_are_blocked() {
        let panel = Rect::from_min_size(pos2(992., 615.), vec2(661., 315.));
        let slot = marker_slot(pos2(1397., 608.), 106., vec2(1653., 930.), &[panel]).unwrap();
        assert!(slot.bottom() < 608. && !slot.intersects(panel));
    }

    #[test]
    fn wide_service_badge_moves_past_the_activity_panel() {
        let panel = Rect::from_min_size(pos2(612., 772.), vec2(496., 81.));
        let slot = marker_slot(pos2(1044., 753.), 132., vec2(1653., 930.), &[panel]).unwrap();
        assert!(slot.left() > panel.right() && !slot.intersects(panel));
    }
    #[test]
    fn starter_tags_preserve_the_snapshot_and_respect_renames() {
        let mut s = Station::default();
        assert_eq!(
            s.structures.iter().map(name_tag).collect::<Vec<_>>(),
            ["Backend", "User App", "Postgres", "Admin App", "Redis"]
        );
        assert_eq!(s.structures[0].name, "Harbor Core");
        s.structures[0].name = "Orders".into();
        assert_eq!(name_tag(&s.structures[0]), "Orders");
    }
}
