use super::{destination, escape, image};
use html5ever::tokenizer::{
    BufferQueue, Tag, TagKind, Token, TokenSink, TokenSinkResult, Tokenizer, states::RawKind,
};
use std::cell::RefCell;

/// Convert the HTML commonly used in READMEs into native document elements.
#[derive(Default)]
pub(super) struct Html {
    output: String,
    link: Option<String>,
    hidden: Option<&'static str>,
}

impl Html {
    pub(super) fn convert(&mut self, input: &str) -> String {
        let buffer = BufferQueue::default();
        buffer.push_back(input.into());
        let tokenizer = Tokenizer::new(Sink(RefCell::new(self)), Default::default());
        let _ = tokenizer.feed(&buffer);
        tokenizer.end();
        std::mem::take(&mut tokenizer.sink.0.into_inner().output)
    }

    fn tag(&mut self, tag: &Tag) -> TokenSinkResult<()> {
        let name = tag.name.as_ref();
        let start = tag.kind == TagKind::StartTag;
        let attr = |key| {
            tag.attrs
                .iter()
                .find(|attr| attr.name.local.as_ref() == key)
                .map_or("", |attr| attr.value.as_ref())
        };
        if let Some(hidden) = self.hidden {
            if !start && name == hidden {
                self.hidden = None;
            }
            return TokenSinkResult::Continue;
        }
        match (name, start) {
            ("script", true) => {
                self.hidden = Some("script");
                return TokenSinkResult::RawData(RawKind::ScriptData);
            }
            ("style", true) => {
                self.hidden = Some("style");
                return TokenSinkResult::RawData(RawKind::Rawtext);
            }
            ("img", true) if !attr("src").is_empty() => {
                self.output
                    .push_str(&image(attr("src"), attr("alt"), attr("title")));
            }
            ("a", true) if !attr("href").is_empty() => {
                self.link = Some(attr("href").to_owned());
                self.output.push('[');
            }
            ("a", false) => {
                if let Some(url) = self.link.take() {
                    self.output.push_str("](");
                    self.output.push_str(&destination(&url));
                    self.output.push(')');
                }
            }
            ("br", true) => self.output.push_str("  \n"),
            ("hr", true) => self.output.push_str("\n\n---\n\n"),
            ("h1" | "h2" | "h3" | "h4" | "h5" | "h6", true) => {
                self.output.push_str("\n\n");
                for _ in 0..tag.name.as_bytes()[1] - b'0' {
                    self.output.push('#');
                }
                self.output.push(' ');
            }
            ("details" | "div" | "p" | "center", _)
            | ("h1" | "h2" | "h3" | "h4" | "h5" | "h6", false) => {
                self.output.push_str("\n\n");
            }
            ("summary", true) => self.output.push_str("\n\n**"),
            ("summary", false) => self.output.push_str("**\n\n"),
            ("strong" | "b", _) => self.output.push_str("**"),
            ("em" | "i", _) => self.output.push('*'),
            ("del" | "s" | "strike", _) => self.output.push_str("~~"),
            _ => {}
        }
        TokenSinkResult::Continue
    }
}

struct Sink<'a>(RefCell<&'a mut Html>);

impl TokenSink for Sink<'_> {
    type Handle = ();

    fn process_token(&self, token: Token, _: u64) -> TokenSinkResult<()> {
        let mut html = self.0.borrow_mut();
        match token {
            Token::TagToken(tag) => return html.tag(&tag),
            Token::CharacterTokens(text) if html.hidden.is_none() => {
                html.output.push_str(&escape(&text))
            }
            _ => {}
        }
        TokenSinkResult::Continue
    }
}
