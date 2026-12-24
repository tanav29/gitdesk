use super::*;
use crate::git::WorktreeMode;

const CUSTOM_REVISION: &str = "Custom revision…";
const REMOTE_SUFFIX: &str = " (remote)";

fn add_action(form: &crate::WorktreeForm) -> Option<Action> {
    let branch = match form.mode {
        WorktreeMode::NewBranch => form.branch.text.trim(),
        WorktreeMode::Existing => form.existing.as_deref()?,
        WorktreeMode::Detached => "",
    };
    if form.mode == WorktreeMode::NewBranch && branch.is_empty() {
        return None;
    }
    let start = match (form.mode, form.start.as_deref()) {
        (WorktreeMode::Existing, _) | (_, None | Some("HEAD")) => String::new(),
        (_, Some(CUSTOM_REVISION)) => {
            let revision = form.revision.text.trim();
            if revision.is_empty() {
                return None;
            }
            revision.to_owned()
        }
        (_, Some(branch)) => match branch.strip_suffix(REMOTE_SUFFIX) {
            Some(remote) => format!("refs/remotes/{remote}"),
            None => format!("refs/heads/{branch}"),
        },
    };
    Some(Action::AddWorktree {
        mode: form.mode,
        branch: branch.into(),
        start,
    })
}

fn add_worktree(s: &mut Desk) {
    if !s.busy
        && let Some(action) = add_action(&s.worktrees)
    {
        s.act(action);
    }
}

pub(super) fn view(
    s: &Desk,
    data: &Snapshot,
    k: &Kit,
    layers: &mut Vec<El>,
    actions: &mut Vec<El>,
) -> El {
    let form = &s.worktrees;
    let mut modes = row().gap(4.0);
    for (name, mode) in [
        ("New branch", WorktreeMode::NewBranch),
        ("Existing branch", WorktreeMode::Existing),
        ("Detached", WorktreeMode::Detached),
    ] {
        modes = modes.child(
            button(name)
                .variant(if form.mode == mode {
                    ButtonVariant::Contrast
                } else {
                    ButtonVariant::Ghost
                })
                .on_press(move |s: &mut Desk| {
                    s.worktrees.mode = mode;
                    s.worktrees.picker = false;
                    s.worktrees.start_picker = false;
                })
                .disabled(s.busy)
                .build(k),
        );
    }
    let mut body = col().gap(4.0).child(heading("Worktrees", 20.0));
    let mut fields = row().gap(8.0).center_y();
    let mut branch_ready = true;
    if form.mode == WorktreeMode::NewBranch {
        let title = "New branch name";
        fields = fields.child(
            TextInput::new(&form.branch)
                .label(title)
                .placeholder(title)
                .height(30.0)
                .on_edit(|s: &mut Desk| &mut s.worktrees.branch)
                .on_submit(|s: &mut Desk, _| add_worktree(s))
                .disabled(s.busy)
                .build(k)
                .grow(1.0)
                .min_w(0.0)
                .key("worktree-branch")
                .autofocus(),
        );
    } else if form.mode == WorktreeMode::Existing {
        let branches: Vec<_> = data
            .branches
            .iter()
            .filter(|b| !data.worktrees.iter().any(|t| t.branch.as_ref() == Some(*b)))
            .cloned()
            .collect();
        let selected = form.existing.as_ref().filter(|b| branches.contains(b));
        branch_ready = selected.is_some();
        fields = fields.child(
            Select::new("worktree-existing", &branches)
                .current(selected.map(String::as_str))
                .placeholder(if branches.is_empty() {
                    "No available branches"
                } else {
                    "Choose local branch"
                })
                .label("Existing local branch")
                .appearance(SelectAppearance::Field)
                .placement(Placement::TopStart)
                .width(208.0)
                .disabled(s.busy || branches.is_empty())
                .open(form.picker)
                .on_toggle(|s: &mut Desk| s.worktrees.picker = true)
                .on_close(|s: &mut Desk| s.worktrees.picker = false)
                .on_choose(|s: &mut Desk, name, _| {
                    s.worktrees.existing = Some(name.into());
                    s.worktrees.picker = false;
                })
                .build(k, layers),
        );
    }
    if form.mode != WorktreeMode::Existing {
        let choices: Vec<_> = std::iter::once("HEAD".to_owned())
            .chain(data.branches.iter().cloned())
            .chain(
                data.remote_branches
                    .iter()
                    .map(|branch| format!("{branch}{REMOTE_SUFFIX}")),
            )
            .chain(std::iter::once(CUSTOM_REVISION.to_owned()))
            .collect();
        fields = fields
            .child(label("Start at", 12.0, 600.0, MUTED).a11y_hidden())
            .child(
                Select::new("worktree-start", &choices)
                    .current(Some(form.start.as_deref().unwrap_or("HEAD")))
                    .label("Start at")
                    .appearance(SelectAppearance::Field)
                    .placement(Placement::TopStart)
                    .width(174.0)
                    .disabled(s.busy)
                    .open(form.start_picker)
                    .on_toggle(|s: &mut Desk| s.worktrees.start_picker = true)
                    .on_close(|s: &mut Desk| s.worktrees.start_picker = false)
                    .on_choose(|s: &mut Desk, start, _| {
                        s.worktrees.start = Some(start.into());
                        s.worktrees.start_picker = false;
                    })
                    .build(k, layers),
            );
    }
    actions.push(modes);
    let custom_revision =
        form.mode != WorktreeMode::Existing && form.start.as_deref() == Some(CUSTOM_REVISION);
    if custom_revision {
        actions.push(fields);
        fields = action_row().child(
            TextInput::new(&form.revision)
                .height(30.0)
                .label("Starting revision")
                .placeholder("Revision")
                .on_edit(|s: &mut Desk| &mut s.worktrees.revision)
                .on_submit(|s: &mut Desk, _| add_worktree(s))
                .disabled(s.busy)
                .build(k)
                .grow(1.0)
                .min_w(0.0)
                .key("worktree-revision")
                .autofocus(),
        );
    }
    if form.mode != WorktreeMode::NewBranch && !custom_revision {
        fields = fields.child(el().grow(1.0));
    }
    actions.push(
        fields.child(
            action_button("Add worktree")
                .icon(&icons::PLUS)
                .help("Create a folder beside the main repository")
                .disabled(s.busy || !branch_ready || add_action(form).is_none())
                .on_press(add_worktree)
                .build(k)
                .key("add-worktree"),
        ),
    );
    for tree in &data.worktrees {
        let name = tree.branch.as_deref().unwrap_or(if tree.bare {
            "Bare repository"
        } else {
            "Detached HEAD"
        });
        let mut title = row()
            .gap(8.0)
            .center_y()
            .child(label(name, 15.0, 600.0, INK).min_w(0.0).truncate());
        if tree.current {
            title = title.child(badge("Current", None));
        }
        if tree.main {
            title = title.child(badge("Main worktree", None));
        }
        if !tree.head.is_empty() {
            title = title.child(label(
                tree.head.chars().take(8).collect::<String>(),
                12.0,
                400.0,
                MUTED,
            ));
        }
        let mut info = col().gap(3.0).grow(1.0).min_w(0.0).child(title).child(
            label(tree.path.display().to_string(), 13.0, 400.0, MUTED)
                .truncate_middle()
                .help(tree.path.display().to_string()),
        );
        for (status, reason) in [("Locked", &tree.locked), ("Missing", &tree.prunable)] {
            if let Some(reason) = reason {
                info = info.child(
                    label(format!("{status} {reason}").trim(), 12.0, 500.0, MUTED).wrap_anywhere(),
                );
            }
        }
        let target = ActionTarget::Worktree(tree.path.clone());
        let actionable = !tree.main || (!tree.current && tree.prunable.is_none());
        if actionable && s.action_target.as_ref() == Some(&target) {
            let mut controls = action_row().child(
                label(name, 13.0, 600.0, INK)
                    .grow(1.0)
                    .min_w(0.0)
                    .truncate(),
            );
            if !tree.current && tree.prunable.is_none() {
                let path = tree.path.clone();
                controls = controls.child(
                    button("Open")
                        .disabled(s.busy)
                        .on_press(move |s: &mut Desk| s.open(path.clone()))
                        .build(k),
                );
            }
            if !tree.main {
                let lock = tree.locked.is_none();
                controls = controls.child(command(
                    k,
                    if lock { "Lock" } else { "Unlock" },
                    Action::LockWorktree(tree.path.clone(), lock),
                    s.busy,
                ));
                if !tree.current {
                    let path = tree.path.clone();
                    controls = controls.child(
                        button("Remove…")
                            .disabled(s.busy || !lock)
                            .on_press(move |s: &mut Desk| {
                                s.act(Action::RemoveWorktree(path.clone()))
                            })
                            .build(k),
                    );
                }
            }
            actions.insert(0, controls);
        }
        let item = if actionable {
            target_row(s, target, name, info).key(format!("worktree-row-{}", tree.path.display()))
        } else {
            info.px(8.0).py(7.0)
        };
        body = body.child(item).child(divider());
    }
    scroll_list(body)
}
