//! Inspect applied sources. Use the same roles as worker write scopes.
use super::*;

pub struct File {
    pub path: String,
    pub source: String,
    pub offset: f32,
    pub lines: Vec<(Option<usize>, String)>,
    pub message: Option<String>,
}

impl File {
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
            if p.cycle != 0 || p.cross {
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
                view.offset =
                    (view.offset + p.y as f32 * 12. - p.left.y * 38. * dt - p.right.y * 320. * dt)
                        .clamp(0., view.lines.len().saturating_sub(1) as f32);
            }
        } else {
            d.move_row(p, indices.len());
            if p.cross
                && let Some(&i) = indices.get(d.row)
            {
                self.show_file(&mut d.panel, i);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
    fn wrap_without_renumbering_or_splitting_unicode() {
        let lines = numbered(&format!("{}\n\n\tend", "é".repeat(99)));
        assert_eq!(lines[1], (None, "éé".into()));
        assert_eq!(lines[2], (Some(2), "".into()));
        assert_eq!(lines[3], (Some(3), "    end".into()));
    }
}
