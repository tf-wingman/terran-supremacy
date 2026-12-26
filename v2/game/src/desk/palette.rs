//! A shape is the same component in both views. Drag for exact placement,
//! click to arm the tool or press Enter on a search result for a free spot.
use super::*;
use editor::icons::{Icon, action_button, glyph, icon_button};

const GENERAL: [Kind; 8] = [
    Kind::Rectangle,
    Kind::Ellipse,
    Kind::Decision,
    Kind::Database,
    Kind::User,
    Kind::Cloud,
    Kind::Text,
    Kind::Note,
];

fn system(kind: Kind) -> bool {
    Kind::ALL[..9].contains(&kind)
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
        Kind::Queue => "queue bus event",
        _ => kind.name(),
    };
    keywords.to_ascii_lowercase().contains(q)
}

fn heading(ui: &mut Ui, label: &str, folded: &mut bool, filtering: bool) -> Rect {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 36.), Sense::hover());
    let response = ui.interact(
        r.shrink2(vec2(16., 0.)),
        ui.make_persistent_id(("group", label)),
        Sense::click(),
    );
    if !filtering && response.on_hover_cursor(CursorIcon::PointingHand).clicked() {
        *folded = !*folded
    }
    let p = ui.painter();
    line(p, r.left_top(), r.right_top(), LINE, 1.);
    glyph(
        p,
        if *folded && !filtering {
            Icon::Right
        } else {
            Icon::Chevron
        },
        r.left_center() + vec2(19., 0.),
        14.,
        MUTED,
    );
    title(
        p,
        r.left_center() + vec2(33., 0.),
        A::LEFT_CENTER,
        label,
        13.,
        MUTED,
    );
    r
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
    pub(super) fn insert(&mut self, kind: Kind, point: Pos2) {
        let q = editor::gesture::snap(&self.view, point);
        let mut node = Node::new(kind, q.x, q.y);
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
        let inside = self.view.area.contains(pt);
        let center = if inside {
            self.view
                .at(editor::gesture::snap(&self.view, self.view.world(pt)))
        } else {
            pt
        };
        let size = if inside {
            let n = Node::new(k, 0., 0.);
            vec2(n.w, n.h) * self.view.scale
        } else {
            vec2(85., 63.)
        };
        let r = Rect::from_center_size(center, size);
        let c = if self.book.page().locked { RED } else { BLUE };
        let fill = C::from_rgba_unmultiplied(23, 63, 90, 130);
        p.rect_filled(r, 4., fill);
        if system(k) && !self.view.flat {
            self.art.as_ref().unwrap().ship(&p, k, r)
        } else {
            conventional(&p, k, r.shrink(4.), c, fill);
        }
        outline(&p, r, c, 4.);
    }
    fn shapes(&mut self, ui: &mut Ui, shapes: &[Kind], general: bool, compact: bool, q: &str) {
        let cols = if general { 4 } else { 3 };
        let height = if general {
            42.
        } else if compact {
            68.
        } else {
            80.
        };
        let items = shapes
            .iter()
            .copied()
            .filter(|k| matches(*k, q))
            .collect::<Vec<_>>();
        if items.is_empty() {
            return;
        }
        let (r, _) = ui.allocate_exact_size(
            vec2(
                ui.available_width(),
                height * items.len().div_ceil(cols) as f32 + 9.,
            ),
            Sense::hover(),
        );
        let size = (r.width() - 16.) / cols as f32;
        let p = ui.painter().clone();
        for (i, k) in items.into_iter().enumerate() {
            let cell = rect(
                r.left() + 8. + (i % cols) as f32 * size,
                r.top() + (i / cols) as f32 * height,
                size,
                height,
            );
            let resp = ui
                .interact(
                    cell,
                    ui.make_persistent_id((general, k as u8)),
                    Sense::click_and_drag(),
                )
                .on_hover_cursor(CursorIcon::Grab)
                .on_hover_text(format!("{}  ·  Drag or click to place", k.name()));
            let on = self.tool == Tool::Place(k);
            if resp.hovered() || on {
                p.rect_filled(
                    cell.shrink(1.),
                    5.,
                    if on { C::from_rgb(22, 59, 81) } else { LINE },
                );
            }
            let center = cell.center() - vec2(0., if general { 0. } else { 9. });
            if general || self.view.flat {
                let dim = if general {
                    vec2(25., 20.)
                } else {
                    vec2(35., 27.)
                };
                conventional(
                    &p,
                    k,
                    Rect::from_center_size(center, dim),
                    if on { BLUE } else { FG },
                    RAISED,
                );
            } else {
                let ship = Rect::from_center_size(center, vec2(size - 11., height - 29.));
                self.art.as_ref().unwrap().ship(&p, k, ship);
            }
            if !general {
                text(
                    &p,
                    cell.center_bottom() - vec2(0., 6.),
                    A::CENTER_BOTTOM,
                    k.name(),
                    if size < 60. { 11. } else { 12.5 },
                    if on { BLUE } else { FG },
                )
            }
            if resp.double_clicked() {
                self.insert(k, free_center(&self.book, &self.view, k))
            } else if resp.clicked() {
                self.act(Act::Tool(if on { Tool::Select } else { Tool::Place(k) }))
            }
            if resp.dragged()
                && let Some(pt) = resp.interact_pointer_pos()
            {
                self.ghost(ui.ctx(), k, pt)
            }
            if resp.drag_stopped()
                && let Some(pt) = resp.interact_pointer_pos()
                && self.view.area.contains(pt)
            {
                self.insert(k, self.view.world(pt))
            }
        }
    }
    pub(super) fn palette(&mut self, ui: &mut Ui, r: Rect) {
        let p = ui.painter().clone();
        p.rect_filled(r, 0., PANEL);
        line(&p, r.right_top(), r.right_bottom(), LINE, 1.);
        let key = Id::new("shape search");
        let search = rect(r.left() + 12., r.top() + 12., r.width() - 24., 32.);
        let response = ui.put(
            search,
            TextEdit::singleline(&mut self.search)
                .id(key)
                .hint_text("Search shapes")
                .margin(Margin {
                    left: 30,
                    top: 7,
                    bottom: 7,
                    right: 22,
                }),
        );
        glyph(
            &p,
            Icon::Search,
            search.left_center() + vec2(15., 0.),
            16.,
            MUTED,
        );
        if !self.search.is_empty()
            && icon_button(
                ui,
                Rect::from_center_size(search.right_center() - vec2(12., 0.), Vec2::splat(20.)),
                Icon::Close,
                "Clear search",
                false,
                true,
            )
            .clicked()
        {
            self.search.clear()
        }
        let q = self.search.trim().to_lowercase();
        let filtering = !q.is_empty();
        if filtering
            && response.lost_focus()
            && ui.input(|i| i.key_pressed(Key::Enter))
            && let Some(k) = Kind::ALL.into_iter().find(|k| matches(*k, &q))
        {
            self.insert(k, free_center(&self.book, &self.view, k));
            self.search.clear();
        }
        let body = Rect::from_min_max(
            r.left_top() + vec2(0., 55.),
            r.right_bottom() - vec2(0., 51.),
        );
        ui.scope_builder(
            UiBuilder::new()
                .id_salt("shapes")
                .max_rect(body)
                .layout(Layout::top_down(Align::Min)),
            |ui| {
                ui.set_clip_rect(body);
                ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing = Vec2::ZERO;
                        for (index, (name, items)) in [
                            ("GENERAL", GENERAL.as_slice()),
                            ("SYSTEMS", &Kind::ALL[..9]),
                        ]
                        .into_iter()
                        .enumerate()
                        {
                            if filtering && !items.iter().any(|k| matches(*k, &q)) {
                                continue;
                            }
                            heading(ui, name, &mut self.folded[index], filtering);
                            if filtering || !self.folded[index] {
                                self.shapes(ui, items, index == 0, r.height() < 656., &q)
                            }
                        }
                        if filtering && !Kind::ALL.iter().any(|k| matches(*k, &q)) {
                            ui.add_space(12.);
                            ui.horizontal(|ui| {
                                ui.add_space(12.);
                                ui.label("No matching shapes");
                            });
                        }
                        let heading = heading(ui, "DIAGRAMS", &mut self.folded[2], false);
                        let plus = Rect::from_center_size(
                            heading.right_center() - vec2(24., 0.),
                            Vec2::splat(24.),
                        );
                        if icon_button(ui, plus, Icon::Plus, "New diagram", false, true).clicked() {
                            self.act(Act::NewPage)
                        }
                        if !self.folded[2] {
                            let mut chosen = None;
                            for (i, d) in self.book.project().diagrams.iter().enumerate() {
                                let (row, resp) = ui.allocate_exact_size(
                                    vec2(ui.available_width(), 35.),
                                    Sense::click(),
                                );
                                let resp = resp
                                    .on_hover_cursor(CursorIcon::PointingHand)
                                    .on_hover_text(&d.name);
                                let on = d.id == self.book.page().id;
                                let p = ui.painter();
                                if resp.hovered() || on {
                                    p.rect_filled(
                                        row.shrink2(vec2(8., 1.)),
                                        5.,
                                        if on { C::from_rgb(23, 54, 78) } else { LINE },
                                    );
                                }
                                let icon = if i == 0 { Icon::Master } else { Icon::Page };
                                glyph(
                                    p,
                                    icon,
                                    row.left_center() + vec2(26., 0.),
                                    16.,
                                    if i == 0 {
                                        AMBER
                                    } else if on {
                                        BLUE
                                    } else {
                                        MUTED
                                    },
                                );
                                let width = row.width() - if d.locked { 75. } else { 56. };
                                let mut job = egui::text::LayoutJob::simple_singleline(
                                    d.name.clone(),
                                    FontId::proportional(14.),
                                    if on { BLUE } else { FG },
                                );
                                job.wrap.max_width = width;
                                job.wrap.max_rows = 1;
                                job.wrap.overflow_character = Some('…');
                                let g = p.layout_job(job);
                                p.galley(row.left_center() + vec2(42., -g.size().y * 0.5), g, FG);
                                if d.locked {
                                    glyph(
                                        p,
                                        Icon::Lock,
                                        row.right_center() - vec2(23., 0.),
                                        14.,
                                        AMBER,
                                    )
                                }
                                if resp.clicked() || resp.secondary_clicked() {
                                    chosen = Some((d.id, resp.secondary_clicked(), row.right_top()))
                                }
                            }
                            if let Some((id, menu, at)) = chosen {
                                if id != self.book.page().id {
                                    self.open(id)
                                }
                                if menu {
                                    self.toggle_menu(Menu::Pages, at)
                                }
                            }
                        }
                    });
            },
        );
        let base = rect(r.left() + 11., r.bottom() - 44., r.width() - 22., 33.);
        if action_button(ui, base, "All projects", Icon::Folder, None)
            .on_hover_text("Projects and diagrams  ·  Ctrl+K")
            .clicked()
        {
            self.act(Act::Inventory)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn synonyms_and_the_first_keyboard_drop_find_a_free_slot() {
        assert!(matches(Kind::Cloud, "aws"));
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
