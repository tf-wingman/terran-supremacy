//! Fixed-height navigation and command bars. Width is reserved for the
//! drawing surface first. Optional controls are also in the menus.
use super::*;
use editor::icons::{Icon, action_button, glyph, icon_button};

fn action_left(w: f32, inspector: bool) -> f32 {
    let reserve = if w >= 1010. {
        388.
    } else if w >= 860. {
        260.
    } else if w >= 680. {
        191.
    } else {
        74.
    };
    w - reserve - if inspector { 0. } else { 72. }
}

fn divider(p: &Painter, x: f32, y: f32, height: f32) {
    line(p, pos2(x, y), pos2(x, y + height), LINE, 1.);
}
fn hot(ui: &mut Ui, r: Rect, id: impl std::hash::Hash, active: bool) -> Response {
    let response = ui
        .interact(r, ui.make_persistent_id(id), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    if response.hovered() || active {
        ui.painter()
            .rect_filled(r, 4., if active { RAISED } else { LINE });
    }
    response
}
impl Desk {
    pub(super) fn header(&mut self, ui: &mut Ui, w: f32) {
        let p = ui.painter().clone();
        p.rect_filled(rect(0., 0., w, 60.), 0., PANEL);
        let brand = if w >= 925. { 196. } else { 63. };
        let brand_rect = rect(5., 4., brand - 11., 52.);
        if hot(ui, brand_rect, "brand", false)
            .on_hover_text("Projects and diagrams  ·  Ctrl+K")
            .clicked()
        {
            self.act(Act::Inventory)
        }
        logo(&p, rect(13., 7., 45., 45.));
        if brand > 100. {
            title(&p, pos2(68., 20.), A::LEFT_CENTER, "TERRAN", 21., FG);
            title(&p, pos2(69., 41.), A::LEFT_CENTER, "SUPREMACY", 14., AMBER);
        }
        divider(&p, brand, 10., 40.);
        let x = brand + 13.;
        let actions = action_left(w, self.panels.visible(Side::Inspector));
        let project = shorten(
            &self.book.project().name,
            if w >= 1040. {
                37
            } else if w >= 710. {
                23
            } else {
                14
            },
        );
        let mut job =
            egui::text::LayoutJob::simple_singleline(project, FontId::proportional(17.), FG);
        job.wrap.max_width = (actions - x - 61.).max(25.);
        job.wrap.max_rows = 1;
        job.wrap.break_anywhere = true;
        let g = p.layout_job(job);
        let r = rect(x - 4., 4., g.size().x + 53., 28.);
        let on = self.menu.is_some_and(|m| m.0 == Menu::Project);
        if hot(ui, r, "project", on)
            .on_hover_text("Switch project")
            .clicked()
        {
            self.toggle_menu(Menu::Project, r.left_bottom())
        }
        glyph(
            &p,
            Icon::Folder,
            r.left_center() + vec2(14., 1.),
            19.,
            AMBER,
        );
        glyph(
            &p,
            Icon::Chevron,
            r.right_center() - vec2(14., 0.),
            15.,
            MUTED,
        );
        p.galley(r.left_center() + vec2(28., -g.size().y * 0.5), g, FG);
        if r.right() + 102. < actions {
            let status = self.net.status();
            let color = match status {
                "Saved" => MINT,
                "Offline" | "Conflict" | "Save failed" => RED,
                _ => AMBER,
            };
            let mid = r.right_center() + vec2(17., 0.);
            glyph(
                &p,
                if status == "Saved" {
                    Icon::Check
                } else {
                    Icon::Refresh
                },
                mid,
                14.,
                color,
            );
            text(
                &p,
                mid + vec2(11., 0.),
                A::LEFT_CENTER,
                status,
                12.5,
                if status == "Saved" { MUTED } else { color },
            );
        }
        let mut next = x - 8.;
        let menu_limit = if w < 680. { w - 3. } else { actions - 3. };
        for (menu, label, width) in [
            (Menu::File, "File", 40.),
            (Menu::Edit, "Edit", 43.),
            (Menu::View, "View", 49.),
            (Menu::Arrange, "Arrange", 69.),
            (Menu::Insert, "Insert", 54.),
            (Menu::Pages, "Diagram", 73.),
        ] {
            if next + width > menu_limit {
                break;
            }
            let r = rect(next, 32., width, 25.);
            let on = self.menu.is_some_and(|m| m.0 == menu);
            let response = hot(ui, r, ("menu", label), on);
            text(
                &p,
                r.center(),
                A::CENTER_CENTER,
                label,
                13.5,
                if on || response.hovered() { FG } else { MUTED },
            );
            if response.clicked() {
                self.toggle_menu(menu, r.left_bottom())
            }
            next += width;
        }
        if next + 50. < menu_limit && button(ui, rect(next, 32., 46., 25.), "Help", false) {
            self.act(Act::Help)
        }
        if !self.panels.visible(Side::Inspector) {
            self.voice_icons(ui, pos2(actions, if w < 680. { 2. } else { 15. }));
        }
        self.header_actions(ui, w);
    }
    fn header_actions(&mut self, ui: &mut Ui, w: f32) {
        if w < 680. {
            let plan = rect(w - 38., 2., 32., 29.);
            ui.painter()
                .rect_filled(plan, 5., AMBER.gamma_multiply(0.35));
            if icon_button(ui, plan, Icon::Plan, "Create plan", false, true).clicked() {
                self.new_plan()
            }
        } else {
            let r = rect(w - 151., 12., 135., 36.);
            if action_button(ui, r, "Create plan", Icon::Plan, Some(AMBER)).clicked() {
                self.new_plan()
            }
        }
        if w < 860. {
            let fleet = if w < 680. {
                rect(w - 74., 2., 32., 29.)
            } else {
                rect(w - 191., 13., 34., 34.)
            };
            if icon_button(ui, fleet, Icon::Fleet, "Open Fleet", false, true).clicked() {
                self.inspect(Panel::Fleet)
            }
        } else {
            let r = rect(w - 260., 12., 100., 36.);
            let active = self
                .net
                .runs
                .iter()
                .filter(|r| r.phase.active() && r.brief.project_id == self.book.project().id)
                .count();
            let label = if active == 0 {
                "Fleet".to_string()
            } else {
                format!("Fleet  {active}")
            };
            if action_button(ui, r, &label, Icon::Fleet, None).clicked() {
                self.inspect(Panel::Fleet)
            }
        }
        if w >= 1010. {
            if icon_button(
                ui,
                rect(w - 388., 13., 34., 34.),
                Icon::Controller,
                "Keyboard and controller help  ·  F1",
                false,
                true,
            )
            .clicked()
            {
                self.act(Act::Help)
            }
            if icon_button(
                ui,
                rect(w - 350., 13., 34., 34.),
                if self.mute { Icon::Mute } else { Icon::Volume },
                "Toggle music and effects",
                self.mute,
                true,
            )
            .clicked()
            {
                self.mute = !self.mute;
                self.apply_mix()
            }
            if icon_button(
                ui,
                rect(w - 312., 13., 34., 34.),
                Icon::Gear,
                "View and sound settings",
                false,
                true,
            )
            .clicked()
            {
                self.act(Act::Settings)
            }
        }
    }

    pub(super) fn toolbar(&mut self, ui: &mut Ui, w: f32) {
        let p = ui.painter().clone();
        p.rect_filled(rect(0., 60., w, 44.), 0., RAISED);
        for y in [60., 103.] {
            line(&p, pos2(0., y), pos2(w, y), LINE, 1.)
        }
        let step = if w >= 1160. { 35. } else { 31. };
        let mut x = 10.;
        let selected = !self.book.selection.is_empty();
        let locked = self.selection_locked();
        let mut items = vec![
            (
                Icon::Library,
                "Show shapes",
                Act::Left,
                self.panels.visible(Side::Shapes),
                true,
                true,
            ),
            (
                Icon::Undo,
                "Undo  ·  Ctrl+Z",
                Act::Undo,
                false,
                self.book.can_undo(),
                false,
            ),
            (
                Icon::Redo,
                "Redo  ·  Ctrl+Shift+Z",
                Act::Redo,
                false,
                self.book.can_redo(),
                true,
            ),
        ];
        if w >= 980. {
            items.extend([
                (
                    Icon::Copy,
                    "Copy  ·  Ctrl+C",
                    Act::Copy,
                    false,
                    selected,
                    false,
                ),
                (
                    Icon::Paste,
                    "Paste  ·  Ctrl+V",
                    Act::Paste,
                    false,
                    !self.book.page().locked,
                    false,
                ),
                (
                    Icon::Delete,
                    "Delete  ·  Del",
                    Act::Delete,
                    false,
                    selected && !locked,
                    true,
                ),
            ]);
        }
        for (icon, label, tool) in [
            (Icon::Select, "Select  ·  V", Tool::Select),
            (Icon::Hand, "Pan  ·  H", Tool::Hand),
            (Icon::Link, "Connect  ·  C", Tool::Connect),
            (Icon::Text, "Text  ·  T", Tool::Place(Kind::Text)),
            (Icon::Note, "Note  ·  N", Tool::Place(Kind::Note)),
        ] {
            items.push((
                icon,
                label,
                Act::Tool(tool),
                tool == self.tool,
                true,
                icon == Icon::Note,
            ));
        }
        if w >= 810. {
            items.push((
                if locked { Icon::Lock } else { Icon::Unlock },
                if selected {
                    "Lock or unlock selection  ·  Ctrl+L"
                } else {
                    "Lock or unlock diagram  ·  Ctrl+L"
                },
                Act::Lock,
                locked,
                true,
                false,
            ));
        }
        if w >= 1090. {
            items.push((
                Icon::Layout,
                "Auto layout",
                Act::Layout,
                false,
                !self.book.page().locked,
                false,
            ));
            items.push((
                Icon::Grid,
                "Grid  ·  Ctrl+G",
                Act::Grid,
                self.view.grid,
                true,
                true,
            ));
        }
        let segment = w - 241.;
        let stop = if w >= 620. { segment } else { w - 45. };
        for (icon, label, act, on, enabled, sep) in items {
            if x + step > stop {
                break;
            }
            if icon_button(ui, rect(x, 66., step - 2., 32.), icon, label, on, enabled).clicked() {
                self.act(act)
            }
            x += step;
            if sep {
                divider(&p, x + 7., 70., 24.);
                x += 16.
            }
        }
        if x + 181. < stop {
            if icon_button(
                ui,
                rect(x, 66., 32., 32.),
                Icon::Minus,
                "Zoom out",
                false,
                true,
            )
            .clicked()
            {
                self.act(Act::Zoom(1. / 1.2))
            }
            if button(
                ui,
                rect(x + 32., 66., 57., 32.),
                &format!("{:.0}%", self.view.scale * 100.),
                false,
            ) {
                self.view
                    .zoom(1. / self.view.scale, self.view.area.center())
            }
            if icon_button(
                ui,
                rect(x + 89., 66., 32., 32.),
                Icon::Plus,
                "Zoom in",
                false,
                true,
            )
            .clicked()
            {
                self.act(Act::Zoom(1.2))
            }
            x += 125.;
        }
        if x + 36. < stop
            && icon_button(
                ui,
                rect(x, 66., 32., 32.),
                Icon::Fit,
                "Fit diagram  ·  F",
                false,
                true,
            )
            .clicked()
        {
            self.act(Act::Fit)
        }
        if w >= 620. {
            p.rect_filled(rect(segment, 65., 185., 34.), 6., DEEP);
            for (r, icon, label, active, act) in [
                (
                    rect(segment + 2., 67., 99., 30.),
                    Icon::Connect,
                    "Diagram",
                    self.view.flat,
                    Act::Diagram,
                ),
                (
                    rect(segment + 101., 67., 82., 30.),
                    Icon::Orbit,
                    "Orbit",
                    !self.view.flat,
                    Act::Orbit,
                ),
            ] {
                let resp = hot(ui, r, ("mode", label), active);
                if active {
                    p.rect_filled(r, 5., C::from_rgb(25, 64, 89));
                    outline(&p, r, C::from_rgb(46, 99, 132), 5.)
                }
                let c = if active {
                    BLUE
                } else if resp.hovered() {
                    FG
                } else {
                    MUTED
                };
                glyph(&p, icon, r.left_center() + vec2(18., 0.), 17., c);
                text(
                    &p,
                    r.left_center() + vec2(33., 0.),
                    A::LEFT_CENTER,
                    label,
                    14.,
                    c,
                );
                if resp.clicked() {
                    self.act(act)
                }
            }
        }
        if icon_button(
            ui,
            rect(w - 42., 66., 32., 32.),
            Icon::Inspector,
            "Show inspector",
            self.panels.visible(Side::Inspector),
            true,
        )
        .clicked()
        {
            self.act(Act::Right)
        }
    }

    pub(super) fn tabs(&mut self, ui: &mut Ui, area: Rect) {
        let p = ui.painter().clone();
        let y = area.bottom();
        p.rect_filled(rect(area.left(), y, area.width(), 40.), 0., PANEL);
        line(&p, area.left_bottom(), area.right_bottom(), LINE, 1.);
        let menu = rect(area.left() + 4., y + 4., 32., 32.);
        if icon_button(ui, menu, Icon::Pages, "Diagram menu", false, true).clicked() {
            self.toggle_menu(Menu::Pages, menu.min)
        }
        let pages = &self.book.project().diagrams;
        let current = self.book.page().id;
        let compact = area.width() < 660.;
        let mut names = Vec::new();
        let mut used = 0.;
        for (i, d) in pages.iter().enumerate() {
            let label = shorten(&d.name, if compact { 14 } else { 21 });
            let g = p.layout_no_wrap(label, FontId::proportional(14.), FG);
            let icon = if d.locked {
                Some(Icon::Lock)
            } else if i == 0 {
                Some(Icon::Master)
            } else {
                None
            };
            let width = g.size().x + 28. + if icon.is_some() { 22. } else { 0. };
            if used + width > area.width() - 82. {
                if current != d.id {
                    continue;
                }
                while !names.is_empty() && used + width > area.width() - 82. {
                    let (_, _, _, w) = names.pop().unwrap();
                    used -= w;
                }
            }
            names.push((d.id, g, icon, width));
            used += width;
        }
        let mut x = menu.right() + 3.;
        for (id, g, icon, width) in names {
            let r = rect(x, y + 1., width, 39.);
            if r.right() > area.right() - 39. {
                break;
            }
            let active = current == id;
            let resp = hot(ui, r, id, active);
            if active {
                line(&p, r.left_top(), r.right_top(), BLUE, 2.)
            }
            let c = if active { BLUE } else { FG };
            let mut start = x + 14.;
            if let Some(icon) = icon {
                glyph(
                    &p,
                    icon,
                    pos2(start + 7., r.center().y),
                    16.,
                    if icon == Icon::Master { AMBER } else { MUTED },
                );
                start += 22.
            }
            p.galley_with_override_text_color(pos2(start, r.center().y - g.size().y * 0.5), g, c);
            if resp.clicked() || resp.secondary_clicked() {
                if !active {
                    self.open(id)
                }
                if resp.secondary_clicked() {
                    self.toggle_menu(Menu::Pages, r.min)
                }
            }
            if resp.double_clicked() {
                self.act(Act::RenamePage)
            }
            x += width
        }
        if icon_button(
            ui,
            rect(x + 3., y + 4., 32., 32.),
            Icon::Plus,
            "New diagram  ·  Ctrl+N",
            false,
            true,
        )
        .clicked()
        {
            self.act(Act::NewPage)
        }
        if area.right() - x > 230. {
            let d = self.book.page();
            text(
                &p,
                area.right_bottom() + vec2(-15., 20.),
                A::RIGHT_CENTER,
                counts(d.nodes.len(), d.links.len()),
                12.,
                MUTED,
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diagram_menu_and_drawing_mode_have_distinct_targets() {
        let ctx = Context::default();
        let mut fonts = FontDefinitions::default();
        let normal = fonts.families[&FontFamily::Proportional].clone();
        fonts
            .families
            .insert(FontFamily::Name("Display".into()), normal);
        ctx.set_fonts(fonts);
        let mut desk = Desk::default();
        let mut draw = |pos: Pos2, down: bool| {
            let events = vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed: down,
                    modifiers: Modifiers::NONE,
                },
            ];
            let _ = ctx.run(
                RawInput {
                    events,
                    screen_rect: Some(rect(0., 0., 1400., 800.)),
                    ..Default::default()
                },
                |ctx| {
                    CentralPanel::default().frame(Frame::NONE).show(ctx, |ui| {
                        desk.header(ui, 1400.);
                        desk.toolbar(ui, 1400.);
                    });
                },
            );
            (desk.menu.is_some(), desk.view.flat)
        };
        draw(pos2(10., 600.), false);
        draw(pos2(1204., 81.), true);
        assert_eq!(draw(pos2(1204., 81.), false), (false, true));
        draw(pos2(485., 41.), true);
        assert_eq!(draw(pos2(485., 41.), false), (true, true));
    }
}
