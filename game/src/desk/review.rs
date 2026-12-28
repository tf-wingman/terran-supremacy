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
    previous: Option<Previous>,
    pub provider: Provider,
    pub all: bool,
    pub direction: String,
}
impl Default for Review {
    fn default() -> Self {
        Self {
            previous: None,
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
        Phase::Complete => ("Source ready", MINT),
        Phase::Failed => ("Failed", RED),
        Phase::Cancelled => ("Cancelled", MUTED),
    }
}
pub(super) fn summary(run: &Run) -> String {
    if run.brief.selection.is_empty() {
        "Whole diagram".into()
    } else {
        counts(run.brief.diagram.nodes.len(), run.brief.diagram.links.len())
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

/// A retry binds the original IDs. A connector created later between the
/// same two nodes belongs to the operator until explicitly assigned.
#[derive(Clone, Copy)]
struct Previous {
    id: KeyId,
    phase: Phase,
}

fn resume_request(
    book: &mut Book,
    run: &Run,
    provider: Provider,
    instruction: String,
) -> Result<RequestPlan, String> {
    if instruction.len() > 8192 || instruction.contains('\0') {
        return Err("Shorten the direction to 8,192 bytes or fewer.".into());
    }
    let d = book.page();
    let ids = &run.brief.selection;
    if d.id != run.brief.diagram.id
        || book.project().id != run.brief.project_id
        || ids
            .iter()
            .any(|&id| d.node(id).is_none() && d.link(id).is_none())
    {
        return Err("The original selection is no longer available. Create a new plan.".into());
    }
    if d.nodes.is_empty() {
        return Err("Add a node to this diagram first.".into());
    }
    if run.phase == Phase::Review {
        if !run.brief.protected(&book.data) {
            return Err("The locked scope changed. Open Fleet to check the assignment.".into());
        }
    } else {
        if run.phase.active() || book.protected.iter().any(|b| b.overlaps(&run.brief)) {
            return Err("This scope has an active assignment. Review it in Fleet.".into());
        }
        if !d.locked {
            book.edit(|book| book.page_mut().set_lock(ids, true))?;
        }
    }
    Ok(RequestPlan {
        revision: book.data.revision,
        diagram: run.brief.diagram.id,
        selection: ids.clone(),
        provider,
        instruction,
    })
}

fn choice<T: Copy + PartialEq>(
    ui: &mut Ui,
    title: &str,
    current: &mut T,
    options: [(T, &str); 2],
    second_enabled: bool,
) {
    let stacked = ui.available_width() < 335.;
    if stacked {
        caption(ui, title);
    }
    ui.horizontal(|ui| {
        if !stacked {
            ui.add_sized(
                [61., 32.],
                Label::new(RichText::new(title).font(font(14.)).color(skin::STEEL))
                    .halign(Align::Min),
            );
        }
        let width = ((ui.available_width() - ui.spacing().item_spacing.x) * 0.5).floor();
        for (index, (pick, label)) in options.into_iter().enumerate() {
            skin::option(
                ui,
                width,
                current,
                pick,
                label,
                index == 0 || second_enabled,
            );
        }
    });
}

impl Desk {
    pub(super) fn revising(&self) -> bool {
        self.review
            .previous
            .is_some_and(|prior| prior.phase == Phase::Review)
    }

    pub(super) fn plan_again(&mut self, run: &Run) -> Result<(), String> {
        let Some((project, d)) = self.book.data.diagram(run.brief.diagram.id) else {
            return Err("This diagram no longer exists.".into());
        };
        if project.id != run.brief.project_id
            || run
                .brief
                .selection
                .iter()
                .any(|&id| d.node(id).is_none() && d.link(id).is_none())
        {
            return Err("Some original items were removed. Create a new plan.".into());
        }
        self.open(run.brief.diagram.id);
        self.book.selection.clone_from(&run.brief.selection);
        self.review.previous = Some(Previous {
            id: run.id,
            phase: run.phase,
        });
        self.review.provider = run.provider;
        self.review.direction.clone_from(&run.instruction);
        self.review.all = run.brief.selection.is_empty();
        self.dialog(Dialog::Plan);
        Ok(())
    }

    fn submit_form(&mut self) -> Result<(), String> {
        let provider = self.review.provider;
        let instruction = self.review.direction.trim().to_owned();
        let Some(previous) = self.review.previous else {
            return self.start_plan(provider, self.review.all, instruction);
        };
        if self.net.submitting() || !self.net.synced(&self.book) {
            return Err("Wait for the host to save the diagram before continuing.".into());
        }
        let run = self
            .net
            .runs
            .iter()
            .find(|r| r.id == previous.id && r.phase == previous.phase)
            .ok_or("The original assignment changed. Review it in Fleet.")?;
        let request = resume_request(&mut self.book, run, provider, instruction)?;
        if previous.phase == Phase::Review {
            self.net.replan(previous.id, request);
        } else {
            self.net.plan(&self.book, request)?;
        }
        self.inspect(Panel::Fleet);
        self.audio.cue(Cue::Launch);
        Ok(())
    }

    pub(super) fn repeating(&self) -> bool {
        self.review.previous.is_some()
    }

    pub(super) fn new_plan(&mut self) {
        self.review.previous = None;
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
        choice(
            ui,
            "Agent",
            &mut self.review.provider,
            [(Provider::Codex, "Codex"), (Provider::OpenCode, "OpenCode")],
            true,
        );
        let scope = if let Some(previous) = self.review.previous {
            let Some(run) = self.net.runs.iter().find(|r| {
                r.id == previous.id && r.phase == previous.phase && r.brief.diagram.id == d.id
            }) else {
                ui.colored_label(AMBER, "The assignment changed. Reopen it in Fleet.");
                return false;
            };
            ui.horizontal_wrapped(|ui| {
                caption(ui, "Original scope");
                ui.label(summary(run));
            });
            run.brief.selection.clone()
        } else {
            let scope = d.scope(&self.book.selection);
            let selected = format!("Selection ({})", scope.len());
            choice(
                ui,
                "Scope",
                &mut self.review.all,
                [(true, "Whole diagram"), (false, &selected)],
                !scope.is_empty(),
            );
            scope
        };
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
                let wide = ui.available_width() >= 365.;
                ui.horizontal(|ui| {
                    if wide && !d.nodes.is_empty() {
                        let (r, _) = ui.allocate_exact_size(vec2(143., 70.), Sense::hover());
                        let focus = (!self.review.all).then_some(scope.as_slice());
                        self.miniature(ui.painter(), r, d, focus);
                    }
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 4.;
                        let what = if self.review.all {
                            "Entire diagram"
                        } else {
                            "Selected scope"
                        };
                        ui.label(RichText::new(what).font(font(15.)).color(skin::GOLD));
                        caption(ui, &counts(names.len(), links));
                        if !names.is_empty() {
                            ui.label(shorten(&names.join(", "), 116));
                        }
                    });
                });
            });
        if d.nodes
            .iter()
            .any(|n| n.detail.is_some() && (self.review.all || scope.contains(&n.id)))
        {
            caption(
                ui,
                "Only this diagram is included. Request a separate plan for linked details.",
            );
        }
        caption(ui, "What should the agent deliver?");
        let editor = ScrollArea::vertical().id_salt("instructions").max_height(128.)
            .show(ui, |ui| {
                ui.add(TextEdit::multiline(&mut self.review.direction)
                    .id(Id::new("direction"))
                    .desired_width(f32::INFINITY)
                    .desired_rows(4)
                    .margin(vec2(10.,9.))
                    .hint_text("Use the diagram and notes. Add features, constraints or acceptance criteria here."))
            }).inner;
        if self.need_focus {
            editor.request_focus();
            self.need_focus = false;
        }
        let button = if self.revising() {
            caption(
                ui,
                "A new plan on the latest code replaces this review and needs fresh approval. The same items stay locked.",
            );
            "Request revised plan"
        } else {
            caption(
                ui,
                "The scope stays locked until you unlock it. Review all five sections before approving implementation.",
            );
            "Lock scope and request plan"
        };
        if wide(ui, button, Icon::Plan, true).clicked() {
            match self.submit_form() {
                Ok(()) => return true,
                Err(e) => self.form_error = e,
            }
        }
        false
    }

    pub(super) fn fleet_panel(&mut self, ui: &mut Ui) {
        if wide(ui, "Create plan", Icon::Plan, false).clicked() {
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
            let (state, c) = if self.net.stale(run.id) {
                ("Needs revision", AMBER)
            } else {
                phase(run.phase)
            };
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
                let (label, icon, primary) = match run.phase {
                    Phase::Review => ("Review plan", Icon::Plan, true),
                    Phase::Complete => ("Open release", Icon::Code, false),
                    _ => ("View assignment", Icon::Eye, false),
                };
                if wide(ui, label, icon, primary).clicked() {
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
    #[test]
    fn revising_a_selection_excludes_links_added_after_planning() {
        let mut book = book();
        let first = book.page().links[0].clone();
        book.selection = vec![first.from, first.to];
        let original = assignment(&mut book, Provider::Codex, false, String::new()).unwrap();
        let mut run = Run {
            id: KeyId::now_v7(),
            provider: Provider::Codex,
            phase: Phase::Review,
            brief: Brief::capture(&book.data, original.diagram, &original.selection).unwrap(),
            instruction: "Keep the schema".into(),
            documents: None,
            progress: String::new(),
            files: vec![],
            baseline: None,
            approved_at: None,
            created_at: String::new(),
            directory: None,
            preview: None,
        };
        book.protected.push(run.brief.clone());
        let added = station::Link::new(first.from, first.to);
        let id = added.id;
        book.edit(|b| b.page_mut().links.push(added)).unwrap();
        let request = resume_request(&mut book, &run, Provider::OpenCode, "Change".into()).unwrap();
        assert_eq!(request.selection, original.selection);
        assert!(!request.selection.contains(&id));
        assert!(!book.page().locked(id));
        run.phase = Phase::Complete;
        assert!(resume_request(&mut book, &run, Provider::Codex, String::new()).is_err());
        book.protected.clear();
        book.edit(|b| b.page_mut().set_lock(&original.selection, false))
            .unwrap();
        let request = resume_request(&mut book, &run, Provider::Codex, String::new()).unwrap();
        assert_eq!(request.selection, original.selection);
        assert!(book.page().locked(first.id));
        assert!(!book.page().locked(id));
        book.adjacent(1);
        assert!(resume_request(&mut book, &run, Provider::Codex, String::new()).is_err());
    }
}
