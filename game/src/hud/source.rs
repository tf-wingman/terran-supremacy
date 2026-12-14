use super::*;
use crate::deck::{desk::Desk, jobs::source::File};

impl Glass {
    pub(super) fn files(&self, d: &Desk, s: &Station, x: f32, y: f32, h: f32) {
        let indices = d.file_indices(s);
        let board = &d.panel.board;
        let count = (h / 56.).floor() as usize;
        let start = d
            .row
            .saturating_sub(count / 2)
            .min(indices.len().saturating_sub(count));
        if indices.is_empty() {
            self.text(
                x + 26.,
                y + 22.,
                A::LEFT_CENTER,
                "No approved files in this scope",
                17.,
                GREY,
            );
        }
        for (row, &index) in indices.iter().enumerate().skip(start).take(count) {
            let full = &board.files[index];
            let (dir, name) = full.rsplit_once('/').unwrap_or(("Project", full));
            let at = y + 27. + (row - start) as f32 * 56.;
            let selected = row == d.row;
            if selected {
                self.box_at(x + 16., at - 25., 432., 51., AMBER);
            }
            self.text(
                x + 28.,
                at - 8.,
                A::LEFT_CENTER,
                &shorten(name, 36),
                17.,
                if selected { BASE } else { WHITE },
            );
            self.text(
                x + 28.,
                at + 12.,
                A::LEFT_CENTER,
                &shorten(dir, 51),
                13.,
                if selected { BASE } else { GREY },
            );
        }
        let w = 594.;
        let x = self.w - w - 36.;
        let y = self.h - 290.;
        self.pane(x, y, w, 212.);
        self.text(
            x + 24.,
            y + 30.,
            A::LEFT_CENTER,
            &format!(
                "APPLIED SOURCE    /    {}    /    {} OF {} FILES",
                shorten(&board.source, 13),
                (d.row + 1).min(indices.len()),
                indices.len()
            ),
            14.,
            AMBER,
        );
        let detail = indices
            .get(d.row)
            .map(|&i| board.files[i].as_str())
            .unwrap_or("Apply a proposal in Runs or switch to another service.");
        self.paragraph(
            self.rect(x + 24., y + 62., w - 48., 128.),
            detail,
            18.,
            WHITE,
            0.,
        );
        let mut buttons = vec![
            ("L1 R1", "Scope"),
            ("L2 R2", "Folder"),
            ("D-PAD", "Tabs and rows"),
            ("X", "Read"),
            ("O", "Back"),
        ];
        if !d.modules(s).is_empty() {
            buttons.insert(1, ("L3", "Module"));
        }
        self.legend(&buttons);
    }

    pub(super) fn source(&self, f: &File, current: &str) {
        let w = 1100.;
        let h = self.h - 191.;
        let x = (self.w - w) * 0.5;
        let y = 114.;
        self.pane(x, y, w, h);
        let fresh = f.source == current;
        let focus = f.current_line().filter(|_| fresh && f.message.is_none());
        self.text(
            x + 25.,
            y + 31.,
            A::LEFT_CENTER,
            if fresh {
                "APPLIED SOURCE"
            } else {
                "EARLIER SOURCE    /    RELOAD TO UPDATE"
            },
            14.,
            if fresh { MINT } else { GOLD },
        );
        self.text(
            x + 25.,
            y + 67.,
            A::LEFT_CENTER,
            &shorten(&f.path, if focus.is_some() { 70 } else { 87 }),
            20.,
            WHITE,
        );
        if let Some(line) = focus {
            self.text(
                x + w - 26.,
                y + 67.,
                A::RIGHT_CENTER,
                &format!("LINE    /    {line}"),
                16.,
                AMBER,
            );
        }
        let visible = ((h - 113.) / 20.).floor() as usize;
        let offset = (f.offset as usize)
            .saturating_sub(visible / 3)
            .min(f.lines.len().saturating_sub(visible));
        let progress = format!(
            "{}   /   {}     {}",
            (offset + visible).min(f.lines.len()),
            f.lines.len(),
            shorten(&f.source, 13)
        );
        self.text(x + w - 26., y + 31., A::RIGHT_CENTER, &progress, 14., GREY);
        self.line([x + 22., y + 89.], [x + w - 22., y + 89.], 1., pale(70));
        if let Some(message) = &f.message {
            self.text(
                x + 26.,
                y + 132.,
                A::LEFT_CENTER,
                &shorten(message, 85),
                18.,
                GREY,
            );
        } else {
            let font = FontId::monospace(15.5 * self.k);
            for (n, (number, line)) in f.lines.iter().skip(offset).take(visible).enumerate() {
                let at = y + 104. + n as f32 * 20.;
                if focus.is_some() && offset + n == f.offset as usize {
                    self.box_at(
                        x + 18.,
                        at - 1.,
                        w - 36.,
                        20.,
                        C::from_rgba_unmultiplied(255, 212, 101, 24),
                    );
                    self.box_at(x + 18., at - 1., 3., 20., AMBER);
                }
                if let Some(number) = number {
                    self.p.text(
                        self.at(x + 80., at),
                        A::RIGHT_TOP,
                        number.to_string(),
                        font.clone(),
                        GREY,
                    );
                }
                let color =
                    if line.trim_start().starts_with('#') || line.trim_start().starts_with("//") {
                        MINT
                    } else {
                        WHITE
                    };
                self.p.text(
                    self.at(x + 100., at),
                    A::LEFT_TOP,
                    line,
                    font.clone(),
                    color,
                );
            }
        }
        let mut buttons = vec![
            ("L1 R1", "File"),
            ("UP DOWN", "Page"),
            ("LEFT RIGHT", "Row"),
            ("LS", "Scroll"),
            ("RS", "Fast"),
            ("X", "Reload"),
            ("O", "Back"),
        ];
        if focus.is_some() {
            buttons.insert(5, ("T", "Audit here"));
        }
        self.legend(&buttons);
    }
}
