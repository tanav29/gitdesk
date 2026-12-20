use super::{
    ACCENT, Desk, INK, MUTED, PAGE, RAIL, RULE, button, color, divider, heading, label, scroll_list,
};
use crate::git::Snapshot;
use crate::readme::{Document, RemoteImages, SCROLL_KEY};
use rune::{Color, Cursor, El, Family, Icon, TextStyle, col, icon, memo, row, text};
use rune_kit::{
    Button, ButtonVariant, ControlSize, Kit, Markdown, MarkdownStyle, TextInput, glyphs,
};

static BRANCH: Icon = Icon {
    name: "gitdesk-branch",
    view: 16.0,
    body: r#"<path d="M4.5 4.5v7M4.5 9.5h3a4 4 0 0 0 4-4v-1" stroke="currentColor" stroke-linecap="round"/><circle cx="4.5" cy="3" r="1.5" stroke="currentColor"/><circle cx="4.5" cy="13" r="1.5" stroke="currentColor"/><circle cx="11.5" cy="3" r="1.5" stroke="currentColor"/>"#,
};

static REMOTE: Icon = Icon {
    name: "gitdesk-remote",
    view: 16.0,
    body: r#"<circle cx="8" cy="8" r="6" stroke="currentColor"/><ellipse cx="8" cy="8" rx="2.7" ry="6" stroke="currentColor"/><path d="M2 8h12" stroke="currentColor"/>"#,
};

pub fn home(s: &Desk, data: &Snapshot, k: &Kit) -> El {
    let changes = data.changes.len();
    let (status_icon, status, status_color) = if data.bare {
        (&glyphs::FOLDER, "Bare repository".into(), MUTED)
    } else if changes == 0 {
        (k.glyph.check, "Working tree clean".into(), super::ADDED)
    } else {
        let changed = if changes == 1 {
            "changed file"
        } else {
            "changed files"
        };
        (&glyphs::FILE_TEXT, format!("{changes} {changed}"), INK)
    };
    let branches = data.branches.len();
    let remotes = data.remotes.len();
    let mut summary = col().px(4.0).gap(8.0).child(
        row()
            .gap(18.0)
            .center_y()
            .child(status_item(status_icon, status, status_color))
            .child(status_item(
                &BRANCH,
                count_label(branches as u64, "branch", "branches"),
                MUTED,
            ))
            .child(status_item(
                &REMOTE,
                count_label(remotes as u64, "remote", "remotes"),
                MUTED,
            )),
    );
    if let Some(stats) = &s.github_stats {
        summary = summary.child(
            row()
                .gap(13.0)
                .center_y()
                .child(
                    label(&stats.name_with_owner, 12.0, 650.0, INK)
                        .min_w(0.0)
                        .shrink()
                        .truncate(),
                )
                .child(status_item(
                    &glyphs::STAR,
                    count_label(stats.stargazer_count, "star", "stars"),
                    MUTED,
                ))
                .child(status_item(
                    &BRANCH,
                    count_label(stats.fork_count, "fork", "forks"),
                    MUTED,
                )),
        );
        if let Some(description) = stats.description.as_ref().filter(|text| !text.is_empty()) {
            summary = summary.child(label(description, 14.0, 400.0, INK).wrap_anywhere());
        }
    }
    scroll_list(
        col().w_full().items_center().pt(4.0).pb(16.0).child(
            col()
                .w_full()
                .max_w(784.0)
                .min_w(0.0)
                .gap(16.0)
                .child(summary)
                .child(readme_panel(s, k)),
        ),
    )
    .key(SCROLL_KEY)
}

fn count_label(count: u64, singular: &str, plural: &str) -> String {
    let unit = if count == 1 { singular } else { plural };
    format!("{count} {unit}")
}

fn status_item(glyph: &'static Icon, value: String, ink: &str) -> El {
    row()
        .gap(5.0)
        .center_y()
        .child(icon(glyph, 15.0).color(color(ink)).a11y_hidden())
        .child(label(value, 12.0, 550.0, ink))
}

fn readme_panel(s: &Desk, k: &Kit) -> El {
    let readme = &s.readme;
    let doc = readme.document.as_ref().ok().and_then(Option::as_ref);
    let title = doc.and_then(|doc| doc.path.file_name()).map_or_else(
        || "README".into(),
        |name| name.to_string_lossy().into_owned(),
    );
    let mut file_label = col()
        .gap(1.0)
        .grow(1.0)
        .min_w(0.0)
        .child(label(title, 13.0, 650.0, INK).truncate());
    if let Some(parent) = doc
        .and_then(|doc| doc.path.parent())
        .filter(|p| !p.as_os_str().is_empty())
    {
        file_label =
            file_label.child(label(parent.display().to_string(), 11.0, 500.0, MUTED).truncate());
    }
    let mut header = row()
        .min_h(48.0)
        .px(12.0)
        .py(6.0)
        .center_y()
        .gap(6.0)
        .fill(color("#edf4fb"))
        .child(
            icon(&glyphs::FILE_TEXT, 20.0)
                .color(color(ACCENT))
                .a11y_hidden(),
        )
        .child(file_label);
    if let Some(doc) = doc {
        if doc
            .markdown
            .as_ref()
            .is_some_and(|md| md.remote_images().next().is_some())
        {
            header = match readme.remote {
                RemoteImages::Available => header.child(
                    readme_button("Load remote images", &glyphs::FILE_IMAGE)
                        .disabled(readme.loading)
                        .on_press(|s: &mut Desk| s.readme.load_remote())
                        .build(k)
                        .px(7.0)
                        .key("load-readme-images"),
                ),
                RemoteImages::Loading => header.child(status_item(
                    &glyphs::FILE_IMAGE,
                    "Loading images…".into(),
                    MUTED,
                )),
                RemoteImages::Loaded(failed) => {
                    let failed = failed
                        + readme
                            .images
                            .iter()
                            .filter(|(src, image)| {
                                crate::readme::web_url(src).is_some() && image.error().is_some()
                            })
                            .count();
                    if failed == 0 {
                        header
                    } else {
                        header.child(status_item(
                            &glyphs::FILE_IMAGE,
                            format!("{failed} images unavailable"),
                            MUTED,
                        ))
                    }
                }
            };
        }
        let file = doc.path.clone();
        header = header.child(
            readme_button("View source", &glyphs::FILE_CODE)
                .disabled(s.busy)
                .on_press(move |s: &mut Desk| s.open_readme_file(file.clone()))
                .build(k)
                .px(8.0)
                .border(1.0, color(RULE))
                .key("readme-source"),
        );
    }
    let body = match &readme.document {
        Ok(Some(doc)) if !doc.source.trim().is_empty() => {
            memo("overview-readme-content", readme.version, || {
                render_readme(s, doc, k)
            })
        }
        Ok(Some(_)) => label("This README is empty.", 14.0, 400.0, MUTED),
        Ok(None) if readme.loading => label("Loading README…", 14.0, 400.0, MUTED),
        Ok(None) => label("No README found in this project.", 14.0, 400.0, MUTED),
        Err(error) => label(
            format!("Could not read README: {error}"),
            14.0,
            400.0,
            super::REMOVED,
        ),
    };
    col()
        .w_full()
        .min_w(0.0)
        .radius(12.0)
        .clip_rounded(12.0)
        .fill(color("#ffffff"))
        .border(1.0, color(RULE))
        .child(header)
        .child(divider())
        .child(col().w_full().min_w(0.0).px(24.0).py(20.0).child(body))
}

fn readme_button(title: &str, glyph: &'static Icon) -> Button {
    Button::new(title)
        .icon(glyph)
        .variant(ButtonVariant::Ghost)
        .control_size(ControlSize::Regular)
}

fn render_readme(s: &Desk, doc: &std::sync::Arc<Document>, k: &Kit) -> El {
    let Some(md) = &doc.markdown else {
        return text(&doc.source)
            .font(TextStyle::new(13.0, 400.0).family(Family::SystemMono))
            .color(color(INK))
            .wrap_anywhere()
            .selectable(true);
    };
    let images = s.readme.images.clone();
    let image_doc = doc.clone();
    let link_doc = doc.clone();
    let kit = k.clone();
    Markdown::new(md.text.as_str())
        .block_keys(md.block_keys.iter().cloned())
        .selectable(true)
        .scroll_wide(true)
        .on_link_tx(Desk::open_readme_link)
        .images(move |src| {
            let md = image_doc.markdown.as_ref()?;
            let source = md.linked_images.get(src).map_or(src, |link| &link.source);
            images.get(source).cloned()
        })
        .image_frame(move |image, frame| {
            let Some(link) = link_doc
                .markdown
                .as_ref()
                .and_then(|md| md.linked_images.get(frame.src))
            else {
                return image.cursor(Cursor::Default);
            };
            let target = link.target.clone();
            image
                .role("link")
                .label(if frame.alt.is_empty() {
                    &target
                } else {
                    frame.alt
                })
                .cursor(Cursor::Pointer)
                .focusable(true)
                .focus_ring(2.0, 0.0, color(ACCENT))
                .on_press_tx(move |s: &mut Desk, tx| s.open_readme_link(&target, tx))
        })
        .code_frame(move |code, frame| {
            let source = frame.source.to_owned();
            col()
                .w_full()
                .min_w(0.0)
                .radius(8.0)
                .clip_rounded(8.0)
                .border(1.0, color(RULE))
                .fill(color(PAGE))
                .child(
                    row()
                        .h(34.0)
                        .px(9.0)
                        .center_y()
                        .gap(6.0)
                        .fill(color(RAIL))
                        .child(
                            icon(&glyphs::FILE_CODE, 15.0)
                                .color(color(MUTED))
                                .a11y_hidden(),
                        )
                        .child(
                            label(frame.language.unwrap_or("Code"), 12.0, 600.0, MUTED)
                                .grow(1.0)
                                .min_w(0.0)
                                .truncate(),
                        )
                        .child(
                            readme_button("Copy code", kit.glyph.copy)
                                .on_press_tx(move |s: &mut Desk, tx| {
                                    tx.copy(&source);
                                    s.workspace.notice = "Code copied.".into();
                                })
                                .build(&kit)
                                .key("copy-code"),
                        ),
                )
                .child(code)
        })
        .render(
            &MarkdownStyle::from_kit(k)
                .text(color(INK))
                .muted(color(MUTED))
                .link(color(ACCENT))
                .link_underline(color(ACCENT))
                .rule(color(RULE))
                .quote_rule(color(RULE))
                .inline_code_bg(color(RAIL))
                .code_block(color(PAGE), Color::TRANSPARENT)
                .code_block_font(TextStyle::new(13.0, 400.0).family(Family::SystemMono))
                .body_font(TextStyle::new(15.0, 400.0).lh(22.0))
                .code_margin(8.0, 16.0)
                .heading_font(1, TextStyle::new(29.0, 700.0))
                .heading_font(2, TextStyle::new(23.0, 650.0)),
        )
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
