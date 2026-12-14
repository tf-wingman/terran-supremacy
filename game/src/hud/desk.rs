use super::*;
use crate::deck::jobs::Tab;
use crate::{
    deck::desk::{Desk, Field},
    voice::Phase,
};

impl Glass {
    pub(super) fn desk(&self, d: &Desk, s: &Station) {
        if let Some(teams) = &d.panel.teams {
            self.teams(d, s, teams);
            return;
        }
        if let Some(reader) = &d.panel.reader {
            self.review(reader, s.revision, &d.panel.board.source);
            return;
        }
        let x = 37.;
        let y = 116.;
        let h = self.h - y - 78.;
        self.pane(x, y, 464., h);
        let title = d.title(s);
        let role = d
            .scope
            .and_then(|id| s.role(id))
            .map_or("PROJECT", |r| r.name());
        let section = if let Some(route) = d.panel.route {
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
        self.text(
            x + 22.,
            y + 65.,
            A::LEFT_CENTER,
            &shorten(&title, 22),
            29.,
            WHITE,
        );
        self.ps(x + 381., y + 65., "L1");
        self.ps(x + 419., y + 65., "R1");
        self.line([x + 21., y + 98.], [x + 443., y + 98.], 1., pale(72));
        let width = 432. / Tab::ALL.len() as f32;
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
        if d.panel.tab == Tab::Brief {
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
            Field::Route(link)=>(format!("{}   /   {} SHARED RULES", link.relation.name().to_uppercase(),s.route_notes(link).len()), s.route_notes(link).last().cloned().unwrap_or_else(||"Describe what should happen between these two services. Both teams will see the same requirement.".into())),
            Field::Note(i)=>(if d.remove.is_some(){"REMOVE THIS REQUIREMENT?".into()}else{format!("REQUIREMENT   {:02} / {:02}",i+1,notes.len())},notes[i].clone()),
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
        self.text(
            x + 25.,
            y + 29.,
            A::LEFT_CENTER,
            &tag,
            14.,
            if d.remove.is_some() { ROSE } else { AMBER },
        );
        self.paragraph(
            self.rect(x + 25., y + 54., w - 50., height + 6.),
            &body,
            18.,
            WHITE,
            0.,
        );
        if d.remove.is_some() {
            self.legend(&[("S", "Remove requirement"), ("O", "Keep")]);
        } else {
            let mut legend = vec![
                ("L1 R1", "Scope"),
                ("D-PAD", "Select"),
                (
                    "X",
                    if matches!(field, Field::Route(_)) {
                        "Open link"
                    } else if matches!(field, Field::Note(_)) {
                        "Remove"
                    } else {
                        "Record"
                    },
                ),
                ("S", "Quick note"),
                ("O", "Back"),
            ];
            if !d.modules(s).is_empty() {
                legend.insert(1, ("L3", "Module"));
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
                ("X", "Replace"),
                ("T", "Spell name"),
                ("O", "Back"),
            ];
            if sel.revised(None).is_some() {
                buttons.insert(4, ("S", "Delete"));
            }
            self.legend(&buttons);
        } else if review {
            let mut buttons = vec![
                ("X", "Accept"),
                ("LEFT RIGHT", "Edit words"),
                ("S", "Retake"),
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
            self.legend(&[("X", "Retry"), ("O", "Cancel")]);
        } else {
            self.legend(&[("O", "Cancel")]);
        }
    }
}
