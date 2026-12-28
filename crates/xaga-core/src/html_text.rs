//! Plain text from HTML, and HTML from plain text.

use std::cell::{Cell, RefCell};

use html5ever::tendril::StrTendril;
use html5ever::tokenizer::states::RawKind;
use html5ever::tokenizer::{
    BufferQueue, TagKind, Token, TokenSink, TokenSinkResult, Tokenizer, TokenizerOpts,
};

/// `s` as HTML that shows it as text.
pub(crate) fn escape_html(s: &str) -> String {
    escape_text(s).replace('"', "&quot;")
}

/// What the app's `escapeText` makes of what the user typed. Not for an attribute.
pub(crate) fn escape_text(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// The text of `html` on one line: tags and comments removed, character references
/// decoded, and each run of whitespace reduced to a space. Reads the markup as tokens
/// without building a document, because the input is untrusted and can nest deeply.
pub(crate) fn html_to_text(html: &str) -> String {
    let input = BufferQueue::default();
    input.push_back(StrTendril::from(html));
    let tokenizer = Tokenizer::new(TextSink::default(), TokenizerOpts::default());
    let _ = tokenizer.feed(&input);
    tokenizer.end();
    let text = tokenizer.sink.text.into_inner();
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[derive(Default)]
struct TextSink {
    text: RefCell<String>,
    /// Inside a script or stylesheet, whose contents are not text to read.
    in_code: Cell<bool>,
}

impl TokenSink for TextSink {
    type Handle = ();

    fn process_token(&self, token: Token, _line: u64) -> TokenSinkResult<()> {
        match token {
            Token::CharacterTokens(text) if !self.in_code.get() => {
                self.text.borrow_mut().push_str(&text);
            }
            Token::TagToken(tag) => {
                let is_code = matches!(&*tag.name, "script" | "style");
                if is_code && tag.kind == TagKind::StartTag && !tag.self_closing {
                    self.in_code.set(true);
                    return TokenSinkResult::RawData(RawKind::ScriptData);
                }
                if is_code {
                    self.in_code.set(false);
                } else if !is_inline(&tag.name) {
                    self.text.borrow_mut().push(' ');
                }
            }
            _ => {}
        }
        TokenSinkResult::Continue
    }
}

/// Whether the element can sit inside a word, so removing its tag must not split one.
fn is_inline(name: &str) -> bool {
    matches!(
        name,
        "a" | "abbr"
            | "acronym"
            | "b"
            | "bdi"
            | "bdo"
            | "big"
            | "cite"
            | "code"
            | "data"
            | "del"
            | "dfn"
            | "em"
            | "font"
            | "i"
            | "ins"
            | "kbd"
            | "mark"
            | "q"
            | "s"
            | "samp"
            | "small"
            | "span"
            | "strike"
            | "strong"
            | "sub"
            | "sup"
            | "time"
            | "tt"
            | "u"
            | "var"
            | "wbr"
    )
}

#[cfg(test)]
mod tests {
    use super::html_to_text;

    #[test]
    fn tags_are_removed_and_references_decoded() {
        for (html, text) in [
            ("Plain text", "Plain text"),
            ("<p>One <b>bo</b>ld word</p><p>Two</p>", "One bold word Two"),
            ("line<br/>break", "line break"),
            ("Q&amp;A &#8212; caf&eacute;&nbsp;news", "Q&A — café news"),
            ("AT&T, 3 < 5 & 7 > 6", "AT&T, 3 < 5 & 7 > 6"),
            ("a<!-- hidden -->b", "ab"),
            (
                "<script>if (a < b) { '<p>' }</script>Kept<style>p{}</style>",
                "Kept",
            ),
            ("<script src='x'/>Kept", "Kept"),
            ("<img src=x onerror=alert(1)>", ""),
            (" \n\t ", ""),
        ] {
            assert_eq!(html_to_text(html), text, "{html:?}");
        }
    }

    #[test]
    fn deeply_nested_markup_is_read_without_recursion() {
        let html = format!(
            "{}deep{}",
            "<div>".repeat(200_000),
            "</div>".repeat(200_000)
        );
        assert_eq!(html_to_text(&html), "deep");
    }
}
