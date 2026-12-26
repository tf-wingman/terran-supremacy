//! An assignment captures a locked diagram or subgraph, including notes.
//! New edits outside that scope are independent of the agent session.
use super::*;
use editor::icons::{Icon, glyph};
use inspector::{caption, wide};
use station::{
    Provider,
    fleet::{Phase, RequestPlan, Run},
};

pub(super) struct Review {
    pub provider: Provider,
    pub all: bool,
    pub direction: String,
}
impl Default for Review {
    fn default() -> Self {
        Self {
            provider: Provider::Codex,
            all: true,
            direction: String::new(),
        }
    }
}

pub(super) fn phase(phase: Phase) -> (&'static str, C) {
    match phase {
        Phase::Planning => ("Planning", BLUE),
        Phase::Review => ("Review", AMBER),
        Phase::Building => ("Building", BLUE),
        Phase::Complete => ("Complete", MINT),
        Phase::Failed => ("Failed", RED),
        Phase::Cancelled => ("Cancelled", MUTED),
    }
}
pub(super) fn summary(run: &Run) -> String {
    if run.brief.selection.is_empty() {
        "Whole diagram".into()
    } else {
        format!(
            "{} nodes · {} links",
            run.brief.diagram.nodes.len(),
            run.brief.diagram.links.len()
        )
    }
}

fn assignment(
    book: &mut Book,
    provider: Provider,
    all: bool,
    instruction: String,
) -> Result<RequestPlan, String> {
    if instruction.len() > 8192 || instruction.contains('\0') {
        return Err("Shorten the direction to 8,192 bytes or fewer.".into());
    }
    let d = book.page();
    if d.nodes.is_empty() {
        return Err("Add a node to this diagram first.".into());
    }
    if !all && book.selection.is_empty() {
        return Err("Select one or more items on the canvas first.".into());
    }
    let selection = if all {
        Vec::new()
    } else {
        d.scope(&book.selection)
    };
    if book.protected.iter().any(|brief| {
        brief.diagram.id == d.id
            && (all
                || brief.selection.is_empty()
                || selection.iter().any(|id| brief.selection.contains(id)))
    }) {
        return Err("This scope has an active assignment. Review it in Fleet.".into());
    }
    let diagram = d.id;
    if !d.locked {
        book.lock(all, true)?
    }
    Ok(RequestPlan {
        provider,
        selection,
        revision: book.data.revision,
        diagram,
        instruction,
    })
}

impl Desk {
    pub(super) fn new_plan(&mut self) {
        self.review.all = self.book.selection.is_empty() || self.book.page().locked;
        self.review.direction.clear();
        self.dialog(Dialog::Plan)
    }
    pub(super) fn start_plan(
        &mut self,
        provider: Provider,
        all: bool,
        instruction: String,
    ) -> Result<(), String> {
        if self.net.submitting() {
            return Err("The host is processing the last request. Try again shortly.".into());
        }
        if matches!(
            self.net.status(),
            "Offline" | "Conflict" | "Save failed" | "Connecting" | "Loading"
        ) {
            return Err("Connect to the host and resolve unsaved changes first.".into());
        }
        self.gesture.cancel(&mut self.book);
        let request = assignment(&mut self.book, provider, all, instruction)?;
        self.net.plan(&self.book, request)?;
        self.inspect(Panel::Fleet);
        self.audio.cue(Cue::Launch);
        Ok(())
    }

    pub(super) fn plan_dialog(&mut self, ui: &mut Ui) -> bool {
        let project = self.book.project();
        let d = self.book.page();
        ui.label(
            RichText::new(format!(
                "{}  /  {}",
                shorten(&project.name, 27),
                shorten(&d.name, 30)
            ))
            .color(BLUE),
        );
        ui.horizontal_wrapped(|ui| {
            caption(ui, "Agent");
            for provider in [Provider::Codex, Provider::OpenCode] {
                ui.selectable_value(&mut self.review.provider, provider, format!("{provider:?}"));
            }
        });
        let scope = d.scope(&self.book.selection);
        ui.horizontal_wrapped(|ui| {
            caption(ui, "Scope");
            ui.selectable_value(&mut self.review.all, true, "Whole diagram");
            ui.add_enabled_ui(!scope.is_empty(), |ui| {
                ui.selectable_value(
                    &mut self.review.all,
                    false,
                    format!("Selection ({})", scope.len()),
                );
            });
        });
        let names = d
            .nodes
            .iter()
            .filter(|n| self.review.all || scope.contains(&n.id))
            .map(|n| shorten(&n.label, 36))
            .collect::<Vec<_>>();
        let links = d
            .links
            .iter()
            .filter(|e| self.review.all || scope.contains(&e.id))
            .count();
        Frame::NONE
            .fill(DEEP)
            .inner_margin(10)
            .corner_radius(5)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                caption(
                    ui,
                    &format!("{} nodes  ·  {} connections", names.len(), links),
                );
                if !names.is_empty() {
                    ui.label(shorten(&names.join(", "), 116));
                }
            });
        caption(ui, "What should the agent deliver?");
        let editor=ui.add(TextEdit::multiline(&mut self.review.direction).id(Id::new("direction")).desired_width(f32::INFINITY)
            .desired_rows(4).margin(vec2(10.,9.)).hint_text("Use the diagram and notes. Include features, constraints or acceptance criteria here."));
        if self.need_focus {
            editor.request_focus();
            self.need_focus = false;
        }
        ui.label(RichText::new("The scope stays locked until you unlock it. Review the plan, specification, directives and checks before any implementation.").size(13.).color(MUTED));
        if wide(ui, "Lock scope and request plan", Icon::Plan, Some(AMBER)).clicked() {
            match self.start_plan(
                self.review.provider,
                self.review.all,
                self.review.direction.trim().to_string(),
            ) {
                Ok(()) => return true,
                Err(e) => self.form_error = e,
            }
        }
        false
    }

    pub(super) fn fleet_panel(&mut self, ui: &mut Ui) {
        if wide(ui, "Create plan", Icon::Plan, None).clicked() {
            self.new_plan()
        }
        if self.net.submitting() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Sending to host…");
            });
        }
        let project = self.book.project();
        let mut runs = self
            .net
            .runs
            .iter()
            .filter(|r| r.brief.project_id == project.id)
            .collect::<Vec<_>>();
        runs.sort_by_key(|r| match r.phase {
            Phase::Review => 0,
            Phase::Planning | Phase::Building => 1,
            _ => 2,
        });
        if runs.is_empty() {
            ui.add_space(8.);
            ui.label(RichText::new("No assignments yet").font(font(17.)));
            ui.label("Choose a diagram or selection and request a plan from Codex or OpenCode.");
            caption(
                ui,
                "You can keep editing everything outside the locked scope.",
            );
        }
        let mut details = None;
        let mut open = None;
        let mut cancel = None;
        for run in runs {
            let (state, c) = phase(run.phase);
            ui.separator();
            ui.push_id(run.id, |ui| {
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(Vec2::splat(17.), Sense::hover());
                    glyph(ui.painter(), Icon::Fleet, r.center(), 17., c);
                    ui.label(RichText::new(format!("{:?}", run.provider)).font(font(16.)));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.colored_label(c, state)
                    });
                });
                ui.label(RichText::new(&run.brief.diagram.name).size(15.));
                caption(ui, &summary(run));
                if !run.progress.is_empty() {
                    ui.label(
                        RichText::new(shorten(&run.progress, 145))
                            .color(MUTED)
                            .size(13.),
                    );
                }
                if !run.instruction.is_empty() {
                    ui.label(shorten(&run.instruction, 160));
                }
                let (label, icon, accent) = match run.phase {
                    Phase::Review => ("Review plan", Icon::Plan, Some(AMBER)),
                    Phase::Complete => ("Open release", Icon::Code, None),
                    _ => ("View assignment", Icon::Eye, None),
                };
                if wide(ui, label, icon, accent).clicked() {
                    details = Some(run.id)
                }
                ui.horizontal_wrapped(|ui| {
                    if ui.button("View scope").clicked() {
                        open = Some((run.brief.diagram.id, run.brief.selection.clone()))
                    }
                    if run.phase.active()
                        && ui
                            .add_enabled(!self.net.submitting(), Button::new("Cancel"))
                            .clicked()
                    {
                        cancel = Some(run.id)
                    }
                });
            });
        }
        if let Some(id) = details {
            self.show_run(id)
        }
        if let Some((page, selection)) = open {
            if self.book.data.diagram(page).is_some() {
                self.open(page);
                self.book.selection = selection
                    .into_iter()
                    .filter(|id| self.book.page().ids().any(|i| i == *id))
                    .collect();
            } else {
                self.show_notice("This diagram is no longer in the project.")
            }
        }
        if let Some(id) = cancel {
            self.net.cancel(id);
            self.audio.cue(Cue::Cancel)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use station::fleet::Brief;
    fn book() -> Book {
        Book::new(station::examples::library())
    }

    #[test]
    fn partial_plan_locks_induced_routes_while_another_node_stays_editable() {
        let mut b = book();
        let edge = b.page().links[0].clone();
        b.selection = vec![edge.from, edge.to];
        let request = assignment(&mut b, Provider::OpenCode, false, String::new()).unwrap();
        assert!(!b.page().locked && b.page().locked(edge.id));
        assert!(request.selection.contains(&edge.id));
        b.protected
            .push(Brief::capture(&b.data, request.diagram, &request.selection).unwrap());
        assert!(assignment(&mut b, Provider::Codex, true, String::new()).is_err());
        assert!(!b.page().locked);
        b.add(Node::new(Kind::Note, 0., 0.)).unwrap();
        assert!(b.lock(true, true).is_ok());
        assert!(b.lock(true, false).is_ok());
        assert!(b.page().locked(edge.id));
    }
    #[test]
    fn never_widen_a_missing_selection_or_lock_an_invalid_request() {
        let mut b = book();
        assert!(assignment(&mut b, Provider::Codex, false, String::new()).is_err());
        assert!(assignment(&mut b, Provider::Codex, true, "a".repeat(8193)).is_err());
        assert!(!b.page().locked);
        let r = assignment(&mut b, Provider::Codex, true, "Make an app".into()).unwrap();
        assert!(b.page().locked && r.selection.is_empty());
    }
}
