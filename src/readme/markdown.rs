mod html;

use html::Html;
use pulldown_cmark::{BlockQuoteKind, Event, Options, Parser, Tag, TagEnd};
use std::{
    collections::{HashMap, HashSet},
    fmt::Write,
    ops::Range,
};

const OPTIONS: Options = Options::ENABLE_TABLES
    .union(Options::ENABLE_STRIKETHROUGH)
    .union(Options::ENABLE_TASKLISTS);

pub struct Document {
    pub text: String,
    pub anchors: HashMap<String, String>,
    pub block_keys: Vec<(usize, String)>,
    pub image_sources: Vec<String>,
    pub linked_images: HashMap<String, LinkedImage>,
}

pub struct LinkedImage {
    pub source: String,
    pub target: String,
}

impl Document {
    pub fn remote_images(&self) -> impl Iterator<Item = &str> {
        self.image_sources
            .iter()
            .filter_map(|src| super::web_url(src))
    }
}

pub fn prepare(source: &str) -> Document {
    let source = source.trim_start_matches('\u{feff}');
    let normalized = if source.contains('<') || source.contains("[^") || source.contains("[!") {
        normalize(source)
    } else {
        source.to_owned()
    };
    let (text, linked_images) = if normalized.contains("![") {
        lift_linked_images(&normalized)
    } else {
        (normalized, HashMap::new())
    };
    let mut document = Document {
        text,
        anchors: HashMap::new(),
        block_keys: Vec::new(),
        image_sources: Vec::new(),
        linked_images,
    };
    let mut image_sources = HashSet::new();
    let mut next_suffix = HashMap::new();
    let mut fragments = HashSet::new();
    let mut headings = Vec::new();
    let mut heading = None;
    let mut depth = 0usize;
    for (event, range) in Parser::new_ext(&document.text, OPTIONS).into_offset_iter() {
        match event {
            Event::Start(Tag::Heading { .. }) if depth == 0 => {
                let line = document.text[..range.start]
                    .rfind('\n')
                    .map_or(0, |n| n + 1);
                heading = Some((line, String::new()));
            }
            Event::Text(value) | Event::Code(value) if heading.is_some() => {
                heading.as_mut().unwrap().1.push_str(&value);
            }
            Event::End(TagEnd::Heading(_)) => headings.extend(heading.take()),
            Event::Start(Tag::List(_) | Tag::BlockQuote(_)) => depth += 1,
            Event::End(TagEnd::List(_) | TagEnd::BlockQuote(_)) => depth -= 1,
            Event::Start(Tag::Link { dest_url, .. }) => {
                if let Some(anchor) = fragment(&dest_url) {
                    fragments.insert(anchor);
                }
            }
            Event::Start(Tag::Image { dest_url, .. }) => {
                let source = document
                    .linked_images
                    .get(dest_url.as_ref())
                    .map_or(dest_url.as_ref(), |image| &image.source);
                if image_sources.insert(source.to_owned()) {
                    document.image_sources.push(source.to_owned());
                }
            }
            _ => {}
        }
    }
    for target in document.linked_images.values() {
        if let Some(anchor) = fragment(&target.target) {
            fragments.insert(anchor);
        }
    }
    let mut used = HashSet::new();
    for (offset, title) in headings {
        let base: String = title
            .trim()
            .to_lowercase()
            .chars()
            .filter_map(|ch| match ch {
                ' ' => Some('-'),
                c if c.is_alphanumeric() || c == '-' || c == '_' => Some(c),
                _ => None,
            })
            .collect();
        if base.is_empty() {
            continue;
        }
        let mut slug = base.clone();
        let suffix = next_suffix.entry(base.clone()).or_insert(1);
        while !used.insert(slug.clone()) {
            slug = format!("{base}-{suffix}");
            *suffix += 1;
        }
        // Rune matches supplied keys against every block. Only give it headings that links use.
        if fragments.contains(&slug) && document.block_keys.len() < 512 {
            let key = format!("readme-heading-{offset}");
            document.block_keys.push((offset, key.clone()));
            document.anchors.insert(slug, key);
        }
    }
    document
}

pub fn fragment(url: &str) -> Option<String> {
    let (_, fragment) = url.split_once('#')?;
    percent_encoding::percent_decode_str(fragment)
        .decode_utf8()
        .ok()
        .map(|s| s.into_owned())
}

fn normalize(source: &str) -> String {
    let mut replacements = Vec::new();
    let mut html_block = false;
    let mut html = Html::default();
    let mut footnotes = Vec::new();
    let mut labels = HashMap::new();
    let options = OPTIONS
        .union(Options::ENABLE_GFM)
        .union(Options::ENABLE_FOOTNOTES);
    for (event, range) in Parser::new_ext(source, options).into_offset_iter() {
        if footnotes
            .last()
            .is_some_and(|(_, def): &(String, Range<usize>)| range.start < def.end)
        {
            continue;
        }
        match event {
            Event::Start(Tag::FootnoteDefinition(label)) => {
                footnotes.push((label.into_string(), range))
            }
            Event::FootnoteReference(label) => {
                let next = labels.len() + 1;
                let number = labels.entry(label.into_string()).or_insert(next);
                replacements.push((
                    range,
                    format!("[\\[{number}\\]](#readme-footnote-{number})"),
                ));
            }
            Event::Start(Tag::BlockQuote(Some(kind))) => {
                let first = source[range.clone()].lines().next().unwrap_or_default();
                if let Some(start) = first.find("[!")
                    && let Some(end) = first[start..].find(']')
                {
                    let name = match kind {
                        BlockQuoteKind::Note => "Note",
                        BlockQuoteKind::Tip => "Tip",
                        BlockQuoteKind::Important => "Important",
                        BlockQuoteKind::Warning => "Warning",
                        BlockQuoteKind::Caution => "Caution",
                    };
                    replacements.push((
                        range.start + start..range.start + start + end + 1,
                        format!("**{name}**  "),
                    ));
                }
            }
            Event::Start(Tag::HtmlBlock) => {
                replacements.push((range.clone(), html.convert(&source[range])));
                html_block = true;
            }
            Event::End(TagEnd::HtmlBlock) => html_block = false,
            Event::InlineHtml(value) if !html_block => {
                replacements.push((range, html.convert(&value)))
            }
            _ => {}
        }
    }
    let mut notes = Vec::new();
    for (label, range) in footnotes {
        let definition = &source[range.clone()];
        if let Some((_, content)) = definition.split_once("]:") {
            let next = labels.len() + 1;
            let number = *labels.entry(label).or_insert(next);
            let mut lines = content.lines();
            let mut body = lines.next().unwrap_or_default().trim_start().to_owned();
            for line in lines {
                body.push('\n');
                body.push_str(
                    line.strip_prefix("    ")
                        .or_else(|| line.strip_prefix('\t'))
                        .unwrap_or(line),
                );
            }
            replacements.push((range, String::new()));
            notes.push((number, body));
        }
    }
    let mut text = rewrite(source, replacements);
    notes.sort_by_key(|(number, _)| *number);
    for (number, body) in notes {
        let _ = write!(text, "\n\n#### README footnote {number}\n\n{body}\n");
    }
    text
}

// Rune renders images as blocks. Lift linked badges into image blocks and keep their click target.
fn lift_linked_images(source: &str) -> (String, HashMap<String, LinkedImage>) {
    let mut replacements = Vec::new();
    let mut links = HashMap::new();
    let mut events = Parser::new_ext(source, OPTIONS).into_offset_iter();
    while let Some((event, range)) = events.next() {
        let Event::Start(Tag::Link { dest_url, .. }) = event else {
            continue;
        };
        let end = range.end;
        let Some((
            Event::Start(Tag::Image {
                dest_url: image_url,
                title,
                ..
            }),
            image_range,
        )) = events.next()
        else {
            continue;
        };
        let mut alt = String::new();
        for (event, _) in events.by_ref() {
            match event {
                Event::End(TagEnd::Image) => break,
                Event::Text(text) | Event::Code(text) => alt.push_str(&text),
                _ => {}
            }
        }
        if !matches!(events.next(), Some((Event::End(TagEnd::Link), _))) || image_range.end > end {
            continue;
        }
        let key = format!("gitdesk-image-{}:", range.start);
        replacements.push((range, image(&key, &alt, &title)));
        links.insert(
            key,
            LinkedImage {
                source: image_url.into_string(),
                target: dest_url.into_string(),
            },
        );
    }
    (rewrite(source, replacements), links)
}

fn rewrite(source: &str, mut replacements: Vec<(Range<usize>, String)>) -> String {
    if replacements.is_empty() {
        return source.to_owned();
    }
    replacements.sort_unstable_by_key(|(range, _)| range.start);
    let mut output = String::with_capacity(source.len());
    let mut at = 0;
    for (range, replacement) in replacements {
        if range.start >= at {
            output.push_str(&source[at..range.start]);
            output.push_str(&replacement);
            at = range.end;
        }
    }
    output.push_str(&source[at..]);
    output
}

fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        if ch.is_ascii_punctuation() {
            out.push('\\');
        }
        out.push(ch);
    }
    out
}

fn destination(url: &str) -> String {
    use percent_encoding::{AsciiSet, CONTROLS, utf8_percent_encode};
    const ESCAPED: &AsciiSet = &CONTROLS.add(b' ').add(b'<').add(b'>').add(b'\\');
    format!("<{}>", utf8_percent_encode(url, ESCAPED))
}

fn image(url: &str, alt: &str, title: &str) -> String {
    let title = if title.is_empty() {
        String::new()
    } else {
        format!(" \"{}\"", escape(title))
    };
    format!("![{}]({}{title})", escape(alt), destination(url))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_readme_extensions_without_changing_fenced_examples() {
        let doc = prepare(concat!(
            "[Go](#usage-1) and a reference[^a].\n\n",
            "# Usage\n\n# Usage\n\n",
            "> [!TIP]\n> Keep **this**.\n\n",
            "[^a]: First line.\n    Second line.\n\n",
            "```html\n<img src=\"example.png\">\n```\n\n",
            "<p><a href=\"https://example.com\"><img src=\"a&amp;b.svg\" alt=\"Build status\"></a></p>\n\n",
            "[![Badge](https://example.com/badge.svg)][link]\n\n",
            "[link]: https://example.com/\n",
        ));
        assert!(doc.anchors.contains_key("usage-1"));
        assert!(doc.anchors.contains_key("readme-footnote-1"));
        assert!(doc.text.contains("**Tip**  \n> Keep **this**"));
        assert!(doc.text.contains("First line.\nSecond line."));
        assert!(doc.text.contains("<img src=\"example.png\">"));
        assert_eq!(
            doc.image_sources,
            ["a&b.svg", "https://example.com/badge.svg"]
        );
        assert_eq!(doc.linked_images.len(), 2);
    }
}
