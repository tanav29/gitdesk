use crate::git::{REPO_ENV, Result};
use serde::Deserialize;
use std::{
    io::{self, ErrorKind, Write},
    path::Path,
    process::{Command, Output, Stdio},
};

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum Section {
    #[default]
    PullRequests,
    Issues,
    Runs,
    AssignedPullRequests,
    AssignedIssues,
}

impl Section {
    pub const ALL: [Self; 5] = [
        Self::PullRequests,
        Self::Issues,
        Self::Runs,
        Self::AssignedPullRequests,
        Self::AssignedIssues,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::PullRequests => "Pull requests",
            Self::Issues => "Issues",
            Self::Runs => "Actions",
            Self::AssignedPullRequests => "My pull requests",
            Self::AssignedIssues => "My issues",
        }
    }

    pub fn empty(self) -> &'static str {
        match self {
            Self::PullRequests => "No open pull requests.",
            Self::Issues => "No open issues.",
            Self::Runs => "No recent workflow runs.",
            Self::AssignedPullRequests => "No pull requests assigned to you.",
            Self::AssignedIssues => "No issues assigned to you.",
        }
    }

    fn query(self) -> (&'static str, &'static str) {
        match self {
            Self::PullRequests | Self::AssignedPullRequests => ("pr", "number,title,url,isDraft"),
            Self::Issues | Self::AssignedIssues => ("issue", "number,title,url"),
            Self::Runs => (
                "run",
                "displayTitle,url,workflowName,headBranch,status,conclusion",
            ),
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    #[serde(alias = "displayTitle")]
    pub title: String,
    pub url: String,
    pub number: Option<u64>,
    #[serde(default)]
    pub is_draft: bool,
    pub workflow_name: Option<String>,
    pub head_branch: Option<String>,
    pub status: Option<String>,
    pub conclusion: Option<String>,
    pub repository: Option<Repository>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Repository {
    pub name_with_owner: String,
}

impl Entry {
    pub fn status(&self) -> Option<String> {
        if self.is_draft {
            return Some("Draft".into());
        }
        self.conclusion
            .as_deref()
            .filter(|value| !value.is_empty())
            .or(self.status.as_deref())
            .map(|value| value.replace('_', " "))
    }
}

#[derive(Deserialize)]
pub struct Conversation {
    pub author: Option<Author>,
    pub body: String,
    pub comments: Vec<Comment>,
}

#[derive(Deserialize)]
pub struct Author {
    pub login: String,
}

#[derive(Deserialize)]
pub struct Comment {
    pub author: Option<Author>,
    pub body: String,
}

fn command(repo: &Path) -> Command {
    let mut gh = Command::new("gh");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        gh.creation_flags(0x08000000);
    }
    gh.current_dir(repo)
        .env("GH_PROMPT_DISABLED", "1")
        .env_remove("GH_FORCE_TTY")
        .env_remove("GH_REPO");
    for key in REPO_ENV {
        gh.env_remove(key);
    }
    gh
}

fn start_error(error: io::Error) -> String {
    if error.kind() == ErrorKind::NotFound {
        "Install GitHub CLI (gh) and add it to PATH to use this view.".into()
    } else {
        format!("Could not start GitHub CLI. {error}")
    }
}

fn stdout(output: Output) -> Result<Vec<u8>> {
    if !output.status.success() {
        let message = String::from_utf8_lossy(&output.stderr);
        let message = message.trim();
        return Err(if message.is_empty() {
            format!("GitHub CLI exited with {}.", output.status)
        } else {
            message.to_owned()
        });
    }
    Ok(output.stdout)
}

fn read(repo: &Path, args: &[&str]) -> Result<Vec<u8>> {
    stdout(command(repo).args(args).output().map_err(start_error)?)
}

pub fn list(repo: &Path, section: Section) -> Result<Vec<Entry>> {
    if matches!(
        section,
        Section::AssignedPullRequests | Section::AssignedIssues
    ) {
        let kind = if section == Section::AssignedPullRequests {
            "prs"
        } else {
            "issues"
        };
        return parse(&read(
            repo,
            &[
                "search",
                kind,
                "--assignee",
                "@me",
                "--state",
                "open",
                "--limit",
                "50",
                "--json",
                "number,title,url,repository",
            ],
        )?);
    }
    let (group, fields) = section.query();
    parse(&read(
        repo,
        &[group, "list", "--limit", "25", "--json", fields],
    )?)
}

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BranchPullRequest {
    pub number: u64,
    pub url: String,
    pub head_ref_name: String,
    pub is_cross_repository: bool,
    pub is_draft: bool,
}

pub fn branch_pull_requests(repo: &Path) -> Result<Vec<BranchPullRequest>> {
    let output = read(
        repo,
        &[
            "pr",
            "list",
            "--limit",
            "100",
            "--json",
            "number,url,headRefName,isCrossRepository,isDraft",
        ],
    )?;
    serde_json::from_slice(&output)
        .map_err(|error| format!("Could not read pull requests. {error}"))
}

pub fn conversation(repo: &Path, section: Section, url: &str) -> Result<Conversation> {
    let (group, _) = section.query();
    let output = read(
        repo,
        &[group, "view", "--json", "author,body,comments", "--", url],
    )?;
    serde_json::from_slice(&output)
        .map_err(|error| format!("Could not read the GitHub conversation. {error}"))
}

pub fn diff(repo: &Path, url: &str) -> Result<String> {
    read(repo, &["pr", "diff", "--color=never", "--", url])
        .map(|output| String::from_utf8_lossy(&output).into_owned())
}

pub fn comment(repo: &Path, section: Section, url: &str, body: &str) -> Result<()> {
    let (group, _) = section.query();
    let mut child = command(repo)
        .args([group, "comment", "--body-file", "-", "--", url])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(start_error)?;
    let written = child.stdin.take().unwrap().write_all(body.as_bytes());
    let output = child
        .wait_with_output()
        .map_err(|error| format!("Could not read the comment submission result. {error}"))?;
    stdout(output)?;
    written.map_err(|error| format!("Could not send the comment text. {error}"))
}

pub fn parse(output: &[u8]) -> Result<Vec<Entry>> {
    serde_json::from_slice(output)
        .map_err(|error| format!("Could not read GitHub results. {error}"))
}

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Stats {
    pub name_with_owner: String,
    pub stargazer_count: u64,
    pub fork_count: u64,
    pub description: Option<String>,
}
pub fn stats(repo: &Path) -> Result<Stats> {
    let bytes = read(
        repo,
        &[
            "repo",
            "view",
            "--json",
            "nameWithOwner,stargazerCount,forkCount,description",
        ],
    )?;
    serde_json::from_slice(&bytes).map_err(|e| format!("Could not read GitHub repository: {e}"))
}
#[cfg(test)]
mod personal_tests {
    use super::*;
    #[test]
    fn assigned_results_keep_the_repository_and_url() {
        let entries = parse(br#"[{"number":42,"title":"Fix it","url":"https://github.com/acme/repo/issues/42","repository":{"nameWithOwner":"acme/repo"}}]"#).unwrap();
        assert_eq!(
            entries[0].repository.as_ref().unwrap().name_with_owner,
            "acme/repo"
        );
        assert_eq!(entries[0].number, Some(42));
        assert_eq!(entries[0].url, "https://github.com/acme/repo/issues/42");
    }
}
