//! Removes characters that hide text or change its direction.
//!
//! `src/text/displayText.ts` applies the same rules when Feed data is displayed.

use std::sync::LazyLock;

use regex::Regex;

macro_rules! class {
    ($name:ident, $pattern:expr) => {
        static $name: LazyLock<Regex> = LazyLock::new(|| Regex::new($pattern).unwrap());
    };
}

// Control characters other than tabs and line breaks, characters that have no
// appearance of their own, and code points that are never characters.
class!(
    HIDDEN,
    r"[[\p{Cc}\p{Default_Ignorable_Code_Point}\x{2028}\x{2029}\x{FFF9}-\x{FFFB}\p{Noncharacter_Code_Point}]--[\t\n\r]]"
);
class!(
    RIGHT_TO_LEFT,
    r"[\p{L}&&[\x{590}-\x{8FF}\x{FB1D}-\x{FDFF}\x{FE70}-\x{FEFC}\x{10800}-\x{10FFF}\x{1E800}-\x{1EFFF}]]"
);
class!(
    VARIATION_SELECTOR,
    r"[\x{180B}-\x{180D}\x{180F}\x{FE00}-\x{FE0F}\x{E0100}-\x{E01EF}]"
);
// A letter or mark of a script whose letters join. A joiner elsewhere is only hidden.
class!(
    JOINS,
    r"[[\p{L}\p{M}]--[\p{Latin}\p{Greek}\p{Cyrillic}\p{Han}\p{Hiragana}\p{Katakana}\p{Hangul}]]"
);
class!(MARK, r"\p{M}");
class!(EMOJI, r"\p{Extended_Pictographic}");
class!(
    EMOJI_END,
    r"[\p{Extended_Pictographic}\p{Emoji_Modifier}\x{FE0F}]"
);
// A character reference that can stand for a hidden character.
class!(
    REFERENCE,
    concat!(
        r"^&(?:#[xX](?P<hex>[0-9a-fA-F]+);?|#(?P<decimal>[0-9]+);?|(?P<name>shy|zwj|zwnj|lrm|rlm|",
        r"NoBreak|af|ApplyFunction|it|InvisibleTimes|ic|InvisibleComma|ZeroWidthSpace|",
        r"NegativeVeryThinSpace|NegativeThinSpace|NegativeMediumSpace|NegativeThickSpace);)"
    )
);

fn is(class: &Regex, character: Option<char>) -> bool {
    character.is_some_and(|c| class.is_match(c.encode_utf8(&mut [0; 4])))
}

/// A character, and how the text spells it: as itself or as a character reference.
#[derive(Clone, Copy)]
struct Spelled<'a> {
    character: char,
    source: &'a str,
}

#[derive(PartialEq)]
enum Direction {
    Embedding,
    Isolate,
    Override,
}

/// Text that is not HTML, without its hidden characters.
pub(crate) fn visible_text(text: &str) -> String {
    if !HIDDEN.is_match(text) {
        return text.to_string();
    }
    let characters: Vec<_> = text
        .char_indices()
        .map(|(at, character)| Spelled {
            character,
            source: &text[at..at + character.len_utf8()],
        })
        .collect();
    visible(&characters)
}

/// HTML without its hidden characters, including those spelled as references. Every
/// other reference stays as the publisher wrote it.
pub(crate) fn visible_html(html: &str) -> String {
    if !html.contains('&') {
        return visible_text(html);
    }
    let mut characters = Vec::with_capacity(html.len());
    let mut at = 0;
    while let Some(character) = html[at..].chars().next() {
        let (character, length) = (character == '&')
            .then(|| hidden_reference(&html[at..]))
            .flatten()
            .unwrap_or((character, character.len_utf8()));
        characters.push(Spelled {
            character,
            source: &html[at..at + length],
        });
        at += length;
    }
    visible(&characters)
}

/// The hidden character that a reference at the start of `html` stands for, and the
/// length of the reference.
fn hidden_reference(html: &str) -> Option<(char, usize)> {
    // The one reference here that HTML also reads without its semicolon.
    if let Some(after) = html.strip_prefix("&shy") {
        let ended = after.starts_with(';');
        if ended || !after.starts_with(|c: char| c == '=' || c.is_ascii_alphanumeric()) {
            return Some(('\u{AD}', "&shy".len() + usize::from(ended)));
        }
        return None;
    }
    let found = REFERENCE.captures(html)?;
    let code = if let Some(hex) = found.name("hex") {
        u32::from_str_radix(hex.as_str(), 16).ok()?
    } else if let Some(decimal) = found.name("decimal") {
        decimal.as_str().parse().ok()?
    } else {
        match &found["name"] {
            "zwj" => 0x200D,
            "zwnj" => 0x200C,
            "lrm" => 0x200E,
            "rlm" => 0x200F,
            "NoBreak" => 0x2060,
            "af" | "ApplyFunction" => 0x2061,
            "it" | "InvisibleTimes" => 0x2062,
            "ic" | "InvisibleComma" => 0x2063,
            _ => 0x200B,
        }
    };
    // HTML reads these as Windows-1252, so `&#150;` is a dash.
    if (0x80..=0x9F).contains(&code) {
        return None;
    }
    let character = char::from_u32(code)?;
    is(&HIDDEN, Some(character)).then(|| (character, found[0].len()))
}

/// The length of a flag that spells its region in tag characters, such as Scotland's.
fn flag_length(characters: &[Spelled]) -> Option<usize> {
    if characters.first()?.character != '\u{1F3F4}' {
        return None;
    }
    let region = characters[1..]
        .iter()
        .take_while(
            |c| matches!(c.character, '\u{E0030}'..='\u{E0039}' | '\u{E0061}'..='\u{E007A}'),
        )
        .count();
    let end = characters.get(region + 1)?.character;
    ((3..=6).contains(&region) && end == '\u{E007F}').then_some(region + 2)
}

/// Whether a joiner, selector, or filler shapes the characters beside it.
fn shapes_text(character: char, before: Option<char>, after: Option<char>) -> bool {
    if is(&VARIATION_SELECTOR, Some(character)) {
        return before.is_some_and(|b| !b.is_whitespace()) && !is(&VARIATION_SELECTOR, before);
    }
    match character {
        '\u{200C}' => is(&JOINS, before),
        '\u{200D}' => is(&JOINS, before) || (is(&EMOJI_END, before) && is(&EMOJI, after)),
        '\u{34F}' => is(&MARK, before) && !is(&HIDDEN, before),
        '\u{115F}' => after.is_some_and(|c| ('\u{1161}'..='\u{11A7}').contains(&c)),
        '\u{1160}' => before.is_some_and(|c| ('\u{1100}'..='\u{115E}').contains(&c)),
        _ => false,
    }
}

fn visible(characters: &[Spelled]) -> String {
    let right_to_left = characters
        .iter()
        .any(|c| is_right_to_left_block(c.character) && is(&RIGHT_TO_LEFT, Some(c.character)));
    let mut kept: Vec<&str> = Vec::with_capacity(characters.len());
    // Each open direction change, and where it is in `kept` unless it was removed.
    let mut open: Vec<(Direction, Option<usize>)> = Vec::new();
    // One left open would change the direction of the text after it.
    fn close(open: &mut Vec<(Direction, Option<usize>)>, kept: &mut [&str], from: usize) {
        for (_, at) in open.drain(from..) {
            if let Some(at) = at {
                kept[at] = "";
            }
        }
    }
    let mut before = None;
    let mut at = 0;
    while at < characters.len() {
        let Spelled { character, source } = characters[at];
        let after = characters.get(at + 1).map(|c| c.character);
        if let Some(length) = flag_length(&characters[at..]) {
            kept.extend(characters[at..at + length].iter().map(|c| c.source));
            before = Some(character);
            at += length;
            continue;
        }
        at += 1;
        if (character.is_ascii() && !character.is_ascii_control()) || !is(&HIDDEN, Some(character))
        {
            // A direction change ends with its line.
            if matches!(character, '\n' | '\r') {
                close(&mut open, &mut kept, 0);
            }
            kept.push(source);
            before = Some(character);
            continue;
        }
        if shapes_text(character, before, after) {
            kept.push(source);
            before = Some(character);
            continue;
        }
        match character {
            '\u{2028}' | '\u{2029}' => {
                close(&mut open, &mut kept, 0);
                kept.push("\n");
                before = Some('\n');
            }
            '\u{202D}' | '\u{202E}' => open.push((Direction::Override, None)),
            // Left-to-right text needs none of the characters below.
            _ if !right_to_left => {}
            '\u{61C}' | '\u{200E}' | '\u{200F}' => kept.push(source),
            '\u{202A}' | '\u{202B}' => {
                open.push((Direction::Embedding, Some(kept.len())));
                kept.push(source);
            }
            '\u{2066}'..='\u{2068}' => {
                open.push((Direction::Isolate, Some(kept.len())));
                kept.push(source);
            }
            '\u{202C}' => {
                let ends = open.last().map(|(direction, _)| direction);
                if ends.is_some_and(|direction| *direction != Direction::Isolate) {
                    if ends == Some(&Direction::Embedding) {
                        kept.push(source);
                    }
                    open.pop();
                }
            }
            '\u{2069}' => {
                if let Some(start) = open
                    .iter()
                    .rposition(|(direction, _)| *direction == Direction::Isolate)
                {
                    close(&mut open, &mut kept, start + 1);
                    open.pop();
                    kept.push(source);
                }
            }
            _ => {}
        }
    }
    close(&mut open, &mut kept, 0);
    kept.concat()
}

/// Rules out most characters before the slower match on their class.
fn is_right_to_left_block(character: char) -> bool {
    character >= '\u{590}'
}

#[cfg(test)]
mod tests {
    use super::{visible_html, visible_text};

    #[test]
    fn hidden_characters_are_removed() {
        for (text, visible) in [
            ("a\0b\u{7}c\u{1B}d\u{7F}e\u{85}f", "abcdef"),
            ("invoice\u{202E}gpj.exe\u{202C}", "invoicegpj.exe"),
            ("שלום\u{202E}abc\u{202C}", "שלוםabc"),
            ("a\u{200E}b\u{200F}c\u{61C}d", "abcd"),
            ("a\u{2067}b\u{2069}c", "abc"),
            ("a\u{200B}b\u{2060}c\u{FEFF}d\u{AD}e\u{3164}f", "abcdef"),
            ("pay\u{200D}pal\u{200C}", "paypal"),
            ("hi\u{E0041}\u{E0042}\u{E007F}", "hi"),
            ("a\u{FE0F}\u{FE01}\u{E0100}b", "a\u{FE0F}b"),
            ("a\u{FFF9}b\u{FFFA}c\u{FFFB}\u{FDD0}", "abc"),
            ("שלום \u{2067}abc", "שלום abc"),
            ("שלום \u{202B}abc\nd\u{202C}", "שלום abc\nd"),
            ("שלום\u{2069}\u{202C}", "שלום"),
            ("ש\u{2067}\u{202B}a\u{2069}", "ש\u{2067}a\u{2069}"),
            ("a\u{2028}b", "a\nb"),
        ] {
            assert_eq!(visible_text(text), visible, "{text:?}");
        }
    }

    #[test]
    fn characters_that_text_needs_are_kept() {
        for text in [
            "a\tb\nc\r\nd",
            "שלום C++\u{200F}!",
            "קראו \u{2066}C++ (2024)\u{2069} עכשיו",
            "مرحبا \u{202A}abc!\u{202C}",
            "می\u{200C}خواهم",
            "क्\u{200D}ष क्\u{200C}ष",
            "ᠠ\u{180B}",
            "👩\u{200D}👩\u{200D}👧\u{200D}👦",
            "👩🏽\u{200D}🚀",
            "❤\u{FE0F}\u{200D}🔥 1\u{FE0F}\u{20E3} 🏳\u{FE0F}\u{200D}🌈",
            "🏴\u{E0067}\u{E0062}\u{E0073}\u{E0063}\u{E0074}\u{E007F}",
            "Café 日本語 한국어 Привет",
        ] {
            assert_eq!(visible_text(text), text, "{text:?}");
            assert_eq!(
                visible_html(&format!("&amp;{text}")),
                format!("&amp;{text}")
            );
        }
    }

    #[test]
    fn hidden_references_are_removed_and_others_are_kept() {
        for (html, visible) in [
            ("a&#x202E;b&#8203;c&shy;d&ZeroWidthSpace;e&#0;f", "abcdef"),
            ("a&#x202Eg&shy b", "ag b"),
            ("می&zwnj;خواهم C++&rlm;", "می&zwnj;خواهم C++&rlm;"),
            (
                "Q&amp;A &#8212; caf&eacute;&nbsp;&#150; &lt;b&gt; ?a=1&shy=2",
                "Q&amp;A &#8212; caf&eacute;&nbsp;&#150; &lt;b&gt; ?a=1&shy=2",
            ),
            ("&#99999999999; &#xD800; &", "&#99999999999; &#xD800; &"),
        ] {
            assert_eq!(visible_html(html), visible, "{html:?}");
        }
    }
}
