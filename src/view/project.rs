use super::{
    ACCENT, Desk, INK, MUTED, PAGE, RAIL, RULE, action_row, button, color, divider, glyph, icons,
    label, rail_item, scroll_list,
};
use crate::git::Snapshot;
use crate::readme::{Document, RemoteImages, SCROLL_KEY};
use rune::{Color, Cursor, El, Family, Icon, TextStyle, col, icon, memo, row, text};
use rune_kit::{
    Button, ButtonVariant, ControlSize, Kit, Markdown, MarkdownStyle, TextInput, glyphs,
};

pub fn home(s: &Desk, data: &Snapshot, k: &Kit, actions: &mut Vec<El>) -> El {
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
    let mut summary = col().px(3.0).gap(6.0).child(
        row()
            .gap(14.0)
            .center_y()
            .child(status_item(status_icon, status, status_color))
            .child(status_item(
                &icons::BRANCH,
                count_label(branches as u64, "branch", "branches"),
                MUTED,
            ))
            .child(status_item(
                &icons::REMOTE,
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
                    &icons::BRANCH,
                    count_label(stats.fork_count, "fork", "forks"),
                    MUTED,
                )),
        );
        if let Some(description) = stats.description.as_ref().filter(|text| !text.is_empty()) {
            summary = summary.child(label(description, 14.0, 400.0, INK).wrap_anywhere());
        }
    }
    scroll_list(
        col()
            .w_full()
            .max_w(860.0)
            .min_w(0.0)
            .pt(2.0)
            .pb(8.0)
            .gap(10.0)
            .child(summary)
            .child(readme_panel(s, k, actions)),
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

fn readme_panel(s: &Desk, k: &Kit, actions: &mut Vec<El>) -> El {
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
        .min_h(34.0)
        .px(9.0)
        .py(4.0)
        .center_y()
        .gap(6.0)
        .fill(color(RAIL))
        .child(glyph(&glyphs::FILE_TEXT, MUTED))
        .child(file_label);
    if let Some(doc) = doc {
        let mut controls = action_row().justify_end();
        if doc
            .markdown
            .as_ref()
            .is_some_and(|md| md.remote_images().next().is_some())
        {
            header = match readme.remote {
                RemoteImages::Available => {
                    controls = controls.child(
                        readme_button("Load remote images", &glyphs::FILE_IMAGE)
                            .disabled(readme.loading || s.busy)
                            .on_press(|s: &mut Desk| s.readme.load_remote())
                            .build(k)
                            .key("load-readme-images"),
                    );
                    header
                }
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
        actions.push(
            controls.child(
                readme_button("View source", &glyphs::FILE_CODE)
                    .disabled(s.busy)
                    .on_press(move |s: &mut Desk| s.open_readme_file(file.clone()))
                    .build(k)
                    .key("readme-source"),
            ),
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
        .clip_rounded(5.0)
        .fill(color(PAGE))
        .border(1.0, color(RULE))
        .child(header)
        .child(divider())
        .child(col().w_full().min_w(0.0).px(16.0).py(14.0).child(body))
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

pub fn files(s: &Desk, k: &Kit, actions: &mut Vec<El>) -> El {
    let mut tree = col().w(185.0).min_h(0.0).gap(4.0);
    let mut controls = action_row()
        .child(
            TextInput::new(&s.file_search)
                .height(29.0)
                .width(None)
                .label("Search files")
                .placeholder("Search files")
                .leading_icon(&glyphs::SEARCH)
                .on_edit(|s: &mut Desk| &mut s.file_search)
                .on_submit(|s: &mut Desk, _| s.search_files())
                .disabled(s.busy)
                .build(k)
                .grow(1.0)
                .min_w(0.0),
        )
        .child(
            button("Search")
                .disabled(s.busy)
                .on_press(Desk::search_files)
                .build(k)
                .key("file-search-submit"),
        );
    if !s.folder.as_os_str().is_empty() {
        let parent = s
            .folder
            .parent()
            .unwrap_or_else(|| std::path::Path::new(""))
            .to_path_buf();
        controls = controls.child(
            button("Parent folder")
                .icon(&icons::BACK)
                .variant(ButtonVariant::Ghost)
                .disabled(s.busy)
                .on_press(move |s: &mut Desk| s.open_folder(parent.clone()))
                .build(k)
                .px(7.0)
                .justify_start(),
        );
    }
    actions.push(controls);
    let folder_path = if s.folder.as_os_str().is_empty() {
        "Repository root".into()
    } else {
        s.folder.to_string_lossy()
    };
    tree = tree.child(
        label(folder_path.as_ref(), 12.0, 600.0, MUTED)
            .help(folder_path.as_ref())
            .truncate_middle(),
    );
    let mut list = col().gap(1.0);
    for entry in &s.files {
        let path = entry.path.clone();
        let folder = entry.directory;
        let selected = s.selected_file.as_ref() == Some(&path);
        let asset = if folder {
            &glyphs::FOLDER
        } else {
            &glyphs::FILE
        };
        let mut item = rail_item(&entry.name, asset, selected, s.busy)
            .description(if selected {
                "Selected file"
            } else if folder {
                "Folder"
            } else {
                "File"
            })
            .help(path.to_string_lossy())
            .key(format!("file-entry-{}", path.display()));
        if !s.busy {
            item = item.on_press(move |s: &mut Desk| {
                if folder {
                    s.open_folder(path.clone())
                } else {
                    s.open_file(path.clone())
                }
            });
        }
        list = list.child(item);
    }
    tree = tree.child(scroll_list(list));
    let title = s
        .selected_file
        .as_ref()
        .map(|p| p.display().to_string())
        .unwrap_or_else(|| "Select a file to preview".into());
    let mut code = col().gap(0.0);
    for (index, line) in s.file_lines.iter().enumerate() {
        let mut line_view = row().child(
            text(format!("{:4}  ", index + 1))
                .font(TextStyle::new(12.0, 400.0).family(Family::SystemMono))
                .color(color(MUTED)),
        );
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
        .gap(5.0)
        .child(
            row()
                .h(29.0)
                .gap(6.0)
                .center_y()
                .child(glyph(&glyphs::FILE_CODE, MUTED))
                .child(
                    label(&title, 13.0, 600.0, INK)
                        .min_w(0.0)
                        .truncate_middle()
                        .help(title),
                ),
        )
        .child(divider())
        .child(
            col()
                .grow(1.0)
                .min_h(0.0)
                .min_w(0.0)
                .scroll_xy()
                .child(code),
        );
    row()
        .grow(1.0)
        .min_h(0.0)
        .gap(9.0)
        .child(tree)
        .child(rune::el().w(1.0).fill(color(RULE)))
        .child(preview)
}
