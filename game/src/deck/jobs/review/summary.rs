//! Compact read-only presentation of model handoffs. The stored report,
//! source diff and the text passed to the next worker stay untouched.
use super::{Details, Status};

const COLS: usize = 96;

fn wrap(s: &str, width: usize) -> Vec<String> {
    let mut out = Vec::new();
    let chars = s.chars().collect::<Vec<_>>();
    let mut rest = &chars[..];
    while rest.len() > width {
        let cut = rest[..=width]
            .iter()
            .rposition(|c| c.is_whitespace())
            .filter(|&n| n > 0)
            .unwrap_or(width);
        out.push(rest[..cut].iter().collect());
        rest = &rest[cut..];
        if rest.first() == Some(&' ') {
            rest = &rest[1..];
        }
    }
    out.push(rest.iter().collect());
    out
}

// Align short comparison tables without dropping long cells or links.
fn table(rows: &[&str], out: &mut Vec<String>) -> usize {
    let cells = |row: &str| {
        row.trim_matches('|')
            .split('|')
            .map(|s| s.trim().to_owned())
            .collect::<Vec<_>>()
    };
    let head = cells(rows[0]);
    let n = head.len();
    if !(2..=4).contains(&n) || rows.len() < 2 {
        return 0;
    }
    let rule = cells(rows[1]);
    if rule.len() != n
        || !rule.iter().all(|c| {
            let cell = c.trim_matches(':');
            cell.len() >= 3 && cell.bytes().all(|c| c == b'-')
        })
    {
        return 0;
    }
    let mut used = 0;
    let width = (COLS - 3 * (n - 1)) / (n + 1);
    for (i, &line) in rows.iter().enumerate() {
        if !line.starts_with('|') || !line.ends_with('|') {
            break;
        }
        let row = cells(line);
        if row.len() != n {
            break;
        }
        used += 1;
        if i == 1 {
            out.push("─".repeat(COLS));
            continue;
        }
        let cols = row
            .iter()
            .enumerate()
            .map(|(k, s)| {
                let w = if k + 1 == n { width * 2 } else { width };
                wrap(s, w)
            })
            .collect::<Vec<_>>();
        for j in 0..cols.iter().map(Vec::len).max().unwrap_or(0) {
            let mut text = String::new();
            for (k, col) in cols.iter().enumerate() {
                let s = col.get(j).map_or("", String::as_str);
                if k + 1 < n {
                    text.push_str(&format!("{s:width$} │ "));
                } else {
                    text.push_str(s);
                }
            }
            out.push(text);
        }
    }
    used
}

pub(super) fn render(report: &Details, saw_diff: bool) -> (Vec<String>, Vec<usize>) {
    let mut lines = Vec::new();
    let mut headings = Vec::new();
    let raw = report.message.lines().collect::<Vec<_>>();
    let mut i = 0;
    let mut code = false;
    while i < raw.len() {
        let line = raw[i];
        if line.trim_start().starts_with("```") {
            code = !code;
        }
        if !code && line.starts_with('|') {
            let used = table(&raw[i..], &mut lines);
            if used > 0 {
                i += used;
                continue;
            }
        }
        i += 1;
        let content = line.trim_start_matches('#');
        let section =
            !code && (1..=6).contains(&(line.len() - content.len())) && content.starts_with(' ');
        if section {
            headings.push(lines.len());
            lines.extend(wrap(content.trim_start(), COLS));
        } else if code {
            for part in line.chars().collect::<Vec<_>>().chunks(COLS) {
                lines.push(part.iter().collect());
            }
        } else {
            lines.extend(wrap(line, COLS));
        }
    }
    if !report.run.files.is_empty() {
        lines.push(String::new());
        headings.push(lines.len());
        lines.push("Changed files".into());
        if report.run.status == Status::Proposed && !saw_diff {
            lines.push("Open Changes to review and enable Apply.".into());
        }
        for path in &report.run.files {
            lines.extend(wrap(path, COLS));
        }
    }
    (lines, headings)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prose_wraps_between_words_and_keeps_long_unicode_tokens() {
        assert_eq!(wrap("One two three", 8), ["One two", "three"]);
        let long = "λ".repeat(138);
        let lines = wrap(&long, COLS);
        assert!(lines.iter().all(|s| s.chars().count() <= COLS));
        assert_eq!(lines.concat(), long);
    }

    #[test]
    fn a_table_ends_at_the_next_paragraph_and_keeps_every_cell() {
        let long = format!("| b | {} |", "λ".repeat(103));
        let mut out = vec![];
        assert_eq!(
            table(&["| A | Label |", "|---|---|", &long, "next"], &mut out),
            3
        );
        assert_eq!(out.concat().matches('λ').count(), 103);
        assert!(out.iter().all(|s| s.chars().count() <= COLS));
        assert_eq!(table(&["| q | r |", "| s | t |"], &mut out), 0);
    }
}
