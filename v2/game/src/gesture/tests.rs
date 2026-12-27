use super::*;
use bevy_egui::egui::{
    CentralPanel, Context, Event as Input, Frame, Modifiers, MouseWheelUnit,
    PointerButton::{Middle, Primary, Secondary},
    RawInput, Shape, vec2,
};
use station::{Library, Link, Node, Port, Project};

struct Canvas {
    ctx: Context,
    input: Gesture,
    tool: Tool,
    view: View,
    book: Book,
    modifiers: Modifiers,
    preview: Option<Vec<Pos2>>,
    blocked: bool,
}

impl Canvas {
    fn new() -> Self {
        let mut project = Project::new("Test");
        project.diagrams[0].nodes = vec![
            Node::new(Kind::User, -240., 0.),
            Node::new(Kind::Server, 0., 0.),
            Node::new(Kind::Database, 240., 0.),
        ];
        let mut canvas = Self {
            ctx: Context::default(),
            input: Gesture::default(),
            tool: Tool::Select,
            view: View {
                area: Rect::from_min_size(Pos2::ZERO, vec2(900., 600.)),
                snap: false,
                ..Default::default()
            },
            book: Book::new(Library {
                revision: 0,
                projects: vec![project],
            }),
            modifiers: Modifiers::default(),
            preview: None,
            blocked: false,
        };
        canvas.frame(vec![]); // register the widget before the first pointer event
        canvas
    }

    fn frame(&mut self, events: Vec<Input>) -> Vec<Event> {
        let raw = RawInput {
            screen_rect: Some(self.view.area),
            modifiers: self.modifiers,
            events,
            ..Default::default()
        };
        let mut out = vec![];
        let output = self.ctx.run(raw, |ctx| {
            CentralPanel::default().frame(Frame::NONE).show(ctx, |ui| {
                out.extend(self.input.frame_masked(
                    ui,
                    &mut self.view,
                    &mut self.book,
                    &mut self.tool,
                    self.blocked,
                ));
            });
        });
        self.preview = output.shapes.into_iter().find_map(|s| match s.shape {
            Shape::Path(path) if !path.closed => Some(path.points),
            _ => None,
        });
        out
    }

    fn rect(&self, index: usize) -> Rect {
        self.view.rect(&self.book.page().nodes[index])
    }

    fn id(&self, index: usize) -> Id {
        self.book.page().nodes[index].id
    }

    fn route(&self, index: usize) -> Vec<Pos2> {
        self.view
            .route(self.book.page(), &self.book.page().links[index])
    }

    fn button(&mut self, pos: Pos2, button: PointerButton, pressed: bool) -> Vec<Event> {
        self.frame(vec![
            Input::PointerMoved(pos),
            Input::PointerButton {
                pos,
                button,
                pressed,
                modifiers: self.modifiers,
            },
        ])
    }

    fn click(&mut self, p: Pos2) -> Vec<Event> {
        self.button(p, Primary, true);
        self.button(p, Primary, false)
    }

    fn drag(&mut self, from: Pos2, to: Pos2) -> Vec<Event> {
        self.button(from, Primary, true);
        let mut out = self.frame(vec![Input::PointerMoved(to)]);
        out.extend(self.button(to, Primary, false));
        out
    }
}

#[test]
fn linked_ships_open_their_detail_even_on_locked_maps() {
    let mut c = Canvas::new();
    let page = station::Diagram::new("Detail");
    let id = page.id;
    c.book.data.projects[0].diagrams.push(page);
    c.book.page_mut().nodes[0].detail = Some(id);
    c.book.page_mut().locked = true;
    let point = c.rect(0).center();
    assert_eq!(c.click(point), [Event::Selected]);
    assert_eq!(c.click(point), [Event::Detail(id)]);
}

#[test]
fn drag_uses_total_distance_and_commits_once() {
    let mut c = Canvas::new();
    c.view.scale = 1.5;
    let original = c.book.page().clone();
    let a = c.rect(0).center();
    c.button(a, Primary, true);
    for step in [9., 21., 48.] {
        c.frame(vec![Input::PointerMoved(a + vec2(step, 0.))]);
        assert!(c.input.active());
        assert_eq!(c.book.serial, 0);
    }
    assert_eq!(c.button(a + vec2(54., 6.), Primary, false), [Event::Moved]);
    assert!(!c.input.active());
    assert_eq!(c.book.serial, 1);
    assert_eq!(c.rect(0).center(), a + vec2(54., 6.));
    c.book.undo(false).unwrap();
    assert_eq!(c.book.page(), &original);
    assert!(!c.book.can_undo());
}

#[test]
fn escape_rolls_back_live_edit_and_selection() {
    let mut c = Canvas::new();
    let a = c.rect(0).center();
    c.book.select(c.id(2), false);
    c.button(a, Primary, true);
    c.frame(vec![Input::PointerMoved(a + vec2(25., 16.))]);
    assert_ne!(c.rect(0).center(), a);
    c.frame(vec![Input::Key {
        key: Key::Escape,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::default(),
    }]);
    c.button(a + vec2(25., 16.), Primary, false);
    assert_eq!(c.rect(0).center(), a);
    assert_eq!(c.book.single(), Some(c.id(2)));
    assert_eq!(c.book.serial, 0);
}

#[test]
fn additive_marquee_and_context_preserve_group_selection() {
    let mut c = Canvas::new();
    c.click(c.rect(2).center());
    c.modifiers = Modifiers::SHIFT;
    c.drag(
        c.rect(0).min - Vec2::splat(18.),
        c.rect(1).max + Vec2::splat(18.),
    );
    assert_eq!(c.book.selection, [c.id(2), c.id(0), c.id(1)]);
    c.click(c.rect(0).center());
    c.modifiers = Modifiers::default();
    let p = c.rect(1).center();
    c.button(p, Secondary, true);
    assert_eq!(c.button(p, Secondary, false), [Event::Context(p)]);
    assert_eq!(c.book.selection, [c.id(2), c.id(1)]);
    c.drag(p, p + vec2(25., -60.));
    assert_eq!(c.book.page().nodes[2].y, -60.);
    assert_eq!(c.book.page().nodes[0].y, 0.);
}

#[test]
fn click_place_snap_and_double_click_rename() {
    let mut c = Canvas::new();
    c.tool = Tool::Place(Kind::Text);
    c.view.snap = true;
    assert_eq!(c.click(c.view.at(pos2(49., -158.))), [Event::Placed]);
    assert_eq!(c.tool, Tool::Select);
    assert_eq!(c.rect(3).center(), c.view.at(pos2(48., -160.)));
    let mut c = Canvas::new();
    let p = c.rect(0).center();
    assert_eq!(c.click(p), [Event::Selected]);
    assert_eq!(c.click(p), [Event::Rename(c.id(0))]);
}

#[test]
fn click_pair_and_drag_both_create_one_connector() {
    let mut c = Canvas::new();
    c.tool = Tool::Connect;
    c.click(c.rect(0).center());
    assert_eq!(c.click(c.rect(1).center()), [Event::Connected]);
    assert_eq!(c.tool, Tool::Select);
    c.tool = Tool::Connect;
    assert_eq!(
        c.drag(c.rect(1).center(), c.rect(2).center()),
        [Event::Connected]
    );
    assert_eq!(c.book.serial, 2);
    assert_eq!(c.book.page().links[1].to, c.id(2));
    for edge in &c.book.page().links {
        assert_eq!((edge.from_port, edge.to_port), (None, None));
    }
    c.book.undo(false).unwrap();
    assert_eq!(c.book.page().links.len(), 1);
}

#[test]
fn middle_pan_and_wheel_zoom_preserve_scene_under_pointer() {
    let mut c = Canvas::new();
    let p = c.rect(0).center();
    let q = p + vec2(35., 65.);
    c.button(p, Middle, true);
    c.frame(vec![Input::PointerMoved(q)]);
    c.button(q, Middle, false);
    assert_eq!(c.rect(0).center(), q);
    c.frame(vec![Input::MouseWheel {
        unit: MouseWheelUnit::Point,
        delta: vec2(0., 50.),
        modifiers: Modifiers::default(),
    }]);
    assert!(c.view.scale > 1.);
    assert!(c.rect(0).center().distance(q) < 0.01);
    assert_eq!(c.book.serial, 0);
}

fn wheel(points: f32) -> Input {
    Input::MouseWheel {
        unit: MouseWheelUnit::Point,
        delta: vec2(0., points),
        modifiers: Modifiers::NONE,
    }
}

#[test]
fn wheel_eases_at_the_original_anchor_then_stops() {
    let mut c = Canvas::new();
    let p = c.rect(0).center();
    let target = (236_f32 * 0.0018).exp();
    c.frame(vec![Input::PointerMoved(p), wheel(236.)]);
    assert!(1. < c.view.scale && c.view.scale < target);
    for _ in 0..18 {
        c.frame(vec![Input::PointerMoved(pos2(500., 100.))]);
        assert!(c.rect(0).center().distance(p) < 0.001);
    }
    assert!((c.view.scale - target).abs() < 0.0001);
    assert!(c.input.wheel.is_none());
    assert_eq!(c.book.serial, 0);
}

#[test]
fn pinch_and_reduced_motion_zoom_immediately() {
    let mut c = Canvas::new();
    let p = c.rect(0).center();
    c.frame(vec![Input::PointerMoved(p), wheel(120.)]);
    let scale = c.view.scale;
    c.frame(vec![Input::Zoom(1.2)]);
    assert_eq!(c.view.scale, scale * 1.2);
    c.frame(vec![]);
    assert_eq!(c.view.scale, scale * 1.2);
    c.view.motion = false;
    c.frame(vec![wheel(-120.)]);
    assert_eq!(c.view.scale, scale * 1.2 * (-120_f32 * 0.0018).exp());
    assert!(c.rect(0).center().distance(p) < 0.001);
    assert!(c.input.wheel.is_none());
}

#[test]
fn two_finger_pinch_uses_the_midpoint_without_moving_the_first_fingers_node() {
    use bevy_egui::egui::{TouchDeviceId, TouchId, TouchPhase::*};
    let touch = |id, pos, phase| Input::Touch {
        device_id: TouchDeviceId(0),
        id: TouchId(id),
        phase,
        pos,
        force: None,
    };
    let button = |pos, pressed| Input::PointerButton {
        pos,
        button: Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    let mut c = Canvas::new();
    let original = c.book.page().clone();
    let a = c.rect(0).center();
    let b = a + vec2(120., 0.);
    let middle = a.lerp(b, 0.5);
    let target = c.view.world(middle);
    c.frame(vec![
        touch(1, a, Start),
        Input::PointerMoved(a),
        button(a, true),
    ]);
    c.frame(vec![touch(2, b, Start)]);
    let a = a - vec2(30., 0.);
    let b = b + vec2(30., 0.);
    c.frame(vec![
        touch(1, a, Move),
        Input::PointerMoved(a),
        touch(2, b, Move),
    ]);
    assert_eq!(c.view.scale, 1.5);
    assert_eq!(c.view.world(middle), target);
    c.frame(vec![touch(2, b, End)]);
    let events = c.frame(vec![touch(1, a, End), button(a, false), Input::PointerGone]);
    assert!(events.is_empty());
    assert!(!c.input.active());
    assert_eq!(c.book.page(), &original);
    assert_eq!(c.book.serial, 0);
}

#[test]
fn wheel_momentum_cannot_cross_a_dialog_or_an_edit() {
    let mut c = Canvas::new();
    let p = c.rect(0).center();
    c.frame(vec![Input::PointerMoved(p), wheel(120.)]);
    let scale = c.view.scale;
    let _ = c.ctx.run(
        RawInput {
            events: vec![wheel(240.)],
            ..Default::default()
        },
        |_| {}, // A modal now owns the pointer, so the canvas does not run.
    );
    c.frame(vec![]);
    assert_eq!(c.view.scale, scale);
    c.frame(vec![wheel(120.)]);
    let scale = c.view.scale;
    let start = c.rect(0).right_center();
    let end = c.rect(1).left_center();
    c.button(start, Primary, true);
    c.frame(vec![Input::PointerMoved(end), wheel(-120.)]);
    assert_eq!(c.button(end, Primary, false), [Event::Connected]);
    c.frame(vec![]);
    assert_eq!(c.view.scale, scale);
}

#[test]
fn hud_blocks_clicks_wheel_and_drops_but_allows_crossing() {
    let mut c = Canvas::new();
    let source = c.rect(0).center();
    let panel = c.rect(1).center();
    let original = c.book.page().clone();
    c.blocked = true;
    assert!(c.click(panel).is_empty());
    c.frame(vec![wheel(120.)]);
    c.blocked = false;
    c.frame(vec![Input::PointerMoved(source)]);
    assert_eq!(c.view.scale, 1.);
    for drop_on_panel in [true, false] {
        c.blocked = false;
        let offset = source + vec2(30., 0.);
        c.button(source, Primary, true);
        c.frame(vec![Input::PointerMoved(offset)]);
        c.blocked = true;
        c.frame(vec![Input::PointerMoved(panel)]);
        assert!(c.input.active());
        assert_eq!(c.rect(0).center(), offset);
        c.blocked = drop_on_panel;
        if drop_on_panel {
            assert!(c.button(panel, Primary, false).is_empty());
            assert_eq!(c.book.page(), &original);
            assert_eq!(c.book.serial, 0);
        } else {
            let end = panel + vec2(140., 60.);
            assert_eq!(c.button(end, Primary, false), [Event::Moved]);
            assert_eq!(c.rect(0).center(), end);
        }
        assert!(!c.input.active());
    }
}

#[test]
fn drags_from_the_hud_neither_pan_nor_grab_nodes_behind_it() {
    let mut c = Canvas::new();
    let start = c.rect(1).center();
    let end = start + vec2(0., 60.);
    for button in [Primary, Secondary, Middle] {
        c.blocked = true;
        c.button(start, button, true);
        c.blocked = false;
        c.frame(vec![Input::PointerMoved(end)]);
        assert!(!c.input.active());
        assert!(c.button(end, button, false).is_empty());
    }
    assert_eq!(c.view.center, Pos2::ZERO);
    assert_eq!(c.book.serial, 0);
    assert_eq!(c.click(start), [Event::Selected]);
}

#[test]
fn right_drag_pans_over_ports_without_losing_a_pending_connection() {
    let mut c = Canvas::new();
    c.tool = Tool::Connect;
    c.click(c.rect(0).right_center());
    let p = c.rect(1).left_center();
    let q = p + vec2(-38., 52.);
    c.button(p, Secondary, true);
    assert!(c.frame(vec![Input::PointerMoved(q)]).is_empty());
    assert!(c.button(q, Secondary, false).is_empty());
    assert_eq!(c.rect(1).left_center(), q);
    assert_eq!(c.book.single(), Some(c.id(0)));
    assert_eq!(c.book.serial, 0);
    assert_eq!(c.click(q), [Event::Connected]);
    assert_eq!(c.book.page().links[0].to_port, Some(Port::Left));
    c.button(q, Secondary, true);
    assert_eq!(c.button(q, Secondary, false), [Event::Context(q)]);
}

#[test]
fn locked_node_and_diagram_remain_selectable_but_unchanged() {
    let mut c = Canvas::new();
    c.book.page_mut().nodes[0].locked = true;
    let p = c.rect(0).center();
    assert!(matches!(
        c.drag(p, p + vec2(50., 20.)).as_slice(),
        [Event::Error(_)]
    ));
    assert_eq!(c.rect(0).center(), p);
    c.book.page_mut().locked = true;
    c.click(p);
    assert_eq!(c.book.single(), Some(c.id(0)));
    c.tool = Tool::Place(Kind::Cloud);
    assert!(matches!(
        c.click(pos2(100., 100.)).as_slice(),
        [Event::Error(_)]
    ));
    assert_eq!(c.book.serial, 0);
}

#[test]
fn side_port_starts_connection_with_select_tool() {
    let mut c = Canvas::new();
    let original = c.rect(0);
    assert_eq!(
        c.drag(original.right_center(), c.rect(1).left_center()),
        [Event::Connected]
    );
    assert_eq!(c.rect(0), original);
    assert_eq!(c.book.page().links[0].from, c.id(0));
    assert_eq!(c.book.page().links[0].to, c.id(1));
    assert_eq!(c.book.page().links[0].from_port, Some(Port::Right));
    assert_eq!(c.book.page().links[0].to_port, Some(Port::Left));
    c.click(c.rect(1).center_top());
    assert_eq!(c.tool, Tool::Connect);
    assert_eq!(c.click(c.rect(2).center()), [Event::Connected]);
    assert_eq!(c.book.page().links[1].from_port, Some(Port::Top));
    assert_eq!(c.book.page().links[1].to_port, None);
}

#[test]
fn connect_tool_retains_both_sides_across_zoom_and_click_or_drag() {
    for (index, source) in Port::ALL.into_iter().enumerate() {
        for drag in [false, true] {
            let mut c = Canvas::new();
            c.tool = Tool::Connect;
            let start = c.view.ports(&c.book.page().nodes[0])[index];
            if !drag {
                c.click(start);
                c.view.zoom(1.3, c.view.area.center());
            }
            let j = (index + 1) % 4;
            let end = c.view.ports(&c.book.page().nodes[1])[j];
            let events = if drag {
                c.drag(start, end)
            } else {
                c.click(end)
            };
            assert_eq!(events, [Event::Connected]);
            let e = &c.book.page().links[0];
            assert_eq!(e.from_port, Some(source));
            assert_eq!(e.to_port, Some(Port::ALL[j]));
        }
    }
}

#[test]
fn hovering_a_port_previews_the_exact_parallel_route_without_editing() {
    let mut c = Canvas::new();
    let start = c.rect(0).center_top();
    let end = c.rect(1).center_top();
    c.drag(start, end);
    let original = c.book.page().clone();
    c.tool = Tool::Connect;
    c.click(start);
    c.frame(vec![Input::PointerMoved(end + vec2(2., -1.))]);
    let preview = c.preview.clone().unwrap();
    assert_eq!(preview.first(), Some(&start));
    assert_eq!(preview.last(), Some(&end));
    assert_eq!(c.book.page(), &original);
    c.click(end);
    assert_eq!(preview, c.route(1));
}

#[test]
fn open_and_snapped_orbital_previews_use_compass_headings() {
    let mut c = Canvas::new();
    c.book.page_mut().nodes[2].y = 180.;
    c.tool = Tool::Connect;
    let start = c.rect(1).right_center();
    c.click(start);
    let end = c.rect(2).left_center();
    for target in [end - vec2(36., 16.), end] {
        c.frame(vec![Input::PointerMoved(target)]);
        let preview = c.preview.as_ref().unwrap();
        assert_eq!(preview.first(), Some(&start));
        assert_eq!(preview.last(), Some(&target));
        assert!(preview.windows(2).all(|w| {
            let d = (w[1] - w[0]).abs();
            d.x == 0. || d.y == 0. || (d.x - d.y).abs() < 0.001
        }));
    }
    let preview = c.preview.clone().unwrap();
    assert_eq!(c.click(end), [Event::Connected]);
    assert_eq!(preview, c.route(0));
}

#[test]
fn generated_turns_do_not_count_as_imported_waypoints() {
    let route = [
        [0., 0.],
        [80., 0.],
        [100., 20.],
        [180., 20.],
        [200., 40.],
        [270., 40.],
    ];
    let via = [route[3], route[3], route[4]];
    assert_eq!(waypoint_slot(&route, &via, pos2(140., 20.)), 0);
    assert_eq!(waypoint_slot(&route, &via, pos2(190., 30.)), 2);
    assert_eq!(waypoint_slot(&route, &via, pos2(246., 39.)), 3);
}

#[test]
fn reconnect_preview_retains_route_and_bend_for_either_end() {
    for source in [true, false] {
        let mut c = Canvas::with_link();
        let edge = &mut c.book.page_mut().links[0];
        edge.route = station::Route::Curve;
        edge.bend = Some([-110., -100.]);
        edge.from_port = Some(Port::Right);
        edge.to_port = Some(Port::Left);
        let original = c.book.page().clone();
        let start = if source {
            c.rect(0).right_center()
        } else {
            c.rect(1).left_center()
        };
        let end = c.rect(2).center_bottom();
        c.button(start, Primary, true);
        c.frame(vec![Input::PointerMoved(end)]);
        let preview = c.preview.clone().unwrap();
        assert_eq!(c.book.page(), &original);
        c.button(end, Primary, false);
        assert_eq!(preview, c.route(0));
        assert_eq!(
            if source {
                preview.first()
            } else {
                preview.last()
            },
            Some(&end)
        );
    }
}

#[test]
fn corner_resize_keeps_opposite_corner_and_limits_crossing() {
    for (x, y) in [(1., 1.), (-1., 1.), (1., -1.), (-1., -1.)] {
        let mut c = Canvas::new();
        c.view.scale = 1.5;
        c.book.select(c.id(1), false);
        let original = c.rect(1);
        let offset = original.size() * vec2(x, y) * 0.5;
        let corner = original.center() + offset;
        let fixed = original.center() - offset;
        let to = corner + vec2(20. * x, 30. * y);
        assert_eq!(c.drag(corner, to), [Event::Moved]);
        assert_eq!(c.rect(1), Rect::from_two_pos(to, fixed));
        c.drag(to, fixed - offset);
        assert_eq!(c.rect(1).size(), vec2(32., 24.) * c.view.scale);
        c.book.undo(false).unwrap();
        c.book.undo(false).unwrap();
        assert_eq!(c.rect(1), original);
    }
}

#[test]
fn shrinking_nodes_at_overview_zoom_keeps_the_center_draggable() {
    let mut c = Canvas::new();
    c.view.scale = 0.08;
    c.book.select(c.id(1), false);
    let a = c.rect(1).center();
    c.drag(a, a + vec2(20., 0.));
    assert_eq!(c.rect(1).center(), a + vec2(20., 0.));
    assert!(c.book.page().links.is_empty());
}

impl Canvas {
    fn with_link() -> Self {
        let mut c = Self::new();
        let mut edge = Link::new(c.id(0), c.id(1));
        edge.label = "RPC".into();
        edge.note = "Use retries".into();
        c.book.select(edge.id, false);
        c.book.page_mut().links.push(edge);
        c
    }

    fn bend(&self) -> Pos2 {
        let d = self.book.page();
        self.view.link_handle(d, &d.links[0]).unwrap()
    }
}

#[test]
fn edge_drag_uses_visible_bend_for_each_route_and_can_be_undone() {
    use station::Route;
    for route in [Route::Direct, Route::Curve, Route::Orthogonal] {
        let mut c = Canvas::with_link();
        c.book.page_mut().links[0].route = route;
        let target = c.bend() - vec2(25., 135.);
        assert_eq!(c.drag(c.bend(), target), [Event::Moved]);
        assert_eq!(c.bend(), target);
        assert_eq!(c.book.serial, 1);
        c.book.undo(false).unwrap();
        assert_eq!(c.book.page().links[0].bend, None);
    }
}

#[test]
fn reconnecting_either_end_preserves_connector_identity_and_notes() {
    for source in [true, false] {
        let mut c = Canvas::with_link();
        let original = c.book.page().clone();
        let start = if source {
            c.rect(0).right_center()
        } else {
            c.rect(1).left_center()
        };
        assert_eq!(c.drag(start, c.rect(2).center()), [Event::Connected]);
        let mut expected = original.clone();
        if source {
            expected.links[0].from = c.id(2);
        } else {
            expected.links[0].to = c.id(2);
        }
        assert_eq!(c.book.page(), &expected);
        c.book.undo(false).unwrap();
        assert_eq!(c.book.page(), &original);
    }
}

#[test]
fn rewiring_sets_or_releases_only_the_dragged_anchor() {
    for source in [true, false] {
        let mut c = Canvas::with_link();
        let edge = &mut c.book.page_mut().links[0];
        edge.from_port = Some(Port::Right);
        edge.to_port = Some(Port::Left);
        let original = c.book.page().clone();
        let start = if source {
            c.rect(0).right_center()
        } else {
            c.rect(1).left_center()
        };
        let next = c.rect(2).center_top();
        assert_eq!(c.drag(start, next), [Event::Connected]);
        let e = &c.book.page().links[0];
        let expected = if source {
            (Port::Top, Port::Left)
        } else {
            (Port::Right, Port::Top)
        };
        assert_eq!(
            (e.from_port, e.to_port),
            (Some(expected.0), Some(expected.1))
        );
        assert_eq!(c.drag(next, c.rect(2).center()), [Event::Connected]);
        let e = &c.book.page().links[0];
        let expected = if source {
            (None, Some(Port::Left))
        } else {
            (Some(Port::Right), None)
        };
        assert_eq!((e.from_port, e.to_port), expected);
        c.book.undo(false).unwrap();
        c.book.undo(false).unwrap();
        assert_eq!(c.book.page(), &original);
    }
}

#[test]
fn reconnect_drop_on_empty_space_or_same_node_keeps_the_link() {
    let mut c = Canvas::with_link();
    let original = c.book.page().clone();
    let start = c.rect(0).right_center();
    assert!(c.drag(start, pos2(100., 130.)).is_empty());
    assert!(matches!(
        c.drag(start, c.rect(1).center()).as_slice(),
        [Event::Error(_)]
    ));
    assert_eq!(c.book.page(), &original);
    assert_eq!(c.book.serial, 0);
}

#[test]
fn edge_label_double_click_and_locked_bend() {
    let mut c = Canvas::with_link();
    c.click(c.bend());
    assert_eq!(
        c.click(c.bend()),
        [Event::Rename(c.book.page().links[0].id)]
    );
    c.book.page_mut().links[0].locked = true;
    assert!(matches!(
        c.drag(c.bend(), pos2(150., 135.)).as_slice(),
        [Event::Error(_)]
    ));
    assert_eq!(c.book.page().links[0].bend, None);
    assert_eq!(c.book.serial, 0);
}

#[test]
fn first_placement_matches_the_preview_and_existing_rows_and_columns() {
    let mut c = Canvas::new();
    c.view.snap = true;
    c.book.page_mut().nodes[0].x = -245.;
    c.book.page_mut().nodes[2].y = 137.;
    c.book.page_mut().nodes[2].locked = true;
    c.book.selection = vec![c.id(0)];
    let at = pos2(-243., 139.);
    let ghost = placement(
        &c.view,
        &c.book,
        Kind::Queue,
        at,
        Some(&c.ctx.debug_painter()),
    );
    assert_eq!((ghost.x, ghost.y), (-245., 137.));
    c.tool = Tool::Place(Kind::Queue);
    assert_eq!(c.click(c.view.at(at)), [Event::Placed]);
    assert_eq!(c.rect(3), c.view.rect(&ghost));
    assert_eq!(c.rect(3).center().x, c.rect(0).center().x);
    assert_eq!(c.rect(3).center().y, c.rect(2).center().y);
    c.book.undo(false).unwrap();
    assert_eq!(c.book.page().nodes.len(), 3);
}

#[test]
fn placement_respects_zoom_visibility_and_the_snap_switch() {
    let mut c = Canvas::new();
    let at = pos2(6., 93.);
    c.book.page_mut().nodes[1].x = 3.;
    c.book.page_mut().nodes[2].x = 2000.;
    c.book.page_mut().nodes[2].y = 91.;
    let drop = |c: &Canvas| {
        let n = placement(&c.view, &c.book, Kind::Queue, at, None);
        pos2(n.x, n.y)
    };
    assert_eq!(drop(&c), at);
    c.view.snap = true;
    assert_eq!(drop(&c), pos2(3., 96.));
    c.view.scale = 2.;
    assert_eq!(drop(&c), pos2(0., 96.));
}

#[test]
fn nearby_center_and_top_alignment_override_grid_but_leave_locked_nodes_fixed() {
    let mut c = Canvas::new();
    c.book.page_mut().nodes[1].y = 137.;
    c.book.page_mut().nodes[1].locked = true;
    c.view.snap = true;
    let fixed = c.rect(1);
    c.drag(c.rect(0).center(), c.view.at(pos2(-210., 139.)));
    assert_eq!(c.rect(0).center().y, fixed.center().y);
    assert_eq!(c.book.page().nodes[0].x, -208.);
    c.drag(c.rect(0).center(), c.view.at(pos2(-182., 127.)));
    assert_eq!(c.rect(0).top(), fixed.top());
    assert_eq!(c.rect(1), fixed);
    c.view.snap = false;
    c.drag(c.rect(0).center(), c.view.at(pos2(-210., 139.)));
    assert_eq!(c.book.page().nodes[0].y, 139.);
}

#[test]
fn group_snap_preserves_offsets_and_off_grid_axis() {
    let mut c = Canvas::new();
    c.view.snap = true;
    c.book.page_mut().nodes[0].y = 3.;
    c.book.selection = vec![c.id(0), c.id(1)];
    let old = c.rect(1).center() - c.rect(0).center();
    c.drag(c.rect(0).center(), c.rect(0).center() + vec2(35., 0.));
    assert_eq!(c.book.page().nodes[0].y, 3.);
    assert_eq!(c.rect(1).center() - c.rect(0).center(), old);
}

#[test]
fn controller_disconnect_cancels_live_edits_even_with_its_synthetic_release() {
    let mut c = Canvas::new();
    let original = c.book.page().clone();
    let p = c.rect(1).center();
    let q = p + vec2(30., 50.);
    c.button(p, Primary, true);
    c.frame(vec![Input::PointerMoved(q)]);
    // Same event sequence as Pad::relinquish when control returns to a mouse.
    c.frame(vec![
        Input::PointerMoved(q + vec2(100., 0.)),
        Input::PointerButton {
            pos: q,
            button: Primary,
            pressed: false,
            modifiers: Modifiers::NONE,
        },
        Input::PointerGone,
        Input::PointerMoved(pos2(10., 11.)),
    ]);
    assert!(!c.input.active());
    assert_eq!(c.book.serial, 0);
    assert_eq!(c.book.page(), &original);
}

#[test]
fn dragging_bend_back_to_its_automatic_position_does_not_pin_it() {
    let mut c = Canvas::with_link();
    let start = c.bend();
    c.button(start, Primary, true);
    c.frame(vec![Input::PointerMoved(start + vec2(20., 80.))]);
    assert!(c.book.page().links[0].bend.is_some());
    c.button(start, Primary, false);
    assert_eq!(c.book.page().links[0].bend, None);
    assert_eq!(c.book.serial, 0);
}

#[test]
fn space_and_hand_pan_over_objects_without_moving_them() {
    for tool in [Tool::Select, Tool::Hand] {
        let mut c = Canvas::new();
        let start = c.rect(1).center();
        c.click(start);
        c.tool = tool;
        if tool == Tool::Select {
            c.frame(vec![Input::Key {
                key: Key::Space,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            }]);
        }
        let end = start - vec2(30., 20.);
        c.drag(start, end);
        assert_eq!(c.rect(1).center(), end);
        assert_eq!(c.book.serial, 0);
        assert_eq!(c.view.center, pos2(30., 20.));
    }
}

#[test]
fn edit_an_imported_corner_or_insert_one_without_losing_the_other_legs() {
    let mut c = Canvas::new();
    let mut edge = Link::new(c.id(0), c.id(1));
    edge.trace.via = vec![[-140., 0.], [-140., -96.], [0., -96.]];
    edge.trace.label = Some([-25., 0.]);
    c.book.connect(edge.clone()).unwrap();
    let start = c.view.at(pos2(-140., -96.));
    let end = c.view.at(pos2(-132., -112.));
    c.drag(start, end);
    let moved = &c.book.page().links[0];
    assert_eq!(moved.trace.via, [[-140., 0.], [-132., -112.], [0., -96.]]);
    assert_eq!(moved.trace.label, edge.trace.label);
    assert_eq!(moved.bend, None);
    c.drag(c.view.at(pos2(-66., -104.)), c.view.at(pos2(-64., -146.)));
    assert_eq!(c.book.page().links[0].trace.via[2], [-64., -146.]);
    c.book.undo(false).unwrap();
    c.book.undo(false).unwrap();
    assert_eq!(c.book.page().links[0], edge);
}

#[test]
fn connect_tool_deploys_each_wire_and_allows_explicit_self_loops() {
    for kind in station::LinkKind::ALL {
        let mut c = Canvas::new();
        c.tool = Tool::Connect;
        c.input.connector = kind;
        assert_eq!(
            c.drag(c.rect(0).right_center(), c.rect(1).left_center()),
            [Event::Connected]
        );
        assert_eq!(c.book.page().links[0].kind, kind);
        c.book.data.validate().unwrap();
    }
    let mut c = Canvas::new();
    assert_eq!(
        c.drag(c.rect(0).right_center(), c.rect(0).center_top()),
        [Event::Connected]
    );
    assert_eq!(c.book.page().links[0].to, c.id(0));
    c.book.undo(false).unwrap();
    assert!(c.book.page().links.is_empty());
}

#[test]
fn sequence_calls_attach_to_the_clicked_row_on_each_lifeline() {
    let mut c = Canvas::new();
    for n in &mut c.book.page_mut().nodes {
        n.kind = Kind::Lifeline;
        n.h = 400.;
    }
    c.tool = Tool::Connect;
    c.input.connector = station::LinkKind::Reply;
    let a = c.rect(0).center() + vec2(0., 50.);
    let b = c.rect(1).center() + vec2(0., 50.);
    assert_eq!(c.drag(a, b), [Event::Connected]);
    let e = &c.book.page().links[0];
    assert_eq!(e.trace.start, Some([0.5, 0.625]));
    assert_eq!(e.trace.start, e.trace.end);
    assert_eq!(e.kind, station::LinkKind::Reply);
    assert_eq!(c.tool, Tool::Select);
}
