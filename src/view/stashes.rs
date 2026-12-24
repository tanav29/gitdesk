use super::{
    ActionTarget, Desk, INK, MUTED, action_button, action_row, command, divider, label,
    scroll_list, target_row,
};
use crate::git::{Action, Change, Snapshot};
use rune::{El, col, el, row};
use rune_kit::{Checkbox, Kit, TextInput};

pub(super) fn view(s: &Desk, data: &Snapshot, k: &Kit, actions: &mut Vec<El>) -> El {
    let include_untracked = s.stash.include_untracked;
    let can_stash = data.has_head
        && !data.changes.iter().any(Change::conflict)
        && data
            .changes
            .iter()
            .any(|change| include_untracked || change.index != b'?');
    let create = action_button("Stash changes")
        .disabled(s.busy || !can_stash)
        .on_press(|s: &mut Desk| {
            s.act(Action::Stash(
                s.stash.message.text.clone(),
                s.stash.include_untracked,
            ));
        })
        .build(k)
        .h(32.0)
        .key("create-stash");
    let message = TextInput::new(&s.stash.message)
        .height(32.0)
        .label("Stash message")
        .placeholder("Stash message (optional)")
        .disabled(s.busy || !data.has_head)
        .on_edit(|s: &mut Desk| &mut s.stash.message)
        .build(k)
        .grow(1.0)
        .min_w(0.0)
        .key("stash-message");
    let include = Checkbox::new(include_untracked)
        .label("Include untracked files")
        .disabled(s.busy || !data.has_head)
        .on_toggle(|s: &mut Desk| s.stash.include_untracked = !s.stash.include_untracked)
        .build(k)
        .key("stash-include-untracked");
    let mut list = col()
        .gap(4.0)
        .child(label("Saved stashes", 17.0, 650.0, INK));
    if !data.has_head {
        list = list.child(label(
            "Make an initial commit before stashing changes.",
            13.0,
            400.0,
            MUTED,
        ));
    } else if data.changes.iter().any(Change::conflict) {
        list = list.child(label(
            "Resolve conflicts before stashing changes.",
            13.0,
            400.0,
            MUTED,
        ));
    }
    if data.stashes.is_empty() {
        list = list.child(label("No stashes yet.", 14.0, 400.0, MUTED));
    }
    for stash in &data.stashes {
        list = list
            .child(
                target_row(
                    s,
                    ActionTarget::Stash(stash.reference.clone(), stash.id.clone()),
                    format!("{} {}", stash.reference, stash.description),
                    row()
                        .gap(8.0)
                        .center_y()
                        .min_w(0.0)
                        .grow(1.0)
                        .child(
                            label(&stash.reference, 12.0, 500.0, MUTED)
                                .w(86.0)
                                .truncate(),
                        )
                        .child(
                            label(&stash.description, 14.0, 500.0, INK)
                                .grow(1.0)
                                .min_w(0.0)
                                .truncate(),
                        ),
                )
                .key(format!("stash-row-{}", stash.reference)),
            )
            .child(divider());

        if s.action_target.as_ref()
            == Some(&ActionTarget::Stash(
                stash.reference.clone(),
                stash.id.clone(),
            ))
        {
            let action = |pop| Action::RestoreStash {
                stash: stash.clone(),
                pop,
                restore_index: s.stash.restore_index,
            };
            actions.push(
                action_row()
                    .child(label(&stash.reference, 13.0, 600.0, INK))
                    .child(el().grow(1.0))
                    .child(
                        Checkbox::new(s.stash.restore_index)
                            .label("Restore staged state")
                            .disabled(s.busy)
                            .on_toggle(|s: &mut Desk| {
                                s.stash.restore_index = !s.stash.restore_index
                            })
                            .build(k)
                            .key("stash-restore-index"),
                    )
                    .child(
                        command(k, "Apply", action(false), s.busy)
                            .help("Apply changes and keep the stash")
                            .key(format!("apply-{}", stash.reference)),
                    )
                    .child(
                        command(k, "Pop", action(true), s.busy)
                            .help("Apply changes and remove the stash on success")
                            .key(format!("pop-{}", stash.reference)),
                    ),
            );
        }
    }
    actions.push(action_row().child(include));
    actions.push(action_row().child(message).child(create));
    scroll_list(list)
}
