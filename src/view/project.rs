use super::{ACCENT, Desk, INK, MUTED, RAIL, button, color, divider, heading, label, scroll_list};
use crate::git::Snapshot;
use pulldown_cmark::{Event, Parser, Tag, TagEnd};
use rune::{El, Family, TextStyle, col, row, text};
use rune_kit::{ButtonVariant, Kit, TextInput};

pub fn home(s: &Desk, data: &Snapshot, k: &Kit) -> El {
    let title = s
        .workspace
        .selected
        .as_ref()
        .and_then(|p| p.file_name())
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|| "Project".into());
    let stats = format!(
        "{}  ·  {} changed  ·  {} branches  ·  {} remotes",
        data.branch,
        data.changes.len(),
        data.branches.len(),
        data.remotes.len()
    );
    let mut body = col()
        .gap(12.0)
        .child(label("Project", 12.0, 600.0, MUTED))
        .child(heading(&title, 36.0))
        .child(label(stats, 14.0, 500.0, ACCENT))
        .child(divider());
    if let Some(stats) = &s.github_stats {
        let summary = format!(
            "{}  |  {} stars  |  {} forks",
            stats.name_with_owner, stats.stargazer_count, stats.fork_count
        );
        body = body.child(label(summary, 13.0, 500.0, MUTED));
        if let Some(description) = &stats.description {
            if !description.is_empty() {
                body = body.child(label(description, 14.0, 400.0, INK).wrap_anywhere());
            }
        }
    }
    if s.github_stats.is_none() && !s.stats_status.is_empty() {
        body = body.child(label(&s.stats_status, 12.0, 400.0, MUTED));
    }
    body = body.child(heading("README", 18.0));
    if let Some(readme) = &s.readme {
        let mut buffer = String::new();
        let mut size = 14.0;
        let mut code = false;
        let mut links = Vec::new();
        for event in Parser::new(readme) {
            match event {
                Event::Start(Tag::Heading { level, .. }) => {
                    size = match level {
                        pulldown_cmark::HeadingLevel::H1 => 27.0,
                        pulldown_cmark::HeadingLevel::H2 => 22.0,
                        _ => 18.0,
                    };
                }
                Event::Start(Tag::Link { dest_url, .. }) => {
                    if dest_url.starts_with("https://") || dest_url.starts_with("http://") {
                        links.push(dest_url.into_string());
                    }
                }
                Event::Start(Tag::CodeBlock(_)) => {
                    code = true;
                }
                Event::Start(Tag::Item) => buffer.push_str("• "),
                Event::Text(t) | Event::Code(t) => buffer.push_str(&t),
                Event::SoftBreak | Event::HardBreak => buffer.push('\n'),
                Event::End(
                    TagEnd::Heading(_) | TagEnd::Paragraph | TagEnd::CodeBlock | TagEnd::Item,
                ) => {
                    if !buffer.trim().is_empty() {
                        let content = std::mem::take(&mut buffer);
                        let mut block =
                            label(content, size, if size > 14.0 { 650.0 } else { 400.0 }, INK)
                                .wrap_anywhere()
                                .selectable(true);
                        if code {
                            block = block.padding(10.0).fill(color(RAIL)).radius(6.0);
                        }
                        body = body.child(block);
                    }
                    size = 14.0;
                    code = false;
                }
                Event::Rule => {
                    body = body.child(divider());
                }
                _ => {}
            }
        }
        if !links.is_empty() {
            body = body.child(heading("Links", 16.0));
            for url in links {
                let target = url.clone();
                body = body.child(
                    button(url)
                        .variant(ButtonVariant::Ghost)
                        .on_press_tx(move |s: &mut Desk, tx| {
                            if let Err(error) = tx.open_url(&target) {
                                s.workspace.notice = error.to_string();
                            }
                        })
                        .build(k),
                );
            }
        }
    } else if !s.busy {
        body = body.child(label("No README.md in this project.", 14.0, 400.0, MUTED));
    }
    scroll_list(body)
}

pub fn files(s: &Desk, k: &Kit) -> El {
    let mut tree = col()
        .w(230.0)
        .min_h(0.0)
        .gap(3.0)
        .child(heading("Files", 17.0))
        .child(
            TextInput::new(&s.file_search)
                .height(32.0)
                .label("Search files")
                .placeholder("Search files; press Enter")
                .on_edit(|s: &mut Desk| &mut s.file_search)
                .on_submit(|s: &mut Desk, _| s.search_files())
                .disabled(s.busy)
                .build(k),
        );
    if !s.folder.as_os_str().is_empty() {
        let parent = s
            .folder
            .parent()
            .unwrap_or_else(|| std::path::Path::new(""))
            .to_path_buf();
        tree = tree.child(
            button("← Parent folder")
                .variant(ButtonVariant::Ghost)
                .disabled(s.busy)
                .on_press(move |s: &mut Desk| s.open_folder(parent.clone()))
                .build(k),
        );
    }
    tree = tree.child(
        label(
            if s.folder.as_os_str().is_empty() {
                "/".into()
            } else {
                s.folder.display().to_string()
            },
            12.0,
            500.0,
            MUTED,
        )
        .wrap_anywhere(),
    );
    let mut list = col().gap(2.0);
    for entry in &s.files {
        let path = entry.path.clone();
        let name = format!(
            "{}  {}",
            if entry.directory { "▸" } else { "·" },
            entry.name
        );
        let folder = entry.directory;
        list = list.child(
            button(name)
                .variant(ButtonVariant::Ghost)
                .disabled(s.busy)
                .on_press(move |s: &mut Desk| {
                    if folder {
                        s.open_folder(path.clone())
                    } else {
                        s.open_file(path.clone())
                    }
                })
                .build(k),
        );
    }
    tree = tree.child(scroll_list(list));
    let title = s
        .selected_file
        .as_ref()
        .map(|p| p.display().to_string())
        .unwrap_or_else(|| "Select a file to preview".into());
    let mut code = col().gap(0.0);
    for (index, line) in s.file_lines.iter().enumerate() {
        let mut line_view =
            row()
                .gap(0.0)
                .child(label(format!("{:4}  ", index + 1), 12.0, 400.0, MUTED));
        for (part, ink) in line {
            line_view = line_view.child(
                text(part.clone())
                    .font(TextStyle::new(12.0, 400.0).family(Family::SystemMono))
                    .color(color(ink))
                    .selectable(true),
            );
        }
        code = code.child(line_view);
    }
    let preview = col()
        .grow(1.0)
        .min_w(0.0)
        .min_h(0.0)
        .gap(8.0)
        .child(label(title, 13.0, 600.0, INK).wrap_anywhere())
        .child(divider())
        .child(scroll_list(code));
    row()
        .grow(1.0)
        .min_h(0.0)
        .gap(16.0)
        .child(tree)
        .child(preview)
}
