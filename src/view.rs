use super::{BranchPrompt, Desk, DiffMode, ExternalTarget, Tab};
use crate::git::{Action, Change, CommitOptions, ConfigEdit, Scope, Snapshot};
use rune::{Color, Cx, El, FileDialogOptions, ScrollSpec, Shadow, TextStyle, col, el, row, text};
use rune_kit::{
    Button, ButtonVariant, Checkbox, ControlSize, Kit, Menu, MenuItem, PaletteFocus, PaletteSeed,
    Placement, Select, SelectAppearance, TextInput, root,
};

mod diff;
mod github_thread;
mod history;
mod history_actions;
mod integration;
mod project;
pub(crate) use history_actions::HistoryForm;
mod stashes;
mod tags;
mod worktrees;

const PAGE: &str = "#f8fbff";
const RAIL: &str = "#e8f1fa";
const HOVER: &str = "#dceaf6";
const SELECTED: &str = "#d5e8fa";
pub(crate) const INK: &str = "#1b293b";
pub(crate) const MUTED: &str = "#526278";
pub(crate) const ACCENT: &str = "#2451b8";
pub(crate) const RULE: &str = "#cbdbe9";
const ADDED: &str = "#21623e";
const REMOVED: &str = "#a3323a";

fn light_kit() -> Kit {
    let mut kit = Kit::from_palette_focus(
        PaletteSeed {
            bg: color(PAGE),
            fg: color(INK),
            accent: color(ACCENT),
        },
        PaletteFocus::Accent,
    );
    let c = &mut kit.c;
    c.bg_button_neutral = color("#e8f3fc");
    c.bg_contrast = color(ACCENT);
    c.text_faint = color(MUTED);
    c.border_muted = color(RULE);
    c.border_weak = color("#8190a3");
    c.std_border = color(ACCENT);
    c.std_icon = color(ACCENT);
    c.surface_weak = color(SELECTED);
    kit.radius.md = 10.0;
    kit.radius.lg = 14.0;
    kit.radius.xl = 18.0;
    kit.elevation.button_neutral = vec![
        Shadow {
            spread: 1.0,
            inset: true,
            color: color("#ffffff").alpha(0.9),
            ..Shadow::default()
        },
        Shadow {
            blur: 5.0,
            y: 2.0,
            color: color("#7395b3").alpha(0.25),
            ..Shadow::default()
        },
    ];
    kit.elevation.button_contrast = vec![
        Shadow {
            spread: 1.0,
            inset: true,
            color: color("#d8edff").alpha(0.55),
            ..Shadow::default()
        },
        Shadow {
            blur: 6.0,
            y: 2.0,
            color: color("#4b75a4").alpha(0.3),
            ..Shadow::default()
        },
    ];
    kit.ring = None;
    kit.elevation = kit.elevation.with_input(vec![Shadow {
        spread: 1.0,
        inset: true,
        color: color("#ffffff"),
        ..Shadow::default()
    }]);
    kit
}

pub(crate) fn button(title: impl Into<String>) -> Button {
    Button::new(title).control_size(ControlSize::Large)
}

pub(crate) fn color(hex: &str) -> Color {
    rune::color::hex(hex).expect("valid palette color")
}
pub(crate) fn label(value: impl Into<String>, size: f32, weight: f32, ink: &str) -> El {
    text(value.into())
        .font(TextStyle::new(size, weight))
        .color(color(ink))
}
fn divider() -> El {
    el().w_full().h(1.0).fill(color(RULE))
}
fn heading(title: &str, size: f32) -> El {
    label(title, size, 650.0, INK).role("heading").level(1)
}
fn branch_badge(title: &str) -> El {
    row()
        .h(24.0)
        .max_w(140.0)
        .px(8.0)
        .center_y()
        .radius(5.0)
        .fill(color(SELECTED))
        .help(title)
        .child(label(title, 12.0, 600.0, ACCENT).truncate())
}
fn scroll_list(body: El) -> El {
    col()
        .min_h(0.0)
        .grow(1.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .child(body)
}
fn command(k: &Kit, name: &str, action: Action, disabled: bool) -> El {
    button(name)
        .variant(ButtonVariant::Neutral)
        .disabled(disabled)
        .on_press(move |s: &mut Desk| s.act(action.clone()))
        .build(k)
}

fn opener(s: &Desk, k: &Kit) -> El {
    let browse = button("Browse…")
        .variant(ButtonVariant::Neutral)
        .disabled(s.busy)
        .on_press_tx(|s: &mut Desk, tx| {
            tx.open_folder(
                FileDialogOptions {
                    title: "Open a Git repository".into(),
                    directory: s.workspace.selected.clone(),
                    ..Default::default()
                },
                |s: &mut Desk, result, _| match result {
                    Ok(Some(path)) => s.open(path),
                    Ok(None) => {}
                    Err(e) => s.workspace.notice = e.to_string(),
                },
            );
        })
        .build(k)
        .h(36.0)
        .key("browse");
    let mut actions = row().gap(8.0).justify_end();
    if s.workspace.selected.is_some() {
        actions = actions.child(
            button("Cancel")
                .variant(ButtonVariant::Ghost)
                .disabled(s.busy)
                .on_press(|s: &mut Desk| {
                    s.opening = false;
                    s.workspace.notice.clear();
                })
                .build(k),
        );
    }
    actions = actions.child(
        button("Open")
            .variant(ButtonVariant::Contrast)
            .disabled(s.busy || s.path.text.trim().is_empty())
            .on_press(|s: &mut Desk| s.open_input())
            .build(k)
            .w(88.0)
            .key("open-path"),
    );
    let mut panel = col()
        .w(510.0)
        .padding(24.0)
        .gap(16.0)
        .radius(20.0)
        .border(1.0, color("#ffffff"))
        .backdrop_blur(16.0)
        .fill(color(PAGE).alpha(0.86))
        .shadow(14.0, 32.0, color("#486b8b").alpha(0.18))
        .child(
            col()
                .gap(5.0)
                .child(heading("Open repository", 24.0))
                .child(label(
                    "Choose a local Git repository or worktree.",
                    14.0,
                    400.0,
                    MUTED,
                )),
        )
        .child(
            col()
                .gap(6.0)
                .child(label("Repository path", 13.0, 600.0, INK).a11y_hidden())
                .child(
                    row()
                        .gap(8.0)
                        .center_y()
                        .child(
                            TextInput::new(&s.path)
                                .height(36.0)
                                .label("Repository path")
                                .placeholder("Enter a folder path")
                                .on_edit(|s: &mut Desk| &mut s.path)
                                .on_submit(|s: &mut Desk, _| s.open_input())
                                .disabled(s.busy)
                                .build(k)
                                .grow(1.0)
                                .min_w(0.0)
                                .key("repo-path")
                                .autofocus(),
                        )
                        .child(browse),
                ),
        );
    if !s.recent.is_empty() {
        let mut recent = col().gap(2.0).child(label("Projects", 13.0, 600.0, MUTED));
        for path in &s.recent {
            let path = path.clone();
            let title = path.display().to_string();
            recent = recent.child(
                button(title)
                    .variant(ButtonVariant::Ghost)
                    .disabled(s.busy)
                    .on_press(move |s: &mut Desk| s.open(path.clone()))
                    .build(k),
            );
        }
        panel = panel.child(
            col()
                .max_h(160.0)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(recent),
        );
    }
    if !s.workspace.notice.is_empty() {
        panel = panel.child(label(&s.workspace.notice, 13.0, 500.0, REMOVED).wrap_anywhere());
    }
    col()
        .w_full()
        .h_full()
        .center()
        .gradient(color("#dbeaf7"), color("#b9d5e8"))
        .child(panel.child(actions))
}

fn sidebar(s: &Desk, k: &Kit) -> El {
    let bare = s.workspace.snapshot.as_ref().is_some_and(|data| data.bare);
    let current = if bare && s.tab == Tab::Changes {
        Tab::History
    } else {
        s.tab
    };
    let mut rail = col()
        .gap(1.0)
        .child(
            row()
                .h(40.0)
                .px(10.0)
                .center_y()
                .child(label("GitDesk", 17.0, 700.0, INK)),
        )
        .child(el().h(4.0));
    let mut primary = row().gap(2.0);
    for (title, tab, glyph) in [
        ("Overview", Tab::Home, &rune_kit::glyphs::FILE_TEXT),
        ("Files", Tab::Files, &rune_kit::glyphs::FOLDER),
    ] {
        primary = primary.child(
            button(title)
                .icon(glyph)
                .variant(if current == tab {
                    ButtonVariant::Contrast
                } else {
                    ButtonVariant::Ghost
                })
                .disabled(s.busy)
                .on_press(move |s: &mut Desk| s.select_tab(tab))
                .build(k)
                .grow(1.0),
        );
    }
    rail = rail.child(primary);
    for (index, (title, tab)) in s.tabs().into_iter().enumerate() {
        if bare && matches!(tab, Tab::Changes | Tab::Stashes) {
            continue;
        }
        if tab == Tab::Settings {
            rail = rail.child(el().h(2.0)).child(divider()).child(el().h(2.0));
        }
        let active = tab == current || matches!((tab, current), (Tab::Diff(_), Tab::Diff(_)));
        let mut item = row()
            .key(format!("tab-{title}"))
            .h(27.0)
            .px(8.0)
            .gap(8.0)
            .center_y()
            .role("button")
            .label(title)
            .description(if active { "Current view" } else { "" })
            .disabled(s.busy)
            .help(title)
            .help_keys([super::PRIMARY_KEY, &(index + 1).to_string()])
            .focusable(!s.busy)
            .radius(10.0)
            .focus_ring(2.0, 0.0, color(ACCENT))
            .hover(color(if active { SELECTED } else { HOVER }))
            .fill(if active {
                color(SELECTED)
            } else {
                Color::TRANSPARENT
            })
            .child(el().w(3.0).h(18.0).radius(1.5).fill(if active {
                color(ACCENT)
            } else {
                Color::TRANSPARENT
            }))
            .child(
                label(
                    title,
                    14.0,
                    if active { 650.0 } else { 500.0 },
                    if active { ACCENT } else { INK },
                )
                .a11y_hidden(),
            );
        if !s.busy {
            item = item.on_press(move |s: &mut Desk| s.select_tab(tab));
        }
        rail = rail.child(item);
    }
    let mut projects = col().gap(2.0).child(label("Projects", 12.0, 600.0, MUTED));
    for (index, path) in s.recent.iter().enumerate() {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| path.display().to_string());
        let selected = s.workspace.selected.as_ref() == Some(path);
        let project_path = path.clone();
        let mut line = row().gap(1.0).center_y().child(
            button(name)
                .variant(if selected {
                    ButtonVariant::Contrast
                } else {
                    ButtonVariant::Ghost
                })
                .disabled(s.busy)
                .on_press(move |s: &mut Desk| s.open(project_path.clone()))
                .build(k)
                .grow(1.0)
                .min_w(0.0)
                .help(path.display().to_string()),
        );
        line = line.child(
            button("^")
                .variant(ButtonVariant::Ghost)
                .disabled(s.busy || index == 0)
                .on_press(move |s: &mut Desk| s.move_project(index, true))
                .build(k),
        );
        line = line.child(
            button("v")
                .variant(ButtonVariant::Ghost)
                .disabled(s.busy || index + 1 == s.recent.len())
                .on_press(move |s: &mut Desk| s.move_project(index, false))
                .build(k),
        );
        line = line.child(
            button("x")
                .variant(ButtonVariant::Ghost)
                .disabled(s.busy)
                .on_press(move |s: &mut Desk| {
                    s.recent.remove(index);
                    s.save_projects();
                })
                .build(k)
                .help("Remove from projects"),
        );
        projects = projects.child(line);
    }
    rail = rail.child(divider()).child(projects);
    col()
        .w(240.0)
        .h_full()
        .padding(8.0)
        .gap(3.0)
        .radius(18.0)
        .border(1.0, color("#ffffff").alpha(0.8))
        .backdrop_blur(14.0)
        .fill(color("#f5faff").alpha(0.72))
        .child(scroll_list(rail))
        .child(divider())
        .child(
            button("Open repository")
                .disabled(s.busy)
                .on_press(Desk::show_opener)
                .build(k)
                .help("Open repository")
                .help_keys([super::PRIMARY_KEY, "O"])
                .key("change-repository"),
        )
}

fn github(s: &Desk, k: &Kit) -> El {
    if let Some(thread) = &s.github_thread {
        return github_thread::view(s, thread, k);
    }
    let mut repo_sections = row().gap(6.0);
    let mut my_sections = row().gap(6.0);
    for section in crate::github::Section::ALL {
        let item = button(section.label())
            .variant(if section == s.github_section {
                ButtonVariant::Contrast
            } else {
                ButtonVariant::Ghost
            })
            .disabled(s.busy)
            .on_press(move |s: &mut Desk| s.load_github(section))
            .build(k)
            .key(format!("github-{}", section.label()));
        if matches!(
            section,
            crate::github::Section::AssignedPullRequests | crate::github::Section::AssignedIssues
        ) {
            my_sections = my_sections.child(item);
        } else {
            repo_sections = repo_sections.child(item);
        }
    }
    let sections = col().gap(4.0).child(repo_sections).child(my_sections);

    let mut list = col().gap(8.0);
    if s.github_entries.is_empty() && !s.busy && s.workspace.notice.is_empty() {
        list = list.child(label(s.github_section.empty(), 14.0, 400.0, MUTED));
    }
    for entry in &s.github_entries {
        let title = entry.number.map_or_else(
            || entry.title.clone(),
            |number| format!("#{number}  {}", entry.title),
        );
        let mut text = col()
            .grow(1.0)
            .min_w(0.0)
            .gap(3.0)
            .child(label(title, 14.0, 500.0, INK).wrap_anywhere());
        let status = entry.status();
        let metadata = [
            entry
                .repository
                .as_ref()
                .map(|r| r.name_with_owner.as_str()),
            entry.workflow_name.as_deref(),
            entry.head_branch.as_deref(),
            status.as_deref(),
        ]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" · ");
        if !metadata.is_empty() {
            text = text.child(label(metadata, 12.0, 400.0, MUTED).wrap_anywhere());
        }
        let mut actions = row().gap(6.0);
        if let Some(number) = entry.number {
            let url = entry.url.clone();
            actions = actions.child(
                button("View details")
                    .disabled(s.busy)
                    .on_press(move |s: &mut Desk| s.open_github_thread(url.clone()))
                    .build(k)
                    .key(
                        if matches!(
                            s.github_section,
                            crate::github::Section::AssignedIssues
                                | crate::github::Section::AssignedPullRequests
                        ) {
                            format!("github-details-{}", entry.url)
                        } else {
                            format!("github-details-{number}")
                        },
                    ),
            );
        }
        list = list
            .child(
                row()
                    .key(format!("github-entry-{}", entry.url))
                    .gap(8.0)
                    .center_y()
                    .child(text)
                    .child(actions.child(open_on_github(k, entry.url.clone()))),
            )
            .child(divider());
    }

    col()
        .grow(1.0)
        .min_h(0.0)
        .gap(8.0)
        .child(sections)
        .child(divider())
        .child(scroll_list(list))
}

fn open_on_github(k: &Kit, url: String) -> El {
    button("Open on GitHub")
        .on_press_tx(move |s: &mut Desk, tx| {
            if let Err(error) = tx.open_url(&url) {
                s.workspace.notice = error.to_string();
            }
        })
        .build(k)
}

fn settings(s: &Desk, k: &Kit) -> El {
    let form = &s.config;
    let mut scopes = row().gap(6.0).center_y();
    for scope in [Scope::Local, Scope::Global, Scope::Worktree, Scope::System] {
        scopes = scopes.child(
            button(scope.label())
                .variant(if form.scope == scope {
                    ButtonVariant::Contrast
                } else {
                    ButtonVariant::Ghost
                })
                .disabled(s.busy)
                .on_press(move |s: &mut Desk| s.settings(scope, None))
                .build(k)
                .key(format!("scope-{}", scope.label())),
        );
    }
    let mut list = col().gap(4.0);
    for (i, (key, value)) in form.entries.iter().enumerate() {
        let (name, val) = (key.clone(), value.clone());
        let mut entry = row()
            .h(30.0)
            .gap(8.0)
            .px(6.0)
            .center_y()
            .role("button")
            .label(format!("Edit {key}"))
            .focusable(!s.busy)
            .key(format!("setting-{i}"))
            .hover(color(HOVER))
            .focus_ring(2.0, 0.0, color(ACCENT))
            .child(label(key, 13.0, 500.0, INK).grow(1.0).truncate_middle())
            .child(label(value, 13.0, 400.0, MUTED).grow(1.0).truncate());
        if !s.busy {
            entry = entry.on_press(move |s: &mut Desk| {
                s.config.key = rune::TextEdit::new(name.clone());
                s.config.value = rune::TextEdit::new(val.clone());
            });
        }
        list = list.child(entry);
    }
    if form.entries.is_empty() && !s.busy {
        list = list.child(label("No entries in this scope.", 13.0, 400.0, MUTED));
    }
    let key = TextInput::new(&form.key)
        .height(28.0)
        .label("Setting name")
        .placeholder("user.name")
        .on_edit(|s: &mut Desk| &mut s.config.key)
        .disabled(s.busy)
        .build(k)
        .key("config-key")
        .grow(1.0);
    let value = TextInput::new(&form.value)
        .height(28.0)
        .label("Setting value")
        .placeholder("Value")
        .on_edit(|s: &mut Desk| &mut s.config.value)
        .disabled(s.busy)
        .build(k)
        .key("config-value")
        .grow(1.0);
    let mut buttons = row().gap(8.0);
    for (title, mode) in [
        ("Save", ConfigEdit::Set),
        ("Add value", ConfigEdit::Add),
        ("Remove value", ConfigEdit::Remove),
    ] {
        buttons = buttons.child(
            button(title)
                .disabled(s.busy || form.key.text.trim().is_empty())
                .on_press(move |s: &mut Desk| s.settings(s.config.scope, Some(mode)))
                .build(k)
                .key(format!("config-{title}")),
        );
    }
    col()
        .grow(1.0)
        .min_h(0.0)
        .gap(8.0)
        .child(scopes)
        .child(divider())
        .child(scroll_list(list))
        .child(divider())
        .child(row().gap(8.0).child(key).child(value))
        .child(buttons)
}

fn change_name(c: &Change, staged: bool) -> &'static str {
    if c.conflict() {
        return "Conflict";
    }
    match if staged { c.index } else { c.work } {
        b'?' => "Untracked",
        b'A' => "Added",
        b'D' => "Deleted",
        b'T' => "Type change",
        _ => "Modified",
    }
}

fn changes(s: &Desk, data: &Snapshot, k: &Kit, layers: &mut Vec<El>) -> El {
    let mut files = col().gap(12.0);
    for staged in [false, true] {
        let selection = &s.selected_changes[usize::from(staged)];
        let section: Vec<_> = data
            .changes
            .iter()
            .filter(|c| if staged { c.staged() } else { c.unstaged() })
            .collect();
        let name = if staged { "Staged" } else { "Working tree" };
        let paths: Vec<_> = section.iter().map(|c| c.path.clone()).collect();
        let selected: Vec<_> = paths
            .iter()
            .filter(|path| selection.contains(*path))
            .cloned()
            .collect();
        let count = selected.len();
        let all = count > 0 && count == paths.len();
        let mixed = count > 0 && !all;
        let action = if staged { "Unstage" } else { "Stage" };
        let mut group = col()
            .clip_rounded(8.0)
            .border(1.0, color(RULE))
            .border_layout()
            .child(
                row()
                    .h(40.0)
                    .px(12.0)
                    .center_y()
                    .gap(10.0)
                    .fill(color(RAIL))
                    .child(
                        Checkbox::new(all)
                            .label(format!("Select all {} files", name.to_lowercase()))
                            .hide_label()
                            .indeterminate(mixed)
                            .icon(if mixed { k.glyph.dash } else { k.glyph.check })
                            .disabled(s.busy || paths.is_empty())
                            .on_toggle(move |s: &mut Desk| {
                                let selection = &mut s.selected_changes[usize::from(staged)];
                                selection.clear();
                                if !all {
                                    selection.extend(paths.iter().cloned());
                                }
                            })
                            .build(k)
                            .w(24.0)
                            .h(26.0)
                            .key(format!("select-all-{action}")),
                    )
                    .child(label(name, 14.0, 650.0, INK))
                    .child(
                        row()
                            .h(21.0)
                            .px(7.0)
                            .center_y()
                            .radius(5.0)
                            .fill(color(HOVER))
                            .child(label(section.len().to_string(), 12.0, 600.0, MUTED)),
                    )
                    .child(el().grow(1.0))
                    .child(label(
                        if count == 0 {
                            String::new()
                        } else {
                            format!("{count} selected")
                        },
                        12.0,
                        500.0,
                        MUTED,
                    ))
                    .child(
                        command(
                            k,
                            &format!("{action} selected"),
                            if staged {
                                Action::Unstage(selected, data.has_head)
                            } else {
                                Action::Stage(selected)
                            },
                            s.busy || count == 0,
                        )
                        .w(140.0)
                        .key(format!("{action}-selected")),
                    ),
            );
        if section.is_empty() {
            let hint = if staged {
                "No changes staged."
            } else {
                "Working tree is clean."
            };
            group = group.child(divider()).child(
                col()
                    .px(14.0)
                    .py(10.0)
                    .child(label(hint, 13.0, 400.0, MUTED)),
            );
        }
        for c in section {
            let kind = change_name(c, staged);
            let action = if staged {
                Action::Unstage(vec![c.path.clone()], data.has_head)
            } else {
                Action::Stage(vec![c.path.clone()])
            };
            let ink = match kind {
                "Conflict" | "Deleted" => REMOVED,
                "Added" => ADDED,
                _ => MUTED,
            };
            let checked = selection.contains(&c.path);
            let path = c.path.clone();
            group = group.child(divider()).child(
                row()
                    .h(38.0)
                    .px(12.0)
                    .center_y()
                    .gap(10.0)
                    .fill(if checked {
                        color(SELECTED)
                    } else {
                        Color::TRANSPARENT
                    })
                    .child(
                        Checkbox::new(checked)
                            .label(format!(
                                "Select {} to {}",
                                c.path.to_string_lossy(),
                                action.label().to_lowercase()
                            ))
                            .hide_label()
                            .disabled(s.busy)
                            .on_toggle(move |s: &mut Desk| {
                                let selection = &mut s.selected_changes[usize::from(staged)];
                                if !selection.remove(&path) {
                                    selection.insert(path.clone());
                                }
                            })
                            .build(k)
                            .w(24.0)
                            .h(26.0)
                            .key(format!(
                                "select-{}-{}",
                                action.label(),
                                c.path.to_string_lossy()
                            )),
                    )
                    .child(
                        label(c.path.to_string_lossy(), 13.0, 400.0, INK)
                            .grow(1.0)
                            .min_w(0.0)
                            .truncate_middle(),
                    )
                    .child(label(kind, 12.0, 500.0, ink).w(74.0))
                    .child(
                        command(k, action.label(), action.clone(), s.busy)
                            .w(84.0)
                            .key(format!("{}-{}", action.label(), c.path.to_string_lossy())),
                    ),
            );
        }
        files = files.child(group);
    }
    if data.operation.is_some() {
        return scroll_list(files);
    }
    let options = s.commit_options;
    let input = TextInput::new(&s.draft)
        .height(32.0)
        .label("Commit message")
        .placeholder(if options.amend {
            "Leave blank to keep the previous message"
        } else {
            "Describe the staged changes"
        })
        .on_edit(|s: &mut Desk| &mut s.draft)
        .disabled(s.busy)
        .build(k)
        .key("commit-message")
        .grow(1.0);
    let has_staged = data.changes.iter().any(Change::staged);
    let available = !s.busy
        && !data.changes.iter().any(Change::conflict)
        && if options.amend {
            data.has_head
        } else {
            (has_staged || options.allow_empty) && !s.draft.text.trim().is_empty()
        };
    let commit = button(if options.amend {
        "Amend last commit"
    } else if options.allow_empty && !has_staged {
        "Create empty commit"
    } else {
        "Commit staged"
    })
    .variant(ButtonVariant::Contrast)
    .disabled(!available)
    .on_press(|s: &mut Desk| s.act(Action::Commit(s.draft.text.clone(), s.commit_options)))
    .build(k)
    .h(32.0)
    .key("commit");
    let more = commit_menu(s, data, k, layers);
    let selected: Vec<_> = [
        (options.sign_off, "Sign off"),
        (options.sign, "Sign commit"),
        (options.allow_empty, "Allow empty commit"),
    ]
    .into_iter()
    .filter_map(|(enabled, label)| enabled.then_some(label))
    .collect();
    let mut composer = col()
        .px(12.0)
        .py(10.0)
        .gap(7.0)
        .radius(8.0)
        .border(1.0, color(RULE))
        .fill(color(RAIL))
        .child(label("Commit message", 13.0, 650.0, INK).a11y_hidden());
    if !selected.is_empty() {
        composer = composer.child(label(selected.join(" · "), 12.0, 500.0, ACCENT));
    }
    col()
        .min_h(0.0)
        .grow(1.0)
        .gap(12.0)
        .child(scroll_list(files))
        .child(
            composer.child(
                row()
                    .gap(8.0)
                    .center_y()
                    .child(input)
                    .child(commit)
                    .child(more),
            ),
        )
}

fn commit_menu(s: &Desk, data: &Snapshot, k: &Kit, layers: &mut Vec<El>) -> El {
    let options = s.commit_options;
    let trigger = button("More")
        .variant(ButtonVariant::Neutral)
        .icon(k.glyph.chevron_down)
        .help("Commit options")
        .disabled(s.busy)
        .on_press(|s: &mut Desk| s.commit_menu_open = !s.commit_menu_open)
        .build(k)
        .h(32.0)
        .key("commit-options-button");
    Menu::new("commit-options")
        .trigger(trigger)
        .open(s.commit_menu_open)
        .on_close(|s: &mut Desk| s.commit_menu_open = false)
        .placement(Placement::TopEnd)
        .min_width(290.0)
        .item(commit_option(
            "Sign off",
            "Add a Signed-off-by trailer",
            options.sign_off,
            |o| &mut o.sign_off,
        ))
        .item(commit_option(
            "Sign commit",
            "Use your configured signing key",
            options.sign,
            |o| &mut o.sign,
        ))
        .separator()
        .item(
            commit_option(
                "Amend last commit",
                "Replace the last commit on this branch",
                options.amend,
                |o| &mut o.amend,
            )
            .disabled(!data.has_head),
        )
        .item(commit_option(
            "Allow empty commit",
            "Allow committing without file changes",
            options.allow_empty,
            |o| &mut o.allow_empty,
        ))
        .build(k, layers)
}

fn commit_option(
    title: &str,
    description: &str,
    checked: bool,
    flag: fn(&mut CommitOptions) -> &mut bool,
) -> MenuItem {
    MenuItem::new(title)
        .description(description)
        .checked(checked)
        .on_select(move |s: &mut Desk| {
            *flag(&mut s.commit_options) = !checked;
            s.commit_menu_open = false;
        })
}

fn diff_controls(s: &Desk, bare: bool, mode: DiffMode, k: &Kit, layers: &mut Vec<El>) -> El {
    let mut modes = row().gap(8.0);
    for (title, choice) in [
        ("Working tree", DiffMode::WorkingTree),
        ("Staged", DiffMode::Staged),
        ("Compare branches", DiffMode::Compare),
        ("Commit", DiffMode::Commit),
    ] {
        if choice == DiffMode::Commit && s.selected_commit.is_none()
            || bare && matches!(choice, DiffMode::WorkingTree | DiffMode::Staged)
        {
            continue;
        }
        modes = modes.child(
            button(title)
                .variant(if mode == choice {
                    ButtonVariant::Contrast
                } else {
                    ButtonVariant::Ghost
                })
                .disabled(s.busy)
                .on_press(move |s: &mut Desk| s.select_tab(Tab::Diff(choice)))
                .build(k)
                .key(title),
        );
    }
    let controls = col().gap(8.0).child(modes);
    if mode == DiffMode::Commit
        && let Some(commit) = &s.selected_commit
    {
        return controls.child(
            row()
                .center_y()
                .gap(8.0)
                .child(label(&commit.short_id, 13.0, 600.0, ACCENT))
                .child(
                    label(&commit.title, 14.0, 500.0, INK)
                        .grow(1.0)
                        .min_w(0.0)
                        .truncate(),
                )
                .child(history_actions::menu(s, bare, k, layers))
                .child(
                    button("Back to History")
                        .disabled(s.busy)
                        .on_press(|s: &mut Desk| s.select_tab(Tab::History))
                        .build(k)
                        .key("commit-back-to-history"),
                ),
        );
    }
    if mode != DiffMode::Compare {
        return controls;
    }
    let comparison = &s.comparison;
    let mut pickers = row().gap(8.0).center_y();
    for (index, (key, title)) in [
        ("base-branch", "Base branch"),
        ("compare-branch", "Compare branch"),
    ]
    .into_iter()
    .enumerate()
    {
        let picker = Select::new(key, &comparison.branches)
            .current(comparison.selected[index].as_deref())
            .placeholder(title)
            .label(title)
            .appearance(SelectAppearance::Field)
            .width(176.0)
            .disabled(s.busy || comparison.branches.is_empty())
            .open(comparison.picker == Some(index))
            .on_toggle(move |s: &mut Desk| s.comparison.picker = Some(index))
            .on_close(|s: &mut Desk| s.comparison.picker = None)
            .on_choose(move |s: &mut Desk, value, _| {
                s.comparison.selected[index] = Some(value.to_owned());
                s.comparison.picker = None;
                s.comparison.compared = false;
                s.workspace.notice.clear();
                s.patch.clear();
            })
            .build(k, layers);
        pickers = pickers.child(
            col()
                .gap(4.0)
                .child(label(title, 12.0, 500.0, MUTED))
                .child(picker),
        );
    }
    controls.child(
        pickers.child(
            button("Compare")
                .disabled(s.busy || comparison.selected.iter().any(Option::is_none))
                .on_press(|s: &mut Desk| s.compare_branches())
                .build(k)
                .key("run-branch-comparison"),
        ),
    )
}

fn detail(s: &Desk, data: &Snapshot, k: &Kit, layers: &mut Vec<El>) -> El {
    if let Some(plan) = &s.integration {
        return integration::preview(s, data, plan, k);
    }
    if let Some(form) = &s.history_form {
        return history_actions::form(s, data, form, k);
    }
    let mut body = col().gap(4.0);
    match s.tab {
        Tab::Home => project::home(s, data, k),
        Tab::Files => project::files(s, k),
        Tab::Worktrees => worktrees::view(s, data, k, layers),
        Tab::Tags => tags::view(s, data, k, layers),
        Tab::Settings => settings(s, k),
        Tab::GitHub => github(s, k),
        Tab::Stashes => stashes::view(s, data, k),
        Tab::Changes if !data.bare => changes(s, data, k, layers),
        Tab::Branches => {
            if data.has_head {
                body = body.child(
                    row()
                        .gap(8.0)
                        .center_y()
                        .child(
                            TextInput::new(&s.branch_name)
                                .height(36.0)
                                .label("New branch name")
                                .placeholder("New branch name")
                                .on_edit(|s: &mut Desk| &mut s.branch_name)
                                .on_submit(|s: &mut Desk, _| s.create_branch())
                                .disabled(s.busy)
                                .build(k)
                                .grow(1.0)
                                .key("new-branch-name"),
                        )
                        .child(
                            button("Create branch")
                                .disabled(s.busy || s.branch_name.text.trim().is_empty())
                                .on_press(Desk::create_branch)
                                .build(k)
                                .h(36.0)
                                .key("create-branch"),
                        ),
                );
            }
            if let Some(prompt) = &s.branch_prompt {
                let (message, needs_name, action) = match prompt {
                    BranchPrompt::Rename(branch) => (format!("Rename {branch}"), true, "Rename"),
                    BranchPrompt::CreateFrom(branch) => {
                        (format!("Create branch from {branch}"), true, "Create")
                    }
                    BranchPrompt::Delete(branch) => (
                        format!("Delete {branch}? Git will keep unmerged branches."),
                        false,
                        "Delete branch",
                    ),
                };
                let mut form = col()
                    .gap(6.0)
                    .child(label(message, 14.0, 600.0, INK).wrap_anywhere());
                let mut controls = row().gap(8.0).center_y();
                if needs_name {
                    controls = controls.child(
                        TextInput::new(&s.branch_prompt_name)
                            .height(36.0)
                            .label("Branch name")
                            .placeholder("Branch name")
                            .on_edit(|s: &mut Desk| &mut s.branch_prompt_name)
                            .on_submit(|s: &mut Desk, _| s.submit_branch_prompt())
                            .disabled(s.busy)
                            .build(k)
                            .grow(1.0)
                            .key("branch-prompt-name"),
                    );
                }
                controls = controls
                    .child(
                        button(action)
                            .disabled(
                                s.busy
                                    || (needs_name && s.branch_prompt_name.text.trim().is_empty()),
                            )
                            .on_press(Desk::submit_branch_prompt)
                            .build(k)
                            .key("confirm-branch-action"),
                    )
                    .child(
                        button("Cancel")
                            .disabled(s.busy)
                            .on_press(|s: &mut Desk| s.branch_prompt = None)
                            .build(k)
                            .key("cancel-branch-action"),
                    );
                form = form.child(controls);
                body = body.child(form).child(divider());
            }
            for branch in &data.branches {
                let current = branch == &data.branch;
                let mut line = row()
                    .h(42.0)
                    .gap(8.0)
                    .center_y()
                    .child(label(branch, 14.0, 500.0, INK).grow(1.0).truncate());
                if current {
                    line = line.child(branch_badge("Current"));
                }
                line = line.child(branch_menu(s, data, branch, false, k, layers));
                body = body.child(line).child(divider());
            }
            if data.branches.is_empty() {
                body = body.child(label(
                    "Local branches appear after the first commit.",
                    14.0,
                    400.0,
                    MUTED,
                ));
            }
            if !data.remote_branches.is_empty() {
                body = body.child(heading("Remote-tracking branches", 16.0));
                for branch in &data.remote_branches {
                    let mut line = row().h(42.0).gap(8.0).center_y().child(
                        label(branch, 14.0, 500.0, INK)
                            .grow(1.0)
                            .min_w(0.0)
                            .truncate(),
                    );
                    if !data.bare && data.has_head && data.operation.is_none() {
                        line = line.child(branch_menu(s, data, branch, true, k, layers));
                    }
                    body = body.child(line).child(divider());
                }
            }
            scroll_list(body)
        }
        Tab::Diff(mode) => {
            let empty = if s.busy || !s.workspace.notice.is_empty() {
                ""
            } else if mode == DiffMode::Compare && s.comparison.branches.is_empty() {
                "No local or remote-tracking branches found."
            } else if mode == DiffMode::Compare && !s.comparison.compared {
                "Select a base branch and a compare branch."
            } else if mode == DiffMode::Compare && s.patch.is_empty() {
                "No differences between the selected branch tips."
            } else if mode == DiffMode::Commit {
                "This commit changes no files."
            } else {
                "No diff for tracked files in this view."
            };
            col()
                .grow(1.0)
                .min_h(0.0)
                .gap(8.0)
                .child(diff_controls(s, data.bare, mode, k, layers))
                .child(diff::view(s, k, empty))
        }
        Tab::History | Tab::Changes => history::view(s, &data.history),
    }
}

fn branch_menu(
    s: &Desk,
    data: &Snapshot,
    branch: &str,
    remote: bool,
    k: &Kit,
    layers: &mut Vec<El>,
) -> El {
    let name = branch.to_owned();
    let source = format!("refs/{}/{branch}", if remote { "remotes" } else { "heads" });
    let menu_name = source.clone();
    let current = !remote && branch == data.branch;
    let trigger = button("Actions")
        .variant(ButtonVariant::Neutral)
        .icon(k.glyph.chevron_down)
        .help(format!("Actions for {branch}"))
        .disabled(s.busy)
        .on_press(move |s: &mut Desk| {
            s.branch_menu = if s.branch_menu.as_deref() == Some(&menu_name) {
                None
            } else {
                Some(menu_name.clone())
            };
        })
        .build(k)
        .key(format!("branch-actions-{source}"));
    let mut menu = Menu::new(format!("branch-menu-{source}"))
        .trigger(trigger)
        .open(s.branch_menu.as_deref() == Some(&source))
        .on_close(|s: &mut Desk| s.branch_menu = None)
        .placement(Placement::TopEnd)
        .min_width(230.0);
    if !data.bare && !current && data.operation.is_none() {
        if !remote {
            let branch = name.clone();
            menu = menu.item(
                MenuItem::new("Switch")
                    .on_select(move |s: &mut Desk| s.act(Action::Switch(branch.clone()))),
            );
        }
        if data.has_head {
            for (title, mode) in [
                ("Merge into current…", crate::git::IntegrationMode::Merge),
                (
                    "Rebase current onto this…",
                    crate::git::IntegrationMode::Rebase,
                ),
            ] {
                let source = source.clone();
                menu = menu
                    .item(MenuItem::new(title).on_select(move |s: &mut Desk| {
                        s.preview_integration(source.clone(), mode)
                    }));
            }
        }
        if !remote {
            menu = menu.separator();
        }
    }
    if remote {
        return menu.build(k, layers);
    }
    for (title, prompt) in [
        (
            "Create branch from this",
            BranchPrompt::CreateFrom(name.clone()),
        ),
        ("Rename", BranchPrompt::Rename(name.clone())),
    ] {
        menu = menu.item(
            MenuItem::new(title).on_select(move |s: &mut Desk| s.prompt_branch(prompt.clone())),
        );
    }
    if !current {
        menu =
            menu.separator()
                .item(
                    MenuItem::new("Delete branch…").on_select(move |s: &mut Desk| {
                        s.prompt_branch(BranchPrompt::Delete(name.clone()))
                    }),
                );
    }
    menu.build(k, layers)
}

fn repository_header(s: &Desk, k: &Kit, layers: &mut Vec<El>) -> El {
    let path = s.workspace.selected.as_deref();
    let title = path
        .and_then(std::path::Path::file_name)
        .map_or_else(|| "Repository".into(), |name| name.to_string_lossy());
    let mut identity = row()
        .gap(6.0)
        .center_y()
        .child(label(title, 15.0, 650.0, INK).min_w(0.0).truncate());
    if let Some(data) = &s.workspace.snapshot {
        identity = identity.child(branch_badge(&data.branch));
    }
    let mut metadata = col().gap(1.0).grow(1.0).min_w(0.0).child(identity);
    if let Some(path) = path {
        metadata = metadata.child(
            label(path.display().to_string(), 12.0, 400.0, MUTED)
                .truncate_middle()
                .selectable(true),
        );
    }
    let header_command = |name: &str, action: Action| {
        Button::new(name)
            .control_size(ControlSize::Regular)
            .variant(ButtonVariant::Ghost)
            .disabled(s.busy)
            .on_press(move |s: &mut Desk| s.act(action.clone()))
            .build(k)
    };
    let mut toolbar = row().center_y().gap(2.0);
    if let Some(data) = &s.workspace.snapshot {
        toolbar = toolbar.child(header_command("Fetch", Action::Fetch));
        if !data.bare {
            toolbar = toolbar.child(header_command("Pull", Action::Pull));
        }
        toolbar = toolbar.child(header_command("Push", Action::Push));
    }
    let refresh = Button::new("Refresh")
        .control_size(ControlSize::Regular)
        .variant(ButtonVariant::Ghost)
        .disabled(s.busy)
        .on_press(Desk::refresh)
        .build(k)
        .help("Refresh")
        .help_keys(["F5"])
        .key("refresh");
    let open_menu = Menu::new("open-external-menu")
        .trigger(
            Button::new("Open in")
                .control_size(ControlSize::Regular)
                .variant(ButtonVariant::Ghost)
                .icon(k.glyph.chevron_down)
                .disabled(s.busy || s.workspace.selected.is_none())
                .on_press(|s: &mut Desk| s.open_menu = !s.open_menu)
                .build(k)
                .key("open-external"),
        )
        .open(s.open_menu)
        .on_close(|s: &mut Desk| s.open_menu = false)
        .placement(Placement::BottomEnd)
        .item(
            MenuItem::new("File manager")
                .on_select(|s: &mut Desk| s.open_external(ExternalTarget::FileManager)),
        )
        .item(
            MenuItem::new("Terminal")
                .on_select(|s: &mut Desk| s.open_external(ExternalTarget::Terminal)),
        )
        .item(
            MenuItem::new("Visual Studio Code")
                .on_select(|s: &mut Desk| s.open_external(ExternalTarget::Editor)),
        )
        .build(k, layers);
    row()
        .center_y()
        .px(20.0)
        .py(6.0)
        .gap(8.0)
        .child(metadata)
        .child(toolbar.child(refresh).child(open_menu))
}

pub fn view(s: &Desk, _: &mut Cx<Desk>) -> El {
    let k = light_kit();
    if s.opening {
        return opener(s, &k);
    }
    let w = &s.workspace;
    let mut layers = Vec::new();
    let mut main = col().grow(1.0).min_h(0.0).px(20.0).py(16.0).gap(12.0);
    if let Some(data) = &w.snapshot {
        if let Some(op) = data.operation {
            main = main.child(integration::recovery(s, data, op, &k));
        }
        main = main.child(detail(s, data, &k, &mut layers));
    } else {
        let hint = "Repository could not be read.";
        if s.tab == Tab::Settings {
            main = main.child(settings(s, &k));
        } else if s.tab == Tab::GitHub {
            main = main.child(github(s, &k));
        } else {
            main = main
                .child(label(hint, 15.0, 400.0, MUTED))
                .child(el().grow(1.0));
        }
    }
    if !w.notice.is_empty() {
        main = main.child(
            col()
                .max_h(76.0)
                .px(10.0)
                .py(5.0)
                .radius(6.0)
                .border(1.0, color(RULE))
                .fill(color(RAIL))
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(
                    label(&w.notice, 12.0, 500.0, INK)
                        .wrap_anywhere()
                        .selectable(true),
                ),
        );
    }
    let body = row()
        .w_full()
        .h_full()
        .padding(10.0)
        .gap(10.0)
        .gradient(color("#d9eaf7"), color("#bed7e9"))
        .child(sidebar(s, &k))
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .h_full()
                .radius(18.0)
                .border(1.0, color("#ffffff").alpha(0.9))
                .fill(color(PAGE))
                .child(repository_header(s, &k, &mut layers))
                .child(divider())
                .child(main),
        );
    root(body, layers)
}
