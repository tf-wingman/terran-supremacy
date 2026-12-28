//! Only the human-facing review window can submit an Approval. It sends the
//! exact documents displayed here. The host compares all five sections.
use super::*;
use editor::icons::{Icon, icon_button};
use inspector::caption;
use serde_json::json;
use station::fleet::{Approval, Phase, Run};

#[derive(Default, Clone, Copy, PartialEq, Eq, Hash)]
enum Tab {
    #[default]
    All,
    Section(usize),
    Design,
    Files,
}
#[derive(Default)]
pub(super) struct Report {
    tab: Tab,
    raw_markdown: bool,
    manifest: Option<Manifest>,
    changed_only: bool,
    source: Option<Source>,
}
struct Manifest {
    token: String,
    paths: Option<Result<Vec<String>, String>>,
}
struct Source {
    token: String,
    path: String,
    text: Option<Result<String, String>>,
}

// The footer changes in place as an assignment advances. Use labeled order
// targets so that releasing a press cannot trigger a newly arrived action.
fn control(ui: &mut Ui, label: &str, icon: Icon, primary: bool) -> Response {
    let title = ui.painter().layout_no_wrap(label.into(), font(14.5), FG);
    let width = (title.size().x + 48.).ceil().min(ui.max_rect().width());
    let (r, _) = ui.allocate_exact_size(vec2(width, 36.), Sense::hover());
    skin::order(ui, r, label, icon, primary)
}

fn approve(run: &Run, book: &Book) -> Result<Approval, String> {
    if run.phase != Phase::Review {
        return Err("This assignment is no longer awaiting approval.".into());
    }
    if !run.brief.protected(&book.data) {
        return Err("The locked scope changed. Request a new plan.".into());
    }
    let docs = run
        .documents
        .as_ref()
        .filter(|d| d.valid())
        .ok_or("The proposal is incomplete.")?;
    Ok(Approval {
        id: run.id,
        documents: docs.clone(),
    })
}
// A constrained, selectable Markdown display. Never evaluate worker output
// as HTML, scripts, paths or links.
fn inline(mut s: &str) -> egui::text::LayoutJob {
    let mut out = egui::text::LayoutJob::default();
    let plain = TextFormat::simple(FontId::proportional(15.), FG);
    while !s.is_empty() {
        let Some(i) = s.find(['`', '*']) else {
            out.append(s, 0., plain.clone());
            break;
        };
        let (prefix, tail) = s.split_at(i);
        out.append(prefix, 0., plain.clone());
        if let Some(code) = tail.strip_prefix('`')
            && let Some((body, rest)) = code.split_once('`')
        {
            out.append(body, 0., TextFormat::simple(FontId::monospace(13.), BLUE));
            s = rest;
        } else if let Some(strong) = tail.strip_prefix("**")
            && (prefix.is_empty() || prefix.ends_with(char::is_whitespace))
            && let Some((body, rest)) = strong.split_once("**")
            && !body.is_empty()
            && !body.starts_with(char::is_whitespace)
            && !body.ends_with(char::is_whitespace)
            && !body.contains(['`', '/', '\\'])
        {
            out.append(
                body,
                0.,
                TextFormat::simple(FontId::proportional(15.), AMBER),
            );
            s = rest;
        } else {
            out.append(&tail[..1], 0., plain.clone());
            s = &tail[1..];
        }
    }
    out
}

fn prose(ui: &mut Ui, body: &str) {
    let mut listing = false;
    for raw in body.lines() {
        let s = raw.trim();
        if s.starts_with("```") {
            listing = !listing;
            continue;
        }
        if s.is_empty() {
            ui.add_space(4.);
            continue;
        }
        if listing {
            ui.label(RichText::new(raw).monospace().size(13.).color(BLUE));
        } else if let Some(heading) = s
            .trim_start_matches('#')
            .strip_prefix(' ')
            .filter(|_| s.starts_with('#'))
        {
            ui.label(RichText::new(heading).strong().size(16.));
        } else {
            ui.add(Label::new(inline(s)).wrap().selectable(true));
        }
    }
}

impl Desk {
    pub(super) fn show_run(&mut self, id: KeyId) {
        self.report = Report::default();
        self.dialog(Dialog::Report(id));
    }
    pub(super) fn source_received(&mut self, token: &str, content: Result<String, String>) {
        if let Some(source) = self.report.source.as_mut().filter(|s| s.token == token) {
            source.text = Some(content)
        } else if let Some(manifest) = self.report.manifest.as_mut().filter(|m| m.token == token) {
            manifest.paths = Some(content.and_then(|body| {
                serde_json::from_str(&body).map_err(|_| "Unreadable source file list.".into())
            }));
        }
    }

    fn files(&mut self, ui: &mut Ui, run: &Run) {
        if let Some(dir) = &run.directory {
            ui.horizontal_wrapped(|ui| {
                caption(ui, "Read-only release folder");
                if ui.small_button("Copy path").clicked() {
                    ui.ctx().copy_text(dir.clone());
                }
                if let Some(url) = &run.preview
                    && ui.small_button("Copy preview URL").clicked()
                {
                    ui.ctx().copy_text(url.clone());
                }
            });
            ui.add(
                Label::new(RichText::new(dir).monospace().color(BLUE).size(13.))
                    .wrap()
                    .selectable(true),
            );
            ui.separator();
        }
        if let Some(source) = &self.report.source {
            let mut back = false;
            ui.horizontal_wrapped(|ui| {
                if ui.button("Back to files").clicked() {
                    back = true
                }
                ui.label(RichText::new(&source.path).strong());
                if let Some(Ok(text)) = &source.text
                    && ui.button("Copy code").clicked()
                {
                    ui.ctx().copy_text(text.clone())
                }
            });
            match &source.text {
                None => {
                    ui.spinner();
                }
                Some(Err(err)) => {
                    ui.colored_label(RED, err);
                }
                Some(Ok(body)) => {
                    ScrollArea::horizontal().show(ui, |ui| {
                        ui.add(
                            Label::new(RichText::new(body).monospace().size(13.))
                                .extend()
                                .selectable(true),
                        );
                    });
                }
            }
            if back {
                self.report.source = None
            }
        } else {
            let Some(manifest) = &self.report.manifest else {
                let token = format!("source:{}", KeyId::now_v7());
                self.net
                    .tool(token.clone(), "/api/manifest", json!({"run":run.id}));
                self.report.manifest = Some(Manifest { token, paths: None });
                ui.spinner();
                return;
            };
            let paths = match &manifest.paths {
                None => {
                    ui.spinner();
                    return;
                }
                Some(Err(reason)) => {
                    ui.colored_label(RED, reason);
                    if ui.button("Retry").clicked() {
                        self.report.manifest = None;
                    }
                    return;
                }
                Some(Ok(paths)) => paths,
            };
            ui.horizontal_wrapped(|ui| {
                let width = ((ui.available_width() - 8.) * 0.5).clamp(98., 151.);
                skin::option(
                    ui,
                    width,
                    &mut self.report.changed_only,
                    false,
                    &format!("All files ({})", paths.len()),
                    true,
                );
                skin::option(
                    ui,
                    width,
                    &mut self.report.changed_only,
                    true,
                    &format!("Changed ({})", run.files.len()),
                    true,
                );
            });
            for path in paths {
                let changed = run.files.contains(path);
                if self.report.changed_only && !changed {
                    continue;
                }
                let row = ui.horizontal_wrapped(|ui| {
                    let clicked = ui
                        .selectable_label(false, RichText::new(path).monospace().color(BLUE))
                        .clicked();
                    if !self.report.changed_only {
                        caption(ui, if changed { "Changed" } else { "Inherited" });
                    }
                    clicked
                });
                if row.inner {
                    let token = format!("source:{}", KeyId::now_v7());
                    self.net.tool(
                        token.clone(),
                        "/api/file",
                        json!({"run":run.id,"path":path}),
                    );
                    self.report.source = Some(Source {
                        token,
                        path: path.clone(),
                        text: None,
                    });
                }
            }
        }
    }

    fn report_body(&mut self, ui: &mut Ui, run: &Run) {
        if self.report.tab == Tab::Files {
            return self.files(ui, run);
        }
        if self.report.tab == Tab::Design {
            let diagram = &run.brief.diagram;
            ui.label(
                RichText::new(format!(
                    "{}   /   revision {}",
                    diagram.name, run.brief.revision
                ))
                .font(font(19.)),
            );
            // Use only the frozen assignment, even if other ships have moved.
            if !diagram.nodes.is_empty() {
                let width = ui.available_width();
                let height = if diagram.nodes.len() == 1 {
                    60.
                } else {
                    (width * 0.22).clamp(74., 141.)
                };
                let (r, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
                self.miniature(ui.painter(), r, diagram, None);
            }
            if !run.instruction.is_empty() {
                ui.label(&run.instruction);
            }
            for n in &diagram.nodes {
                ui.separator();
                ui.label(
                    RichText::new(format!("{}   ·   {}", n.label, n.kind.name())).color(AMBER),
                );
                if !n.stack.is_empty() {
                    ui.label(RichText::new(&n.stack).monospace().color(BLUE));
                }
                if !n.note.is_empty() {
                    ui.label(&n.note);
                }
            }
            let endpoint = |id| {
                diagram
                    .node(id)
                    .map(|n| n.label.as_str())
                    .or_else(|| {
                        run.brief
                            .context
                            .iter()
                            .find(|(k, _)| *k == id)
                            .map(|(_, s)| s.as_str())
                    })
                    .unwrap_or("External")
            };
            for e in &diagram.links {
                ui.separator();
                let mut label =
                    inspector::connection_label(e, endpoint(e.from), endpoint(e.to), true);
                if !e.label.is_empty() {
                    label.push_str("  ·  ");
                    label.push_str(&e.label);
                }
                ui.colored_label(BLUE, label);
                if !e.note.is_empty() {
                    ui.label(&e.note);
                }
            }
            return;
        }
        if !run.progress.is_empty() {
            ui.label(
                RichText::new(&run.progress).color(if run.phase == Phase::Failed {
                    RED
                } else {
                    MUTED
                }),
            );
        }
        if let Some(docs) = &run.documents {
            ui.horizontal_wrapped(|ui| {
                skin::switch(ui, 166., "Raw Markdown", &mut self.report.raw_markdown);
                if ui.small_button("Copy documents").clicked() {
                    ui.ctx().copy_text(
                        docs.sections()
                            .map(|(heading, text)| format!("# {heading}\n\n{text}"))
                            .join("\n\n"),
                    );
                }
            });
            for (i, (title, body)) in docs.sections().into_iter().enumerate() {
                if self.report.tab == Tab::All || self.report.tab == Tab::Section(i) {
                    ui.add_space(6.);
                    ui.label(RichText::new(title).font(font(21.)).color(AMBER));
                    if self.report.raw_markdown {
                        ui.add(
                            Label::new(RichText::new(body).monospace())
                                .wrap()
                                .selectable(true),
                        );
                    } else {
                        prose(ui, body);
                    }
                    ui.add_space(8.);
                }
            }
        } else if run.phase == Phase::Planning {
            ui.spinner();
            ui.label("You can close this window. Fleet will notify you when the plan is ready.");
        }
    }

    fn report_header(&mut self, ui: &mut Ui, run: &Run) -> bool {
        let (state, c) = review::phase(run.phase);
        let mut close = false;
        ui.horizontal(|ui| {
            ui.set_height(30.);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let (r, _) = ui.allocate_exact_size(Vec2::splat(29.), Sense::hover());
                close = icon_button(ui, r, Icon::Close, "Return to map", false, true).clicked();
                self.dialog_mic(ui, false);
                ui.colored_label(c, state);
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    let title = format!("{:?}  /  {}", run.provider, run.brief.diagram.name);
                    skin::console_title(ui, Icon::Fleet, &title, c);
                });
            });
        });
        let when = if run.created_at.ends_with("+00:00") || run.created_at.ends_with('Z') {
            format!(
                "{} UTC",
                run.created_at
                    .get(..16)
                    .unwrap_or(&run.created_at)
                    .replace('T', " ")
            )
        } else {
            run.created_at.clone()
        };
        caption(
            ui,
            &format!(
                "{}    ·    {}    ·    {}",
                shorten(&run.brief.project, 38),
                review::summary(run),
                when
            ),
        );
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(3., 4.);
            let mut tabs = vec![(Tab::All, "Overview")];
            if let Some(docs) = &run.documents {
                for (i, (title, _)) in docs.sections().into_iter().enumerate() {
                    tabs.push((Tab::Section(i), title));
                }
            }
            tabs.push((Tab::Design, "Diagram"));
            if run.phase == Phase::Complete {
                tabs.push((Tab::Files, "Files"));
            }
            // Keep the entire document strip readable on narrow windows.
            // Balance two rows instead of wrapping the last tab on its own.
            let row = ui.available_width() + 3.;
            let room = ((row / 104.).floor() as usize).max(1);
            let cols = tabs.len().div_ceil(tabs.len().div_ceil(room));
            let width = (row / cols as f32 - 3.).floor().min(171.);
            for (tab, label) in tabs {
                skin::option(ui, width, &mut self.report.tab, tab, label, true);
            }
        });
        close
    }

    fn approval_blocker(&self, run: &Run) -> Option<&'static str> {
        if self.net.stale(run.id) {
            return Some(
                "A newer release has changed the starting code. Revise this plan before approval.",
            );
        }
        if self.net.runs.iter().any(|other| {
            other.brief.project_id == run.brief.project_id && other.phase == Phase::Building
        }) {
            return Some(
                "This project is building. Wait for that release before approving another plan.",
            );
        }
        if !self.net.synced(&self.book) {
            return Some("Approval is available once the host has saved the diagram.");
        }
        None
    }

    fn report_controls(&mut self, ui: &mut Ui, run: &Run) -> bool {
        let mut close = false;
        if !self.form_error.is_empty() {
            ui.colored_label(RED, &self.form_error);
        }
        let blocked = self.approval_blocker(run);
        if run.phase == Phase::Review {
            if let Some(why) = blocked {
                ui.colored_label(AMBER, why);
            } else {
                caption(
                    ui,
                    "Approval authorizes the agent to implement all five sections in a new local release.",
                );
            }
        } else if run.phase == Phase::Complete {
            caption(
                ui,
                "Source generated. The host has not run the project’s checks.",
            );
        }
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 4.;
            close |= control(ui, "Close", Icon::Close, false).clicked();
            if self.net.submitting() {
                ui.spinner();
                return;
            }
            if run.phase.active() && control(ui, "Cancel assignment", Icon::Stop, false).clicked() {
                self.net.cancel(run.id);
                self.audio.cue(Cue::Cancel);
                return;
            }
            let repeat = match run.phase {
                Phase::Review => Some("Revise plan"),
                Phase::Complete | Phase::Cancelled | Phase::Failed => Some("New plan from this"),
                _ => None,
            };
            if let Some(label) = repeat
                && control(ui, label, Icon::Plan, false).clicked()
            {
                if let Err(error) = self.plan_again(run) {
                    self.form_error = error;
                }
                return;
            }
            if run.phase == Phase::Review
                && blocked.is_none()
                && control(ui, "Approve and implement", Icon::Play, true).clicked()
            {
                match approve(run, &self.book) {
                    Ok(approval) => {
                        self.net.approve(approval);
                        self.form_error.clear();
                        self.audio.cue(Cue::Launch);
                    }
                    Err(error) => self.form_error = error,
                }
            }
            if run.phase == Phase::Complete {
                if self.net.exporting() {
                    ui.spinner();
                } else if control(ui, "Export source ZIP", Icon::Export, run.preview.is_none())
                    .on_hover_text("A writable copy of all source files, including inherited files")
                    .clicked()
                {
                    self.audio.cue(Cue::Servo);
                    self.net.export_source(run);
                }
            }
            if let Some(url) = &run.preview {
                if control(ui, "Open preview", Icon::External, true).clicked() {
                    self.audio.cue(Cue::Confirm);
                    ui.ctx().open_url(OpenUrl::new_tab(url));
                }
                if control(ui, "Test with Emma", Icon::Headset, false)
                    .on_hover_text("Send the approved checks to Emma to test in the isolated browser")
                    .clicked()
                {
                    if self.book.project().id != run.brief.project_id {
                        self.form_error = "Open the release’s project before testing.".into();
                    } else {
                        self.dialog = None;
                        self.inspect(Panel::Emma);
                        self.ask_emma(&format!(
                            "Read the approved checks for run {}. Test this release in the isolated browser with sample data, then close it. Report what you observed, what failed and what remains untested.",
                            run.id
                        ));
                    }
                }
            }
        });
        close
    }

    pub(super) fn run_dialog(&mut self, ctx: &Context, id: KeyId) {
        let Some(run) = self.net.runs.iter().find(|r| r.id == id).cloned() else {
            self.dialog = None;
            self.show_notice("Assignment unavailable.");
            return;
        };
        let mut close = false;
        let screen = ctx.content_rect();
        let dismissed = skin::console(
            ctx,
            Id::new(("assignment", id)),
            review::phase(run.phase).1,
            |ui| {
                // ScrollArea otherwise inherits egui's 400-point popup height.
                ui.set_max_height((screen.height() - 54.).max(120.));
                ui.set_width((screen.width() - 54.).clamp(214., 843.));
                ui.spacing_mut().item_spacing = vec2(8., 8.);
                ScrollArea::vertical()
                    .id_salt(("assignment panels", id))
                    .max_height((screen.height() - 60.).max(100.))
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        close |= self.report_header(ui, &run);
                        let reserve = if ui.available_width() < 600. {
                            364.
                        } else {
                            291.
                        };
                        let height = (screen.height() - reserve).clamp(100., 584.);
                        Frame::NONE
                            .fill(DEEP)
                            .inner_margin(14)
                            .corner_radius(5)
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                let key = (
                                    id,
                                    self.report.tab,
                                    self.report.source.as_ref().map(|s| &s.token),
                                );
                                ScrollArea::vertical()
                                    .id_salt(key)
                                    .auto_shrink([false, false])
                                    .max_height(height)
                                    .show(ui, |ui| {
                                        ui.spacing_mut().item_spacing.y = 5.;
                                        self.report_body(ui, &run);
                                    });
                            });
                        close |= self.report_controls(ui, &run);
                    });
            },
        );
        if self.dialog == Some(Dialog::Report(id)) && (close || dismissed) {
            self.dialog = None;
            self.report.source = None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use station::{
        Provider,
        fleet::{Brief, Documents},
    };
    #[test]
    fn inline_code_globs_exponents_and_unmatched_punctuation_survive_review() {
        let raw = "**Build** `src/**/*.rs` and `x ** 2`, then test/** and **";
        assert_eq!(
            inline(raw).text,
            "Build src/**/*.rs and x ** 2, then test/** and **"
        );
        assert_eq!(inline("One ` unfinished").text, "One ` unfinished");
        assert_eq!(inline("x ** 2 plus y ** 3").text, "x ** 2 plus y ** 3");
    }

    #[test]
    fn delayed_release_list_cannot_populate_the_next_report() {
        let mut desk = Desk::default();
        desk.report.manifest = Some(Manifest {
            token: "source:new".into(),
            paths: None,
        });
        desk.source_received("source:old", Ok("[\"wrong\"]".into()));
        assert!(desk.report.manifest.as_ref().unwrap().paths.is_none());
        desk.source_received("source:new", Ok(r#"["style.css","index.html"]"#.into()));
        assert_eq!(
            desk.report.manifest.unwrap().paths.unwrap().unwrap(),
            ["style.css", "index.html"]
        );
    }

    #[test]
    fn only_the_locked_review_can_produce_an_exact_approval() {
        let mut book = Book::new(station::examples::library());
        book.lock(true, true).unwrap();
        let docs = Documents {
            scope: "A".into(),
            specification: "B".into(),
            plan: "C".into(),
            directives: "D".into(),
            checks: "E".into(),
        };
        let mut run = Run {
            id: KeyId::now_v7(),
            provider: Provider::Codex,
            phase: Phase::Review,
            brief: Brief::capture(&book.data, book.page().id, &[]).unwrap(),
            instruction: String::new(),
            documents: Some(docs.clone()),
            progress: String::new(),
            files: vec![],
            baseline: None,
            approved_at: None,
            created_at: String::new(),
            directory: None,
            preview: None,
        };
        let approved = approve(&run, &book).unwrap();
        assert_eq!(approved.id, run.id);
        assert_eq!(approved.documents, docs);
        run.phase = Phase::Cancelled;
        assert!(approve(&run, &book).is_err());
        run.phase = Phase::Review;
        book.lock(true, false).unwrap();
        assert!(approve(&run, &book).is_err());
        book.lock(true, true).unwrap();
        run.documents.as_mut().unwrap().checks.clear();
        assert!(approve(&run, &book).is_err());
    }
}
