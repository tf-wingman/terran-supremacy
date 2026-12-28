//! Short dialogs keep their actions in view. Taller forms can scroll on a
//! small display without covering the close and microphone controls.
mod manual;
mod skies;
use super::*;
use editor::icons::{Icon, icon_button};

impl Dialog {
    // The deck binds Cross to Enter. Keep destructive and approval dialogs
    // on their own explicit controls.
    pub(in crate::desk) fn uses_deck(self) -> bool {
        matches!(self, Self::Inventory | Self::Name(_))
    }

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
            let width = match dialog {
                Dialog::Inventory => 698.,
                Dialog::Help => 620.,
                _ => 455.,
            };
            ui.set_width((screen.width() - 54.).clamp(208., width));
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
                        Dialog::Help => manual::show(ui),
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
        let submit = ui
            .horizontal_wrapped(|ui| {
                let save = ui.button(if create { "Create" } else { "Save" });
                if self.pad_active {
                    ui.colored_label(skin::ICE, "Cross to confirm   ·   Triangle to type");
                }
                save.clicked()
            })
            .inner;
        if submit || response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
            match self.name(n) {
                Ok(()) => return true,
                Err(e) => {
                    self.form_error = e;
                    response.request_focus();
                }
            }
        }
        false
    }

    fn settings(&mut self, ui: &mut Ui) {
        self.skies(ui);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 32.;
            let w = ui.available_width();
            let w = if w < 375. {
                w
            } else {
                ((w - ui.spacing().item_spacing.x) * 0.5).floor()
            };
            skin::switch(ui, w, "Animate ships", &mut self.view.motion);
            skin::switch(ui, w, "Show labels", &mut self.view.labels);
            skin::switch(ui, w, "Show grid", &mut self.view.grid);
            skin::switch(ui, w, "Snap to grid", &mut self.view.snap);
            #[cfg(not(target_arch = "wasm32"))]
            skin::switch(ui, w, "Pad vibration", &mut self.vibration);
        });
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
        skin::switch(
            ui,
            ui.available_width(),
            "Mute music and effects",
            &mut self.mute,
        );
        self.apply_mix();
    }
}

fn volume_slider(ui: &mut Ui, name: &str, value: &mut f32) {
    ui.horizontal(|ui| {
        let width = ui.available_width();
        ui.add_sized(
            [66., 27.],
            Label::new(RichText::new(name).font(font(14.5))).halign(Align::Min),
        );
        let visuals = ui.visuals_mut();
        visuals.widgets.inactive.bg_fill = C::from_rgb(28, 62, 80);
        visuals.widgets.inactive.fg_stroke = Stroke::new(2.0_f32, skin::ICE);
        visuals.widgets.hovered.bg_fill = skin::GOLD;
        visuals.widgets.active.bg_fill = skin::GOLD;
        visuals.selection.bg_fill = C::from_rgb(49, 164, 203);
        ui.spacing_mut().slider_width = (width - 141.).max(48.);
        ui.add(
            Slider::new(value, 0.0..=1.0)
                .show_value(false)
                .handle_shape(egui::style::HandleShape::Rect { aspect_ratio: 0.43 })
                .step_by(0.01)
                .trailing_fill(true),
        );
        ui.colored_label(skin::ICE, format!("{:.0}%", *value * 100.));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn context() -> Context {
        let ctx = Context::default();
        let mut fonts = FontDefinitions::default();
        fonts.families.insert(
            FontFamily::Name("Display".into()),
            fonts.families[&FontFamily::Proportional].clone(),
        );
        ctx.set_fonts(fonts);
        ctx
    }

    #[test]
    fn a_name_accepts_the_deck_enter_key_even_after_an_empty_attempt() {
        let ctx = context();
        let mut desk = Desk {
            pad_active: true,
            ..Default::default()
        };
        desk.dialog(Dialog::Name(Name::NewPage));
        assert!(desk.dialog.is_some_and(Dialog::uses_deck));
        for dialog in [
            Dialog::Delete(true),
            Dialog::Discard,
            Dialog::Plan,
            Dialog::Report(desk.book.page().id),
        ] {
            assert!(!dialog.uses_deck());
        }
        let frame = |d: &mut Desk, enter: bool| {
            let mut input = RawInput::default();
            if enter {
                input.events.extend([true, false].map(|pressed| Event::Key {
                    key: Key::Enter,
                    physical_key: None,
                    pressed,
                    repeat: false,
                    modifiers: Modifiers::NONE,
                }));
            }
            let _ = ctx.run(input, |ctx| d.dialogs(ctx));
        };
        frame(&mut desk, false);
        frame(&mut desk, true);
        assert!(!desk.form_error.is_empty());
        assert!(ctx.memory(|m| m.has_focus(Id::new("name field"))));
        desk.field = "Listening post".into();
        frame(&mut desk, true);
        assert!(desk.dialog.is_none());
        assert_eq!(desk.book.page().name, "Listening post");
    }

    #[test]
    fn ordinary_laptop_height_keeps_plan_action_visible() {
        let ctx = context();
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
