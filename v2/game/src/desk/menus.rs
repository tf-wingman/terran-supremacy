//! Extended controls and navigation for large project inventories.
use super::*;
use editor::icons::{Icon, glyph};
use skin::*;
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
    fn icon(&self) -> Icon {
        use Act::*;
        match self.act {
            NewProject | NewPage => Icon::Plus,
            Open(_) => Icon::Page,
            RenameProject | RenamePage | Rename => Icon::Pen,
            RemoveProject | RemovePage | Delete => Icon::Delete,
            DuplicatePage | Copy | Duplicate => Icon::Copy,
            MakeMaster => Icon::Master,
            Inventory => Icon::Pages,
            Export(_) => Icon::Export,
            Import => Icon::Import,
            Reload => Icon::Refresh,
            Recover => Icon::Save,
            Undo => Icon::Undo,
            Redo => Icon::Redo,
            Cut => Icon::Left,
            Paste => Icon::Paste,
            SelectAll => Icon::Select,
            Lock | LockPage => Icon::Lock,
            Fit => Icon::Fit,
            Focus => Icon::Search,
            Zoom(k) if k > 1. => Icon::Plus,
            Zoom(_) => Icon::Minus,
            Align(_) => Icon::Align,
            Layout => Icon::Layout,
            Front => Icon::Right,
            Back => Icon::Left,
            Grid | Snap | Diagram => Icon::Grid,
            Labels => Icon::Eye,
            Motion => Icon::Play,
            Left => Icon::Library,
            Right => Icon::Inspector,
            Settings => Icon::Gear,
            Orbit => Icon::Orbit,
            _ => Icon::Chevron,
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
        self.panels.command = 0;
        self.panels.menu_fresh = true;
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
                if self.recovery_needed() {
                    rows[0].separate = true;
                    rows.insert(0, r("Recover unsaved changes", Recover, ""));
                }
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
                r("Focus selection", Focus, "Z"),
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
            Menu::Command => Vec::new(),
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
                let mut rows: Vec<_> = pages().collect();
                rows.extend([
                    r("New diagram", NewPage, "Ctrl+N").group(),
                    r("Rename diagram", RenamePage, ""),
                    r("Duplicate diagram", DuplicatePage, ""),
                    r("Set as master", MakeMaster, ""),
                    r(page_lock, LockPage, "Ctrl+Shift+L"),
                    r("Delete diagram…", RemovePage, ""),
                ]);
                rows
            }
        }
    }
    pub(super) fn popup(&mut self, ctx: &Context) {
        let Some((menu, anchor)) = self.menu else {
            return;
        };
        let fresh = std::mem::take(&mut self.panels.menu_fresh);
        if menu == Menu::Command {
            return self.command_deck(ctx);
        }
        let (label, icon) = match menu {
            Menu::Command => unreachable!(),
            Menu::Project => ("Projects", Icon::Folder),
            Menu::File => ("Project operations", Icon::Save),
            Menu::Edit => ("Selection", Icon::Select),
            Menu::View => ("Map controls", Icon::Orbit),
            Menu::Arrange => ("Formation", Icon::Layout),
            Menu::Pages => ("Diagrams", Icon::Pages),
            Menu::Export => ("Export", Icon::Export),
        };
        let rows = self.rows(menu);
        let screen = ctx.content_rect().shrink(5.);
        let width = 314_f32.min(screen.width().max(1.));
        let height = (rows
            .iter()
            .map(|r| if r.separate { 41. } else { 32. })
            .sum::<f32>()
            + 54.)
            .min(screen.height().max(1.));
        let at = anchor.min(screen.max - vec2(width, height)).max(screen.min);
        let mut selected = None;
        let mut close = false;
        let n = rows.len();
        let (down, up, moved) = ctx.input(|i| {
            (
                i.num_presses(Key::ArrowDown),
                i.num_presses(Key::ArrowUp),
                i.pointer.delta() != Vec2::ZERO,
            )
        });
        let key = !fresh && (down > 0 || up > 0);
        if fresh {
            self.panels.command = rows.iter().position(|r| r.checked).unwrap_or(0);
        } else if key {
            self.panels.command = (self.panels.command + down + n - up % n) % n;
            self.audio.cue(Cue::Step);
        }
        let confirm = !fresh && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter));
        let area = Area::new(Id::new(("bridge menu", menu as u8)))
            .order(Order::Foreground)
            .fixed_pos(at)
            .movable(false)
            .fade_in(false)
            .show(ctx, |ui| {
                ui.set_min_size(vec2(width, height));
                let shell = Rect::from_min_size(ui.min_rect().min, vec2(width, height));
                let p = &ui.painter().clone();
                plate(p, shell, 10., GOLD);
                let start = shell.min;
                glyph(p, icon, start + vec2(23., 22.), 19., GOLD);
                title(p, start + vec2(43., 22.), A::LEFT_CENTER, label, 18., WHITE);
                let dismiss =
                    Rect::from_center_size(shell.right_top() + vec2(-20., 21.), Vec2::splat(32.));
                let x = target(ui, dismiss, "dismiss", "Close  ·  Esc");
                glyph(
                    p,
                    Icon::Close,
                    dismiss.center(),
                    16.,
                    if x.hovered() { GOLD } else { STEEL },
                );
                close = x.clicked();
                let body = Rect::from_min_max(start + vec2(7., 44.), shell.max - vec2(7., 10.));
                line(
                    p,
                    body.left_top(),
                    body.right_top(),
                    STEEL.gamma_multiply(0.45),
                    1.,
                );
                ui.scope_builder(UiBuilder::new().max_rect(body), |ui| {
                    ui.set_clip_rect(body.intersect(ui.clip_rect()));
                    ui.spacing_mut().item_spacing = Vec2::ZERO;
                    ScrollArea::vertical()
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            let w = ui.available_width();
                            for (i, row) in rows.into_iter().enumerate() {
                                if row.separate {
                                    let (sep, _) =
                                        ui.allocate_exact_size(vec2(w, 9.), Sense::hover());
                                    line(
                                        ui.painter(),
                                        sep.left_center(),
                                        sep.right_center(),
                                        STEEL.gamma_multiply(0.37),
                                        1.,
                                    );
                                }
                                let (r, response) = ui.allocate_exact_size(
                                    vec2(w, 32.),
                                    Sense::click() - Sense::focusable_noninteractive(),
                                );
                                let response = response.on_hover_cursor(CursorIcon::PointingHand);
                                if response.hovered() && moved && !key {
                                    self.panels.command = i;
                                }
                                let hot = self.panels.command == i;
                                if hot && (key || fresh) {
                                    response.scroll_to_me(None);
                                }
                                if response.clicked() || hot && confirm {
                                    selected = Some(row.act);
                                }
                                if !ui.is_rect_visible(r) {
                                    continue;
                                }
                                let p = ui.painter().with_clip_rect(r.intersect(ui.clip_rect()));
                                if hot {
                                    blade(&p, r.shrink(1.), 7., false, true);
                                }
                                let c = if matches!(
                                    row.act,
                                    Act::Delete
                                        | Act::RemovePage
                                        | Act::RemoveProject
                                        | Act::Recover
                                ) {
                                    RED
                                } else if row.checked || hot {
                                    GOLD
                                } else {
                                    WHITE
                                };
                                glyph(
                                    &p,
                                    if row.checked { Icon::Check } else { row.icon() },
                                    r.left_center() + vec2(18., 0.),
                                    16.,
                                    if row.checked || hot { c } else { ICE },
                                );
                                let mut name = r;
                                name.min.x += 36.;
                                name.max.x -= 13.;
                                if !row.key.is_empty() && !self.pad_active {
                                    let key = p.layout_no_wrap(
                                        row.key.to_owned(),
                                        FontId::proportional(12.),
                                        MUTED,
                                    );
                                    name.max.x -= key.size().x + 12.;
                                    p.galley(
                                        r.right_center()
                                            - vec2(key.size().x + 13., key.size().y * 0.5),
                                        key,
                                        MUTED,
                                    );
                                }
                                nameplate(&p, name, &row.label, 15., c);
                            }
                        });
                });
            });
        if let Some(action) = selected {
            self.act(action)
        } else if close
            || (!fresh
                && ctx.input(|i| {
                    i.key_pressed(Key::Escape)
                        || i.pointer.any_pressed()
                            && i.pointer
                                .interact_pos()
                                .is_some_and(|p| !area.response.rect.contains(p))
                }))
        {
            self.menu = None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn arrow_then_enter_switches_from_current_diagram_to_the_next() {
        let ctx = Context::default();
        let mut fonts = FontDefinitions::default();
        fonts.families.insert(
            FontFamily::Name("Display".into()),
            fonts.families[&FontFamily::Proportional].clone(),
        );
        ctx.set_fonts(fonts);
        let mut d = Desk::default();
        let diagrams = &d.book.project().diagrams;
        let target = diagrams[1].id;
        d.open(diagrams[0].id);
        d.toggle_menu(Menu::Pages, pos2(1195., 660.));
        for stroke in [None, Some(Key::ArrowDown), Some(Key::Enter)] {
            let input = RawInput {
                screen_rect: Some(rect(0., 0., 1200., 680.)),
                events: stroke
                    .into_iter()
                    .map(|key| Event::Key {
                        key,
                        physical_key: None,
                        pressed: true,
                        repeat: false,
                        modifiers: Modifiers::NONE,
                    })
                    .collect(),
                ..RawInput::default()
            };
            let _ = ctx.run(input, |ctx| d.popup(ctx));
        }
        assert!(d.menu.is_none());
        assert_eq!(d.book.page().id, target);
    }
}
