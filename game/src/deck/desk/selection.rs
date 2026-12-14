//! Select words on a reviewed transcript without modifying the station.
#[derive(Debug)]
pub struct Selection {
    original: String,
    spans: Vec<std::ops::Range<usize>>,
    first: usize,
    last: usize,
    pub spelling: bool,
}
impl Selection {
    pub fn start(text: &str, step: i32) -> Option<Self> {
        let mut end = 0;
        let spans: Vec<_> = text
            .split_whitespace()
            .map(|part| {
                let start = end + text[end..].find(part).unwrap();
                end = start + part.len();
                start..end
            })
            .collect();
        if spans.is_empty() {
            return None;
        }
        let first = if step < 0 { spans.len() - 1 } else { 0 };
        Some(Self {
            original: text.into(),
            spans,
            first,
            last: first,
            spelling: false,
        })
    }
    pub fn jump(&mut self, direction: i32) {
        let end = self.spans.len() - 1;
        self.first = self
            .first
            .saturating_add_signed(5 * direction.signum() as isize)
            .min(end);
        self.last = self.first;
    }
    pub fn text(&self) -> &str {
        &self.original
    }
    pub fn step(&mut self, x: i32, y: i32) {
        if x != 0 {
            self.first = (self.first as i32 + x).rem_euclid(self.spans.len() as i32) as usize;
            self.last = self.first;
        } else {
            self.last = (self.last as i32 + y).clamp(self.first as i32, self.spans.len() as i32 - 1)
                as usize;
        }
    }
    pub fn parts(&self) -> (&str, &str, &str) {
        let (left, tail) = self.original.split_at(self.spans[self.first].start);
        let (middle, right) = tail.split_at(self.spans[self.last].end - left.len());
        (left, middle, right)
    }
    pub fn original(self) -> String {
        self.original
    }

    pub fn replace(&self, text: &str) -> Result<String, String> {
        let name;
        let value = if self.spelling {
            name = super::spelling::identifier(text)?;
            &name
        } else {
            text
        };
        self.revised(Some(value))
            .ok_or_else(|| "Try a shorter replacement".into())
    }

    pub fn revised(&self, replacement: Option<&str>) -> Option<String> {
        let (left, selected, right) = self.parts();
        let result = if let Some(text) = replacement {
            // A short second recording commonly adds a full stop. Keep
            // the punctuation of the original phrase at the splice.
            let marks = ['.', ',', '!', '?', ':', ';'];
            let part = if self.spelling {
                text
            } else {
                text.trim().trim_end_matches(marks)
            };
            if part.is_empty() {
                return None;
            }
            let suffix = &selected[selected.trim_end_matches(marks).len()..];
            format!("{left}{part}{suffix}{right}")
        } else {
            format!("{} {}", left.trim_end(), right.trim_start())
                .trim()
                .to_owned()
        };
        station::valid_text(&result, 500).then_some(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn select_and_replace_a_phrase_in_both_directions() {
        let mut sel = Selection::start("Génère un joli clip, puis exporte.", 1).unwrap();
        sel.step(1, 0);
        sel.step(1, 0);
        sel.step(0, 1);
        assert_eq!(sel.parts(), ("Génère un ", "joli clip,", " puis exporte."));
        assert_eq!(
            sel.revised(Some("film.")).unwrap(),
            "Génère un film, puis exporte."
        );
        sel.step(0, -1);
        assert_eq!(sel.revised(None).unwrap(), "Génère un clip, puis exporte.");
        sel.step(4, 0);
        assert_eq!(sel.parts().1, "Génère");
        sel.step(-1, 0);
        assert_eq!(sel.parts().1, "exporte.");
    }
    #[test]
    fn spelling_is_explicit_and_keeps_the_surrounding_transcript() {
        let mut sel = Selection::start("Load a new model, then test.", 1).unwrap();
        sel.step(2, 0);
        sel.step(0, 1);
        assert_eq!(
            sel.replace("Echo Delta.").unwrap(),
            "Load a Echo Delta, then test."
        );
        sel.spelling = true;
        assert!(sel.replace("Echo question.").is_err());
        assert_eq!(
            sel.replace("Capital Delta Echo Victor.").unwrap(),
            "Load a Dev, then test."
        );
        assert_eq!(sel.original(), "Load a new model, then test.");
    }
    #[test]
    fn block_empty_or_oversize_rewrites() {
        let a = Selection::start("Last word.", -1).unwrap();
        assert_eq!(a.parts().1, "word.");
        assert_eq!(a.revised(Some("room.")).unwrap(), "Last room.");
        assert_eq!(a.revised(None).unwrap(), "Last");
        assert!(a.revised(Some(&"a".repeat(500))).is_none());
        assert!(Selection::start("sole", 1).unwrap().revised(None).is_none());
        assert!(Selection::start("", 1).is_none());
    }
}
