//! Strips Feed data of potential dangers before it is saved.
//!
//! Nothing here escapes text or undoes the publisher's escaping: dangers are removed,
//! and what remains keeps the publisher's spelling. Read
//! `docs/architecture/security/handling_remote_content.md` before making any changes.

use std::cell::{Cell, RefCell};

use html5ever::tendril::StrTendril;
use html5ever::tokenizer::states::RawKind;
use html5ever::tokenizer::{
    BufferQueue, Tag, TagKind, Token, TokenSink, TokenSinkResult, Tokenizer, TokenizerOpts,
};

use crate::visible_text::visible_html;
pub(crate) use crate::visible_text::visible_text as strip_text;

/// Stands for `&` while the tokenizer reads, so that it decodes no reference. It is not
/// a character, and `visible_html` removes any that the publisher sent.
const AMPERSAND: &str = "\u{FDD0}";

/// Removing one thing can join the text around it into another. Text that still changes
/// after this many passes was built to do that.
const MAX_PASSES: usize = 10;

/// Titles and descriptions: `html` on one line, without its tags, comments, scripts, and
/// stylesheets. Each run of whitespace is reduced to a space.
pub(crate) fn strip_to_text(html: &str) -> String {
    let text = until_unchanged(html, |html| tokenize(html, TextSink::default()).into_text());
    text.split_ascii_whitespace().collect::<Vec<_>>().join(" ")
}

/// Summaries and content: `html` with only the elements, attributes, and addresses that
/// structure text, link it, and show images.
pub(crate) fn strip_html(html: &str) -> String {
    until_unchanged(html, |html| tokenize(html, HtmlSink::default()).into_html())
}

fn until_unchanged(html: &str, strip: impl Fn(&str) -> String) -> String {
    let mut current = html.to_string();
    for _ in 0..MAX_PASSES {
        let protected = visible_html(&current).replace('&', AMPERSAND);
        let next = strip(&protected).replace(AMPERSAND, "&");
        if next == current {
            return current;
        }
        current = next;
    }
    String::new()
}

/// Reads the markup as tokens without building a document, because the input is
/// untrusted and can nest deeply.
fn tokenize<S: TokenSink<Handle = ()>>(html: &str, sink: S) -> S {
    let input = BufferQueue::default();
    input.push_back(StrTendril::from(html));
    let tokenizer = Tokenizer::new(sink, TokenizerOpts::default());
    let _ = tokenizer.feed(&input);
    tokenizer.end();
    tokenizer.sink
}

#[derive(Default)]
struct TextSink {
    text: RefCell<String>,
    /// Inside a script or stylesheet, whose contents are not text to read.
    in_code: Cell<bool>,
}

impl TextSink {
    fn into_text(self) -> String {
        self.text.into_inner()
    }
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

#[derive(Default)]
struct HtmlSink {
    html: RefCell<String>,
    /// The element whose contents are being removed, and how many of it are open.
    removing: RefCell<Option<(String, usize)>>,
}

impl HtmlSink {
    fn into_html(self) -> String {
        self.html.into_inner()
    }
}

impl TokenSink for HtmlSink {
    type Handle = ();

    fn process_token(&self, token: Token, _line: u64) -> TokenSinkResult<()> {
        let mut removing = self.removing.borrow_mut();
        match token {
            Token::CharacterTokens(text) if removing.is_none() => {
                self.html.borrow_mut().push_str(&text);
            }
            Token::TagToken(tag) => {
                let starts = tag.kind == TagKind::StartTag;
                if let Some((name, open)) = removing.as_mut() {
                    if **name == *tag.name {
                        if !starts {
                            *open -= 1;
                        } else if !tag.self_closing {
                            *open += 1;
                        }
                    }
                    if *open == 0 {
                        *removing = None;
                    }
                } else if has_removed_contents(&tag.name) {
                    if starts && !tag.self_closing {
                        *removing = Some((tag.name.to_string(), 1));
                        if let Some(kind) = raw_kind(&tag.name) {
                            return TokenSinkResult::RawData(kind);
                        }
                    }
                } else if is_allowed(&tag.name) {
                    write_tag(&mut self.html.borrow_mut(), &tag);
                }
            }
            _ => {}
        }
        TokenSinkResult::Continue
    }
}

fn write_tag(html: &mut String, tag: &Tag) {
    html.push('<');
    if tag.kind == TagKind::EndTag {
        html.push('/');
    }
    html.push_str(&tag.name);
    if tag.kind == TagKind::StartTag {
        for attribute in &tag.attrs {
            let name = &*attribute.name.local;
            let value = &*attribute.value;
            let quote = if value.contains('"') { '\'' } else { '"' };
            if value.contains(quote)
                || !is_allowed_attribute(&tag.name, name)
                || (matches!(name, "href" | "src" | "cite")
                    && !is_allowed_address(&tag.name, value, quote))
            {
                continue;
            }
            html.extend([" ", name, "="]);
            html.push(quote);
            html.push_str(value);
            html.push(quote);
        }
    }
    html.push('>');
}

/// Elements that structure text, link it, or show an image. Any other element is removed
/// and its contents are kept.
fn is_allowed(name: &str) -> bool {
    matches!(
        name,
        "a" | "abbr"
            | "acronym"
            | "address"
            | "article"
            | "aside"
            | "b"
            | "bdi"
            | "big"
            | "blockquote"
            | "br"
            | "caption"
            | "cite"
            | "code"
            | "col"
            | "colgroup"
            | "data"
            | "dd"
            | "del"
            | "details"
            | "dfn"
            | "div"
            | "dl"
            | "dt"
            | "em"
            | "figcaption"
            | "figure"
            | "footer"
            | "h1"
            | "h2"
            | "h3"
            | "h4"
            | "h5"
            | "h6"
            | "header"
            | "hr"
            | "i"
            | "img"
            | "ins"
            | "kbd"
            | "li"
            | "main"
            | "mark"
            | "nav"
            | "ol"
            | "p"
            | "pre"
            | "q"
            | "rp"
            | "rt"
            | "ruby"
            | "s"
            | "samp"
            | "section"
            | "small"
            | "span"
            | "strike"
            | "strong"
            | "sub"
            | "summary"
            | "sup"
            | "table"
            | "tbody"
            | "td"
            | "tfoot"
            | "th"
            | "thead"
            | "time"
            | "tr"
            | "tt"
            | "u"
            | "ul"
            | "var"
            | "wbr"
    )
}

/// Elements whose contents are not the summary's own text, or that follow other rules
/// than HTML. They are removed with their contents.
fn has_removed_contents(name: &str) -> bool {
    raw_kind(name).is_some()
        || matches!(
            name,
            "audio"
                | "datalist"
                | "math"
                | "noscript"
                | "object"
                | "select"
                | "svg"
                | "template"
                | "video"
        )
}

/// How to read an element whose contents are not markup.
fn raw_kind(name: &str) -> Option<RawKind> {
    match name {
        "script" => Some(RawKind::ScriptData),
        "iframe" | "noembed" | "noframes" | "style" | "xmp" => Some(RawKind::Rawtext),
        "textarea" | "title" => Some(RawKind::Rcdata),
        _ => None,
    }
}

fn is_allowed_attribute(element: &str, name: &str) -> bool {
    match name {
        "dir" | "id" | "lang" | "title" => true,
        "href" | "name" => element == "a",
        "alt" | "src" => element == "img",
        "width" | "height" => matches!(element, "img" | "table" | "td" | "th" | "col"),
        "align" | "valign" | "colspan" | "rowspan" | "headers" | "scope" => {
            matches!(element, "td" | "th" | "tr")
        }
        "span" => matches!(element, "col" | "colgroup"),
        "start" | "reversed" | "type" => element == "ol",
        "value" => matches!(element, "li" | "data"),
        "datetime" => matches!(element, "time" | "del" | "ins"),
        "cite" => matches!(element, "blockquote" | "q" | "del" | "ins"),
        "open" => element == "details",
        _ => false,
    }
}

/// Whether an address is relative or has a scheme that cannot run anything.
fn is_allowed_address(element: &str, value: &str, quote: char) -> bool {
    // Browsers ignore these characters when they look for the scheme.
    let address: String = decoded(value, quote)
        .chars()
        .filter(|c| !c.is_whitespace() && !c.is_control())
        .flat_map(char::to_lowercase)
        .collect();
    let end = address.find(['/', '?', '#']).unwrap_or(address.len());
    match address[..end].split_once(':') {
        None => true,
        Some(("http" | "https" | "mailto" | "tel", _)) => true,
        Some(("data", _)) => element == "img" && address.starts_with("data:image/"),
        Some(_) => false,
    }
}

/// An attribute's value as a browser reads it.
fn decoded(value: &str, quote: char) -> String {
    #[derive(Default)]
    struct ValueSink(RefCell<String>);
    impl TokenSink for ValueSink {
        type Handle = ();
        fn process_token(&self, token: Token, _line: u64) -> TokenSinkResult<()> {
            if let Token::TagToken(tag) = token {
                if let Some(attribute) = tag.attrs.first() {
                    *self.0.borrow_mut() = attribute.value.to_string();
                }
            }
            TokenSinkResult::Continue
        }
    }
    let value = value.replace(AMPERSAND, "&");
    if !value.contains('&') {
        return value;
    }
    tokenize(
        &format!("<a v={quote}{value}{quote}>"),
        ValueSink::default(),
    )
    .0
    .into_inner()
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
    use super::{is_allowed, is_allowed_attribute, strip_html, strip_to_text};

    #[test]
    fn titles_lose_their_tags_and_keep_the_publishers_escaping() {
        for (html, text) in [
            ("Plain text", "Plain text"),
            ("Drawing with &lt;canvas&gt;", "Drawing with &lt;canvas&gt;"),
            ("Drawing with <canvas>", "Drawing with"),
            (
                "Drawing with &lt;canvas&gt;<img src=x onerror=steal()>",
                "Drawing with &lt;canvas&gt;",
            ),
            (
                "Drawing &lt;img src=x onerror=steal()&gt;",
                "Drawing &lt;img src=x onerror=steal()&gt;",
            ),
            ("<p>One <b>bo</b>ld word</p><p>Two</p>", "One bold word Two"),
            ("line<br/>break", "line break"),
            (
                "Q&amp;A &#8212; caf&eacute;&nbsp;news",
                "Q&amp;A &#8212; caf&eacute;&nbsp;news",
            ),
            ("AT&T, 3 < 5 & 7 > 6", "AT&T, 3 < 5 & 7 > 6"),
            ("東京\u{3000}大阪", "東京\u{3000}大阪"),
            ("a<!-- hidden -->b", "ab"),
            ("in\u{202E}voice&#x200B;s", "invoices"),
            (
                "<script>if (a < b) { '<p>' }</script>Kept<style>p{}</style>",
                "Kept",
            ),
            ("<script src='x'/>Kept", "Kept"),
            ("<img src=x onerror=alert(1)>", ""),
            (" \n\t ", ""),
        ] {
            assert_eq!(strip_to_text(html), text, "{html:?}");
        }
    }

    #[test]
    fn removing_a_tag_or_a_character_does_not_create_a_tag() {
        for html in [
            "<<b>script>steal()</script>",
            "<\u{200B}script>steal()</script>",
            "<&#x200B;script>steal()</script>",
            "<<b><b>i>script>steal()</script>",
            "<scr<script></script>ipt>steal()</script>",
            "&#x20&#x200B;2E;",
        ] {
            for stripped in [strip_to_text(html), strip_html(html)] {
                assert!(!stripped.contains("<s"), "{html:?} gave {stripped:?}");
                assert!(!stripped.contains("&#x202E"), "{html:?} gave {stripped:?}");
            }
        }
        // Built to change on every pass.
        let html = format!("{}{}", "<".repeat(50), "b>".repeat(50));
        assert!(!strip_to_text(&html).contains("<b"));
    }

    #[test]
    fn summaries_keep_structure_links_and_images_as_written() {
        for html in [
            "AT&T &amp; caf&eacute; 3 < 5\n\n> quoted **Markdown** `&lt;b&gt;`",
            "<p>Learn <b>shapes</b> &lt;canvas&gt;<br></p>",
            r##"<h2 id="top">A</h2><a href="https://x.test/?a=1&amp;b=2">b</a><a href="#top">c</a>"##,
            r#"<img src="../a.png" alt="A 'b'" width="1"><img src="data:image/png;base64,AA==">"#,
            r#"<a title='say "hi"' href="mailto:a@x.test">c</a>"#,
            r#"<table><tbody><tr><td colspan="2">1</td></tr></tbody></table>"#,
            r#"<ol start="3"><li>x</li></ol><p dir="rtl">שלום</p>"#,
        ] {
            assert_eq!(strip_html(html), html);
        }
    }

    #[test]
    fn summaries_lose_scripts_styles_forms_and_unsafe_addresses() {
        for (html, stripped) in [
            (
                r#"<p onclick="steal()">Learn <b>shapes</b></p><script>steal()</script>"#,
                "<p>Learn <b>shapes</b></p>",
            ),
            (r#"<p style="x" class="y" data-z="1">a</p>"#, "<p>a</p>"),
            ("a<style>p{}</style>b<!-- c -->", "ab"),
            (
                "<form action=x><label>Name</label><input><textarea><b></textarea><button>Go</button></form>",
                "NameGo",
            ),
            ("a<svg><svg></svg><style>x</style></svg>b", "ab"),
            ("a<iframe src=x><p></iframe>b<object>c</object>", "ab"),
            (r#"<a href="javascript:x">a</a>"#, "<a>a</a>"),
            (r#"<a href="java&#x73;cript&colon;x">a</a>"#, "<a>a</a>"),
            ("<a href=\" java\nscript:x\">a</a>", "<a>a</a>"),
            (r#"<a href="data:text/html,x">a</a>"#, "<a>a</a>"),
            (r#"<img src="vbscript:x" onerror=x>"#, "<img>"),
            (r#"<bdo dir="rtl">gpj.exe</bdo>"#, "gpj.exe"),
            (
                "sha\u{200B}pes<img alt=\"a\u{202E}b\">",
                r#"shapes<img alt="ab">"#,
            ),
            ("<P Title=a>b</P>", r#"<p title="a">b</p>"#),
        ] {
            assert_eq!(strip_html(html), stripped, "{html:?}");
        }
    }

    /// Reads the result with a full HTML parser, which must find nothing that the rules
    /// remove, however the pieces were combined.
    #[test]
    fn a_parser_finds_only_allowed_markup_in_any_combination() {
        const PIECES: &[&str] = &[
            "<",
            ">",
            "/",
            "\"",
            "'",
            "=",
            " ",
            "&",
            "&lt;",
            "&#60;",
            "<!--",
            "-->",
            "--!>",
            "<![CDATA[",
            "]]>",
            "<p ",
            "<a href=",
            "javascript:x",
            "<img src=x onerror=x>",
            "<script>",
            "</script>",
            "<style>",
            "</style>",
            "<svg>",
            "</svg>",
            "<math>",
            "<title>",
            "</title>",
            "<textarea>",
            "</textarea>",
            "<noscript>",
            "</noscript>",
            "<plaintext>",
            "<template>",
            "<table>",
            "<select>",
            "<iframe>",
            "</iframe>",
            "style=x",
            "onclick=x",
            "\u{200B}",
            "&#x200B;",
            "\0",
            "\n",
            "text",
            "<b>",
            "</b>",
        ];
        let mut state = 0x2545_F491_4F6C_DD1D_u64;
        for _ in 0..20_000 {
            let mut html = String::new();
            for _ in 0..12 {
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                html.push_str(PIECES[(state % PIECES.len() as u64) as usize]);
            }
            let stripped = strip_html(&html);
            let parsed = scraper::Html::parse_fragment(&stripped);
            for node in parsed.tree.root().descendants() {
                assert!(!node.value().is_comment(), "{html:?} gave {stripped:?}");
                let Some(element) = node.value().as_element() else {
                    continue;
                };
                let name = element.name();
                assert!(
                    name == "html" || is_allowed(name),
                    "{html:?} gave {stripped:?}"
                );
                for (attribute, value) in element.attrs() {
                    assert!(
                        is_allowed_attribute(name, attribute)
                            && !(attribute == "href"
                                && value.trim_start().starts_with("javascript:")),
                        "{html:?} gave {stripped:?}"
                    );
                }
            }
            let title = strip_to_text(&html);
            let parsed = scraper::Html::parse_fragment(&title);
            assert!(
                parsed.tree.root().descendants().all(|node| node
                    .value()
                    .as_element()
                    .is_none_or(|element| element.name() == "html")
                    && !node.value().is_comment()),
                "{html:?} gave {title:?}"
            );
        }
    }

    #[test]
    fn deeply_nested_markup_is_read_without_recursion() {
        let html = format!(
            "{}deep{}",
            "<div>".repeat(200_000),
            "</div>".repeat(200_000)
        );
        assert_eq!(strip_to_text(&html), "deep");
        assert_eq!(strip_html(&html), html);
    }
}
