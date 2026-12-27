//! Standalone SVG for reviews and printouts. Only static vector primitives and
//! escaped text are emitted, including when a label contains markup.
use super::{colors, xml};
use crate::{Arrows, Diagram, Kind, Node, geometry};
use std::fmt::Write;

type Point = [f32; 2];

#[derive(Clone, Copy)]
struct Bounds {
    min: Point,
    max: Point,
}

impl Bounds {
    fn new([x, y]: Point, w: f32, h: f32) -> Self {
        Self {
            min: [x - w / 2., y - h / 2.],
            max: [x + w / 2., y + h / 2.],
        }
    }
    fn add(&mut self, [x, y]: Point) {
        self.min[0] = self.min[0].min(x);
        self.min[1] = self.min[1].min(y);
        self.max[0] = self.max[0].max(x);
        self.max[1] = self.max[1].max(y);
    }
    fn overlaps(&self, other: &Self) -> bool {
        (0..2).all(|i| self.min[i] < other.max[i] + 5. && self.max[i] > other.min[i] - 5.)
    }
}

// Conservative advance estimates keep wrapping stable across system fonts
// without requiring platform-specific text metrics in the shared graph.
fn width(ch: char) -> f32 {
    match ch {
        'i' | 'l' | 'I' | '1' | ' ' | '.' | ',' | '!' | '|' => 0.38,
        'W' | 'M' | 'w' | 'm' | '%' | '@' => 0.97,
        'A'..='Z' => 0.78,
        a if a.is_ascii() => 0.62,
        _ => 1.06,
    }
}
fn wrap(text: &str, available: f32, size: f32, max: usize) -> Vec<String> {
    if max == 0 || text.trim().is_empty() {
        return vec![];
    }
    let limit = (available / size).max(1.);
    let mut lines = Vec::new();
    let mut current = String::new();
    let mut used = 0.;
    for word in text.split_whitespace() {
        let length = word.chars().map(width).sum::<f32>();
        if !current.is_empty() {
            if used + width(' ') + length > limit {
                lines.push(std::mem::take(&mut current));
                used = 0.;
            } else {
                current.push(' ');
                used += width(' ');
            }
        }
        for ch in word.chars() {
            if used + width(ch) > limit && !current.is_empty() {
                lines.push(std::mem::take(&mut current));
                used = 0.;
            }
            if lines.len() == max {
                let line = &mut lines[max - 1];
                line.pop();
                line.push('…');
                return lines;
            }
            current.push(ch);
            used += width(ch);
        }
    }
    lines.push(current);
    lines
}

fn text(out: &mut String, [x, y]: Point, s: &str, size: f32, bold: bool) {
    let (weight, ink) = if bold {
        ("600", "#173550")
    } else {
        ("400", "#405974")
    };
    let value = xml(s);
    writeln!(
        out,
        r#"<text x="{x:.2}" y="{y:.2}" font-size="{size}" font-weight="{weight}" fill="{ink}">{value}</text>"#).unwrap();
}

/// Shapes are expressed in local coordinates centered on the origin.
fn silhouette(out: &mut String, n: &Node) {
    let (x, y) = (n.w / 2., n.h / 2.);
    match n.kind {
        Kind::User if n.h < 54. => {}
        Kind::User => {
            let r = (x * 0.28).min(y * 0.24);
            let top = -y + 2. + r;
            let mid = top + r * 2.;
            let bottom = y - if n.stack.is_empty() { 24. } else { 37. };
            let waist = (mid + bottom) * 0.5;
            let arm = r * 1.85;
            let leg = r * 1.35;
            writeln!(
                out,
                r#"<circle cy="{top}" r="{r}"/><path d="M0 {} V{waist} M-{arm} {mid} H{arm} M-{leg} {bottom} L0 {waist} L{leg} {bottom}" fill="none" stroke-width="2.4"/>"#,
                top + r
            ).unwrap();
        }
        Kind::App | Kind::Ellipse => writeln!(out, r#"<ellipse rx="{x}" ry="{y}"/>"#).unwrap(),
        Kind::Decision => writeln!(out, r#"<path d="M0 -{y} L{x} 0 L0 {y} L-{x} 0 Z"/>"#).unwrap(),
        Kind::Database | Kind::Cache | Kind::Bucket | Kind::Wallet => {
            let r = (y * 0.22).min(14.);
            let h = y - r;
            writeln!(
                out,
                r#"<path d="M-{x} -{h} V{h} A{x} {r} 0 0 0 {x} {h} V-{h} Z"/><ellipse cy="-{h}" rx="{x}" ry="{r}"/>"#).unwrap();
            if n.kind == Kind::Cache {
                writeln!(
                    out,
                    r#"<path d="M-{x} {} a{x} {r} 0 0 0 {} 0" fill="none"/>"#,
                    h - r,
                    n.w
                )
                .unwrap();
            }
        }
        Kind::Cloud => {
            writeln!(
                out,
                r#"<path transform="scale({} {})" vector-effect="non-scaling-stroke" d="M-70 68 C-108 66 -112 -27 -65 -35 C-61 -100 8 -125 35 -69 C66 -84 84 -56 81 -24
                    C114 -2 102 70 68 74 C45 110 -12 100 -36 82 Q-60 91 -70 68 Z"/>"#,
                x / 100., y / 100.
            ).unwrap();
        }
        Kind::Worker
        | Kind::Server
        | Kind::Rectangle
        | Kind::Process
        | Kind::Success
        | Kind::Failure
        | Kind::Frame
        | Kind::Phase
        | Kind::Lifeline
        | Kind::Table => {
            writeln!(
                out,
                r#"<rect x="-{x}" y="-{y}" width="{}" height="{}" rx="4"/>"#,
                n.w, n.h
            )
            .unwrap();
            if n.kind == Kind::Worker {
                let dx = x - 8.;
                writeln!(out, r#"<path d="M-{dx} -{y} V{y} M{dx} -{y} V{y}"/>"#).unwrap();
            }
        }
        Kind::External | Kind::Gateway | Kind::Model => {
            let inner = x * 0.72;
            writeln!(
                out,
                r#"<path d="M-{inner} -{y} H{inner} L{x} 0 L{inner} {y} H-{inner} L-{x} 0 Z"/>"#
            )
            .unwrap();
        }
        Kind::Queue => {
            let offset = x * 0.70;
            writeln!(
                out,
                r#"<path d="M-{offset} -{y} H{x} L{offset} {y} H-{x} Z"/>"#
            )
            .unwrap();
        }
        Kind::Note => {
            let dx = x - 15.;
            let dy = -y + 15.;
            writeln!(
                out,
                r#"<path d="M-{x} -{y} H{dx} L{x} {dy} V{y} H-{x} Z M{dx} -{y} V{dy} H{x}"/>"#
            )
            .unwrap();
        }
        Kind::Text => {}
    };
}

fn node(out: &mut String, n: &Node) {
    let (ink, fill) = colors(n.color);
    let fill = if n.kind == Kind::Note && n.color == 0 {
        "#FFF5CE"
    } else {
        fill
    };
    writeln!(
        out,
        r#"<g id="node-{}" transform="translate({} {})">
<title>{}&#10;{}&#10;{}</title>
<g stroke="{ink}" stroke-width="1.75" fill="{fill}">"#,
        n.id,
        n.x,
        n.y,
        xml(&n.label),
        xml(&n.stack),
        xml(&n.note)
    )
    .unwrap();
    silhouette(out, n);
    out.push_str("</g>\n");
    let (w, h, y) = match n.kind {
        Kind::App | Kind::Ellipse | Kind::Cloud | Kind::External | Kind::Queue => {
            (n.w * 0.76, n.h * 0.62, 0.)
        }
        Kind::Decision => (n.w * 0.57, n.h * 0.48, 0.),
        Kind::Database | Kind::Cache => (n.w - 16., n.h * 0.59, n.h * 0.05),
        Kind::User if n.h >= 54. => (
            n.w,
            if n.stack.is_empty() { 18. } else { 32. },
            n.h * 0.5 - if n.stack.is_empty() { 10. } else { 16. },
        ),
        Kind::Worker => (n.w - 24., n.h - 10., 0.),
        _ => (n.w - 18., n.h - 14., 0.),
    };
    let large_title = n.label.chars().map(width).sum::<f32>() * 14. > w;
    let size = if w < 75. || large_title && !n.stack.is_empty() {
        12.
    } else {
        14.
    };
    let rows = ((h / (size + 1.)).floor() as usize).max(1);
    let title = wrap(
        &n.label,
        w,
        size,
        if n.kind == Kind::User { 1 } else { rows.min(2) },
    );
    let sub = if n.kind == Kind::Note {
        &n.note
    } else {
        &n.stack
    };
    let sub = wrap(sub, w, 12., rows.saturating_sub(title.len()));
    let count = title.len() + sub.len();
    let mut baseline = y + size * 0.35 - (count.saturating_sub(1) as f32) * (size + 1.) * 0.5;
    for (i, s) in title.iter().chain(&sub).enumerate() {
        let bold = i < title.len();
        text(out, [0., baseline], s, if bold { size } else { 12. }, bold);
        baseline += size + 1.;
    }
    out.push_str("</g>\n");
}

fn arrow(out: &mut String, tip: Point, prev: Point, ink: &str) {
    let angle = (tip[1] - prev[1]).atan2(tip[0] - prev[0]).to_degrees();
    writeln!(
        out,
        r#"<path transform="translate({} {}) rotate({angle})" fill="{ink}" d="M0 0 L-10 -4.8 L-8 0 L-10 4.8 Z"/>"#,
        tip[0], tip[1]
    ).unwrap();
}

fn along(points: &[Point], fraction: f32) -> Point {
    let len = |p: &[Point]| (p[1][0] - p[0][0]).hypot(p[1][1] - p[0][1]);
    let mut target = points.windows(2).map(len).sum::<f32>() * fraction;
    for p in points.windows(2) {
        let segment = len(p);
        if target <= segment && segment > 0. {
            let t = target / segment;
            return [
                p[0][0] + (p[1][0] - p[0][0]) * t,
                p[0][1] + (p[1][1] - p[0][1]) * t,
            ];
        }
        target -= segment;
    }
    points[0]
}

fn attach(endpoint: &mut Point, n: &Node) {
    // Actors have narrower bodies than their captions. Loose line anchors
    // have a hitbox in the editor but no visible outline on paper.
    if n.kind == Kind::Text && n.label.is_empty() && n.stack.is_empty() {
        *endpoint = [n.x, n.y];
    } else if n.kind == Kind::User && (endpoint[1] - n.y).abs() < n.h * 0.18 {
        let reach = (n.w * 0.14).min(n.h * 0.12) * 1.85 + 6.;
        endpoint[0] = n.x + (endpoint[0] - n.x).signum() * reach.min(n.w / 2.);
    }
}

/// Generate a self-contained, conventional vector diagram. Labels remain
/// selectable. Hover titles preserve the full text of implementation notes.
pub fn svg(d: &Diagram) -> String {
    let mut occupied: Vec<_> = d
        .nodes
        .iter()
        .map(|n| Bounds::new([n.x, n.y], n.w, n.h))
        .collect();
    let mut bounds = occupied
        .first()
        .copied()
        .unwrap_or(Bounds::new([0., 0.], 320., 180.));
    for rect in &occupied {
        bounds.add(rect.min);
        bounds.add(rect.max)
    }
    let mut body = String::new();
    let mut labels = String::new();
    for edge in &d.links {
        let mut points = geometry::path(d, edge);
        if points.len() < 2 {
            continue;
        }
        if let (Some(from), Some(to)) = (d.node(edge.from), d.node(edge.to)) {
            attach(&mut points[0], from);
            let end = points.len() - 1;
            attach(&mut points[end], to);
        }
        let (ink, _) = colors(edge.color);
        writeln!(
            body,
            r#"<g id="link-{}"><title>{}&#10;{}</title>"#,
            edge.id,
            xml(&edge.label),
            xml(&edge.note)
        )
        .unwrap();
        write!(
            body,
            r#"<polyline stroke="{ink}" stroke-width="1.8" fill="none" points=""#
        )
        .unwrap();
        for &[x, y] in &points {
            bounds.add([x, y]);
            write!(body, "{x:.2},{y:.2} ").unwrap()
        }
        body.push_str("\"/>\n");
        let end = points.len() - 1;
        if edge.arrows != Arrows::None {
            arrow(&mut body, points[end], points[end - 1], ink)
        }
        if edge.arrows == Arrows::Both {
            arrow(&mut body, points[0], points[1], ink)
        }
        body.push_str("</g>\n");
        let lines = wrap(&edge.label, 185., 12., 3);
        if lines.is_empty() {
            continue;
        }
        let w = lines
            .iter()
            .map(|s| s.chars().map(width).sum::<f32>() * 12.)
            .fold(0., f32::max)
            + 12.;
        let h = lines.len() as f32 * 14. + 6.;
        let p = [0.5, 0.38, 0.62, 0.25, 0.75].map(|f| along(&points, f));
        let [x, y] = p
            .into_iter()
            .find(|&at| !occupied.iter().any(|b| b.overlaps(&Bounds::new(at, w, h))))
            .unwrap_or(p[0]);
        let box_ = Bounds::new([x, y], w, h);
        bounds.add(box_.min);
        bounds.add(box_.max);
        occupied.push(box_);
        writeln!(
            labels,
            r#"<g><title>{}&#10;{}</title><rect x="{}" y="{}" width="{w}" height="{h}" rx="3" fill="white"/>"#,
            xml(&edge.label),xml(&edge.note),box_.min[0],box_.min[1]
        ).unwrap();
        for (i, line) in lines.iter().enumerate() {
            text(
                &mut labels,
                [x, box_.min[1] + 14. + i as f32 * 14.],
                line,
                12.,
                false,
            )
        }
        labels.push_str("</g>\n");
    }
    body.push_str(&labels);
    for n in &d.nodes {
        node(&mut body, n)
    }
    let x = bounds.min[0].floor() - 24.;
    let y = bounds.min[1].floor() - 24.;
    let w = bounds.max[0].ceil() - x + 24.;
    let h = bounds.max[1].ceil() - y + 24.;
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="{x} {y} {w} {h}" width="{w}" height="{h}" role="img">
<title>{}</title>
<rect x="{x}" y="{y}" width="{w}" height="{h}" fill="white"/>
<g font-family="DejaVu Sans,Arial,sans-serif" text-anchor="middle" stroke-linejoin="round" stroke-linecap="round">
{body}</g>
</svg>
"#,
        xml(&d.name)
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Link, Route};
    use roxmltree::Document;

    #[test]
    fn all_kinds_render_as_inert_text_and_primitives() {
        let mut d = Diagram::new("<script/>");
        for (i, kind) in Kind::ALL.into_iter().enumerate() {
            let mut n = Node::new(kind, (i as f32) * 250. - 100., -40.);
            n.label = "</text><image href=\"data:\"/>".into();
            n.note = "Unicode ✓ & <policy>\n\u{000b}".into();
            d.nodes.push(n);
        }
        let source = svg(&d);
        let doc = Document::parse(&source).unwrap();
        let count = doc
            .descendants()
            .filter(|n| n.attribute("id").is_some_and(|v| v.starts_with("node-")))
            .count();
        assert_eq!(count, d.nodes.len());
        assert!(!source.contains("<script") && !source.contains("<image"));
        assert!(source.contains("Unicode ✓ &amp; &lt;policy&gt;"));
    }

    #[test]
    fn routes_and_both_arrowheads_fit_even_beyond_the_nodes() {
        let mut d = Diagram::new("Bent");
        d.nodes = vec![
            Node::new(Kind::Server, 0., 0.),
            Node::new(Kind::Database, 400., 0.),
        ];
        let mut edge = Link::new(d.nodes[0].id, d.nodes[1].id);
        edge.route = Route::Curve;
        edge.bend = Some([200., -600.]);
        edge.arrows = Arrows::Both;
        edge.label = "Read".into();
        edge.note = "Expected <100 ms".into();
        d.links.push(edge);
        let source = svg(&d);
        let doc = Document::parse(&source).unwrap();
        let view: Vec<f32> = doc
            .root_element()
            .attribute("viewBox")
            .unwrap()
            .split_whitespace()
            .map(|v| v.parse().unwrap())
            .collect();
        assert!(
            view[0] < -79.
                && view[1] < -600.
                && view[0] + view[2] > 464.
                && view[1] + view[3] > 55.
        );
        assert_eq!(source.matches("rotate(").count(), 2);
        assert!(source.contains(">Read</text>"));
        assert!(source.contains("Expected &lt;100 ms"));
    }
}
