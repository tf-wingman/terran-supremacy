//! Short dialogs keep their actions in view. Taller forms can scroll on a
//! small display without covering the close and microphone controls.
use super::*;
use crate::voice::Mode;
use editor::icons::{Icon, icon_button};

impl Dialog {
    fn icon(self) -> Icon {
        match self {
            Self::Name(Name::NewProject | Name::Project) => Icon::Folder,
            Self::Name(Name::NewPage | Name::Detail(_)) => Icon::Page,
            Self::Name(_) => Icon::Pen,
            Self::Delete(_) => Icon::Delete,
            Self::Inventory => Icon::Pages,
            Self::Help => Icon::Controller,
            Self::Settings => Icon::Gear,
            Self::Recovery | Self::Discard => Icon::Refresh,
            Self::Plan => Icon::Plan,
            Self::Report(_) => Icon::Fleet,
        }
    }
    fn title(self) -> &'static str {
        match self {
            Self::Name(n) => n.title(),
            Self::Delete(true) => "Delete project?",
            Self::Delete(false) => "Delete diagram?",
            Self::Inventory => "Projects and diagrams",
            Self::Help => "Flight manual",
            Self::Settings => "View and sound",
            Self::Discard => "Reload saved diagrams?",
            Self::Recovery => "Recover unsaved changes",
            Self::Plan => "Create plan",
            Self::Report(_) => "Assignment",
        }
    }
}

impl Desk {
    pub(in crate::desk) fn dialog_mic(&mut self, ui: &mut Ui, can_dictate: bool) {
        let current = self.comms.voice.mode();
        let active = matches!(current, Some(Mode::Dictate | Mode::Emma));
        if can_dictate || active {
            let label = if active {
                "Stop mic"
            } else {
                "Dictate  ·  F3"
            };
            let (r, _) = ui.allocate_exact_size(Vec2::splat(30.), Sense::hover());
            if active {
                ui.painter().rect_filled(r, 5., AMBER.gamma_multiply(0.3));
            }
            if icon_button(
                ui,
                r,
                if active { Icon::Stop } else { Icon::Mic },
                label,
                active,
                true,
            )
            .clicked()
            {
                self.toggle_voice(
                    if active {
                        current.unwrap()
                    } else {
                        Mode::Dictate
                    },
                    ui.ctx(),
                );
            }
        }
    }

    pub(in crate::desk) fn dialogs(&mut self, ctx: &Context) {
        let Some(dialog) = self.dialog else { return };
        if let Dialog::Report(id) = dialog {
            return self.run_dialog(ctx, id);
        }
        let mut close = false;
        let mut action = None;
        let screen = ctx.content_rect();
        let title = if dialog == Dialog::Plan && self.revising() {
            "Revise plan"
        } else {
            dialog.title()
        };
        let tint = if matches!(dialog, Dialog::Delete(_) | Dialog::Discard) {
            RED
        } else {
            skin::GOLD
        };
        let dismissed = skin::console(ctx, Id::new(("dialog", title)), tint, |ui| {
            // ScrollArea otherwise inherits egui's 400-point popup height.
            ui.set_max_height((screen.height() - 54.).max(120.));
            ui.set_width((screen.width() - 54.).clamp(208., 455.));
            ui.spacing_mut().item_spacing = vec2(8., 10.);
            ui.horizontal(|ui| {
                ui.set_height(32.);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let (r, _) = ui.allocate_exact_size(Vec2::splat(30.), Sense::hover());
                    close = icon_button(ui, r, Icon::Close, "Close  ·  Esc", false, true).clicked();
                    self.dialog_mic(
                        ui,
                        matches!(dialog, Dialog::Name(_) | Dialog::Plan | Dialog::Inventory),
                    );
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        skin::console_title(ui, dialog.icon(), title, tint);
                    });
                });
            });
            ui.separator();
            ScrollArea::vertical().auto_shrink([false, true]).max_height((screen.height()-130.).max(80.)).show(ui, |ui| {
                    match dialog {
                        Dialog::Plan => close |= self.plan_dialog(ui),
                        Dialog::Report(_) => {}
                        Dialog::Name(n) => close |= self.name_field(ui, n),
                        Dialog::Inventory => action = self.inventory(ui),
                        Dialog::Delete(project) => {
                            let what = if project { &self.book.project().name } else { &self.book.page().name };
                            ui.label(format!("Remove “{what}” from your library? Completed releases stay on disk."));
                            if ui.button(RichText::new("Delete").color(RED)).clicked() {
                                match self.book.remove_page(project) {
                                    Ok(()) => close = true,
                                    Err(s) => self.form_error = s,
                                }
                            }
                        }
                        Dialog::Recovery => {
                            let offline = self.net.status() == "Offline";
                            let can_copy = self.net.can_save_conflict_copies(&self.book);
                            ui.colored_label(AMBER, self.net.status());
                            if can_copy {
                                ui.label("Keep both versions. Every changed project in this window gets a new copy. The host keeps the originals, assignments and releases. This clears this window’s undo history.");
                                if ui.button("Keep local copies").clicked() {
                                    self.gesture.cancel(&mut self.book);
                                    match self.net.save_conflict_copies(&mut self.book) {
                                        Ok(count) => {
                                            self.tool = Tool::Select;
                                            self.panels.close();
                                            self.audio.cue(Cue::Confirm);
                                            self.show_notice(format!("Saving {} as local copies. Check for Saved on the ribbon.", quantity(count, "project")));
                                            close = true;
                                        }
                                        Err(error) => self.form_error = error,
                                    }
                                }
                                ui.separator();
                            } else if offline {
                                ui.label("The host is offline. Keep this window open while it reconnects. You can export the current project at any time.");
                            } else if self.recovery_needed() {
                                ui.label("Export each edited project before reloading. Use Import to add a saved copy to the library.");
                            } else {
                                ui.label("The host connection has recovered. Check the save indicator before closing this window.");
                            }
                            ui.label(&self.book.project().name);
                            ui.horizontal_wrapped(|ui| {
                                if ui.button("Export project JSON").clicked() {
                                    action = Some(Act::Export(Format::Json));
                                }
                                if !offline && self.recovery_needed() && ui.button("Reload from host…").clicked() {
                                    action = Some(Act::Reload);
                                }
                            });
                        }
                        Dialog::Discard => {
                            ui.label("Reloading discards unsaved changes in this window. Export a copy first if you need to keep them.");
                            if ui.button(RichText::new("Discard changes and reload").color(RED)).clicked() {
                                self.net.reload();
                                close = true;
                            }
                        }
                        Dialog::Settings => self.settings(ui),
                        Dialog::Help => help(ui),
                    }
                    if !self.form_error.is_empty() {
                        ui.colored_label(RED, &self.form_error);
                    }
                });
        });
        if close || dismissed || action.is_some() {
            self.dialog = None
        }
        if let Some(act) = action {
            self.act(act)
        }
    }

    fn name_field(&mut self, ui: &mut Ui, n: Name) -> bool {
        let response = ui.add(
            TextEdit::singleline(&mut self.field)
                .id(Id::new("name field"))
                .desired_width(f32::INFINITY)
                .hint_text("Name")
                .margin(vec2(10., 9.)),
        );
        if self.need_focus {
            response.request_focus();
            self.need_focus = false;
            if let Some(mut state) = TextEdit::load_state(ui.ctx(), response.id) {
                use egui::text::{CCursor, CCursorRange};
                state.cursor.set_char_range(Some(CCursorRange::two(
                    CCursor::new(0),
                    CCursor::new(self.field.chars().count()),
                )));
                state.store(ui.ctx(), response.id);
            }
        }
        let create = matches!(n, Name::NewPage | Name::NewProject | Name::Detail(_));
        if ui.button(if create { "Create" } else { "Save" }).clicked()
            || response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter))
        {
            match self.name(n) {
                Ok(()) => return true,
                Err(e) => self.form_error = e,
            }
        }
        false
    }

    fn inventory(&mut self, ui: &mut Ui) -> Option<Act> {
        let search = ui.add(
            TextEdit::singleline(&mut self.field)
                .id(Id::new("inventory search"))
                .hint_text("Find a project or diagram")
                .desired_width(f32::INFINITY)
                .margin(vec2(9., 7.)),
        );
        if self.need_focus {
            search.request_focus();
            self.need_focus = false;
        }
        let enter = search.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        let q = self.field.trim().to_lowercase();
        let mut action = None;
        let mut matches = 0;
        ScrollArea::vertical()
            .max_height((ui.ctx().content_rect().height() * 0.54).min(475.))
            .show(ui, |ui| {
                for project in &self.book.data.projects {
                    let all = project.name.to_lowercase().contains(&q);
                    if !all
                        && !project
                            .diagrams
                            .iter()
                            .any(|p| p.name.to_lowercase().contains(&q))
                    {
                        continue;
                    }
                    ui.label(RichText::new(&project.name).font(font(17.)).color(AMBER));
                    for (i, d) in project.diagrams.iter().enumerate() {
                        if !all && !d.name.to_lowercase().contains(&q) {
                            continue;
                        }
                        let badge = if i == 0 { "   /   Master" } else { "" };
                        let label = format!(
                            "{}{badge}    ·    {}",
                            d.name,
                            quantity(d.nodes.len(), "node")
                        );
                        let selected = d.id == self.book.page().id;
                        if ui.selectable_label(selected, label).clicked() || enter && matches == 0 {
                            action = Some(Act::Open(d.id));
                        }
                        matches += 1;
                    }
                    ui.separator();
                }
                if matches == 0 {
                    ui.label("No matching projects or diagrams.");
                }
            });
        ui.horizontal_wrapped(|ui| {
            if ui.button("New project").clicked() {
                action = Some(Act::NewProject)
            }
            if ui.button("New diagram").clicked() {
                action = Some(Act::NewPage)
            }
            if ui.button("Import diagram").clicked() {
                action = Some(Act::Import)
            }
        });
        action
    }

    fn settings(&mut self, ui: &mut Ui) {
        ui.label(RichText::new("Space background").color(MUTED));
        ui.horizontal_wrapped(|ui| {
            for (s, name) in [
                (Sky::Orbit, "Black hole"),
                (Sky::WhiteHole, "White hole"),
                (Sky::Gravastar, "Gravastar"),
                (Sky::DeepSpace, "Stars"),
            ] {
                if ui.selectable_value(&mut self.view.sky, s, name).clicked() {
                    self.view.flat = false;
                }
            }
        });
        ui.checkbox(&mut self.view.motion, "Animate ships and traffic");
        ui.checkbox(&mut self.view.grid, "Show grid");
        ui.checkbox(&mut self.view.snap, "Snap to grid");
        ui.checkbox(&mut self.view.labels, "Show labels");
        ui.separator();
        ui.label(
            RichText::new("Original score")
                .font(font(16.))
                .color(skin::ICE),
        );
        ui.horizontal_wrapped(|ui| {
            let w = ((ui.available_width() - ui.spacing().item_spacing.x) * 0.5).max(139.);
            for (index, name) in ["Orbital Dawn", "Voyage"].iter().enumerate() {
                let on = self.soundtrack == index;
                let (r, response) = ui.allocate_exact_size(vec2(w, 37.), Sense::click());
                let response = response.on_hover_cursor(CursorIcon::PointingHand);
                let p = ui.painter();
                skin::blade(
                    p,
                    r.shrink(1.),
                    8.,
                    on,
                    response.hovered() || response.has_focus(),
                );
                let color = if on { skin::WHITE } else { skin::ICE };
                let icon = if on && !self.mute && self.music > 0. {
                    Icon::Volume
                } else if on {
                    Icon::Mute
                } else {
                    Icon::Play
                };
                editor::icons::glyph(p, icon, r.left_center() + vec2(21., 0.), 17., color);
                title(
                    p,
                    r.left_center() + vec2(39., 0.),
                    A::LEFT_CENTER,
                    *name,
                    15.,
                    color,
                );
                if on && self.view.motion && !self.mute && self.music > 0. && w > 165. {
                    for n in 0..5 {
                        let mid = r.right_center() - vec2(16. + n as f32 * 4., 0.);
                        let dy = vec2(
                            0.,
                            2. + 6.
                                * (self.time as f32 * (3.1 + n as f32 * 0.6) + 1.5 * n as f32)
                                    .sin()
                                    .abs(),
                        );
                        line(p, mid - dy, mid + dy, skin::GOLD, 1.7);
                    }
                }
                if !on && response.clicked() {
                    self.soundtrack = index;
                    self.audio.soundtrack(index);
                }
            }
        });
        volume_slider(ui, "Music", &mut self.music);
        volume_slider(ui, "Effects", &mut self.effects);
        ui.checkbox(&mut self.mute, "Mute music and effects");
        self.apply_mix();
    }
}

fn volume_slider(ui: &mut Ui, name: &str, value: &mut f32) {
    ui.horizontal(|ui| {
        let width = ui.available_width();
        ui.add_sized([70., 27.], Label::new(name).halign(Align::Min));
        ui.spacing_mut().slider_width = (width - 141.).max(48.);
        ui.add(
            Slider::new(value, 0.0..=1.0)
                .show_value(false)
                .step_by(0.01)
                .trailing_fill(true),
        );
        ui.colored_label(skin::ICE, format!("{:.0}%", *value * 100.));
    });
}

fn help(ui: &mut Ui) {
    for (input, result) in [
        (
            "Drag a shape",
            "Add a component. Double-click a label to edit it.",
        ),
        (
            "Drag a side port",
            "Link nodes. Drop on a specific side to pin it, or on the body for automatic routing.",
        ),
        (
            "Drag a handle",
            "Use a corner to resize, the middle of a line to bend it or an endpoint to reconnect.",
        ),
        (
            "Shift + click",
            "Select several items for a group edit or a partial lock.",
        ),
        ("Wheel / Space + drag", "Zoom / pan"),
        ("V  H  C  T  N", "Select, hand, connect, text, note"),
        ("F / Ctrl + 0", "Fit diagram"),
        ("Arrow keys", "Nudge selection. Shift for a larger step."),
        ("Ctrl + C / X / V / D", "Copy, cut, paste, duplicate"),
        ("Ctrl + Z / Ctrl + Shift + Z", "Undo / redo"),
        ("Ctrl + L", "Lock or unlock selection, or the entire page"),
        ("Ctrl + O / S", "Import / export draw.io"),
        (
            "Ctrl + K",
            "Find projects and diagrams. Enter opens the first match.",
        ),
        ("F3 / F4", "Dictate into a field or note / Talk to Emma"),
        (
            "Controller",
            "Left stick moves the cursor. Right stick pans. Cross selects or drags, Circle goes back, Square opens a menu, Triangle opens tools or the keyboard.",
        ),
        (
            "L1 / R1  ·  L2 / R2",
            "Switch diagrams and zoom. L3 fits the diagram, R3 dictates and Share opens live Emma.",
        ),
    ] {
        ui.label(RichText::new(input).color(BLUE).strong());
        ui.label(result);
        ui.separator();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ordinary_laptop_height_keeps_plan_action_visible() {
        let ctx = Context::default();
        let mut fonts = FontDefinitions::default();
        fonts.families.insert(
            FontFamily::Name("Display".into()),
            fonts.families[&FontFamily::Proportional].clone(),
        );
        ctx.set_fonts(fonts);
        let mut desk = Desk::default();
        desk.new_plan();
        desk.review.direction = "Check this requirement.\n".repeat(80);
        let mut visible = false;
        for _ in 0..4 {
            let out = ctx.run(
                RawInput {
                    screen_rect: Some(rect(0., 0., 1280., 720.)),
                    focused: true,
                    ..Default::default()
                },
                |ctx| desk.dialogs(ctx),
            );
            visible = out.shapes.iter().any(|clipped| {
                let Shape::Text(text) = &clipped.shape else {
                    return false;
                };
                text.galley.text() == "Lock scope and request plan"
                    && clipped
                        .clip_rect
                        .contains_rect(Rect::from_min_size(text.pos, text.galley.size()))
            });
        }
        assert!(
            visible,
            "The action must be reachable without scrolling the proposal"
        );
    }
}
