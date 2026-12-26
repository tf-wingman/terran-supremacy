//! The menu bar, selection context menu and gamepad quick menu use the same
//! action list. Large inventories scroll inside the available window.
use super::*;
use editor::icons::{Icon, glyph};
use station::geometry::Align as Position;

struct Row {
    label: String,
    key: &'static str,
    act: Act,
    checked: bool,
    separate: bool,
}
impl Row {
    fn new(label: impl Into<String>, act: Act, key: &'static str) -> Self {
        Self {
            label: label.into(),
            act,
            key,
            checked: false,
            separate: false,
        }
    }
    fn checked(mut self, on: bool) -> Self {
        self.checked = on;
        self
    }
    fn group(mut self) -> Self {
        self.separate = true;
        self
    }
}

impl Desk {
    pub(super) fn toggle_menu(&mut self, menu: Menu, anchor: Pos2) {
        self.gesture.cancel(&mut self.book);
        self.menu = if self.menu.is_some_and(|m| m.0 == menu) {
            None
        } else {
            Some((menu, anchor))
        };
    }
    pub(super) fn selection_locked(&self) -> bool {
        if self.book.selection.is_empty() {
            self.book.page().locked
        } else {
            self.book
                .selection
                .iter()
                .all(|id| self.book.page().locked(*id))
        }
    }
    fn rows(&self, menu: Menu) -> Vec<Row> {
        use Act::*;
        use editor::gesture::Tool as T;
        let r = Row::new;
        let lock = if self.selection_locked() {
            "Unlock"
        } else {
            "Lock"
        };
        let page_lock = if self.book.page().locked {
            "Unlock diagram"
        } else {
            "Lock diagram"
        };
        let exports = || {
            vec![
                r("Export draw.io file", Export(Format::Drawio), "Ctrl+S"),
                r("Export SVG diagram", Export(Format::Svg), ""),
                r("Export Markdown", Export(Format::Markdown), ""),
                r("Export project JSON", Export(Format::Json), ""),
            ]
        };
        let pages = || {
            self.book
                .project()
                .diagrams
                .iter()
                .enumerate()
                .map(|(i, d)| {
                    Row::new(
                        shorten(&d.name, 29),
                        Open(d.id),
                        if i == 0 { "Master" } else { "" },
                    )
                    .checked(d.id == self.book.page().id)
                })
        };
        match menu {
            Menu::File => {
                let mut rows = vec![
                    r("New project", NewProject, "Ctrl+Shift+N"),
                    r("New diagram", NewPage, "Ctrl+N"),
                    r("Projects and diagrams", Inventory, "Ctrl+K"),
                    r("Import file…", Import, "Ctrl+O").group(),
                ];
                rows.extend(exports());
                rows.extend([
                    r("Rename project", RenameProject, "").group(),
                    r("Reload from host", Reload, ""),
                    r("Delete project…", RemoveProject, ""),
                ]);
                rows
            }
            Menu::Export => exports(),
            Menu::Project => {
                let mut rows = vec![
                    r("All projects", Inventory, "Ctrl+K"),
                    r("New project", NewProject, "Ctrl+Shift+N"),
                ];
                for (i, p) in self.book.data.projects.iter().enumerate() {
                    let row = Row::new(shorten(&p.name, 30), Open(p.diagrams[0].id), "")
                        .checked(self.book.project().id == p.id);
                    rows.push(if i == 0 { row.group() } else { row });
                }
                rows.extend([
                    r("Rename project", RenameProject, "").group(),
                    r("Delete project…", RemoveProject, ""),
                ]);
                rows
            }
            Menu::Edit => vec![
                r("Undo", Undo, "Ctrl+Z"),
                r("Redo", Redo, "Ctrl+Shift+Z"),
                r("Cut", Cut, "Ctrl+X").group(),
                r("Copy", Copy, "Ctrl+C"),
                r("Paste", Paste, "Ctrl+V"),
                r("Duplicate", Duplicate, "Ctrl+D"),
                r("Delete", Delete, "Del"),
                r("Select all", SelectAll, "Ctrl+A").group(),
                r("Edit label", Rename, "Enter"),
                r(lock, Lock, "Ctrl+L"),
                r(page_lock, LockPage, "Ctrl+Shift+L"),
            ],
            Menu::View => vec![
                r("Diagram", Diagram, "").checked(self.view.flat),
                r("Orbit", Orbit, "").checked(!self.view.flat),
                r("Fit diagram", Fit, "F").group(),
                r("Zoom in", Zoom(1.2), "+"),
                r("Zoom out", Zoom(1. / 1.2), "-"),
                r("Shape library", Left, "")
                    .checked(self.panels.visible(Side::Shapes))
                    .group(),
                r("Inspector", Right, "").checked(self.panels.visible(Side::Inspector)),
                r("Grid", Grid, "Ctrl+G").checked(self.view.grid),
                r("Snap to grid", Snap, "").checked(self.view.snap),
                r("Labels", Labels, "").checked(self.view.labels),
                r("Animation", Motion, "").checked(self.view.motion),
                r("View and sound…", Settings, "").group(),
            ],
            Menu::Insert => Kind::ALL
                .into_iter()
                .map(|k| {
                    r(
                        k.name(),
                        Tool(T::Place(k)),
                        match k {
                            Kind::Text => "T",
                            Kind::Note => "N",
                            _ => "",
                        },
                    )
                    .checked(self.tool == T::Place(k))
                })
                .collect(),
            Menu::Arrange => vec![
                r("Bring to front", Front, ""),
                r("Send to back", Back, ""),
                r("Align left", Align(Position::Left), "").group(),
                r("Center horizontally", Align(Position::Center), ""),
                r("Align right", Align(Position::Right), ""),
                r("Align top", Align(Position::Top), "").group(),
                r("Center vertically", Align(Position::Middle), ""),
                r("Align bottom", Align(Position::Bottom), ""),
                r("Distribute horizontally", Align(Position::Horizontal), "").group(),
                r("Distribute vertically", Align(Position::Vertical), ""),
                r("Auto layout", Layout, "").group(),
            ],
            Menu::Pages => {
                let mut rows = vec![
                    r("New diagram", NewPage, "Ctrl+N"),
                    r("Rename diagram", RenamePage, ""),
                    r("Duplicate diagram", DuplicatePage, ""),
                    r("Set as master", MakeMaster, ""),
                    r(page_lock, LockPage, "Ctrl+Shift+L"),
                    r("Delete diagram…", RemovePage, ""),
                ];
                rows.extend(
                    pages()
                        .enumerate()
                        .map(|(i, page)| if i == 0 { page.group() } else { page }),
                );
                rows
            }
            Menu::Context if !self.book.selection.is_empty() => {
                let mut rows = vec![];
                if let Some(id) = self.book.single() {
                    rows.push(r("Edit label", Rename, "Enter"));
                    if let Some(n) = self.book.page().node(id) {
                        rows.push(r(
                            if n.detail.is_some() {
                                "Open detail diagram"
                            } else {
                                "Create detail diagram"
                            },
                            Detail,
                            "",
                        ));
                    }
                }
                rows.extend([
                    r("Cut", Cut, "Ctrl+X"),
                    r("Copy", Copy, "Ctrl+C"),
                    r("Duplicate", Duplicate, "Ctrl+D"),
                    r(lock, Lock, "Ctrl+L").group(),
                    r("Bring to front", Front, ""),
                    r("Send to back", Back, ""),
                    r("Delete", Delete, "Del").group(),
                ]);
                rows
            }
            Menu::Quick | Menu::Context => vec![
                r("Select", Tool(T::Select), "V"),
                r("Pan", Tool(T::Hand), "H"),
                r("Connect", Tool(T::Connect), "C"),
                r("Text", Tool(T::Place(Kind::Text)), "T"),
                r("Note", Tool(T::Place(Kind::Note)), "N"),
                r("Undo", Undo, "Ctrl+Z").group(),
                r("Redo", Redo, "Ctrl+Shift+Z"),
                r("Paste", Paste, "Ctrl+V"),
                r("Select all", SelectAll, "Ctrl+A"),
                r("Fit diagram", Fit, "F").group(),
                r("Projects and diagrams", Inventory, "Ctrl+K"),
                r("Controls", Help, "F1"),
            ],
        }
    }
    pub(super) fn popup(&mut self, ctx: &Context) {
        let Some((menu, anchor)) = self.menu else {
            return;
        };
        let rows = self.rows(menu);
        let screen = ctx.content_rect().shrink(6.);
        let width = 245.0_f32.min(screen.width() - 18.);
        let height = rows
            .iter()
            .map(|r| if r.separate { 39. } else { 30. })
            .sum::<f32>()
            + 18.;
        let pt = pos2(
            anchor
                .x
                .min(screen.right() - width - 18.)
                .max(screen.left()),
            anchor.y.min(screen.bottom() - height).max(screen.top()),
        );
        let mut selected = None;
        let area = Area::new(Id::new(("drawing menu", menu as u8)))
            .order(Order::Foreground)
            .fixed_pos(pt)
            .movable(false)
            .show(ctx, |ui| {
                Frame::popup(ui.style())
                    .inner_margin(6)
                    .corner_radius(7)
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing = Vec2::ZERO;
                        ScrollArea::vertical()
                            .max_height((screen.height() - 18.).max(30.))
                            .show(ui, |ui| {
                                ui.set_width(width);
                                for row in rows {
                                    if row.separate {
                                        ui.separator();
                                    }
                                    let (r, resp) =
                                        ui.allocate_exact_size(vec2(width, 30.), Sense::click());
                                    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
                                    let p =
                                        ui.painter().with_clip_rect(r.intersect(ui.clip_rect()));
                                    if resp.hovered() {
                                        p.rect_filled(r, 4., LINE);
                                    }
                                    if row.checked {
                                        glyph(
                                            &p,
                                            Icon::Check,
                                            r.left_center() + vec2(12., 0.),
                                            15.,
                                            BLUE,
                                        )
                                    }
                                    let c = if matches!(
                                        row.act,
                                        Act::Delete | Act::RemovePage | Act::RemoveProject
                                    ) {
                                        RED
                                    } else if row.checked {
                                        BLUE
                                    } else {
                                        FG
                                    };
                                    text(
                                        &p,
                                        r.left_center() + vec2(25., 0.),
                                        A::LEFT_CENTER,
                                        &row.label,
                                        14.,
                                        c,
                                    );
                                    if !row.key.is_empty() {
                                        text(
                                            &p,
                                            r.right_center() - vec2(9., 0.),
                                            A::RIGHT_CENTER,
                                            row.key,
                                            12.,
                                            MUTED,
                                        );
                                    }
                                    if resp.clicked() {
                                        selected = Some(row.act)
                                    }
                                }
                            });
                    });
            });
        if let Some(action) = selected {
            self.act(action)
        } else if ctx.input(|i| {
            i.key_pressed(Key::Escape)
                || i.pointer.any_pressed()
                    && i.pointer
                        .interact_pos()
                        .is_some_and(|p| !area.response.rect.contains(p))
        }) {
            self.menu = None
        }
    }
}
