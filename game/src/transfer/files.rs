use station::{Diagram, Library, Project, interchange};

pub(super) const MAX_IMPORT: usize = 8 * 1024 * 1024;

#[derive(Debug)]
pub enum Event {
    Imported(Project),
    Saved(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Drawio,
    Json,
    Svg,
    Markdown,
}

pub(super) struct Export {
    pub name: String,
    pub bytes: Vec<u8>,
    pub kind: ExportKind,
}

// A release is never a diagram export option. It has its own approval flow.
#[derive(Clone, Copy)]
pub(super) enum ExportKind {
    Diagram(Format),
    Source,
}

impl ExportKind {
    pub(super) fn extension(self) -> &'static str {
        match self {
            Self::Diagram(Format::Drawio) => "drawio",
            Self::Diagram(Format::Json) => "json",
            Self::Diagram(Format::Svg) => "svg",
            Self::Diagram(Format::Markdown) => "md",
            Self::Source => "zip",
        }
    }
}

impl Format {
    pub(super) fn encode(self, project: &Project, page: &Diagram) -> Result<Export, String> {
        let text = match self {
            Self::Drawio => interchange::drawio(project),
            Self::Svg => interchange::svg(page),
            Self::Markdown => interchange::markdown(project),
            Self::Json => serde_json::to_string_pretty(project)
                .map_err(|_| "Could not encode project JSON")?,
        };
        let label = if self == Self::Svg {
            &page.name
        } else {
            &project.name
        };
        Ok(Export::new(
            ExportKind::Diagram(self),
            label,
            text.into_bytes(),
        ))
    }
}

impl Export {
    pub(super) fn new(kind: ExportKind, label: &str, bytes: Vec<u8>) -> Self {
        // Treat a project name as a suggestion, never as a path.
        let mut stem = label
            .chars()
            .map(|ch| match ch {
                '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '-',
                ch if ch.is_control() => '-',
                ch => ch,
            })
            .collect::<String>();
        stem.truncate(stem.floor_char_boundary(140));
        let stem = stem.trim_matches(|ch: char| ch == '.' || ch == '-' || ch.is_whitespace());
        let stem = match kind {
            ExportKind::Source if stem.is_empty() => "Source",
            ExportKind::Diagram(_) if stem.is_empty() => "Diagram",
            _ => stem,
        };
        Export {
            name: format!("{stem}.{}", kind.extension()),
            bytes,
            kind,
        }
    }
}

pub(super) fn decode(bytes: &[u8]) -> Result<Event, String> {
    if bytes.len() > MAX_IMPORT {
        return Err("Choose a diagram up to 8 MiB".into());
    }
    let text = std::str::from_utf8(bytes)
        .map_err(|_| "Expected UTF-8 draw.io XML or Terran project JSON")?
        .trim_start_matches('\u{feff}')
        .trim();
    let mut project = if text.starts_with('{') {
        let p: Project = serde_json::from_str(text).map_err(|error| {
            format!(
                "Invalid project JSON at line {}, column {}",
                error.line(),
                error.column()
            )
        })?;
        let mut library = Library {
            revision: 0,
            projects: vec![p],
        };
        // Validate foreign IDs before replacing them to catch dangling links.
        library.validate()?;
        library.projects.remove(0)
    } else {
        interchange::from_drawio(text)?
    };
    interchange::fresh_ids(&mut project);
    Ok(Event::Imported(project))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn project_formats_reopen_as_independent_copies() {
        let p = station::examples::atlas();
        let mut lib = Library {
            revision: 0,
            projects: vec![p.clone()],
        };
        for format in [Format::Drawio, Format::Json] {
            let export = format.encode(&p, &p.diagrams[1]).unwrap();
            assert!(export.name.ends_with(export.kind.extension()));
            let Event::Imported(copy) = decode(&export.bytes).unwrap() else {
                panic!()
            };
            assert_eq!(p.name, copy.name);
            assert_eq!(copy.diagrams.len(), p.diagrams.len());
            assert_eq!(copy.diagrams[0].nodes[2].detail, Some(copy.diagrams[1].id));
            lib.projects.push(copy);
            lib.validate().unwrap();
        }
    }
    #[test]
    fn export_names_cannot_escape_the_chosen_folder() {
        let mut p = Project::new("../../.env\nname");
        p.diagrams[0].name = "A/B".into();
        let f = Format::Svg.encode(&p, &p.diagrams[0]).unwrap();
        assert_eq!(f.name, "A-B.svg");
        let f = Format::Markdown.encode(&p, &p.diagrams[0]).unwrap();
        assert_eq!(f.name, "env-name.md");
        assert!(
            std::str::from_utf8(&f.bytes)
                .unwrap()
                .contains("Master diagram")
        );
    }
    #[test]
    fn invalid_and_oversized_projects_fail_before_insertion() {
        assert!(decode(&vec![b' '; MAX_IMPORT + 1]).is_err());
        let mut p = station::examples::atlas();
        p.diagrams[0].nodes.clear();
        assert!(decode(&serde_json::to_vec(&p).unwrap()).is_err());
        assert!(decode(b"{\"token\":\"abc\"}").is_err());
    }
}
