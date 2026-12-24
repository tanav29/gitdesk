use super::{ActionTarget, BranchPrompt, Desk, DiffMode, ExternalTarget, Tab};
use crate::git::{Action, Change, CommitOptions, Snapshot};
use rune::{
    Color, Cx, El, FileDialogOptions, Icon, ScrollSpec, Shadow, TextStyle, col, el, icon, row, text,
};
use rune_kit::{
    Button, ButtonVariant, Checkbox, ControlSize, Dialog, IconButton, IconButtonVariant, Kit, Menu,
    MenuItem, PaletteFocus, PaletteSeed, Placement, Select, SelectAppearance, TextInput, glyphs,
    root,
};

mod diff;
mod github_thread;
mod history;
mod history_actions;
mod icons;
mod integration;
mod project;
pub(crate) use history_actions::HistoryForm;
mod stashes;
mod tags;
mod worktrees;

const PAGE: &str = "#ffffff";
const RAIL: &str = "#f6f8f8";
const HOVER: &str = "#ebefef";
const SELECTED: &str = "#e0f0ec";
pub(crate) const INK: &str = "#1d292e";
pub(crate) const MUTED: &str = "#526269";
pub(crate) const ACCENT: &str = "#11665d";
pub(crate) const RULE: &str = "#dbe4e2";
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
    c.layer_01 = color(PAGE);
    c.bg_button_neutral = color(HOVER);
    c.bg_contrast = color(ACCENT);
    c.text_faint = color(MUTED);
    c.border_muted = color(RULE);
    c.border_weak = color("#7b8d8b");
    c.border_focus = color(ACCENT);
    c.std_border = color(ACCENT);
    c.std_icon = color(ACCENT);
    c.surface_weak = color(SELECTED);
    kit.motion.control = rune::Spring::new(0.09, 0.0);
    kit.motion.overlay = rune::Spring::new(0.11, 0.0);
    kit.motion.disclosure = rune::Spring::new(0.14, 0.0);
    kit.radius.sm = 4.0;
    kit.radius.md = 5.0;
    kit.radius.lg = 6.0;
    kit.radius.xl = 8.0;
    kit.elevation.button_neutral = vec![];
    kit.elevation.button_contrast = vec![];
    kit.elevation = kit.elevation.with_input(vec![Shadow {
        spread: 1.0,
        inset: true,
        color: kit.c.border_weak,
        ..Shadow::default()
    }]);
    kit.ring = None;
    kit
}

pub(crate) fn button(title: impl Into<String>) -> Button {
    Button::new(title)
}

fn icon_button(glyph: &'static Icon, title: impl Into<String>) -> IconButton {
    IconButton::new(glyph)
        .variant(IconButtonVariant::Ghost)
        .help(title)
}

fn glyph(icon_asset: &'static Icon, ink: &str) -> El {
    icon(icon_asset, 16.0).color(color(ink)).a11y_hidden()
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
fn badge(title: &str, asset: Option<&'static Icon>) -> El {
    let mut chip = row()
        .h(21.0)
        .max_w(156.0)
        .px(6.0)
        .gap(4.0)
        .center_y()
        .radius(4.0)
        .fill(color(SELECTED))
        .help(title);
    if let Some(asset) = asset {
        chip = chip.child(glyph(asset, ACCENT));
    }
    chip.child(label(title, 12.0, 600.0, ACCENT).min_w(0.0).truncate())
}

fn brand_mark(size: f32) -> El {
    el().size(size, size)
        .center()
        .radius(6.0)
        .fill(color(ACCENT))
        .child(
            icon(&icons::BRANCH, size * 0.64)
                .color(color(PAGE))
                .a11y_hidden(),
        )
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
fn action_row() -> El {
    row().w_full().min_w(0.0).gap(8.0).center_y()
}

fn action_button(title: impl Into<String>) -> Button {
    button(title).variant(ButtonVariant::Contrast)
}

fn target_row(s: &Desk, target: ActionTarget, title: impl Into<String>, content: El) -> El {
    let title = title.into();
    let selected = s.action_target.as_ref() == Some(&target);
    let mut item = row()
        .w_full()
        .min_w(0.0)
        .px(8.0)
        .py(7.0)
        .center_y()
        .gap(8.0)
        .radius(5.0)
        .fill(if selected {
            color(SELECTED)
        } else {
            Color::TRANSPARENT
        })
        .hover(color(HOVER))
        .role("button")
        .label(title)
        .description(if selected {
            "Selected"
        } else {
            "Select to show actions below"
        })
        .disabled(s.busy)
        .focus_ring(2.0, 0.0, color(ACCENT))
        .focusable(!s.busy)
        .child(content);
    if !s.busy {
        item = item.on_press(move |s: &mut Desk| {
            s.action_target = (!selected).then(|| target.clone());
            s.branch_menu = None;
            s.tags.menu = None;
            s.branch_prompt = None;
        });
    }
    item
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
        .icon(&glyphs::FOLDER_OPEN)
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
        .h(32.0)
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
            .icon(&glyphs::ARROW_RIGHT)
            .variant(ButtonVariant::Contrast)
            .disabled(s.busy || s.path.text.trim().is_empty())
            .on_press(|s: &mut Desk| s.open_input())
            .build(k)
            .h(30.0)
            .w(90.0)
            .key("open-path"),
    );
    let mut panel = col()
        .w_full()
        .max_w(460.0)
        .padding(16.0)
        .gap(12.0)
        .radius(8.0)
        .border(1.0, color(RULE))
        .fill(color(PAGE))
        .child(
            row()
                .center_y()
                .gap(9.0)
                .child(brand_mark(28.0))
                .child(heading("Open repository", 18.0)),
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
                                .height(32.0)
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
        let mut recent = col().gap(1.0).child(label("Projects", 12.0, 650.0, MUTED));
        for path in &s.recent {
            let path = path.clone();
            let title = path.display().to_string();
            let mut item = rail_item(&title, &glyphs::FOLDER, false, s.busy).help(&title);
            if !s.busy {
                item = item.on_press(move |s: &mut Desk| s.open(path.clone()));
            }
            recent = recent.child(item);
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
        .padding(12.0)
        .center()
        .fill(color(RAIL))
        .child(panel.child(actions))
}

fn rail_item(title: &str, asset: &'static Icon, active: bool, disabled: bool) -> El {
    let ink = if active { ACCENT } else { INK };
    row()
        .h(25.0)
        .px(7.0)
        .gap(7.0)
        .center_y()
        .radius(4.0)
        .role("button")
        .label(title)
        .description(if active { "Current view" } else { "" })
        .disabled(disabled)
        .focusable(!disabled)
        .focus_ring(2.0, 0.0, color(ACCENT))
        .hover(color(if active { SELECTED } else { HOVER }))
        .fill(if active {
            color(SELECTED)
        } else {
            Color::TRANSPARENT
        })
        .child(glyph(asset, if active { ACCENT } else { MUTED }))
        .child(
            label(title, 13.0, if active { 650.0 } else { 500.0 }, ink)
                .min_w(0.0)
                .grow(1.0)
                .truncate()
                .a11y_hidden(),
        )
}

fn tab_icon(tab: Tab) -> &'static Icon {
    match tab {
        Tab::Home => &icons::OVERVIEW,
        Tab::Files => &glyphs::FOLDER,
        Tab::Changes => &icons::CHANGES,
        Tab::Diff(_) => &icons::DIFF,
        Tab::History => &icons::HISTORY,
        Tab::Branches => &icons::BRANCH,
        Tab::Stashes => &icons::STASH,
        Tab::GitHub => &icons::REMOTE,
        Tab::Tags => &icons::TAG,
        Tab::Worktrees => &icons::WORKTREES,
    }
}

fn sidebar(s: &Desk, k: &Kit) -> El {
    let snapshot = s.workspace.snapshot.as_ref();
    let bare = snapshot.is_some_and(|data| data.bare);
    let current = if bare && s.tab == Tab::Changes {
        Tab::History
    } else {
        s.tab
    };
    let mut rail = col().gap(1.0);
    if !s.managing_projects {
        let primary = [("Overview", Tab::Home), ("Files", Tab::Files)];
        let views = primary.into_iter().chain(s.tabs());
        for (index, (title, tab)) in views.enumerate() {
            if bare && matches!(tab, Tab::Changes | Tab::Stashes) {
                continue;
            }
            if index == primary.len() {
                rail = rail.child(el().h(3.0)).child(divider()).child(el().h(3.0));
            }
            let active = tab == current || matches!((tab, current), (Tab::Diff(_), Tab::Diff(_)));
            let mut item = rail_item(title, tab_icon(tab), active, s.busy)
                .key(format!("tab-{title}"))
                .help(title);
            if index >= primary.len() {
                item =
                    item.help_keys([super::PRIMARY_KEY, &(index - primary.len() + 1).to_string()]);
            }
            if matches!(tab, Tab::Changes)
                && let Some(count) = snapshot
                    .map(|data| data.changes.len())
                    .filter(|&count| count != 0)
            {
                item = item.description(if active {
                    format!("Current view, {count} changed files")
                } else {
                    format!("{count} changed files")
                });
                item = item.child(label(count.to_string(), 11.0, 600.0, MUTED).a11y_hidden());
            }
            if !s.busy {
                item = item.on_press(move |s: &mut Desk| s.select_tab(tab));
            }
            rail = rail.child(item);
        }
    }

    if !s.recent.is_empty() {
        rail = rail.child(el().h(5.0)).child(divider()).child(
            row().h(22.0).px(7.0).center_y().child(
                label("Projects", 12.0, 650.0, MUTED)
                    .role("heading")
                    .level(2),
            ),
        );
    }
    for (index, path) in s.recent.iter().enumerate() {
        let full_path = path.to_string_lossy();
        let name = path
            .file_name()
            .map_or_else(|| full_path.clone(), |n| n.to_string_lossy());
        let selected = if s.managing_projects {
            s.managed_project.as_ref() == Some(path)
        } else {
            s.workspace.selected.as_ref() == Some(path)
        };
        let project_path = path.clone();
        let mut project = rail_item(&name, &glyphs::FOLDER, selected, s.busy)
            .description(match (selected, s.managing_projects) {
                (true, true) => "Selected project",
                (true, false) => "Current repository",
                _ => "",
            })
            .help(full_path.as_ref())
            .key(format!("project-{index}"));
        if !s.busy {
            project = project.on_press(move |s: &mut Desk| {
                if s.managing_projects {
                    s.managed_project = Some(project_path.clone());
                } else {
                    s.open(project_path.clone());
                }
            });
        }
        rail = rail.child(project);
    }

    let mut project_actions = col().gap(4.0);
    if s.managing_projects
        && let Some(path) = &s.managed_project
        && let Some(index) = s.recent.iter().position(|entry| entry == path)
    {
        let mut controls = action_row().justify_end();
        for (key, control) in [
            (
                "move-project-up",
                icon_button(k.glyph.chevron_up, "Move selected project up")
                    .disabled(s.busy || index == 0)
                    .on_press(move |s: &mut Desk| s.move_project(index, true)),
            ),
            (
                "move-project-down",
                icon_button(k.glyph.chevron_down, "Move selected project down")
                    .disabled(s.busy || index + 1 == s.recent.len())
                    .on_press(move |s: &mut Desk| s.move_project(index, false)),
            ),
            (
                "remove-project",
                icon_button(k.glyph.close, "Remove selected project from list")
                    .disabled(s.busy)
                    .on_press(move |s: &mut Desk| s.remove_managed_project(index)),
            ),
        ] {
            controls = controls.child(control.control_size(ControlSize::Regular).build(k).key(key));
        }
        project_actions = project_actions.child(controls);
    }
    if !s.recent.is_empty() {
        project_actions = project_actions.child(
            button(if s.managing_projects {
                "Done managing projects"
            } else {
                "Manage projects"
            })
            .variant(ButtonVariant::Ghost)
            .disabled(s.busy)
            .on_press(Desk::toggle_project_management)
            .build(k)
            .h(29.0)
            .px(7.0)
            .justify_start()
            .key("manage-projects"),
        );
    }
    col()
        .w(190.0)
        .h_full()
        .padding(7.0)
        .gap(5.0)
        .fill(color(RAIL))
        .child(
            row()
                .h(35.0)
                .px(6.0)
                .gap(8.0)
                .center_y()
                .child(brand_mark(24.0))
                .child(label("GitDesk", 15.0, 700.0, INK)),
        )
        .child(scroll_list(rail))
        .child(divider())
        .child(project_actions)
        .child(
            button("Open repository")
                .icon(&glyphs::FOLDER_OPEN)
                .variant(ButtonVariant::Ghost)
                .disabled(s.busy)
                .on_press(Desk::show_opener)
                .build(k)
                .h(29.0)
                .px(7.0)
                .justify_start()
                .help("Open repository")
                .help_keys([super::PRIMARY_KEY, "O"])
                .key("change-repository"),
        )
}

fn github(s: &Desk, k: &Kit, actions: &mut Vec<El>) -> El {
    if let Some(thread) = &s.github_thread {
        return github_thread::view(s, thread, k, actions);
    }
    use crate::github::Section;

    let mut repository = row().gap(4.0);
    let mut assigned = row().gap(4.0);
    for section in Section::ALL {
        let active = section == s.github_section;
        let item = button(section.label())
            .variant(if active {
                ButtonVariant::Neutral
            } else {
                ButtonVariant::Ghost
            })
            .disabled(s.busy)
            .on_press(move |s: &mut Desk| s.select_github_section(section))
            .build(k)
            .description(if active { "Current section" } else { "" })
            .key(format!("github-{}", section.label()));
        match section {
            Section::AssignedPullRequests | Section::AssignedIssues => {
                assigned = assigned.child(item);
            }
            _ => repository = repository.child(item),
        }
    }

    let list = s.github_list();
    let mut rows = col().gap(0.0);
    for entry in list.data.iter().flatten() {
        let ident = entry.number.map_or_else(
            || {
                entry
                    .workflow_name
                    .clone()
                    .unwrap_or_else(|| "Workflow".into())
            },
            |number| format!("#{number}"),
        );
        let context = entry
            .repository
            .as_ref()
            .map(|r| r.name_with_owner.as_str())
            .or(entry.head_branch.as_deref());
        let mut copy = col()
            .gap(3.0)
            .min_w(0.0)
            .grow(1.0)
            .child(label(&entry.title, 14.0, 600.0, INK).wrap_anywhere());
        if let Some(context) = context {
            copy = copy.child(label(context, 12.0, 400.0, MUTED).truncate());
        }
        let mut item = row()
            .gap(8.0)
            .center_y()
            .grow(1.0)
            .min_w(0.0)
            .px(8.0)
            .py(9.0)
            .radius(5.0)
            .child(label(ident, 12.0, 500.0, MUTED).w(72.0).truncate())
            .child(copy);
        if let Some(status) = entry.status() {
            item = item.child(badge(&status, None));
        }
        let url = entry.url.clone();
        let details = entry.number.is_some();
        let item_key = match (s.github_section, entry.number) {
            (Section::PullRequests | Section::Issues, Some(number)) => {
                format!("github-details-{number}")
            }
            _ => format!("github-details-{url}"),
        };
        item = item
            .key(item_key)
            .role("button")
            .label(format!(
                "{} {}",
                if details {
                    "View details for"
                } else {
                    "Open on GitHub"
                },
                entry.title
            ))
            .focusable(!s.busy)
            .focus_ring(2.0, 0.0, color(ACCENT))
            .hover(color(HOVER));
        if !s.busy {
            let link = url.clone();
            item = item.on_press_tx(move |s: &mut Desk, tx| {
                if details {
                    s.open_github_thread(link.clone());
                } else {
                    open_github_url(s, tx, &link);
                }
            });
        }
        let mut line = row()
            .gap(4.0)
            .center_y()
            .key(format!("github-entry-{url}"))
            .child(item);
        if details {
            line = line.child(
                icon_button(&icons::EXTERNAL, "Open on GitHub")
                    .label(format!("Open {} on GitHub", entry.title))
                    .on_press_tx(move |s: &mut Desk, tx| open_github_url(s, tx, &url))
                    .build(k)
                    .key("github-external"),
            );
        }
        rows = rows.child(line).child(divider());
    }

    let title = row()
        .gap(8.0)
        .center_y()
        .child(heading(s.github_section.label(), 17.0).grow(1.0))
        .child(list.data.as_ref().map_or_else(el, |entries| {
            label(format!("{} shown", entries.len()), 12.0, 500.0, MUTED)
        }));
    let mut body = col()
        .grow(1.0)
        .min_h(0.0)
        .min_w(0.0)
        .gap(8.0)
        .child(heading("GitHub", 23.0))
        .child(col().gap(4.0).child(repository).child(assigned))
        .child(divider())
        .child(title);
    if let Some(status) = github_status(k, list, "Loading GitHub...", s.busy, actions) {
        body = body.child(status);
    } else if list.data.as_ref().is_some_and(Vec::is_empty) {
        body = body.child(label(s.github_section.empty(), 14.0, 400.0, MUTED));
    }
    body.child(scroll_list(rows).key(format!("github-list-{}", s.github_section as usize)))
}

fn github_status<T: Send + 'static>(
    k: &Kit,
    state: &super::GitHubRead<T>,
    loading: &str,
    busy: bool,
    actions: &mut Vec<El>,
) -> Option<El> {
    let mut status = col()
        .gap(6.0)
        .px(10.0)
        .py(8.0)
        .radius(5.0)
        .fill(color(RAIL))
        .border(1.0, color(RULE));
    if state.loading {
        let message = if state.data.is_some() {
            "Refreshing..."
        } else {
            loading
        };
        status = status.child(label(message, 13.0, 500.0, MUTED));
    } else if let Some(error) = &state.error {
        status = status.child(
            label(error, 13.0, 400.0, INK)
                .max_lines(4)
                .wrap_anywhere()
                .selectable(true),
        );
        actions.push(
            action_row().justify_end().child(
                button("Retry")
                    .disabled(busy)
                    .on_press(|s: &mut Desk| s.show_github(true))
                    .build(k)
                    .key("github-retry"),
            ),
        );
    } else {
        return None;
    }
    Some(status)
}

fn open_github_url(s: &mut Desk, tx: &mut rune::Tx, url: &str) {
    if let Err(error) = tx.open_url(url) {
        s.workspace.notice = error.to_string();
    }
}

fn open_on_github(k: &Kit, url: String) -> El {
    button("Open on GitHub")
        .icon(&icons::EXTERNAL)
        .variant(ButtonVariant::Ghost)
        .on_press_tx(move |s: &mut Desk, tx| open_github_url(s, tx, &url))
        .build(k)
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

fn changes(s: &Desk, data: &Snapshot, k: &Kit, layers: &mut Vec<El>, actions: &mut Vec<El>) -> El {
    let mut selection_actions = action_row().justify_end();
    let mut files = col().gap(8.0);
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
        selection_actions = selection_actions.child(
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
            .key(format!("{action}-selected")),
        );
        let mut group = col()
            .clip_rounded(5.0)
            .border(1.0, color(RULE))
            .border_layout()
            .child(
                row()
                    .h(34.0)
                    .px(8.0)
                    .center_y()
                    .gap(7.0)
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
                    .child(label(name, 13.0, 650.0, INK).role("heading").level(2))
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
                    )),
            );
        if section.is_empty() {
            let hint = if staged {
                "No changes staged."
            } else {
                "Working tree is clean."
            };
            group = group.child(divider()).child(
                col()
                    .px(10.0)
                    .py(8.0)
                    .child(label(hint, 13.0, 400.0, MUTED)),
            );
        }
        for c in section {
            let kind = change_name(c, staged);
            let ink = match kind {
                "Conflict" | "Deleted" => REMOVED,
                "Added" => ADDED,
                _ => MUTED,
            };
            let checked = selection.contains(&c.path);
            let path = c.path.clone();
            group = group.child(divider()).child(
                row()
                    .h(31.0)
                    .px(8.0)
                    .center_y()
                    .gap(7.0)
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
                                action.to_lowercase()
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
                            .key(format!("select-{action}-{}", c.path.to_string_lossy())),
                    )
                    .child(glyph(&glyphs::FILE, ink))
                    .child(
                        label(c.path.to_string_lossy(), 13.0, 400.0, INK)
                            .grow(1.0)
                            .min_w(0.0)
                            .help(c.path.to_string_lossy())
                            .truncate_middle(),
                    )
                    .child(label(kind, 12.0, 500.0, ink).w(67.0)),
            );
        }
        files = files.child(group);
    }
    actions.push(selection_actions);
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
    .icon(k.glyph.check)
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
    if !selected.is_empty() {
        actions.push(label(selected.join(" · "), 12.0, 500.0, ACCENT));
    }
    actions.push(action_row().child(input).child(more).child(commit));
    scroll_list(files)
}

fn commit_menu(s: &Desk, data: &Snapshot, k: &Kit, layers: &mut Vec<El>) -> El {
    let options = s.commit_options;
    let trigger = icon_button(&icons::MORE, "Commit options")
        .variant(IconButtonVariant::Neutral)
        .expanded(s.commit_menu_open)
        .disabled(s.busy)
        .on_press(|s: &mut Desk| s.commit_menu_open = !s.commit_menu_open)
        .build(k)
        .h(32.0)
        .w(32.0)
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

fn diff_controls(
    s: &Desk,
    bare: bool,
    mode: DiffMode,
    k: &Kit,
    layers: &mut Vec<El>,
    actions: &mut Vec<El>,
) -> El {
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
        actions.push(
            action_row()
                .child(
                    button("Back to History")
                        .disabled(s.busy)
                        .on_press(|s: &mut Desk| s.select_tab(Tab::History))
                        .build(k)
                        .key("commit-back-to-history"),
                )
                .child(el().grow(1.0))
                .child(history_actions::menu(s, bare, k, layers)),
        );
        return controls.child(
            action_row()
                .child(label(&commit.short_id, 13.0, 600.0, ACCENT))
                .child(
                    label(&commit.title, 14.0, 500.0, INK)
                        .grow(1.0)
                        .min_w(0.0)
                        .truncate(),
                ),
        );
    }
    if mode != DiffMode::Compare {
        return controls;
    }
    let comparison = &s.comparison;
    let mut pickers = action_row();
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
            .placement(Placement::TopStart)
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
                s.patch = Default::default();
            })
            .build(k, layers);
        pickers = pickers.child(picker);
    }
    actions.push(
        pickers.child(el().grow(1.0)).child(
            action_button("Compare")
                .disabled(s.busy || comparison.selected.iter().any(Option::is_none))
                .on_press(|s: &mut Desk| s.compare_branches())
                .build(k)
                .key("run-branch-comparison"),
        ),
    );
    controls
}

fn detail(s: &Desk, data: &Snapshot, k: &Kit, layers: &mut Vec<El>, actions: &mut Vec<El>) -> El {
    if let Some(plan) = &s.integration {
        return integration::preview(s, data, plan, k, actions);
    }
    if let Some(form) = &s.history_form {
        return history_actions::form(s, data, form, k, actions);
    }
    let mut body = col().gap(4.0);
    match s.tab {
        Tab::Home => project::home(s, data, k, actions),
        Tab::Files => project::files(s, k, actions),
        Tab::Worktrees => worktrees::view(s, data, k, layers, actions),
        Tab::Tags => tags::view(s, data, k, layers, actions),
        Tab::GitHub => github(s, k, actions),
        Tab::Stashes => stashes::view(s, data, k, actions),
        Tab::Changes if !data.bare => changes(s, data, k, layers, actions),
        Tab::Branches => {
            if let Some(prompt) = &s.branch_prompt {
                let (message, action) = match prompt {
                    BranchPrompt::Rename(branch) => (format!("Rename {branch}"), "Rename"),
                    BranchPrompt::CreateFrom(branch) => {
                        (format!("Create branch from {branch}"), "Create")
                    }
                };
                actions.push(label(message, 13.0, 600.0, INK).truncate());
                actions.push(
                    action_row()
                        .child(
                            TextInput::new(&s.branch_prompt_name)
                                .height(32.0)
                                .label("Branch name")
                                .placeholder("Branch name")
                                .on_edit(|s: &mut Desk| &mut s.branch_prompt_name)
                                .on_submit(|s: &mut Desk, _| s.submit_branch_prompt())
                                .disabled(s.busy)
                                .build(k)
                                .grow(1.0)
                                .min_w(0.0)
                                .key("branch-prompt-name"),
                        )
                        .child(
                            button("Cancel")
                                .disabled(s.busy)
                                .on_press(|s: &mut Desk| s.branch_prompt = None)
                                .build(k)
                                .key("cancel-branch-action"),
                        )
                        .child(
                            action_button(action)
                                .disabled(s.busy || s.branch_prompt_name.text.trim().is_empty())
                                .on_press(Desk::submit_branch_prompt)
                                .build(k)
                                .key("confirm-branch-action"),
                        ),
                );
            } else {
                if let Some(ActionTarget::Branch(branch, remote)) = &s.action_target
                    && if *remote {
                        data.remote_branches.contains(branch)
                            && !data.bare
                            && data.has_head
                            && data.operation.is_none()
                    } else {
                        data.branches.contains(branch)
                    }
                {
                    actions.push(
                        action_row()
                            .child(
                                label(branch, 13.0, 600.0, INK)
                                    .grow(1.0)
                                    .min_w(0.0)
                                    .truncate(),
                            )
                            .child(branch_menu(s, data, branch, *remote, k, layers)),
                    );
                }
                if data.has_head {
                    actions.push(
                        action_row()
                            .child(
                                TextInput::new(&s.branch_name)
                                    .height(32.0)
                                    .label("New branch name")
                                    .placeholder("New branch name")
                                    .on_edit(|s: &mut Desk| &mut s.branch_name)
                                    .on_submit(|s: &mut Desk, _| s.create_branch())
                                    .disabled(s.busy)
                                    .build(k)
                                    .grow(1.0)
                                    .min_w(0.0)
                                    .key("new-branch-name"),
                            )
                            .child(
                                action_button("Create branch")
                                    .disabled(s.busy || s.branch_name.text.trim().is_empty())
                                    .on_press(Desk::create_branch)
                                    .build(k)
                                    .key("create-branch"),
                            ),
                    );
                }
            }
            body = body.child(heading("Local branches", 16.0));
            if s.branch_pr_loading {
                body = body.child(label("Loading pull requests...", 12.0, 400.0, MUTED));
            } else if s.branch_pr_error {
                body = body.child(label(
                    "Pull requests unavailable. Check GitHub CLI authentication.",
                    12.0,
                    400.0,
                    MUTED,
                ));
            }
            for branch in &data.branches {
                let current = branch == &data.branch;
                let mut line = row()
                    .h(32.0)
                    .gap(8.0)
                    .center_y()
                    .child(glyph(&icons::BRANCH, MUTED))
                    .child(
                        label(branch, 13.0, 500.0, INK)
                            .grow(1.0)
                            .min_w(0.0)
                            .truncate(),
                    );
                if current {
                    line = line.child(badge("Current", None));
                }
                for pr in s
                    .branch_prs
                    .iter()
                    .filter(|pr| !pr.is_cross_repository && pr.head_ref_name == *branch)
                {
                    let url = pr.url.clone();
                    let title = if pr.is_draft {
                        format!("PR #{} Draft", pr.number)
                    } else {
                        format!("PR #{}", pr.number)
                    };
                    line = line.child(
                        button(title)
                            .on_press_tx(move |s: &mut Desk, tx| {
                                if let Err(error) = tx.open_url(&url) {
                                    s.workspace.notice = error.to_string();
                                }
                            })
                            .build(k),
                    );
                }
                body = body
                    .child(
                        target_row(s, ActionTarget::Branch(branch.clone(), false), branch, line)
                            .key(format!("branch-row-refs/heads/{branch}")),
                    )
                    .child(divider());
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
                    let line = row()
                        .center_y()
                        .gap(8.0)
                        .center_y()
                        .child(glyph(&icons::REMOTE, MUTED))
                        .child(
                            label(branch, 14.0, 500.0, INK)
                                .grow(1.0)
                                .min_w(0.0)
                                .truncate(),
                        );
                    let line = if !data.bare && data.has_head && data.operation.is_none() {
                        target_row(s, ActionTarget::Branch(branch.clone(), true), branch, line)
                            .key(format!("branch-row-refs/remotes/{branch}"))
                    } else {
                        line.px(8.0).py(7.0)
                    };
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
                .child(diff_controls(s, data.bare, mode, k, layers, actions))
                .child(diff::view(s, k, empty, actions))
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
        menu = menu.separator().item(
            MenuItem::new("Delete branch…")
                .on_select(move |s: &mut Desk| s.act(Action::DeleteBranch(name.clone()))),
        );
    }
    menu.build(k, layers)
}

fn repository_header(s: &Desk) -> El {
    let path = s.workspace.selected.as_deref();
    let title = path
        .and_then(std::path::Path::file_name)
        .map_or_else(|| "Repository".into(), |name| name.to_string_lossy());
    let mut identity = row()
        .gap(7.0)
        .center_y()
        .child(label(title, 14.0, 700.0, INK).min_w(0.0).truncate());
    if let Some(data) = &s.workspace.snapshot {
        identity = identity.child(badge(&data.branch, Some(&icons::BRANCH)));
    }
    let mut metadata = col().gap(1.0).grow(1.0).min_w(0.0).child(identity);
    if let Some(path) = path {
        metadata = metadata.child(
            label(path.display().to_string(), 12.0, 400.0, MUTED)
                .truncate_middle()
                .selectable(true),
        );
    }
    row().center_y().px(12.0).py(6.0).child(metadata)
}

fn repository_actions(s: &Desk, k: &Kit, layers: &mut Vec<El>) -> El {
    let repository_command = |asset: &'static Icon, action: Action| {
        button(action.label())
            .variant(ButtonVariant::Ghost)
            .icon(asset)
            .disabled(s.busy)
            .on_press(move |s: &mut Desk| s.act(action.clone()))
            .build(k)
            .px(7.0)
            .h(28.0)
    };
    let mut toolbar = row().center_y().gap(2.0);
    if let Some(data) = &s.workspace.snapshot {
        toolbar = toolbar.child(repository_command(&icons::FETCH, Action::Fetch));
        let mut remote = Menu::new("git-remote-menu")
            .trigger(
                button("Remote")
                    .variant(ButtonVariant::Ghost)
                    .icon(k.glyph.chevron_down)
                    .expanded(s.remote_menu)
                    .disabled(s.busy)
                    .on_press(|s: &mut Desk| s.remote_menu = !s.remote_menu)
                    .build(k)
                    .px(7.0)
                    .h(28.0)
                    .key("git-remote-actions"),
            )
            .open(s.remote_menu)
            .on_close(|s: &mut Desk| s.remote_menu = false)
            .placement(Placement::TopEnd);
        if !data.bare && data.operation.is_none() {
            remote = remote.item(
                MenuItem::new("Pull...")
                    .icon(&icons::PULL)
                    .on_select(|s: &mut Desk| s.act(Action::Pull)),
            );
        }
        toolbar = toolbar
            .child(
                remote
                    .item(
                        MenuItem::new("Push...")
                            .icon(&icons::PUSH)
                            .on_select(|s: &mut Desk| s.act(Action::Push)),
                    )
                    .build(k, layers),
            )
            .child(el().w(1.0).h(17.0).fill(color(RULE)));
    }
    let refresh = icon_button(&icons::REFRESH, "Refresh")
        .control_size(ControlSize::Large)
        .disabled(s.busy)
        .on_press(Desk::refresh)
        .build(k)
        .help("Refresh")
        .help_keys(["F5"])
        .key("refresh");
    let open_menu = Menu::new("open-external-menu")
        .trigger(
            button("Open in")
                .variant(ButtonVariant::Ghost)
                .icon(&icons::EXTERNAL)
                .expanded(s.open_menu)
                .disabled(s.busy || s.workspace.selected.is_none())
                .on_press(|s: &mut Desk| s.open_menu = !s.open_menu)
                .build(k)
                .px(7.0)
                .h(28.0)
                .key("open-external"),
        )
        .open(s.open_menu)
        .on_close(|s: &mut Desk| s.open_menu = false)
        .placement(Placement::TopEnd)
        .item(
            MenuItem::new("File manager")
                .icon(&glyphs::FOLDER)
                .on_select(|s: &mut Desk| s.open_external(ExternalTarget::FileManager)),
        )
        .item(
            MenuItem::new("Terminal")
                .icon(&icons::TERMINAL)
                .on_select(|s: &mut Desk| s.open_external(ExternalTarget::Terminal)),
        )
        .item(
            MenuItem::new("Visual Studio Code")
                .icon(&glyphs::FILE_CODE)
                .on_select(|s: &mut Desk| s.open_external(ExternalTarget::Editor)),
        )
        .build(k, layers);
    toolbar
        .w_full()
        .justify_end()
        .child(refresh)
        .child(open_menu)
}

pub fn view(s: &Desk, _: &mut Cx<Desk>) -> El {
    let k = light_kit();
    if s.opening {
        return opener(s, &k);
    }
    let w = &s.workspace;
    let mut layers = Vec::new();
    let mut actions = Vec::new();
    let mut recovery_actions = Vec::new();
    let mut main = col().grow(1.0).min_h(0.0).min_w(0.0).padding(10.0).gap(8.0);
    if let Some(data) = &w.snapshot {
        if let Some(op) = data.operation {
            main = main.child(integration::recovery(
                s,
                data,
                op,
                &k,
                &mut recovery_actions,
            ));
        }
        main = main.child(detail(s, data, &k, &mut layers, &mut actions));
    } else {
        let hint = "Repository could not be read.";
        if s.tab == Tab::GitHub {
            main = main.child(github(s, &k, &mut actions));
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
                    label(&w.notice, 12.0, 500.0, MUTED)
                        .wrap_anywhere()
                        .selectable(true),
                ),
        );
    }
    let mut footer = col()
        .key("workspace-actions")
        .role("group")
        .label("Workspace actions")
        .w_full()
        .fill(color(RAIL))
        .child(divider());
    if !actions.is_empty() || !recovery_actions.is_empty() {
        let flow = col()
            .px(10.0)
            .py(7.0)
            .gap(6.0)
            .children(actions)
            .children(recovery_actions);
        footer = footer.child(flow).child(divider());
    }
    footer = footer.child(repository_actions(s, &k, &mut layers).px(10.0).py(3.0));
    let body = row()
        .w_full()
        .h_full()
        .gap(0.0)
        .fill(color(RAIL))
        .child(sidebar(s, &k))
        .child(el().w(1.0).h_full().fill(color(RULE)))
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .h_full()
                .fill(color(PAGE))
                .child(repository_header(s))
                .child(divider())
                .child(main)
                .child(footer),
        );
    if let Some((repo, action)) = &s.confirmation
        && let Some(message) = action.confirmation()
    {
        Dialog::new("confirm-git-action", action.label())
            .description(message)
            .open(true)
            .click_outside(false)
            .fit()
            .on_close(|s: &mut Desk| s.confirmation = None)
            .child(
                col()
                    .px(16.0)
                    .pb(16.0)
                    .gap(12.0)
                    .child(label(repo.display().to_string(), 12.0, 400.0, MUTED).truncate_middle())
                    .child(
                        row()
                            .gap(8.0)
                            .justify_end()
                            .child(
                                button("Cancel")
                                    .on_press(|s: &mut Desk| s.confirmation = None)
                                    .build(&k)
                                    .key("cancel-git-action")
                                    .autofocus(),
                            )
                            .child(
                                button(action.label())
                                    .variant(ButtonVariant::Danger)
                                    .on_press(Desk::confirm_action)
                                    .build(&k)
                                    .key("execute-git-action"),
                            ),
                    ),
            )
            .build(&k, &mut layers);
    }
    root(body, layers)
}
