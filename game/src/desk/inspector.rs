//! Direct editing of the object under selection. A focused field coalesces
//! typing into one undo step without postponing autosave until focus moves.
use super::*;
use editor::icons::{Icon, glyph, icon_button};
use station::{Arrows, Cardinality, Link, LinkKind, Port, Route};

pub(super) fn route_name(route: Route, flat: bool) -> &'static str {
    match route {
        Route::Direct if flat => "Straight",
        Route::Direct => "Auto",
        Route::Orthogonal => "Elbow",
        Route::Curve => "Curve",
    }
}

fn port_name(port: Option<Port>) -> &'static str {
    match port {
        None => "Auto",
        Some(Port::Left) => "Left",
        Some(Port::Top) => "Top",
        Some(Port::Right) => "Right",
        Some(Port::Bottom) => "Bottom",
    }
}

pub(super) fn connection_label(edge: &Link, from: &str, to: &str, ports: bool) -> String {
    let end = |name: &str, port: Option<Port>| match port {
        Some(_) if ports => format!("{name} ({})", port_name(port)),
        _ => name.to_string(),
    };
    let a = end(from, edge.from_port);
    let b = end(to, edge.to_port);
    if let Some([x, y]) = edge.cardinality {
        return format!("{a}  {}  —  {}  {b}", x.symbol(), y.symbol());
    }
    match edge.arrows {
        Arrows::Forward => format!("{a} to {b}"),
        Arrows::Both => format!("{a} and {b}  ·  Both ways"),
        Arrows::None => format!("{a} and {b}  ·  No arrows"),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Property {
    Label,
    Stack,
    Notes,
}

#[derive(Default)]
struct Changes {
    changed: bool,
    table: bool,
    focus: Option<Id>,
    field: Option<Id>,
}
impl Changes {
    fn mark(&mut self, r: &Response) {
        if r.changed() {
            self.changed = true
        }
        if r.has_focus() || r.dragged() {
            self.focus = Some(r.id);
            if r.changed() {
                self.field = Some(r.id)
            }
        }
    }
    fn text(&mut self, ui: &mut Ui, target: KeyId, kind: Property, text: &mut String) {
        let (label, hint) = match kind {
            Property::Label => ("Label", "Display name"),
            Property::Stack if self.table => {
                ("Columns · one per line", "PK  id\nFK  project_id\nname")
            }
            Property::Stack => ("Technology", "Language, framework, runtime"),
            Property::Notes => ("Notes", "Requirements, behavior, edge cases…"),
        };
        caption(ui, label);
        let multi = kind == Property::Notes
            || (kind == Property::Stack && self.table)
            || text.contains('\n');
        let short = ui.ctx().content_rect().height() < 790.;
        let editor = if multi {
            TextEdit::multiline(text)
        } else {
            TextEdit::singleline(text)
        };
        let widget = editor
            .id(Id::new((target, kind)))
            .hint_text(hint)
            .desired_width(f32::INFINITY)
            .desired_rows(if multi { if short { 3 } else { 5 } } else { 1 })
            .margin(vec2(9., 7.));
        if multi {
            ScrollArea::vertical()
                .id_salt(("scroll", target, kind))
                .max_height(if short { 97. } else { 166. })
                .show(ui, |ui| self.mark(&ui.add(widget)));
        } else {
            self.mark(&ui.add(widget))
        }
    }
    fn endpoint(
        &mut self,
        ui: &mut Ui,
        label: &str,
        side: &mut Option<Port>,
        anchor: &mut Option<[f32; 2]>,
    ) {
        caption(ui, label);
        let selected = if let Some([x, y]) = anchor {
            format!("{:.0}% · {:.0}%", *x * 100., *y * 100.)
        } else {
            port_name(*side).to_owned()
        };
        ComboBox::from_id_salt(label)
            .width(ui.available_width())
            .selected_text(selected)
            .show_ui(ui, |ui| {
                for port in std::iter::once(None).chain(Port::ALL.map(Some)) {
                    if ui
                        .selectable_label(anchor.is_none() && *side == port, port_name(port))
                        .clicked()
                    {
                        *side = port;
                        *anchor = None;
                        self.changed = true;
                    }
                }
            });
    }

    fn cardinality(&mut self, ui: &mut Ui, label: &str, arity: &mut Cardinality) {
        caption(ui, label);
        ComboBox::from_id_salt(label)
            .width(ui.available_width())
            .selected_text(arity.symbol())
            .show_ui(ui, |ui| {
                for (value, text) in [
                    (Cardinality::One, "1  ·  Exactly one"),
                    (Cardinality::Optional, "0..1  ·  Optional"),
                    (Cardinality::Many, "0..*  ·  Zero or more"),
                    (Cardinality::OneOrMore, "1..*  ·  One or more"),
                ] {
                    self.mark(&ui.selectable_value(arity, value, text));
                }
            });
    }

    fn notation(&mut self, ui: &mut Ui, edge: &mut Link) {
        caption(ui, "Connector");
        ComboBox::from_id_salt("connector type")
            .width(ui.available_width())
            .selected_text(edge.kind.name())
            .show_ui(ui, |ui| {
                for kind in LinkKind::ALL {
                    if ui
                        .selectable_label(edge.kind == kind, kind.name())
                        .clicked()
                    {
                        edge.set_kind(kind);
                        self.changed = true;
                    }
                }
            });
        if let Some(values) = &mut edge.cardinality {
            ui.columns(2, |cols| {
                self.cardinality(&mut cols[0], "At source", &mut values[0]);
                self.cardinality(&mut cols[1], "At target", &mut values[1]);
            });
        } else {
            caption(ui, "Arrows");
            ui.horizontal_wrapped(|ui| {
                for (tip, s) in [
                    (Arrows::Forward, "Forward"),
                    (Arrows::Both, "Both"),
                    (Arrows::None, "None"),
                ] {
                    self.mark(&ui.selectable_value(&mut edge.arrows, tip, s));
                }
            });
        }
    }

    fn swatches(&mut self, ui: &mut Ui, tint: &mut u8) {
        caption(ui, "Color");
        ui.horizontal(|ui| {
            let size = ((ui.available_width() - 6. * 7.) / 7.).clamp(18., 25.);
            ui.spacing_mut().item_spacing.x = 7.;
            for (i, c) in TINTS.iter().enumerate() {
                let (r, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
                let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
                ui.painter().circle_filled(r.center(), size * 0.35, *c);
                if i as u8 == *tint {
                    ui.painter()
                        .circle_stroke(r.center(), size * 0.48, Stroke::new(1.5_f32, *c));
                    glyph(ui.painter(), Icon::Check, r.center(), 13., DEEP);
                } else if resp.hovered() {
                    ui.painter()
                        .circle_stroke(r.center(), size * 0.48, Stroke::new(1_f32, MUTED));
                }
                if resp.clicked() {
                    *tint = i as u8;
                    self.changed = true
                }
            }
        });
    }
}

pub(super) fn caption(ui: &mut Ui, label: &str) {
    ui.label(RichText::new(label).size(13.).color(MUTED));
}
pub(super) fn wide(ui: &mut Ui, label: &str, icon: Icon, primary: bool) -> Response {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 34.), Sense::hover());
    skin::order(ui, r, label, icon, primary)
}
pub(super) fn scroll(ui: &mut Ui, r: Rect, id: impl std::hash::Hash, f: impl FnOnce(&mut Ui)) {
    if r.width() < 50. || r.height() < 16. {
        return;
    }
    ui.scope_builder(
        UiBuilder::new()
            .id_salt(id)
            .max_rect(r)
            .layout(Layout::top_down(Align::Min)),
        |ui| {
            ui.set_clip_rect(r.intersect(ui.clip_rect()));
            ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    Frame::NONE
                        .inner_margin(Margin::symmetric(16, 13))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.spacing_mut().item_spacing.y = 7.;
                            f(ui);
                        });
                });
        },
    );
}

impl Desk {
    pub(super) fn inspector(&mut self, ui: &mut Ui, r: Rect) {
        use skin::*;
        let p = ui.painter().clone();
        let (icon, label, tint) = match self.panel {
            Panel::Emma => (Icon::Headset, "CAPTAIN'S CHANNEL", ICE),
            Panel::Fleet => (Icon::Fleet, "FLEET OPERATIONS", GOLD),
            Panel::Properties => {
                let contact = self.book.single().and_then(|id| self.book.page().node(id));
                if contact.is_some() {
                    (Icon::Orbit, "SYSTEM DETAILS", ICE)
                } else if self.book.single().is_some() {
                    (Icon::Route, "LINK DETAILS", ICE)
                } else if self.book.selection.is_empty() {
                    (Icon::Master, "SECTOR DETAILS", ICE)
                } else {
                    (Icon::Layout, "GROUP ORDERS", ICE)
                }
            }
        };
        plate(&p, r, 15., tint);
        let head = rect(r.left(), r.top(), r.width(), 48.);
        let left = head.left_center();
        glyph(&p, icon, left + vec2(28., 0.), 23., tint);
        nameplate(&p, head.shrink2(vec2(52., 0.)), label, 17., WHITE);
        line(
            &p,
            head.left_bottom(),
            head.right_bottom(),
            STEEL.gamma_multiply(0.62),
            1.,
        );
        let x = rect(head.right() - 44., head.top() + 7., 37., 34.);
        let close = target(ui, x, "dismiss dossier", "Close  ·  Esc");
        blade(&p, x, 6., false, close.hovered());
        glyph(
            &p,
            Icon::Close,
            x.center(),
            20.,
            if close.hovered() { GOLD } else { WHITE },
        );
        if close.clicked() {
            self.panels.close();
            self.audio.cue(Cue::Servo);
            return;
        }
        let body = Rect::from_min_max(head.left_bottom(), r.right_bottom() - vec2(0., 10.));
        let id = self.book.single().unwrap_or(self.book.page().id);
        match self.panel {
            Panel::Properties => scroll(ui, body, ("properties", id), |ui| self.properties(ui)),
            Panel::Emma => self.chat(ui, body),
            Panel::Fleet => scroll(ui, body, ("fleet", self.book.project().id), |ui| {
                self.fleet_panel(ui)
            }),
        }
    }

    fn action_row(&mut self, ui: &mut Ui) {
        let all = self.book.page().locked || self.book.selection.is_empty();
        let locked = self.selection_locked();
        let caption = match (all, locked) {
            (true, true) => "Unlock diagram",
            (true, false) => "Lock diagram",
            (false, true) => "Unlock selection",
            (false, false) => "Lock selection",
        };
        let availability = if locked {
            "Unlock to edit"
        } else {
            "Protect the chosen scope from edits"
        };
        if wide(
            ui,
            caption,
            if locked { Icon::Unlock } else { Icon::Lock },
            false,
        )
        .on_hover_text(availability)
        .clicked()
        {
            self.act(if all { Act::LockPage } else { Act::Lock });
        }
    }

    fn properties(&mut self, ui: &mut Ui) {
        let mut change = Changes::default();
        let mut action = None;
        let Some(id) = self.book.single() else {
            self.last_field = None;
            let count = self.book.selection.len();
            if count > 1 {
                ui.label(RichText::new(format!("{count} items selected")).font(font(18.)));
                let scope = self.book.page().scope(&self.book.selection);
                let extra = scope.len() - count;
                if extra > 0 {
                    ui.label(format!(
                        "Locks include {}.",
                        quantity(extra, "internal link")
                    ));
                }
                if wide(ui, "Align and distribute", Icon::Align, false).clicked() {
                    self.toggle_menu(Menu::Arrange, ui.cursor().left_top())
                }
                if wide(ui, "Duplicate", Icon::Copy, false).clicked() {
                    self.act(Act::Duplicate)
                }
                self.action_row(ui);
                return;
            }
            let page = self.book.page();
            ui.label(RichText::new(&page.name).size(18.).strong());
            caption(ui, &counts(page.nodes.len(), page.links.len()));
            if wide(ui, "Rename diagram", Icon::Pen, false).clicked() {
                self.act(Act::RenamePage)
            }
            self.action_row(ui);
            ui.separator();
            ui.label(RichText::new("Instruments").font(font(17.)));
            let w = ui.available_width();
            skin::switch(ui, w, "Show grid", &mut self.view.grid);
            skin::switch(ui, w, "Snap to grid", &mut self.view.snap);
            skin::switch(ui, w, "Show labels", &mut self.view.labels);
            skin::switch(ui, w, "Animate ships", &mut self.view.motion);
            if wide(ui, "View and sound", Icon::Gear, false).clicked() {
                self.act(Act::Settings)
            }
            ui.separator();
            if wide(ui, "Auto layout", Icon::Layout, false).clicked() {
                self.act(Act::Layout)
            }
            if wide(ui, "Export diagram", Icon::Export, false).clicked() {
                self.toggle_menu(Menu::Export, ui.cursor().left_top())
            }
            return;
        };
        let editable = !self.book.page().locked(id);
        if let Some(mut node) = self.book.page().node(id).cloned() {
            ui.horizontal(|ui| {
                caption(ui, "Shape");
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.add_enabled_ui(editable, |ui| {
                        ComboBox::from_id_salt("kind")
                            .selected_text(RichText::new(node.kind.name()).color(BLUE))
                            .width(127.)
                            .show_ui(ui, |ui| {
                                for k in Kind::ALL {
                                    change.mark(&ui.selectable_value(&mut node.kind, k, k.name()));
                                }
                            });
                    });
                });
            });
            ui.add_enabled_ui(editable, |ui| {
                change.text(ui, id, Property::Label, &mut node.label);
                change.table = node.kind == Kind::Table;
                change.text(ui, id, Property::Stack, &mut node.stack);
                change.text(ui, id, Property::Notes, &mut node.note);
                change.swatches(ui, &mut node.color);
                ui.horizontal(|ui| {
                    caption(ui, "W");
                    change.mark(
                        &ui.add(
                            DragValue::new(&mut node.w)
                                .speed(1.)
                                .range(32.0..=4096.)
                                .max_decimals(1),
                        ),
                    );
                    ui.add_space(10.);
                    caption(ui, "H");
                    change.mark(
                        &ui.add(
                            DragValue::new(&mut node.h)
                                .speed(1.)
                                .range(24.0..=4096.)
                                .max_decimals(1),
                        ),
                    );
                });
            });
            ui.separator();
            let current = self.book.page().id;
            let linked = |id| {
                self.book
                    .project()
                    .diagrams
                    .iter()
                    .find(|d| d.id == id)
                    .map(|d| shorten(&d.name, 22))
            };
            caption(ui, "Detail diagram");
            ui.horizontal(|ui| {
                let width = ui.available_width() - 39.;
                ui.add_enabled_ui(editable, |ui| {
                    ComboBox::from_id_salt("detail")
                        .width(width)
                        .selected_text(
                            node.detail
                                .and_then(linked)
                                .unwrap_or_else(|| "None".into()),
                        )
                        .show_ui(ui, |ui| {
                            change.mark(&ui.selectable_value(&mut node.detail, None, "None"));
                            for d in &self.book.project().diagrams {
                                if d.id != current {
                                    change.mark(&ui.selectable_value(
                                        &mut node.detail,
                                        Some(d.id),
                                        &d.name,
                                    ))
                                }
                            }
                        });
                });
                let (r, _) = ui.allocate_exact_size(Vec2::splat(29.), Sense::hover());
                let (icon, tip) = if node.detail.is_some() {
                    (Icon::External, "Open detail diagram")
                } else {
                    (Icon::Plus, "Create detail diagram")
                };
                if icon_button(ui, r, icon, tip, false, editable || node.detail.is_some()).clicked()
                {
                    action = Some(Act::Detail);
                }
            });
            self.commit_property(change, |book| {
                if let Some(n) = book.page_mut().nodes.iter_mut().find(|n| n.id == id) {
                    *n = node
                }
            });
        } else if let Some(mut edge) = self.book.page().link(id).cloned() {
            let endpoint = |id| {
                self.book
                    .page()
                    .node(id)
                    .map(|n| shorten(&n.label, 16))
                    .unwrap_or_default()
            };
            ui.label(RichText::new("Connection").font(font(17.)));
            ui.colored_label(
                BLUE,
                connection_label(&edge, &endpoint(edge.from), &endpoint(edge.to), false),
            );
            ui.add_enabled_ui(editable, |ui| {
                change.text(ui, id, Property::Label, &mut edge.label);
                change.notation(ui, &mut edge);
                change.text(ui, id, Property::Notes, &mut edge.note);
                ui.columns(2, |cols| {
                    change.endpoint(
                        &mut cols[0],
                        "Source side",
                        &mut edge.from_port,
                        &mut edge.trace.start,
                    );
                    change.endpoint(
                        &mut cols[1],
                        "Target side",
                        &mut edge.to_port,
                        &mut edge.trace.end,
                    );
                });
                caption(ui, "Route");
                ui.horizontal_wrapped(|ui| {
                    for route in [Route::Direct, Route::Orthogonal, Route::Curve] {
                        let s = route_name(route, self.view.flat);
                        if ui
                            .selectable_label(edge.trace.via.is_empty() && edge.route == route, s)
                            .clicked()
                        {
                            edge.route = route;
                            edge.trace.via.clear();
                            edge.trace.label = None;
                            change.changed = true;
                        }
                    }
                });
                if !edge.trace.via.is_empty() {
                    ui.label(format!(
                        "{}  ·  Drag a corner to adjust",
                        quantity(edge.trace.via.len(), "waypoint")
                    ));
                }
                change.swatches(ui, &mut edge.color);
                if wide(ui, "Reverse connection", Icon::Refresh, false).clicked() {
                    edge.reverse();
                    change.changed = true;
                }
                if (edge.bend.is_some() || !edge.trace.via.is_empty() || edge.trace.label.is_some())
                    && wide(ui, "Reset route", Icon::Route, false).clicked()
                {
                    edge.bend = None;
                    edge.trace.via.clear();
                    edge.trace.label = None;
                    change.changed = true
                }
            });
            self.commit_property(change, |book| {
                if let Some(l) = book.page_mut().links.iter_mut().find(|l| l.id == id) {
                    *l = edge
                }
            });
        }
        ui.add_space(3.);
        self.action_row(ui);
        if let Some(act) = action {
            self.act(act)
        }
    }

    fn commit_property(&mut self, change: Changes, f: impl FnOnce(&mut Book)) {
        let prior = self
            .last_field
            .filter(|(id, _)| Some(*id) == change.field)
            .map(|v| v.1);
        if change.changed {
            let result = self.book.edit_field(prior, f);
            self.done(result);
            self.last_field = change.field.map(|id| (id, self.book.serial));
        }
        if self
            .last_field
            .is_some_and(|(id, _)| Some(id) != change.focus)
        {
            self.last_field = None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relationships_describe_both_ends_and_swap_their_cardinalities() {
        let mut link = Link::new(KeyId::now_v7(), KeyId::now_v7());
        link.set_kind(LinkKind::Relationship);
        assert_eq!(
            connection_label(&link, "Job", "File", false),
            "Job  1  —  0..*  File"
        );
        link.reverse();
        assert_eq!(
            connection_label(&link, "File", "Job", false),
            "File  0..*  —  1  Job"
        );
    }
    #[test]
    fn reversing_keeps_fixed_sides_with_their_nodes() {
        let mut link = Link::new(KeyId::now_v7(), KeyId::now_v7());
        link.from_port = Some(Port::Right);
        link.to_port = Some(Port::Top);
        link.arrows = Arrows::Both;
        let original = link.clone();
        link.reverse();
        assert_eq!(link.from, original.to);
        assert_eq!(link.to, original.from);
        assert_eq!(
            connection_label(&link, "B", "A", true),
            "B (Top) and A (Right)  ·  Both ways"
        );
        link.reverse();
        assert_eq!(link, original);
    }
}
