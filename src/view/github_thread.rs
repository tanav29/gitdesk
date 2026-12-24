use super::{
    ACCENT, Desk, INK, MUTED, action_button, action_row, button, diff, divider, github_status,
    label, open_on_github, scroll_list,
};
use crate::{GitHubThread, github::Section};
use rune::{El, col, el, row};
use rune_kit::{ButtonVariant, Kit, TextArea};

pub(super) fn view(s: &Desk, thread: &GitHubThread, k: &Kit, actions: &mut Vec<El>) -> El {
    let mut panel = col().grow(1.0).min_h(0.0).gap(8.0).child(
        label(
            format!("#{}  {}", thread.number, thread.title),
            17.0,
            600.0,
            INK,
        )
        .max_lines(2)
        .wrap_anywhere(),
    );
    if matches!(
        s.github_section,
        Section::PullRequests | Section::AssignedPullRequests
    ) {
        let mut tabs = row().gap(8.0);
        for (show_diff, title) in [(false, "Conversation"), (true, "Files changed")] {
            tabs = tabs.child(
                button(title)
                    .variant(if thread.show_diff == show_diff {
                        ButtonVariant::Contrast
                    } else {
                        ButtonVariant::Ghost
                    })
                    .disabled(s.busy)
                    .on_press(move |s: &mut Desk| s.show_github_diff(show_diff))
                    .build(k)
                    .key(title),
            );
        }
        panel = panel.child(tabs);
    }
    panel = panel.child(divider());
    if let Some(status) = if thread.show_diff {
        github_status(
            k,
            &thread.patch,
            "Loading changed files...",
            s.busy,
            actions,
        )
    } else {
        github_status(
            k,
            &thread.conversation,
            "Loading conversation...",
            s.busy,
            actions,
        )
    } {
        panel = panel.child(status);
    }
    let mut controls = action_row()
        .child(
            button(format!(
                "Back to {}",
                s.github_section.label().to_lowercase()
            ))
            .disabled(s.busy)
            .on_press(Desk::close_github_thread)
            .build(k)
            .key("github-back"),
        )
        .child(el().grow(1.0))
        .child(open_on_github(k, thread.url.clone()));
    let content = if thread.show_diff {
        let changed_files = if let Some(patch) = &thread.patch.data {
            diff::contents(
                patch,
                thread.diff_pages,
                k,
                "No changed files.",
                actions,
                |s| {
                    if let Some(thread) = &mut s.github_thread {
                        thread.diff_pages += 1;
                    }
                },
            )
        } else {
            scroll_list(col())
        };
        changed_files.key("github-changed-files")
    } else {
        actions.push(label("Add a comment", 13.0, 500.0, INK));
        actions.push(
            TextArea::new(&thread.draft)
                .label("Add a comment")
                .width(None)
                .rows(3)
                .wrap_anywhere()
                .disabled(s.busy)
                .on_edit(|s: &mut Desk| &mut s.github_thread.as_mut().unwrap().draft)
                .build(k)
                .key("github-comment-body"),
        );
        controls = controls.child(
            action_button("Post comment")
                .disabled(s.busy || thread.draft.text.trim().is_empty())
                .on_press(Desk::post_github_comment)
                .build(k)
                .key("github-post-comment"),
        );
        conversation(thread)
    };
    actions.push(controls);
    panel.child(content)
}

fn conversation(thread: &GitHubThread) -> El {
    let mut messages = col().gap(8.0);
    if let Some(conversation) = &thread.conversation.data {
        messages = messages.child(message(
            conversation.author.as_ref(),
            if conversation.body.trim().is_empty() {
                "No description provided."
            } else {
                &conversation.body
            },
        ));
        if conversation.comments.is_empty() {
            messages = messages.child(label("No comments yet.", 13.0, 400.0, MUTED));
        }
        for comment in &conversation.comments {
            messages = messages
                .child(divider())
                .child(message(comment.author.as_ref(), &comment.body));
        }
    }
    scroll_list(messages).key("github-messages")
}

fn message(author: Option<&crate::github::Author>, body: &str) -> El {
    let author = author.map_or("Unknown author", |author| author.login.as_str());
    col()
        .gap(4.0)
        .child(label(author, 13.0, 600.0, ACCENT).wrap_anywhere())
        .child(
            label(body, 14.0, 400.0, INK)
                .wrap_anywhere()
                .selectable(true),
        )
}
