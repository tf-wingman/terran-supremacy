//! Decoded only when the operator explicitly chooses Spell on a selection.
//! Never treat control words in ordinary dictation as spelling commands.
const ALPHABET: [&str; 26] = [
    "alpha", "bravo", "charlie", "delta", "echo", "foxtrot", "golf", "hotel", "india", "juliett",
    "kilo", "lima", "mike", "november", "oscar", "papa", "quebec", "romeo", "sierra", "tango",
    "uniform", "victor", "whiskey", "xray", "yankee", "zulu",
];

pub(super) fn identifier(heard: &str) -> Result<String, String> {
    let words = heard.to_lowercase();
    let mut words = words
        .split_whitespace()
        .map(|s| s.trim_matches(['.', ',', ';', ':', '?', '!', '"', '“', '”']))
        .filter(|s| !s.is_empty())
        .peekable();
    let mut name = String::new();
    let mut caps = false;
    let mut capital = false;
    let mut waiting = false;
    while let Some(word) = words.next() {
        let ch = match word {
            "capital" => {
                capital = true;
                waiting = true;
                continue;
            }
            "caps" | "uppercase" | "lowercase" => {
                caps = word != "lowercase";
                capital = false;
                waiting = true;
                continue;
            }
            "alfa" => 'a',
            "juliet" => 'j',
            "whisky" => 'w',
            "x-ray" => 'x',
            "x" if words.peek() == Some(&"ray") => {
                words.next();
                'x'
            }
            "dot" | "period" => '.',
            "dash" | "hyphen" => '-',
            "underscore" => '_',
            "zero" => '0',
            "one" => '1',
            "two" => '2',
            "three" => '3',
            "four" => '4',
            "five" => '5',
            "six" => '6',
            "seven" => '7',
            "eight" => '8',
            "nine" | "niner" => '9',
            digits if digits.bytes().all(|x| x.is_ascii_digit()) && !capital => {
                name.push_str(digits);
                waiting = false;
                continue;
            }
            part if ALPHABET.contains(&part)
                || (part.len() == 1 && part.as_bytes()[0].is_ascii_lowercase()) =>
            {
                part.as_bytes()[0] as char
            }
            _ => {
                return Err(format!(
                    "Heard “{}”. Use a radio word per letter and say digits separately.",
                    word.chars().take(30).collect::<String>()
                ));
            }
        };
        if capital && !ch.is_ascii_alphabetic() {
            return Err("Say a letter after “capital”.".into());
        }
        name.push(if capital || caps {
            ch.to_ascii_uppercase()
        } else {
            ch
        });
        capital = false;
        waiting = false;
    }
    if waiting || !name.chars().any(|c| c.is_ascii_alphanumeric()) {
        return Err("Spell the complete name. Say one radio word for each letter.".into());
    }
    Ok(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spell_names_with_digits_case_and_separators() {
        assert_eq!(
            identifier("Capital Quebec, Whiskey, Echo, November 3").unwrap(),
            "Qwen3"
        );
        assert_eq!(
            identifier("Caps Oscar November November X-ray, dash, lowercase golf 12.").unwrap(),
            "ONNX-g12"
        );
        assert_eq!(
            identifier("Alpha 2 dot five underscore x ray.").unwrap(),
            "a2.5_x"
        );
        assert_eq!(identifier("Alfa Juliet Whisky Xray").unwrap(), "ajwx");
        assert_eq!(
            identifier(&ALPHABET.join(" ")).unwrap(),
            "abcdefghijklmnopqrstuvwxyz"
        );
    }
    #[test]
    fn reject_unknown_tokens_and_incomplete_names_instead_of_dropping_them() {
        for phrase in [
            "",
            "...",
            "Capital",
            "Capital one",
            "Dot dash",
            "echo caps",
            "alpha weather romeo",
        ] {
            assert!(identifier(phrase).is_err(), "{phrase}");
        }
    }
}
