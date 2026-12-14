//! Inspect applied sources. Use the same roles as worker write scopes.
use super::*;
use station::work::AuditPoint;

pub struct File {
    pub path: String,
    pub source: String,
    pub offset: f32,
    pub lines: Vec<(Option<usize>, String)>,
    pub message: Option<String>,
}

impl File {
    pub fn current_line(&self) -> Option<usize> {
        // A long source line may span many rows, only the first is numbered.
        self.lines
            .get(..=self.offset as usize)?
            .iter()
            .rev()
            .find_map(|r| r.0)
    }

    fn load(&mut self, result: Result<String, String>) {
        self.message = match result {
            Err(e) => Some(e),
            Ok(text) if text.is_empty() => Some("Empty file".into()),
            Ok(text) => {
                self.lines = numbered(&text);
                None
            }
        };
    }
}

fn numbered(text: &str) -> Vec<(Option<usize>, String)> {
    let mut lines = vec![];
    for (i, line) in text.lines().enumerate() {
        let mut row = Some(i + 1);
        let mut s = String::new();
        for (n, c) in line.replace('\t', "    ").chars().enumerate() {
            if n > 0 && n % 97 == 0 {
                lines.push((row.take(), std::mem::take(&mut s)));
            }
            s.push(c);
        }
        lines.push((row, s));
    }
    lines
}

impl desk::Desk {
    /// Keep the original index from the server even when filtering the list.
    pub fn file_indices(&self, s: &Station) -> Vec<usize> {
        let panel = &self.panel;
        let role = self.scope.and_then(|id| s.role(id));
        let folder = panel
            .module
            .as_ref()
            .and_then(|m| s.module_directory(self.scope?, m));
        panel
            .board
            .files
            .iter()
            .enumerate()
            .filter_map(|(n, path)| {
                let allowed = match &folder {
                    Some(dir) => path
                        .strip_prefix(dir)
                        .is_some_and(|tail| tail.starts_with('/')),
                    None if panel.module.is_some() => false,
                    _ => self.scope.is_none() || role.is_some_and(|r| r.owns(path)),
                };
                allowed.then_some(n)
            })
            .collect()
    }
}

impl Jobs {
    fn show_file(&mut self, panel: &mut Panel, index: usize) {
        let source = &panel.board.source;
        self.file = Some(send(
            ehttp::Request::get(format!("{}/api/source/{source}/{index}", link::base())),
            |b| serde_json::from_slice(b).map_err(|_| "Invalid source response".into()),
        ));
        panel.file = Some(File {
            path: panel.board.files[index].clone(),
            source: source.clone(),
            offset: 0.,
            lines: vec![],
            message: Some("Reading file…".into()),
        });
    }
    pub(crate) fn browse(&mut self, d: &mut desk::Desk, s: &Station, p: &Pad, dt: f32) {
        let indices = d.file_indices(s);
        if let Some(view) = &mut d.panel.file {
            if p.circle || p.options || !p.connected {
                self.file = None;
                d.panel.file = None;
                return;
            }
            if let Some(Ok(result)) = self.file.as_ref().map(Receiver::try_recv) {
                self.file = None;
                view.load(result);
            }
            if p.triangle
                && view.source == d.panel.board.source
                && view.message.is_none()
                && let Some(line) = view.current_line()
            {
                let point = AuditPoint {
                    path: view.path.clone(),
                    source: view.source.clone(),
                    line,
                };
                d.panel.file = None;
                d.panel.error = None;
                d.panel.tab = Tab::Codex;
                d.row = d
                    .panel
                    .tasks()
                    .iter()
                    .position(|t| *t == Task::Review)
                    .unwrap();
                d.panel.select(d.row, s.revision, d.scope);
                if let Some(pending) = &mut d.panel.pending {
                    pending.audit_point = Some(point);
                }
            } else if p.cycle != 0 || p.cross {
                let Some(i) = indices
                    .iter()
                    .position(|&i| d.panel.board.files[i] == view.path)
                else {
                    view.message = Some("File removed. Return to the list.".into());
                    return;
                };
                d.row = (i as i32 + p.cycle).rem_euclid(indices.len() as i32) as usize;
                self.show_file(&mut d.panel, indices[d.row]);
            } else {
                view.offset = (view.offset + p.x as f32 + p.y as f32 * 12.
                    - p.left.y * 38. * dt
                    - p.right.y * 320. * dt)
                    .clamp(0., view.lines.len().saturating_sub(1) as f32);
            }
        } else {
            d.move_row(p, indices.len());
            if p.trigger != 0 {
                d.row = folder_jump(&d.panel.board.files, &indices, d.row, p.trigger);
                return;
            }
            if p.cross
                && let Some(&i) = indices.get(d.row)
            {
                self.show_file(&mut d.panel, i);
            }
        }
    }
}

// Navigate runs of siblings in the visible list. The board stays in its
// original order so a jump never changes the source index sent to the server.
fn folder_jump(files: &[String], indices: &[usize], row: usize, step: i32) -> usize {
    let folder = |i: usize| files[indices[i]].rsplit_once('/').map(|(path, _)| path);
    let starts = (0..indices.len())
        .filter(|&i| i == 0 || folder(i) != folder(i - 1))
        .collect::<Vec<_>>();
    if starts.len() < 2 {
        return row;
    }
    let group = starts.partition_point(|&i| i <= row) - 1;
    starts[(group as i32 + step).rem_euclid(starts.len() as i32) as usize]
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn triggers_wrap_between_visible_folders_even_from_the_middle_of_a_group() {
        let files = ["a", "b", "data/sql", "server/a", "server/b", "web/index"].map(str::to_owned);
        let visible = [0, 1, 3, 4, 5];
        assert_eq!(folder_jump(&files, &visible, 1, 1), 2);
        assert_eq!(folder_jump(&files, &visible, 3, -1), 0);
        assert_eq!(folder_jump(&files, &visible, 4, 1), 0);
        assert_eq!(folder_jump(&files, &visible, 0, -1), 4);
        assert_eq!(folder_jump(&files, &[3, 4], 1, 1), 1);
        assert_eq!(folder_jump(&files, &[], 0, -1), 0);
    }
    #[test]
    fn retains_ordered_file_numbers_and_keeps_data_out_of_the_api() {
        let mut s = Station::workspace();
        for edit in [
            Edit::Dock(Role::Api),
            Edit::Dock(Role::Postgres),
            Edit::AddModule(
                1,
                Module {
                    name: "Orders".into(),
                    equipment: Equipment::Dish,
                    requirements: vec![],
                },
            ),
        ] {
            s.apply(station::Command {
                revision: s.revision,
                edit,
            })
            .unwrap();
        }
        let mut d = desk::Desk::default();
        d.panel.board.files = [
            "CONTRACT.md",
            "backend/db/app.sql",
            "backend/modules/orders/main.py",
            "backend/modules/orders_v2/test.py",
            "backend/server.py",
        ]
        .map(str::to_owned)
        .to_vec();
        assert_eq!(d.file_indices(&s), [0, 1, 2, 3, 4]);
        d.scope = Some(2);
        assert_eq!(d.file_indices(&s), [1]);
        d.scope = Some(1);
        assert_eq!(d.file_indices(&s), [2, 3, 4]);
        d.panel.module = Some("Orders".into());
        assert_eq!(d.file_indices(&s), [2]);
        d.panel.module = Some("Unknown".into());
        assert!(d.file_indices(&s).is_empty());
    }
    #[test]
    fn file_audit_uses_original_line_numbers_and_preserves_the_owner() {
        let mut d = desk::Desk::default();
        let mut s = Station::workspace();
        s.apply(station::Command {
            revision: 0,
            edit: Edit::Dock(Role::Web),
        })
        .unwrap();
        d.enter(Some(1), &s);
        d.panel.tab = Tab::Files;
        d.panel.update(Board {
            source: "other".into(),
            files: vec!["frontend/title.ts".into()],
            models: vec![Model {
                id: "test".into(),
                efforts: vec!["medium".into()],
            }],
            ..Default::default()
        });
        d.panel.file = Some(File {
            path: d.panel.board.files[0].clone(),
            source: "approved".into(),
            lines: numbered(&format!("short\n{}\nend", "z".repeat(110))),
            offset: 1.,
            message: None,
        });
        let mut jobs = Jobs::default();
        let ask = Pad {
            connected: true,
            triangle: true,
            ..Default::default()
        };
        jobs.browse(&mut d, &s, &ask, 0.);
        assert!(d.panel.file.is_some() && d.panel.pending.is_none());
        d.panel.board.source = "approved".into();
        jobs.browse(
            &mut d,
            &s,
            &Pad {
                connected: true,
                x: 1,
                ..Default::default()
            },
            0.,
        );
        assert_eq!(d.panel.file.as_ref().unwrap().offset, 2.);
        jobs.browse(&mut d, &s, &ask, 0.);
        assert!(d.panel.file.is_none() && jobs.launched.is_none());
        let r = d.panel.pending.unwrap();
        assert_eq!(r.job.subject, Some(1));
        assert_eq!(r.job.task, Task::Review);
        assert!(r.validate().is_ok());
        let point = r.audit_point.unwrap();
        assert_eq!(point.line, 2);
        assert_eq!(point.path, "frontend/title.ts");
        assert_eq!(point.source, "approved");
    }
    #[test]
    fn wrap_without_renumbering_or_splitting_unicode() {
        let lines = numbered(&format!("{}\n\n\tend", "é".repeat(99)));
        assert_eq!(lines[1], (None, "éé".into()));
        assert_eq!(lines[2], (Some(2), "".into()));
        assert_eq!(lines[3], (Some(3), "    end".into()));
    }
}
