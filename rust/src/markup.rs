//! Values inside generated documents.
//!
//! Pages and CV components mix text of the project's own manifest with values from registries,
//! from the reports of other sites and from visitors (page paths). Manifest text may carry
//! inline markup. Every other value is shown as it is: it starts no link, macro, export snippet
//! or raw HTML, and it stays in its line and in its table cell.

use crate::http::{encode_component, encode_path};

/// Punctuation without a meaning inside a line of Org, Markdown or reStructuredText.
const PLAIN: &str = " .,;-+/()#%'\"!?";

/// The markup language of a page.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Markup {
    Org,
    Markdown,
}

impl Markup {
    /// A value that is no markup, shown as it is.
    pub(crate) fn text(self, text: &str) -> String {
        let text = one_line(text);
        match self {
            Markup::Org => org_text(&text, "&").unwrap_or_else(|| self.code(&text)),
            Markup::Markdown => markdown_text(&text, ""),
        }
    }

    /// `text` in a code span, or nothing when it is empty.
    pub(crate) fn code(self, text: &str) -> String {
        let text = span(&one_line(text));
        match self {
            _ if text.is_empty() => text,
            Markup::Markdown => format!("`{text}`"),
            // An inner mark before a space or a period would end the span.
            Markup::Org if text.contains('=') && !text.contains('~') => format!("~{text}~"),
            Markup::Org => format!("={}=", text.replace('=', "%3D")),
        }
    }

    /// Manifest text in one table cell. Its inline markup is kept.
    pub(crate) fn cell(self, text: &str) -> String {
        let text = one_line(text);
        match self {
            Markup::Org => text.replace('|', r"\vert{}"),
            Markup::Markdown => {
                let mut cell = String::with_capacity(text.len());
                let mut escaped = false;
                for c in text.chars() {
                    if c == '|' && !escaped {
                        cell.push('\\');
                    }
                    escaped = c == '\\' && !escaped;
                    cell.push(c);
                }
                cell
            }
        }
    }

    /// A link to `url`, or `None` when that is neither a web address nor a path.
    pub(crate) fn link(self, label: &str, url: &str) -> Option<String> {
        Some(self.link_to(label, &link_target(url)?))
    }

    /// A link to the work that `doi` names.
    pub(crate) fn doi(self, label: &str, doi: &str) -> String {
        let url = format!("https://doi.org/{}", encode_path(&one_line(doi)));
        self.link_to(label, &url)
    }

    fn link_to(self, label: &str, url: &str) -> String {
        let label = one_line(label);
        match self {
            // No further link, target or timestamp starts inside the text of a link, but the
            // first pair of closing brackets ends it, also in a code span.
            Markup::Org => {
                let label = org_text(&label, "&:<>")
                    .unwrap_or_else(|| self.code(&label).replace(']', "%5D"));
                format!("[[{url}][{label}]]")
            }
            Markup::Markdown => format!("[{}]({url})", markdown_text(&label, ":")),
        }
    }

    /// `code` as a source block.
    pub(crate) fn code_block(self, language: &str, code: &str) -> String {
        let code = code.trim_end();
        match self {
            Markup::Org => {
                let lines: Vec<String> = code.lines().map(org_source_line).collect();
                format!("#+begin_src {language}\n{}\n#+end_src", lines.join("\n"))
            }
            Markup::Markdown => {
                let mut fence = "```".to_string();
                while code.contains(&fence) {
                    fence.push('`');
                }
                format!("{fence}{language}\n{code}\n{fence}")
            }
        }
    }
}

/// `text` on one line: every run of white space and control characters becomes one space.
pub(crate) fn one_line(text: &str) -> String {
    text.split(|c: char| c.is_whitespace() || c.is_control())
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// The target of a link to `url`: an http(s) address, or a path without a scheme. Characters
/// that could end the link are percent-encoded.
pub(crate) fn link_target(url: &str) -> Option<String> {
    let url = one_line(url);
    // A colon behind the first slash, question mark or number sign belongs to the path.
    if let Some((scheme, rest)) = url.split_once(':')
        && !scheme.contains(['/', '?', '#'])
        && !(rest.starts_with("//")
            && ["http", "https"]
                .iter()
                .any(|web| scheme.eq_ignore_ascii_case(web)))
    {
        return None;
    }
    let mut target = String::with_capacity(url.len());
    for c in url.chars() {
        if c.is_ascii() && !" \"<>\\^`{|}[]()".contains(c) {
            target.push(c);
        } else {
            target.push_str(&encode_component(c.encode_utf8(&mut [0; 4])));
        }
    }
    (!target.is_empty()).then_some(target)
}

/// A value inside a reStructuredText block, shown as it is.
pub(crate) fn rst_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in one_line(text).chars() {
        if !is_plain(c, "") {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// `text` as inline literal of a reStructuredText block.
pub(crate) fn rst_code(text: &str) -> String {
    format!("``{}``", span(&one_line(text)))
}

/// `text` as a string of YAML front matter.
pub(crate) fn yaml_string(text: &str) -> String {
    serde_json::Value::from(text).to_string()
}

/// `text` inside HTML or SVG, also in a quoted attribute.
pub(crate) fn html(text: &str) -> String {
    one_line(text)
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#x27;")
}

/// `text` inside a LaTeX document.
pub(crate) fn latex(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 8);
    for (at, c) in one_line(text).chars().enumerate() {
        match c {
            // The end of a table row looks for an argument or a star behind it, also when that is
            // the first character of the next row.
            '[' => out.push_str("{[}"),
            '*' if at == 0 => out.push_str("{*}"),
            '\\' => out.push_str(r"\textbackslash{}"),
            '~' => out.push_str(r"\textasciitilde{}"),
            '^' => out.push_str(r"\textasciicircum{}"),
            '&' | '%' | '$' | '#' | '_' | '{' | '}' => {
                out.push('\\');
                out.push(c);
            }
            _ => out.push(c),
        }
    }
    out
}

/// The address of a LaTeX link. A bare `%` or `#` works in `\href`, but not in the argument of
/// another macro, where a percent sign hides the rest of the line.
pub(crate) fn latex_url(url: &str) -> Option<String> {
    let mut out = String::new();
    for c in link_target(url)?.chars() {
        if "%#&_$".contains(c) {
            out.push('\\');
        }
        out.push(c);
    }
    Some(out)
}

/// `text` inside a quoted string of Typst.
pub(crate) fn typst(text: &str) -> String {
    one_line(text).replace('\\', r"\\").replace('"', "\\\"")
}

fn is_plain(c: char, inert: &str) -> bool {
    !c.is_ascii() || c.is_ascii_alphanumeric() || PLAIN.contains(c) || inert.contains(c)
}

/// `text` for a line of Markdown. `inert` names more characters that mean nothing where the text
/// stands. Not every dialect lets a backslash escape all punctuation, and a tag behind an
/// unknown escape stays a tag, so everything outside the common set becomes a reference.
fn markdown_text(text: &str, inert: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            _ if is_plain(c, inert) => out.push(c),
            '\\' | '`' | '*' | '_' | '{' | '}' | '[' | ']' | '|' => {
                out.push('\\');
                out.push(c);
            }
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            _ => out.push_str(&format!("&#{};", u32::from(c))),
        }
    }
    out
}

/// `text` for a line of Org, which has no escape character, or `None` when only a code span can
/// show it. `inert` as in `markdown_text`.
fn org_text(text: &str, inert: &str) -> Option<String> {
    let mut out = String::with_capacity(text.len());
    let mut in_word = false;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if is_plain(c, inert) {
            out.push(c);
        } else if c == '_' && in_word && chars.peek().is_some_and(|next| next.is_alphanumeric()) {
            // A bare underscore starts a subscript.
            out.push_str(r"\under{}");
        } else {
            return None;
        }
        in_word = c.is_alphanumeric();
    }
    Some(out)
}

/// The content of a code span. Nothing is markup in there, so what could end the span or its
/// table cell, or start a shortcode of the site generator, is percent-encoded.
fn span(text: &str) -> String {
    text.replace('`', "%60")
        .replace('{', "%7B")
        .replace('|', "%7C")
        .replace('}', "%7D")
}

/// A headline star or `#+` at the start of a line needs a comma to stay inside a source block.
fn org_source_line(line: &str) -> String {
    let code = line.trim_start_matches([' ', '\t']);
    let bare = code.trim_start_matches(',');
    if bare.starts_with('*') || bare.starts_with("#+") {
        let indent = &line[..line.len() - code.len()];
        format!("{indent},{code}")
    } else {
        line.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::Markup::{Markdown, Org};
    use super::*;

    #[test]
    fn a_value_from_elsewhere_starts_no_markup() {
        for plain in ["C++ / Lua, 3.1 (beta)", "linux-64", "#2 \"next\"!", "größe"] {
            assert_eq!(Org.text(plain), plain);
            assert_eq!(Markdown.text(plain), plain);
            assert_eq!(rst_text(plain), plain);
        }

        assert_eq!(Org.text("my_tag"), r"my\under{}tag");
        assert_eq!(Org.text("_tag"), "=_tag=");
        assert_eq!(Org.text("R&D"), "R&D");
        assert_eq!(Org.text("v1\n* @@html:<b>@@"), "=v1 * @@html:<b>@@=");
        assert_eq!(Org.text("[[elisp:(f)][a|b]]"), "=[[elisp:(f)][a%7Cb]]=");

        assert_eq!(Markdown.text("my_tag"), r"my\_tag");
        assert_eq!(Markdown.text("<img>|`a`"), r"&lt;img&gt;\|\`a\`");
        assert_eq!(Markdown.text("[a](b)\n{{< c"), r"\[a\](b) \{\{&lt; c");
        assert_eq!(Markdown.text("&lt; $x$"), "&amp;lt; &#36;x&#36;");
        assert_eq!(
            rst_text("v1_ |x|\n.. raw:: html"),
            r"v1\_ \|x\| .. raw\:\: html"
        );
    }

    #[test]
    fn a_code_span_ends_where_its_value_ends() {
        assert_eq!(Org.code("/guide/"), "=/guide/=");
        assert_eq!(Org.code("eon=2.0"), "~eon=2.0~");
        assert_eq!(Org.code("a= @@html:~@@"), "=a%3D @@html:~@@=");
        assert_eq!(Org.code("a|b"), "=a%7Cb=");
        assert_eq!(Markdown.code("a` <b>|{{< c"), "`a%60 <b>%7C%7B%7B< c`");
        assert_eq!(rst_code("a`` b"), "``a%60%60 b``");
        for page in [Org, Markdown] {
            assert_eq!(page.code(" \n"), "");
        }
    }

    #[test]
    fn manifest_text_stays_in_its_table_cell() {
        assert_eq!(Org.cell("a | *b*\nc"), r"a \vert{} *b* c");
        assert_eq!(Markdown.cell("a | *b*\nc"), r"a \| *b* c");
        // An escaped bar stays escaped once, and an escaped backslash escapes no bar.
        assert_eq!(Markdown.cell(r"a \| b \\| c"), r"a \| b \\\| c");
    }

    #[test]
    fn links_lead_to_web_addresses_and_paths_only() {
        for (url, target) in [
            (
                "HTTPS://example.org/a?b=c:d#e",
                "HTTPS://example.org/a?b=c:d#e",
            ),
            (
                "https://example.org/a (b)|]c\n",
                "https://example.org/a%20%28b%29%7C%5Dc",
            ),
            ("../_static/stats.json", "../_static/stats.json"),
            ("/größe:1", "/gr%C3%B6%C3%9Fe:1"),
        ] {
            assert_eq!(link_target(url).as_deref(), Some(target));
        }
        for url in [
            "",
            " \n",
            "javascript:alert(1)",
            "java\nscript:alert(1)",
            "elisp:(f)",
            "data:text/html,x",
            "https:example.org",
            "file:///etc/passwd",
        ] {
            assert_eq!(link_target(url), None, "{url:?}");
            assert_eq!(Org.link("Docs", url), None, "{url:?}");
        }

        let url = "https://example.org/x";
        assert_eq!(
            Org.link("a_b", url).as_deref(),
            Some(r"[[https://example.org/x][a\under{}b]]")
        );
        assert_eq!(
            Org.link("a]][[b", url).as_deref(),
            Some("[[https://example.org/x][=a%5D%5D[[b=]]")
        );
        assert_eq!(
            Markdown.link("a](b) <c>", url).as_deref(),
            Some(r"[a\](b) &lt;c&gt;](https://example.org/x)")
        );
    }

    #[test]
    fn a_doi_link_keeps_every_character() {
        let doi = "10.1002/(SICI)1096<490::AID>3.0.CO;2-P";
        let url = "https://doi.org/10.1002/%28SICI%291096%3C490%3A%3AAID%3E3.0.CO%3B2-P";
        assert_eq!(Org.doi(doi, doi), format!("[[{url}][{doi}]]"));
        assert_eq!(
            Markdown.doi(doi, doi),
            format!("[10.1002/(SICI)1096&lt;490::AID&gt;3.0.CO;2-P]({url})")
        );
        assert_eq!(
            Markdown.doi("doi:10.1021/acs.jctc.5c00866", "10.1021/acs.jctc.5c00866"),
            "[doi:10.1021/acs.jctc.5c00866](https://doi.org/10.1021/acs.jctc.5c00866)"
        );
    }

    #[test]
    fn a_source_block_ends_with_its_code() {
        assert_eq!(
            Org.code_block("bibtex", "@misc{a}\n* b\n  #+end_src\n,* c\n"),
            "#+begin_src bibtex\n@misc{a}\n,* b\n  ,#+end_src\n,,* c\n#+end_src"
        );
        assert_eq!(
            Markdown.code_block("bibtex", "@misc{a}\n"),
            "```bibtex\n@misc{a}\n```"
        );
        assert_eq!(
            Markdown.code_block("bibtex", "a\n```\nb"),
            "````bibtex\na\n```\nb\n````"
        );
    }

    #[test]
    fn other_formats_escape_their_own_syntax() {
        assert_eq!(yaml_string("a \"b\"\\\n---"), r#""a \"b\"\\\n---""#);
        assert_eq!(
            html("<a href='x'>\n\"&"),
            "&lt;a href=&#x27;x&#x27;&gt; &quot;&amp;"
        );
        assert_eq!(
            latex("50% \\x{a}_b\n\nc~^"),
            r"50\% \textbackslash{}x\{a\}\_b c\textasciitilde{}\textasciicircum{}"
        );
        assert_eq!(latex("[a] *b*"), "{[}a] *b*");
        assert_eq!(latex("*a"), "{*}a");
        assert_eq!(
            latex_url("https://example.org/a_b?q=is%3Apr&x=1#c}").as_deref(),
            Some(r"https://example.org/a\_b?q=is\%3Apr\&x=1\#c\%7D")
        );
        assert_eq!(latex_url("javascript:alert(1)"), None);
        assert_eq!(typst("a\"\n#b\\"), r#"a\" #b\\"#);
    }
}
