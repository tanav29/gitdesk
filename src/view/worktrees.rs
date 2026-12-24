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

pub(super) fn view(s: &Desk, data: &Snapshot, k: &Kit, layers: &mut Vec<El>) -> El {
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
    let mut body = col()
        .gap(8.0)
        .child(heading("Worktrees", 20.0))
        .child(modes);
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
    body = body.child(
        fields.child(
            button("Add worktree")
                .icon(&icons::PLUS)
                .variant(ButtonVariant::Contrast)
                .help("Create a folder beside the main repository")
                .disabled(s.busy || !branch_ready || add_action(form).is_none())
                .on_press(add_worktree)
                .build(k)
                .h(30.0)
                .key("add-worktree"),
        ),
    );
    if form.mode != WorktreeMode::Existing && form.start.as_deref() == Some(CUSTOM_REVISION) {
        body = body.child(
            TextInput::new(&form.revision)
                .width(None)
                .height(30.0)
                .label("Starting revision")
                .placeholder("Commit, tag, or revision")
                .on_edit(|s: &mut Desk| &mut s.worktrees.revision)
                .on_submit(|s: &mut Desk, _| add_worktree(s))
                .disabled(s.busy)
                .build(k)
                .key("worktree-revision")
                .autofocus(),
        );
    }
    body = body.child(divider());
    if let Some(path) = &form.removing {
        return col().gap(8.0).child(heading("Remove worktree", 20.0)).child(label(format!("Remove {} and its directory, including ignored files? Git will check for uncommitted changes.", path.display()), 14.0, 500.0, INK).wrap_anywhere())
            .child(row().gap(8.0).child(command(k, "Remove worktree", Action::RemoveWorktree(path.clone()), s.busy))
            .child(button("Cancel").disabled(s.busy).on_press(|s: &mut Desk| s.worktrees.removing = None).build(k)));
    }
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
        body = body.child(title).child(
            label(tree.path.display().to_string(), 13.0, 400.0, MUTED)
                .wrap_anywhere()
                .selectable(true),
        );
        for (status, reason) in [("Locked", &tree.locked), ("Missing", &tree.prunable)] {
            if let Some(reason) = reason {
                body = body.child(
                    label(format!("{status} {reason}").trim(), 12.0, 500.0, MUTED).wrap_anywhere(),
                );
            }
        }
        let mut controls = row().gap(6.0);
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
                        .on_press(move |s: &mut Desk| s.worktrees.removing = Some(path.clone()))
                        .build(k),
                );
            }
        }
        body = body.child(controls).child(divider());
    }
    scroll_list(body)
}
