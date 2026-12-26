//! Orbit bridge rendering. Paths and dock points are projected screen positions.
use super::{along, path_length};
use crate::art::{DEEP, FG, halo, line};
use bevy_egui::egui::*;

/// A slim pressure tube inside a box truss. Extend only its housing under
/// the artwork so editing, flow arrows and reconnection stay on real ports.
pub(super) fn orbit_link(
    p: &Painter,
    path: &[Pos2],
    docks: [Option<Pos2>; 2],
    tint: Color32,
    scale: f32,
    hot: bool,
    pulse: Option<f32>,
) {
    const STEEL: Color32 = Color32::from_rgb(86, 106, 126);
    const FOIL: Color32 = Color32::from_rgb(148, 169, 181);
    const IRON: Color32 = Color32::from_rgb(28, 40, 55);
    let mut tube = Vec::with_capacity(path.len() + 2);
    if let Some(start) = docks[0] {
        tube.push(start);
    }
    tube.extend_from_slice(path);
    if let Some(end) = docks[1] {
        tube.push(end);
    }
    for (width, color) in [
        (16., tint.gamma_multiply(if hot { 0.26 } else { 0.09 })),
        (11., DEEP),
        (8.6, STEEL),
        (6.5, IRON),
    ] {
        p.add(Shape::line(tube.clone(), Stroke::new(width * scale, color)));
    }

    let length = path_length(path);
    if length > 82. * scale {
        let bays = (length / (20. * scale)).round().min(48.) as usize;
        let mut last = None;
        for i in 0..=bays {
            let t = (i as f32 + 0.1) / (bays as f32 + 0.2);
            let Some((q, dir)) = along(path, t) else {
                continue;
            };
            let side = dir.rot90() * (3.75 * scale);
            let corner = if i % 2 == 0 { q + side } else { q - side };
            if let Some((prev, tangent)) = last
                && dir.dot(tangent) > 0.94
            {
                line(p, prev, corner, STEEL, scale);
            }
            last = Some((corner, dir));
            let clamp = i == 0 || i == bays;
            let span = side * if clamp { 1.45 } else { 1.16 };
            line(
                p,
                q - span,
                q + span,
                DEEP,
                if clamp { 5. * scale } else { 3. * scale },
            );
            line(
                p,
                q - span,
                q + span,
                if clamp { FOIL } else { STEEL },
                1.45 * scale,
            );
        }
    }
    let lane = if hot { 2.5 } else { 1.65 };
    p.add(Shape::line(
        tube.clone(),
        Stroke::new(4. * scale, tint.gamma_multiply(0.22)),
    ));
    p.add(Shape::line(tube, Stroke::new(lane * scale, tint)));
    if let Some(t) = pulse
        && let Some((q, dir)) = along(path, t)
    {
        halo(p, q, 13. * scale, tint);
        line(p, q - dir * (9. * scale), q, tint, 3. * scale);
        line(p, q - dir * (5. * scale), q, FG, 2.4 * scale);
    }
}

pub(super) fn chevron(p: &Painter, tip: Pos2, dir: Vec2, size: f32, tint: Color32) {
    let tail = tip - dir * (8. * size);
    let side = dir.rot90() * (6.5 * size);
    let marks = [tail + side, tip, tail - side];
    p.add(Shape::line(marks.to_vec(), Stroke::new(5.5 * size, DEEP)));
    p.add(Shape::line(marks.to_vec(), Stroke::new(3. * size, tint)));
}
