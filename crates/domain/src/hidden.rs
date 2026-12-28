//! Characters that change what a reader sees without being seen themselves:
//! the ones that reorder a line, take up no room, or spell text invisibly.
//! A command or an instruction that holds one can read differently from what
//! runs, so it is pointed out. Nothing is removed or refused: the text is the
//! user's own.
//!
//! Joiners used by emoji and by many scripts are left alone, as are the tag
//! characters that spell a regional flag. The interface has the same rules in
//! `lib/hidden.ts`.

/// Where the black flag's tags may end: a short region code, then a cancel tag.
const MAX_FLAG_TAGS: usize = 6;

/// The hidden characters in `text`, each once, in the order first met.
pub fn hidden_characters(text: &str) -> Vec<char> {
    let chars: Vec<char> = text.chars().collect();
    let mut found = Vec::new();
    let mut index = 0;
    while index < chars.len() {
        let c = chars[index];
        if c == '\u{1F3F4}' {
            index += 1 + flag_tags(&chars[index + 1..]);
            continue;
        }
        if is_hidden(c) && !found.contains(&c) {
            found.push(c);
        }
        index += 1;
    }
    found
}

fn is_hidden(c: char) -> bool {
    matches!(c, '\u{061C}' | '\u{200B}' | '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}' | '\u{E0000}'..='\u{E007F}')
}

/// How many of the characters after a black flag are the rest of a regional flag.
fn flag_tags(rest: &[char]) -> usize {
    let code = rest.iter().take_while(|c| matches!(c, '\u{E0030}'..='\u{E0039}' | '\u{E0061}'..='\u{E007A}')).count();
    if (1..=MAX_FLAG_TAGS).contains(&code) && rest.get(code) == Some(&'\u{E007F}') { code + 1 } else { 0 }
}

/// A sentence that says so, or `None` when there is nothing hidden.
pub fn hidden_note(text: &str) -> Option<String> {
    let found = hidden_characters(text);
    let codes: Vec<String> = found.iter().take(3).map(|c| format!("U+{:04X}", u32::from(*c))).collect();
    (!found.is_empty()).then(|| {
        format!(
            "It holds characters that cannot be seen ({}), which can hide text or show it in another order. Read it carefully before you trust it.",
            codes.join(", ")
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_characters_that_reorder_hide_or_spell_invisibly() {
        for c in ['\u{202A}', '\u{202E}', '\u{2066}', '\u{2069}', '\u{200B}', '\u{200E}', '\u{200F}', '\u{061C}', '\u{E0041}'] {
            assert_eq!(hidden_characters(&format!("a{c}b")), [c], "{:04X}", u32::from(c));
        }
    }

    #[test]
    fn joiners_flags_and_right_to_left_text_are_quiet() {
        let family = "\u{1F468}\u{200D}\u{1F469}";
        let england = "\u{1F3F4}\u{E0067}\u{E0062}\u{E0065}\u{E006E}\u{E0067}\u{E007F}";
        for text in [family, england, "می\u{200C}خواهم", "שלום مرحبا", "plain text\twith a tab\n"] {
            assert_eq!(hidden_characters(text), [], "{text:?}");
            assert_eq!(hidden_note(text), None);
        }
        // Tags that do not end as a flag does are not one.
        assert!(!hidden_characters("\u{1F3F4}\u{E0067}\u{E0062}").is_empty());
    }
}
