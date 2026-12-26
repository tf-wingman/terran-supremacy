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

impl View {
    /// Call immediately after draw. The cached caption rectangles are in
    /// screen coordinates and include the actual lock glyph and text metrics.
    pub fn operations(&self, p: &Painter, d: &Diagram, runs: &[Run], _time: f32) {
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
        for &(id, tag) in &projection.tags {
            let Some(&(_, stage)) = scopes.get(&id) else {
                continue;
            };
            if !locked.contains_key(&id)
                || !clip.intersects(tag)
                || projection
                    .preview
                    .is_some_and(|r| r.intersects(tag.expand(4.)))
            {
                continue;
            }
            beacon(&p, tag, stage);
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
}
