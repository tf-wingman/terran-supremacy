//! A shape is the same component in both views. Drag for exact placement,
//! click to arm the tool or press Enter on a search result for a free spot.
use super::*;
use editor::icons::{Icon, glyph};
use skin::*;

fn system(kind: Kind) -> bool {
    kind.ship()
}
fn matches(kind: Kind, q: &str) -> bool {
    let keywords = match kind {
        Kind::Server => "server backend service api",
        Kind::User => "user person human client",
        Kind::App => "app web mobile browser frontend circle",
        Kind::Database => "database cylinder sql db storage",
        Kind::Cloud => "cloud aws internet",
        Kind::External => "external integration third party",
        Kind::Worker => "worker job",
        Kind::Cache => "cache redis",
        Kind::Queue => "queue bus event sqs",
        Kind::Process => "process action step flow",
        Kind::Gateway => "gateway proxy ingress router nginx",
        Kind::Model => "model ai registry llm inference",
        Kind::Bucket => "bucket objects storage s3",
        Kind::Wallet => "wallet payment credits billing",
        Kind::Success => "success done complete outcome",
        Kind::Failure => "failure fail error warning outcome",
        Kind::Lifeline => "lifeline participant actor sequence",
        Kind::Table => "table entity erd schema columns database sql",
        Kind::Frame => "frame group container boundary",
        Kind::Phase => "phase stage band sequence",
        _ => kind.name(),
    };
    keywords.to_ascii_lowercase().contains(q)
}

pub(super) fn free_center(book: &Book, view: &View, kind: Kind) -> Pos2 {
    let n = Node::new(kind, 0., 0.);
    let size = vec2(n.w, n.h + 26.);
    let step = vec2(n.w + 48., n.h + 58.);
    let mut first = None;
    for radius in 0_i32..=9 {
        for y in -radius..=radius {
            for x in -radius..=radius {
                if x.abs().max(y.abs()) != radius {
                    continue;
                }
                let center =
                    editor::gesture::snap(view, view.center + step * vec2(x as f32, y as f32));
                let r = Rect::from_center_size(center, size).expand(6.);
                if book.page().nodes.iter().any(|node| {
                    r.intersects(Rect::from_center_size(
                        pos2(node.x, node.y),
                        vec2(node.w, node.h + 26.),
                    ))
                }) {
                    continue;
                }
                first.get_or_insert(center);
                if view
                    .area
                    .contains_rect(Rect::from_center_size(view.at(center), size * view.scale))
                {
                    return center;
                }
            }
        }
    }
    first.unwrap_or(view.center)
}

impl Desk {
    pub(super) fn insert(&mut self, kind: Kind, point: Option<Pos2>) {
        let mut node = if let Some(point) = point {
            editor::gesture::placement(&self.view, &self.book, kind, point, None)
        } else {
            // The automatic finder has already checked this exact spot for collisions.
            let q = free_center(&self.book, &self.view, kind);
            Node::new(kind, q.x, q.y)
        };
        if kind == Kind::Note {
            node.color = 3
        }
        let r = self.view.rect(&node);
        if let Err(e) = self.book.add(node) {
            self.show_notice(e);
            return;
        }
        self.reveal(r);
        self.tool = Tool::Select;
        self.audio.cue_at(
            Cue::Deploy,
            ((r.center().x - self.view.area.center().x) * 1.6 / self.view.area.width())
                .clamp(-1., 1.),
        )
    }
    pub(super) fn ghost(&self, ctx: &Context, k: Kind, pt: Pos2) {
        let p = ctx.layer_painter(LayerId::new(Order::Tooltip, Id::new("place ghost")));
        let node =
            editor::gesture::placement(&self.view, &self.book, k, self.view.world(pt), Some(&p));
        let locked = self.book.page().locked;
        if !self.view.flat {
            self.view
                .placement(&p, self.art.as_ref().unwrap(), &node, locked);
            return;
        }
        let r = self.view.rect(&node);
        let c = if locked { RED } else { BLUE };
        let fill = C::from_rgba_unmultiplied(23, 63, 90, 130);
        p.rect_filled(r, 4., fill);
        conventional(&p, k, r.shrink(4.), c, fill);
        outline(&p, r, c, 4.);
    }
    pub(super) fn palette(&mut self, ui: &mut Ui, r: Rect) {
        let p = ui.painter().clone();
        plate(&p, r, 12., ICE);
        let key = Id::new("shape search");
        let field = rect(r.left() + 11., r.top() + 10., r.width() - 63., 34.);
        let response = ui.put(
            field,
            TextEdit::singleline(&mut self.search)
                .id(key)
                .hint_text("Find a ship or shape")
                .margin(Margin {
                    left: 30,
                    top: 8,
                    bottom: 8,
                    right: 6,
                }),
        );
        if std::mem::take(&mut self.focus_search) {
            response.request_focus();
        }
        glyph(
            &p,
            Icon::Search,
            field.left_center() + vec2(15., 0.),
            17.,
            ICE,
        );
        let close = rect(r.right() - 46., r.top() + 10., 36., 34.);
        if self.flight_key(ui, close, Icon::Close, "Close ship search  ·  Esc", false)
            || ui.input(|i| i.key_pressed(Key::Escape))
        {
            self.panels.close();
            return;
        }
        let query = self.search.trim().to_lowercase();
        let matches = Kind::ALL
            .into_iter()
            .filter(|k| matches(*k, &query))
            .collect::<Vec<_>>();
        if response.lost_focus()
            && ui.input(|i| i.key_pressed(Key::Enter))
            && let Some(&kind) = matches.first()
        {
            self.insert(kind, None);
            self.panels.close();
            self.search.clear();
            return;
        }
        let body = Rect::from_min_max(
            r.left_top() + vec2(8., 53.),
            r.right_bottom() - vec2(8., 14.),
        );
        ui.scope_builder(
            UiBuilder::new()
                .id_salt("ship finder")
                .max_rect(body)
                .layout(Layout::top_down(Align::Min)),
            |ui| {
                ui.set_clip_rect(body.intersect(ui.clip_rect()));
                ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        if matches.is_empty() {
                            ui.label("No matches. Try app, data or AWS.");
                            return;
                        }
                        let cols = 4_usize;
                        let width = ui.available_width() / cols as f32;
                        let (grid, _) = ui.allocate_exact_size(
                            vec2(
                                ui.available_width(),
                                matches.len().div_ceil(cols) as f32 * 76.,
                            ),
                            Sense::hover(),
                        );
                        for (i, kind) in matches.into_iter().enumerate() {
                            let cell = rect(
                                grid.left() + (i % cols) as f32 * width + 1.,
                                grid.top() + (i / cols) as f32 * 76. + 1.,
                                width - 3.,
                                73.,
                            );
                            let hit = ui
                                .interact(
                                    cell.intersect(ui.clip_rect()),
                                    ui.make_persistent_id(("match", kind as u8)),
                                    Sense::click_and_drag(),
                                )
                                .on_hover_cursor(CursorIcon::Grab)
                                .on_hover_text("Deploy by dragging or click to equip");
                            let on = self.tool == Tool::Place(kind);
                            let p = ui.painter();
                            blade(p, cell, 4., on, hit.hovered());
                            let icon = Rect::from_center_size(
                                cell.center() - vec2(0., 9.),
                                Vec2::splat(47.),
                            );
                            if system(kind) && !self.view.flat {
                                self.art.as_ref().unwrap().ship(p, kind, icon);
                            } else {
                                conventional(p, kind, icon.shrink2(vec2(6., 10.)), ICE, RAISED);
                            }
                            text(
                                p,
                                cell.center_bottom() - vec2(0., 6.),
                                A::CENTER_BOTTOM,
                                kind.name(),
                                11.8,
                                WHITE,
                            );
                            if hit.clicked() {
                                self.act(Act::Tool(if on {
                                    Tool::Select
                                } else {
                                    Tool::Place(kind)
                                }));
                                self.panels.close();
                                self.search.clear();
                            }
                            if let Some(pt) = hit.interact_pointer_pos().filter(|pt| {
                                self.view.area.contains(*pt) && !self.panels.blocks(*pt)
                            }) {
                                if hit.dragged() {
                                    self.ghost(ui.ctx(), kind, pt)
                                }
                                if hit.drag_stopped() {
                                    self.insert(kind, Some(self.view.world(pt)));
                                    self.panels.close();
                                    self.search.clear();
                                }
                            }
                        }
                    });
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typing_into_the_new_finder_cannot_activate_map_shortcuts() {
        let ctx = Context::default();
        let mut fonts = FontDefinitions::default();
        fonts.families.insert(
            FontFamily::Name("Display".into()),
            fonts.families[&FontFamily::Proportional].clone(),
        );
        ctx.set_fonts(fonts);
        let mut desk = Desk::default();
        desk.view.flat = true;
        desk.frame_page(rect(0., 0., 1280., 720.));
        desk.act(Act::Left);
        let c = Event::Key {
            key: Key::C,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        };
        for events in [vec![], vec![c, Event::Text("cache".into())]] {
            let input = RawInput {
                events,
                screen_rect: Some(desk.view.area),
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| {
                desk.keys(ctx);
                CentralPanel::default()
                    .show(ctx, |ui| desk.palette(ui, rect(12., 240., 350., 374.)));
            });
            assert!(ctx.wants_keyboard_input());
        }
        assert_eq!(desk.tool, Tool::Select);
        assert_eq!(desk.search, "cache");
        assert!(desk.panels.visible(Side::Shapes));
    }

    #[test]
    fn synonyms_and_the_first_keyboard_drop_find_a_free_slot() {
        assert!(matches(Kind::Cloud, "aws"));
        assert!(matches(Kind::Table, "erd"));
        assert!(matches(Kind::Lifeline, "sequence"));
        assert!(matches(Kind::Model, "llm"));
        assert!(matches(Kind::Database, "sql"));
        assert!(matches(Kind::User, "person"));
        let b = Book::new(station::examples::library());
        let mut v = View {
            area: rect(0., 0., 1200., 800.),
            ..Default::default()
        };
        v.fit(b.page());
        let at = free_center(&b, &v, Kind::App);
        assert_eq!(at.x % 16., 0.);
        assert!(v.hit(b.page(), v.at(at)).is_none());
    }
}
