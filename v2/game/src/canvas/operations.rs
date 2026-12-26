//! A lock means “read only”. A beacon beside it means that the fleet is
//! actually working on this particular part of the drawing.
use super::*;
use station::fleet::{Phase, Run};

/// Clip the stage signal to the left rim of the lock caption. The icon and
/// type stay readable, even for the compact lock-only badges at low zoom.
fn beacon(p: &Painter, tag: Rect, stage: Phase) {
    let q = tag.left_center() + vec2(0.75, 0.);
    match stage {
        Phase::Review => {
            let diamond = [Vec2::UP, Vec2::RIGHT, Vec2::DOWN, Vec2::LEFT];
            p.add(Shape::convex_polygon(
                diamond.map(|v| q + v * 3.8).to_vec(),
                AMBER,
                Stroke::new(1.0_f32, DEEP),
            ));
        }
        Phase::Planning => line(p, q - vec2(0., 4.), q + vec2(0., 4.), BLUE, 2.5),
        Phase::Building => {
            for side in [1., -1.] {
                let offset = vec2(0., side);
                line(p, q + offset, q + offset * 5., MINT, 2.5);
            }
        }
        _ => {}
    }
}

/// A small survey or welding drone. Both tools sweep back and forth, never
/// implying a percentage complete. Keep its full orbit inside the reserved box.
fn drone(p: &Painter, q: Pos2, stage: Phase, s: f32, time: f32) {
    let (sweep, lift) = (time * 1.42).sin_cos();
    let c = q + vec2(9. * sweep, -18. + lift * 2.) * s;
    let at = |x, y| c + vec2(x, y) * s;
    let lens = at(0., 3.);
    let tint = if stage == Phase::Building {
        let weld = q + vec2(4. * (time * 2.).sin(), 0.) * s;
        let flare = 0.6 + 0.4 * (time * 9.).sin();
        line(p, lens, weld, MINT.gamma_multiply(0.23), 3.5 * s);
        line(p, lens, weld, MINT, s);
        p.circle_filled(weld, (2. + 1.5 * flare) * s, MINT.gamma_multiply(0.32));
        p.circle_filled(weld, 1.4 * s, FG);
        for dir in [vec2(0.9, -0.4), vec2(-0.8, -0.6)] {
            let spark = dir * s * (3. + flare * 4.);
            line(
                p,
                weld + spark * 0.5,
                weld + spark,
                AMBER.gamma_multiply(flare),
                s,
            );
        }
        MINT
    } else {
        let radius = vec2(17. * s, 0.);
        let focus = q + radius * (time * 2.).sin() * 0.72;
        let spread = radius * 0.26;
        p.add(Shape::convex_polygon(
            vec![lens, q + radius, q - radius],
            BLUE.gamma_multiply(0.11),
            Stroke::NONE,
        ));
        p.add(Shape::convex_polygon(
            vec![lens, focus + spread, focus - spread],
            BLUE.gamma_multiply(0.36),
            Stroke::NONE,
        ));
        line(p, q - radius, q + radius, BLUE.gamma_multiply(0.55), s);
        line(p, focus - spread, focus + spread, BLUE, 2. * s);
        BLUE
    };

    // A lit upper deck, shaded belly and a pair of maneuvering jets.
    let hull = [
        (-7., 0.),
        (-4., -4.),
        (4., -4.),
        (7., 0.),
        (4., 4.),
        (-4., 4.),
    ];
    p.add(Shape::convex_polygon(
        hull.map(|(x, y)| at(x, y)).to_vec(),
        LINE,
        Stroke::new(1.0_f32, DEEP),
    ));
    p.add(Shape::convex_polygon(
        vec![at(-6., 0.), at(-3., -3.), at(3., -3.), at(6., 0.)],
        MUTED,
        Stroke::NONE,
    ));
    line(p, at(-2., -3.), at(2., -3.), FG, s);
    for x in [-8., 8.] {
        line(p, at(x, -2.), at(x, 3.), LINE, 4. * s);
        line(p, at(x, -2.), at(x, 0.), MUTED, 2. * s);
        line(p, at(x, 3.), at(x, 5. + lift), tint, 1.5 * s);
    }
    p.circle(lens, 2.2 * s, tint, Stroke::new(s, DEEP));
}

struct Site {
    run: Key,
    stage: Phase,
    bounds: Rect,
    link: bool,
}

impl View {
    /// Call immediately after draw. The cached caption rectangles are in
    /// screen coordinates and include the actual lock glyph and text metrics.
    pub fn operations(&self, p: &Painter, d: &Diagram, runs: &[Run], time: f32) {
        let scopes: HashMap<_, _> = runs
            .iter()
            .filter(|r| r.phase.active() && r.brief.diagram.id == d.id)
            .flat_map(|r| r.brief.diagram.ids().map(move |id| (id, (r.id, r.phase))))
            .collect();
        if scopes.is_empty() {
            return;
        }

        let projection = self.cache.0.borrow();
        let clip = p.clip_rect().intersect(self.area);
        let locked: HashMap<_, _> = d
            .nodes
            .iter()
            .filter(|n| d.locked || n.locked)
            .map(|n| (n.id, Some(self.rect(n))))
            .chain(
                d.links
                    .iter()
                    .filter(|e| d.locked || e.locked)
                    .map(|e| (e.id, None)),
            )
            .collect();
        let p = p.with_clip_rect(clip);
        let mut sites = Vec::new();
        for &(id, tag) in &projection.tags {
            let (Some(&(run, stage)), Some(&body)) = (scopes.get(&id), locked.get(&id)) else {
                continue;
            };
            if !clip.intersects(tag)
                || projection
                    .preview
                    .is_some_and(|r| r.intersects(tag.expand(4.)))
            {
                continue;
            }
            beacon(&p, tag, stage);
            if self.motion && !self.flat && self.scale >= 0.4 && stage != Phase::Review {
                sites.push(Site {
                    run,
                    stage,
                    bounds: body.unwrap_or(tag),
                    link: body.is_none(),
                });
            }
        }
        if sites.is_empty() {
            return;
        }

        // One work site per assignment, three at most across the viewport.
        // Limit collision searches even on very dense, fully locked pages.
        sites.sort_by_key(|site| {
            (
                site.stage != Phase::Building,
                site.link,
                site.bounds.center().distance_sq(clip.center()) as u32,
            )
        });
        let mut occupied: Vec<_> = d
            .nodes
            .iter()
            .map(|n| self.rect(n).expand(8.))
            .chain(projection.tags.iter().map(|(_, r)| r.expand(3.)))
            .chain(projection.preview.map(|r| r.expand(4.)))
            .collect();
        let s = self.scale.sqrt().clamp(0.8, 1.35);
        let mut shown = Vec::new();
        let mut attempts = 0;
        for site in sites {
            if shown.len() == 3 || attempts == 18 {
                break;
            }
            if shown.contains(&site.run) {
                continue;
            }
            attempts += 1;
            let shoulder = (site.bounds.width() * 0.34).min(40. * s);
            let offsets = if site.link {
                [0., shoulder, -shoulder]
            } else {
                [shoulder, -shoulder, 0.]
            };
            for dx in offsets {
                let q = site.bounds.center_top() + vec2(dx, -9. - 4. * s);
                let frame = Rect::from_center_size(q - vec2(0., 12.) * s, vec2(46., 32.) * s);
                if !clip.contains_rect(frame)
                    || occupied.iter().any(|r| r.intersects(frame))
                    || projection
                        .paths
                        .iter()
                        .any(|path| crosses(frame.expand(9. * s), path))
                {
                    continue;
                }
                drone(&p, q, site.stage, s, time + shown.len() as f32 * 1.7);
                shown.push(site.run);
                occupied.push(frame.expand(8.));
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use station::{Provider, fleet::Brief};

    fn run(d: &Diagram, phase: Phase) -> Run {
        Run {
            id: Key::now_v7(),
            phase,
            provider: Provider::Codex,
            brief: Brief {
                project_id: Key::now_v7(),
                project: String::new(),
                revision: 1,
                selection: vec![],
                diagram: d.clone(),
                context: vec![],
            },
            instruction: String::new(),
            documents: None,
            progress: String::new(),
            files: vec![],
            baseline: None,
            approved_at: None,
            created_at: String::new(),
            directory: None,
            preview: None,
        }
    }

    fn frame(view: &View, d: &Diagram, runs: &[Run], time: f32) -> Vec<Shape> {
        let ctx = Context::default();
        let output = ctx.run(RawInput::default(), |ctx| {
            view.operations(&ctx.debug_painter(), d, runs, time);
        });
        output.shapes.into_iter().map(|s| s.shape).collect()
    }

    fn scene() -> (View, Diagram) {
        let view = View {
            area: Rect::from_min_size(Pos2::ZERO, vec2(520., 380.)),
            ..View::default()
        };
        let mut d = Diagram::new("Production");
        d.nodes.push(Node::new(Kind::Server, 0., 0.));
        d.locked = true;
        let tag = Rect::from_center_size(pos2(260., 270.), vec2(72., 24.));
        view.projection(&d).tags.push((d.nodes[0].id, tag));
        (view, d)
    }

    #[test]
    fn locks_alone_and_runs_elsewhere_have_no_effect() {
        let (view, mut d) = scene();
        let mut job = run(&d, Phase::Complete);
        assert!(frame(&view, &d, &[], 0.).is_empty());
        for phase in [Phase::Complete, Phase::Failed, Phase::Cancelled] {
            job.phase = phase;
            assert!(frame(&view, &d, std::slice::from_ref(&job), 0.).is_empty());
        }
        job.phase = Phase::Review;
        d.locked = false;
        assert!(frame(&view, &d, std::slice::from_ref(&job), 0.).is_empty());
        d.locked = true;
        d.id = Key::now_v7();
        assert!(frame(&view, &d, &[job], 0.).is_empty());
    }

    #[test]
    fn only_the_submitted_selection_gets_a_pending_signal() {
        let (view, mut d) = scene();
        let mut job = run(&d, Phase::Review);
        job.brief.selection = vec![d.nodes[0].id];
        d.nodes.push(Node::new(Kind::User, -180., 0.));
        let added = Rect::from_center_size(pos2(80., 265.), vec2(80., 20.));
        let name = Rect::from_center_size(pos2(260., 270.), vec2(72., 24.));
        view.projection(&d).tags = vec![(d.nodes[0].id, name), (d.nodes[1].id, added)];
        let signals = frame(&view, &d, std::slice::from_ref(&job), 0.);
        assert_eq!(signals.len(), 1);
        assert!(
            signals[0]
                .visual_bounding_rect()
                .contains(name.left_center())
        );
        assert_eq!(signals, frame(&view, &d, std::slice::from_ref(&job), 3.));
        view.cache.0.borrow_mut().preview = Some(name);
        assert!(frame(&view, &d, &[job], 0.).is_empty());
    }

    #[test]
    fn reduced_motion_flat_mode_and_overviews_retain_only_the_beacons() {
        for stage in [Phase::Planning, Phase::Building] {
            let (mut view, d) = scene();
            let jobs = [run(&d, stage)];
            let active = frame(&view, &d, &jobs, 0.);
            assert_ne!(active, frame(&view, &d, &jobs, 1.));
            view.motion = false;
            let still = frame(&view, &d, &jobs, 0.);
            assert!(!still.is_empty() && active.starts_with(&still));
            assert_eq!(still, frame(&view, &d, &jobs, 1.));
            view.motion = true;
            view.flat = true;
            assert_eq!(still, frame(&view, &d, &jobs, 2.));
            view.flat = false;
            view.scale = 0.25;
            assert_eq!(still, frame(&view, &d, &jobs, 3.));
        }
    }

    #[test]
    fn a_busy_shoulder_remains_reserved_for_routes_and_note_previews() {
        let (view, d) = scene();
        let jobs = [run(&d, Phase::Planning)];
        let q = view.rect(&d.nodes[0]).center_top() - vec2(0., 20.);
        let band = Rect::from_center_size(q, vec2(200., 14.));
        view.cache.0.borrow_mut().preview = Some(band);
        let signal = frame(&view, &d, &jobs, 0.);
        assert_eq!(signal.len(), 1);
        view.cache.0.borrow_mut().preview = None;
        view.cache
            .0
            .borrow_mut()
            .paths
            .push(vec![band.left_center(), band.right_center()]);
        assert_eq!(signal, frame(&view, &d, &jobs, 1.));
        view.cache.0.borrow_mut().paths.clear();
        assert!(frame(&view, &d, &jobs, 1.).len() > signal.len());
    }

    #[test]
    fn a_link_can_host_a_drone_without_locking_its_endpoints() {
        let (view, mut d) = scene();
        d.locked = false;
        d.nodes[0].x = -160.;
        d.nodes.push(Node::new(Kind::Server, 160., 0.));
        let mut edge = Link::new(d.nodes[0].id, d.nodes[1].id);
        edge.locked = true;
        let id = edge.id;
        d.links.push(edge);
        let tag = Rect::from_center_size(pos2(260., 170.), vec2(72., 24.));
        view.projection(&d).tags = vec![(id, tag)];
        let mut job = run(&d, Phase::Building);
        job.brief.selection = vec![id];
        job.brief.diagram.nodes.clear();
        let jobs = [job];
        assert_ne!(frame(&view, &d, &jobs, 0.), frame(&view, &d, &jobs, 1.));
        d.links[0].locked = false;
        assert!(frame(&view, &d, &jobs, 0.).is_empty());
    }

    #[test]
    fn one_drone_per_run_and_three_per_viewport() {
        let (mut view, mut d) = scene();
        view.area = Rect::from_min_size(Pos2::ZERO, vec2(1000., 500.));
        d.nodes = [-360., -120., 120., 360.]
            .map(|x| Node::new(Kind::Server, x, 0.))
            .to_vec();
        view.projection(&d).tags = d
            .nodes
            .iter()
            .map(|n| {
                let pos = view.rect(n).center_bottom() + vec2(0., 18.);
                (n.id, Rect::from_center_size(pos, vec2(72., 24.)))
            })
            .collect();
        let page = run(&d, Phase::Planning);
        let individual: Vec<_> = d
            .nodes
            .iter()
            .map(|n| {
                let mut job = run(&d, Phase::Planning);
                job.brief.diagram.nodes.retain(|item| item.id == n.id);
                job
            })
            .collect();
        let one = frame(&view, &d, &individual[..1], 0.).len() - 1;
        assert!(one > 0);
        assert_eq!(frame(&view, &d, &[page], 0.).len(), 4 + one);
        assert_eq!(frame(&view, &d, &individual, 0.).len(), 4 + 3 * one);
    }
}
