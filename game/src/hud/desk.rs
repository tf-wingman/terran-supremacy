mod spec;
use super::*;
use crate::deck::jobs::Tab;
use crate::{
    deck::desk::{Desk, Field},
    voice::Phase,
};

impl Glass {
    /// Anchor the labels to the visible hulls. The arrows follow the same
    /// physical path as the route's shuttles, including obstacle detours.
    pub(super) fn diagram(&self, d: &Desk, data: &Readout) {
        use crate::scene::Diagram;
        let Some(diagram) = data.preview.diagram else {
            return;
        };
        if d.panel.teams.is_some() || d.panel.reader.is_some() {
            return;
        }
        let city = &data.city.0;
        let (camera, pose) = *data.camera;
        let left = d.panel.tab.diagram_left() - 34.;
        let mut occupied = vec![Rect::from_min_max(pos2(0., 0.), pos2(left, self.h))];
        if d.panel.tab != Tab::Spec || d.panel.playtest.is_some() {
            let bottom = if d.panel.pending.is_some() || d.voice.is_some() {
                420.
            } else {
                316.
            };
            occupied.push(Rect::from_min_max(
                pos2(self.w - 656., self.h - bottom),
                pos2(self.w, self.h),
            ));
        }
        if let Diagram::Route(link) = diagram
            && let Some(path) = crate::shipyard::Route::plan(city, link, None)
        {
            let project = |p| camera.world_to_viewport(pose, p).ok().map(|v| v / self.k);
            let mut offset = self
                .p
                .ctx()
                .input(|i| (i.time * 47.).rem_euclid(54.) as f32);
            for (a, b) in path.spans() {
                let (Some(a), Some(b)) = (project(a), project(b)) else {
                    continue;
                };
                let delta = b - a;
                let len = delta.length();
                if len < 0.5 || len > self.w {
                    continue;
                }
                self.line(a.to_array(), b.to_array(), 6., ink(190));
                self.line(a.to_array(), b.to_array(), 1.7, AMBER);
                let v = delta / len;
                let normal = v.perp();
                while offset < len {
                    let tip = a + v * offset;
                    let tail = tip - v * 10.;
                    let arrow = [
                        (tail + normal * 5.).to_array(),
                        tip.to_array(),
                        (tail - normal * 5.).to_array(),
                    ];
                    self.path(&arrow, BASE, 5.);
                    self.path(&arrow, MINT, 2.75);
                    offset += 54.;
                }
                offset -= len;
            }
        }
        if let Some((owner, index)) = d.bay(city)
            && let Some(m) = city.get(owner).and_then(|n| n.modules.get(index))
            && let Some((_, t, _)) = data.sockets.iter().find(|(socket, _, visible)| {
                socket.0 == index && socket.1 == Some(owner) && visible.get()
            })
            && let Ok(v) = camera.world_to_viewport(pose, t.transform_point(Vec3::Y * 0.75))
        {
            let p = v / self.k;
            if p.x > left + 10. && p.x < self.w - 25. && p.y > 100. && p.y < self.h - 115. {
                self.module_marker(
                    p.x,
                    p.y,
                    index,
                    m,
                    t.translation().distance(pose.translation()),
                    left,
                );
            }
        }
        for node in city.structures.iter().filter(|n| diagram.contains(n.id)) {
            let Some(tip) = label_point(camera, pose, node) else {
                continue;
            };
            let at = tip / self.k + Vec2::Y * 5.;
            if at.x < left + 2. || at.x > self.w - 8. || at.y < 90. || at.y > self.h - 127. {
                continue;
            }
            let title = match diagram {
                Diagram::Route(link) => format!(
                    "{}   /   {}",
                    if link.from == node.id { "FROM" } else { "TO" },
                    node.name
                ),
                _ => node.name.clone(),
            };
            self.marker(
                at.x,
                at.y,
                &title,
                diagram != Diagram::Project,
                d.panel.counts_for(Some(node.id)),
                &mut occupied,
            );
        }
    }

    pub(super) fn desk(&self, d: &Desk, s: &Station) {
        if let Some(teams) = &d.panel.teams {
            self.teams(d, s, teams);
            return;
        }
        if let Some(reader) = &d.panel.reader {
            self.review(reader, s.revision, &d.panel.board);
            return;
        }
        let x = 37.;
        let y = 116.;
        let h = self.h - y - 78.;
        let reading = d.panel.tab == Tab::Spec;
        let w = d.panel.tab.width();
        self.pane(x, y, w, h);
        let title = if reading { s.name.clone() } else { d.title(s) };
        let role = d
            .scope
            .and_then(|id| s.role(id))
            .map_or("PROJECT", |r| r.name());
        let section = if reading {
            format!(
                "SPEC R{:03}    /    {} SECTIONS    /    {} RULES",
                s.revision,
                d.spec.sections.len(),
                d.spec.rule_count
            )
        } else if d.panel.tab == Tab::Runs {
            "MISSION    /    ACTIVITY".into()
        } else if d.panel.tab == Tab::Docker {
            "PREVIEW    /    PROJECT".into()
        } else if d.panel.pending.is_some() {
            "ASSIGNMENT    /    CONFIRM".into()
        } else if let Some(route) = d.panel.route {
            format!(
                "CONNECTION    /    {}",
                route.relation.name().to_uppercase()
            )
        } else if d.panel.module.is_some() {
            format!("{}    /    MODULE", role.to_uppercase())
        } else {
            format!("WORKBENCH    /    {}", role.to_uppercase())
        };
        self.text(x + 23., y + 26., A::LEFT_CENTER, &section, 13., AMBER);
        if reading {
            self.text(
                x + w - 24.,
                y + 26.,
                A::RIGHT_CENTER,
                &format!("{}/spec.txt", crate::link::base()),
                13.,
                MINT,
            );
        }
        self.text(
            x + 22.,
            y + 65.,
            A::LEFT_CENTER,
            &shorten(&title, 22),
            29.,
            WHITE,
        );
        if matches!(d.panel.tab, Tab::Brief | Tab::Codex)
            && (d.panel.pending.is_none() || d.can_retarget(s))
        {
            self.ps(x + 381., y + 65., "L1");
            self.ps(x + 419., y + 65., "R1");
        }
        self.line([x + 21., y + 98.], [x + w - 21., y + 98.], 1., pale(72));
        let width = (w - 32.) / Tab::ALL.len() as f32;
        for (i, tab) in Tab::ALL.iter().enumerate() {
            let left = x + 16. + i as f32 * width;
            let selected = d.panel.tab == *tab;
            self.text(
                left + width / 2.,
                y + 122.,
                A::CENTER_CENTER,
                tab.name(),
                17.,
                if selected { AMBER } else { GREY },
            );
            if selected {
                self.line(
                    [left + 8., y + 141.],
                    [left + width - 8., y + 141.],
                    2.,
                    GOLD,
                );
            }
        }
        if reading {
            self.spec(d, x, y + 153., h - 171.);
        } else if d.panel.tab == Tab::Brief {
            self.brief(d, s, x, y + 153., h - 171.);
        } else {
            self.jobs(d, s, x, y + 153., h - 171.);
        }
    }

    fn brief(&self, d: &Desk, s: &Station, x: f32, y: f32, h: f32) {
        let notes = d.notes(s);
        let fields = d.fields(s);
        let count = (h / 48.).floor() as usize;
        let start = (d.row + 1).saturating_sub(count);
        for (i, field) in fields.iter().enumerate().skip(start).take(count) {
            let selected = i == d.row;
            let y = y + 24. + (i - start) as f32 * 48.;
            let (label, caption) = match *field {
                Field::Service(id) => {
                    let Some(n) = s.get(id) else {
                        continue;
                    };
                    (
                        shorten(&n.name, 25),
                        format!("SERVICE  {:02}", n.notes.len()),
                    )
                }
                Field::Installed(idx) => {
                    let Some(m) = d.installed(s, idx) else {
                        continue;
                    };
                    (
                        shorten(&m.name, 25),
                        format!("MODULE  {:02}", m.requirements.len()),
                    )
                }
                Field::Route(l) => (
                    shorten(&s.route_name(l), 27),
                    format!("LINK  {:02}", s.route_notes(l).len()),
                ),
                Field::Note(n) => (shorten(&notes[n], 32), format!("{:02}", n + 1)),
                f => (f.label(d.scope.is_some()).into(), "VOICE".into()),
            };
            if selected {
                self.box_at(x + 16., y - 21., 432., 42., AMBER);
            }
            self.text(
                x + 30.,
                y,
                A::LEFT_CENTER,
                &label,
                18.,
                if selected { BASE } else { WHITE },
            );
            self.text(
                x + 430.,
                y,
                A::RIGHT_CENTER,
                &caption,
                13.,
                if selected { BASE } else { GREY },
            );
        }
        let Some(field) = fields.get(d.row).copied() else {
            return;
        };
        if let Some(active) = d.voice {
            self.recording(d, active);
            return;
        }
        let (tag,body)=match field{
            Field::Instruction=>return,
            Field::Service(id) => {
                let Some(n)=s.get(id) else {return;};
                let tag=format!("{}   /   {} MODULES   /   {} LINKS", shorten(&n.name,20).to_uppercase(), n.modules.len(),s.touching(id).count());
                let body=n.notes.first().cloned().unwrap_or_else(||"Open this service to add requirements, install a module or describe a connection.".into());
                (tag,body)
            }
            Field::Installed(i) => {
                let Some(m)=d.installed(s,i) else {return;};
                let tag=format!("{}   /   {} REQUIREMENTS",shorten(&m.name,25).to_uppercase(),m.requirements.len());
                let body=m.requirements.first().cloned().unwrap_or_else(||"Open this module and describe one thing the user should be able to do.".into());
                (tag,body)
            }
            Field::Route(link)=>(format!("{}   /   {} SHARED RULES", link.relation.name().to_uppercase(),s.route_notes(link).len()), s.route_notes(link).last().cloned().unwrap_or_else(||"Describe what should happen between these two services. Both teams will see the same requirement.".into())),
            Field::Note(i)=>(if d.rule_menu.is_some(){"EDIT REQUIREMENT".into()}else{format!("REQUIREMENT   {:02} / {:02}",i+1,notes.len())},notes[i].clone()),
            Field::Name=>("CURRENT NAME".into(),d.scope.and_then(|id|s.get(id)).map_or_else(||s.name.clone(),|n|n.name.clone())),
            Field::Module=>(d.equipment(s).name().to_uppercase(),"Say the name of one responsibility. The service grows by one module when you accept.".into()),
            Field::Requirement=>{
                let header=format!("{}   /   {} REQUIREMENTS",shorten(&d.title(s),24).to_uppercase(),notes.len());
                let body=notes.last().cloned().unwrap_or_else(||"Say one thing the software should do. Review the transcript before adding it to the brief.".into());
                (header,body)
            }
        };
        let w = 604.;
        let x = self.w - w - 36.;
        let height = self
            .p
            .layout(
                body.clone(),
                FontId::proportional(18. * self.k),
                WHITE,
                (w - 50.) * self.k,
            )
            .size()
            .y
            / self.k;
        let h = height + 78.;
        let y = self.h - h - 78.;
        self.pane(x, y, w, h);
        self.text(x + 25., y + 29., A::LEFT_CENTER, &tag, 14., AMBER);
        self.paragraph(
            self.rect(x + 25., y + 54., w - 50., height + 6.),
            &body,
            18.,
            WHITE,
            0.,
        );
        if d.rule_menu.is_some() {
            self.legend(&[
                ("X", "Edit words or record again"),
                ("S", "Remove rule"),
                ("O", "Keep"),
            ]);
        } else {
            let mut legend = vec![
                ("L1 R1", "Scope"),
                ("D-PAD", "Select"),
                (
                    "X",
                    if matches!(
                        field,
                        Field::Route(_) | Field::Service(_) | Field::Installed(_)
                    ) {
                        "Open"
                    } else if matches!(field, Field::Note(_)) {
                        "Edit"
                    } else {
                        "Record"
                    },
                ),
                ("S", "Add rule"),
                ("R3", "Implement"),
                ("T", "Runs"),
                ("O", "Back"),
            ];
            if !d.modules(s).is_empty() {
                legend.insert(1, ("L3", "Module"));
            }
            if d.bay(s).is_some() {
                legend.insert(2, ("R2", "Inspect"));
            }
            self.legend(&legend);
        }
    }

    pub(super) fn recording(&self, d: &Desk, field: Field) {
        let w = 610.;
        let x = self.w - w - 36.;
        let review = d.draft.is_some();
        let (status, body, color) = if let Some(t) = &d.draft {
            (
                if d.selection.is_some() {
                    "Select words"
                } else if matches!(field, Field::Note(_)) {
                    "Review requirement"
                } else {
                    "Review transcript"
                },
                t.clone(),
                MINT,
            )
        } else if let Some(e) = &d.error {
            ("Try again", e.clone(), ROSE)
        } else {
            match d.phase {
                Phase::Idle | Phase::Opening => (
                    "Opening microphone",
                    "Allow microphone access to continue.".into(),
                    GREY,
                ),
                Phase::Live if d.selection.as_ref().is_some_and(|s| s.spelling) => (
                    "Spell a name",
                    format!(
                        "{:.1} s    /    26 s\n\nSay “capital Delta, Echo, Victor, dash, two” for Dev-2.\nUse caps or lowercase, dot, dash and underscore.\n\nAlpha   Bravo   Charlie   Delta   Echo   Foxtrot\nGolf   Hotel   India   Juliet   Kilo   Lima   Mike\nNovember   Oscar   Papa   Quebec   Romeo\nSierra   Tango   Uniform   Victor   Whiskey   X-ray\nYankee   Zulu",
                        d.seconds
                    ),
                    ROSE,
                ),
                Phase::Live => (
                    if d.selection.is_some() {
                        "Say the replacement"
                    } else {
                        "Listening"
                    },
                    format!("{:.1} s    /    26 s", d.seconds),
                    ROSE,
                ),
                Phase::Decoding | Phase::Transcribing => (
                    "Transcribing",
                    "Processing speech on the station server.".into(),
                    AMBER,
                ),
            }
        };
        let font = FontId::proportional(20. * self.k);
        let width = (w - 50.) * self.k;
        let layout = if review && let Some(sel) = &d.selection {
            let mut job = egui::text::LayoutJob::default();
            job.wrap.max_width = width;
            let normal = egui::TextFormat::simple(font, WHITE);
            let (a, b, c) = sel.parts();
            job.append(a, 0., normal.clone());
            job.append(
                b,
                0.,
                egui::TextFormat {
                    background: AMBER,
                    color: BASE,
                    ..normal.clone()
                },
            );
            job.append(c, 0., normal);
            self.p.layout_job(job)
        } else {
            self.p.layout(body, font, WHITE, width)
        };
        let height = layout.size().y / self.k;
        let h = height + 156.;
        let y = self.h - h - 78.;
        self.pane(x, y, w, h);
        self.text(
            x + 25.,
            y + 29.,
            A::LEFT_CENTER,
            &format!(
                "VOICE    /    {}",
                field.label(d.scope.is_some()).to_uppercase()
            ),
            14.,
            AMBER,
        );
        self.circle(x + 33., y + 75., 6., color);
        self.text(x + 54., y + 75., A::LEFT_CENTER, status, 27., color);
        self.p.galley(
            self.rect(x + 25., y + 114., w - 50., height).min,
            layout,
            WHITE,
        );
        if review && let Some(sel) = &d.selection {
            let mut buttons = vec![
                ("LEFT RIGHT", "Word"),
                ("DOWN UP", "Extend or shrink"),
                ("L1 R1", "5 words"),
                ("X", "Replace"),
                ("T", "Spell name"),
                ("O", "Back"),
            ];
            if sel.revised(None).is_some() {
                buttons.insert(5, ("S", "Delete"));
            }
            self.legend(&buttons);
        } else if review {
            let mut buttons = vec![
                (
                    "X",
                    if matches!(field, Field::Note(_)) {
                        "Save"
                    } else {
                        "Accept"
                    },
                ),
                ("LEFT RIGHT", "Edit words"),
                (
                    "S",
                    if matches!(field, Field::Note(_)) {
                        "Record again"
                    } else {
                        "Retake"
                    },
                ),
                ("O", "Cancel"),
            ];
            if d.undo.is_some() {
                buttons.insert(2, ("T", "Undo"));
            }
            self.legend(&buttons);
        } else if d.phase == Phase::Live {
            self.box_at(
                x + 24.,
                y + h - 17.,
                (w - 48.) * (d.seconds / 26.).min(1.),
                2.,
                color,
            );
            self.legend(&[("X", "Stop recording"), ("O", "Cancel")]);
        } else if d.error.is_some() {
            self.legend(&[
                ("X", "Retry"),
                (
                    "O",
                    if d.selection.is_some() {
                        "Back to selection"
                    } else {
                        "Cancel"
                    },
                ),
            ]);
        } else {
            self.legend(&[("O", "Cancel")]);
        }
    }
}
