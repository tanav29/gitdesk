mod git;
mod github;
mod project;
mod readme;
#[cfg(test)]
mod tests;
mod view;

use git::{Action, CommitOptions, Snapshot};
use rune::time::Instant;
use rune::{AppSpec, Chord, KeyEvent, Latest, TextEdit, Tx};
use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

const PRIMARY_KEY: &str = if cfg!(target_os = "macos") {
    "⌘"
} else {
    "Ctrl"
};

const LOCAL_TTL: Duration = Duration::from_secs(5);
const GITHUB_TTL: Duration = Duration::from_secs(60);

struct Cached<T> {
    value: T,
    loaded: Instant,
}

impl<T> Cached<T> {
    fn new(value: T) -> Self {
        Self {
            value,
            loaded: Instant::now(),
        }
    }

    fn fresh(&self, ttl: Duration) -> bool {
        self.loaded.elapsed() < ttl
    }
}

const MIN_WINDOW_SIZE: (f32, f32) = (740.0, 460.0);

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum DiffMode {
    WorkingTree,
    Staged,
    Compare,
    Commit,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Tab {
    Home,
    Files,
    Changes,
    Diff(DiffMode),
    History,
    Branches,
    Stashes,
    GitHub,
    Tags,
    Worktrees,
}

#[derive(Clone, PartialEq, Eq, Hash)]
enum DiffRequest {
    WorkingTree(bool),
    Commit(String),
    Compare(String, String),
}

#[derive(Default)]
struct Workspace {
    selected: Option<PathBuf>,
    snapshot: Option<Arc<Snapshot>>,
    notice: String,
}

#[derive(Default)]
struct TagForm {
    name: TextEdit,
    target: TextEdit,
    message: TextEdit,
    publishing: Option<git::Tag>,
    menu: Option<String>,
    remote: Option<String>,
    remote_picker: bool,
}

#[derive(Default)]
struct WorktreeForm {
    branch: TextEdit,
    existing: Option<String>,
    picker: bool,
    start: Option<String>,
    start_picker: bool,
    revision: TextEdit,
    mode: git::WorktreeMode,
}

struct StashForm {
    message: TextEdit,
    include_untracked: bool,
    restore_index: bool,
}

impl Default for StashForm {
    fn default() -> Self {
        Self {
            message: TextEdit::new(""),
            include_untracked: false,
            restore_index: true,
        }
    }
}

#[derive(Default)]
struct BranchComparison {
    branches: Vec<String>,
    selected: [Option<String>; 2],
    picker: Option<usize>,
    compared: bool,
}

#[derive(Clone)]
enum BranchPrompt {
    Rename(String),
    CreateFrom(String),
}

#[derive(Clone, PartialEq, Eq)]
enum ActionTarget {
    Branch(String, bool),
    Tag(String),
    Stash(String, String),
    Worktree(PathBuf),
}

struct GitHubRead<T: Send + 'static> {
    data: Option<T>,
    error: Option<String>,
    checked: Option<Instant>,
    loading: bool,
    task: Latest<git::Result<T>>,
}

impl<T: Send + 'static> Default for GitHubRead<T> {
    fn default() -> Self {
        Self {
            data: None,
            error: None,
            checked: None,
            loading: false,
            task: Latest::default(),
        }
    }
}

impl<T: Send + 'static> GitHubRead<T> {
    fn load(&mut self, force: bool, job: impl FnOnce() -> git::Result<T> + Send + 'static) {
        if self.loading || (!force && self.checked.is_some_and(|t| t.elapsed() < GITHUB_TTL)) {
            return;
        }
        self.loading = true;
        self.error = None;
        self.task.request((), move |()| job());
    }

    fn poll(&mut self) -> bool {
        let Some(result) = self.task.take() else {
            return false;
        };
        self.loading = false;
        self.checked = Some(Instant::now());
        match result {
            Ok(data) => self.data = Some(data),
            Err(error) => self.error = Some(error),
        }
        true
    }

    fn set_waker(&mut self, waker: &rune::Waker) {
        self.task.set_waker(waker.clone());
    }
}

type GitHubLists = [GitHubRead<Vec<github::Entry>>; github::Section::ALL.len()];

struct GitHubThread {
    number: u64,
    title: String,
    url: String,
    conversation: GitHubRead<github::Conversation>,
    draft: TextEdit,
    show_diff: bool,
    patch: GitHubRead<String>,
    diff_pages: usize,
}

enum Update {
    Opened(git::Result<(PathBuf, Snapshot)>),
    ReadmeLink(git::Result<project::LinkPreview>),
    Folder(git::Result<Vec<project::Entry>>),
    File(git::Result<(PathBuf, project::Highlighted)>),
    GitHubComment(git::Result<()>),
    Repository {
        path: PathBuf,
        snapshot: git::Result<Snapshot>,
        outcome: git::Result<String>,
        completed: Option<Action>,
    },
    IntegrationPreview(git::Result<git::Integration>),
    TaggedCommit(git::Result<git::Commit>),
    Diff(DiffRequest, git::Result<String>),
    ComparisonBranches(git::Result<Vec<String>>),
}

#[derive(Clone, Copy)]
enum ExternalTarget {
    FileManager,
    Terminal,
    Editor,
}

impl ExternalTarget {
    fn label(self) -> &'static str {
        match self {
            Self::FileManager => "file manager",
            Self::Terminal => "terminal",
            Self::Editor => "VS Code",
        }
    }
}

fn launch_external(path: &Path, target: ExternalTarget) -> std::io::Result<()> {
    use std::process::Command;
    #[cfg(target_os = "windows")]
    let mut command = match target {
        ExternalTarget::FileManager => {
            let mut c = Command::new("explorer.exe");
            c.arg(path);
            c
        }
        ExternalTarget::Terminal => {
            let mut c = Command::new("cmd.exe");
            c.args(["/c", "start", "", "cmd.exe"]);
            c.current_dir(path);
            c
        }
        ExternalTarget::Editor => {
            let mut c = Command::new("code.cmd");
            c.arg(path);
            c
        }
    };
    #[cfg(target_os = "macos")]
    let mut command = match target {
        ExternalTarget::FileManager => {
            let mut c = Command::new("open");
            c.arg(path);
            c
        }
        ExternalTarget::Terminal => {
            let mut c = Command::new("open");
            c.args(["-a", "Terminal"]).arg(path);
            c
        }
        ExternalTarget::Editor => {
            let mut c = Command::new("open");
            c.args(["-a", "Visual Studio Code"]).arg(path);
            c
        }
    };
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    let mut command = match target {
        ExternalTarget::FileManager => {
            let mut c = Command::new("xdg-open");
            c.arg(path);
            c
        }
        ExternalTarget::Terminal => {
            let mut c = Command::new("x-terminal-emulator");
            c.current_dir(path);
            c
        }
        ExternalTarget::Editor => {
            let mut c = Command::new("code");
            c.arg(path);
            c
        }
    };
    command.spawn().map(|_| ())
}

struct Desk {
    workspace: Workspace,
    snapshots: HashMap<PathBuf, Cached<Arc<Snapshot>>>,
    diffs: HashMap<DiffRequest, Cached<Arc<str>>>,
    active_diff: Option<DiffRequest>,
    folder_loaded: Option<Instant>,
    readme_loaded: Option<Instant>,
    comparison_loaded: Option<Instant>,
    stats_cache: HashMap<PathBuf, Cached<git::Result<github::Stats>>>,
    branch_pr_cache: HashMap<PathBuf, Cached<git::Result<Vec<github::BranchPullRequest>>>>,
    recent: Vec<PathBuf>,
    managing_projects: bool,
    managed_project: Option<PathBuf>,
    github_stats: Option<github::Stats>,
    stats_task: Latest<(PathBuf, git::Result<github::Stats>)>,
    branch_prs: Vec<github::BranchPullRequest>,
    branch_pr_error: bool,
    branch_pr_loading: bool,
    branch_pr_task: Latest<(PathBuf, git::Result<Vec<github::BranchPullRequest>>)>,
    readme: readme::Readme,
    folder: PathBuf,
    file_search: TextEdit,
    files: Vec<project::Entry>,
    selected_file: Option<PathBuf>,
    file_lines: project::Highlighted,
    tab: Tab,
    draft: TextEdit,
    drafts: HashMap<PathBuf, String>,
    commit_options: CommitOptions,
    commit_menu_open: bool,
    selected_changes: [HashSet<OsString>; 2],
    patch: Arc<str>,
    diff_pages: usize,
    selected_commit: Option<git::Commit>,
    history_form: Option<view::HistoryForm>,
    history_menu: bool,
    integration: Option<git::Integration>,
    comparison: BranchComparison,
    opening: bool,
    path: TextEdit,
    branch_name: TextEdit,
    action_target: Option<ActionTarget>,
    branch_menu: Option<String>,
    branch_prompt: Option<BranchPrompt>,
    branch_prompt_name: TextEdit,
    tags: TagForm,
    worktrees: WorktreeForm,
    stash: StashForm,
    github_section: github::Section,
    github_lists: GitHubLists,
    github_lists_by_repo: HashMap<PathBuf, GitHubLists>,
    github_thread: Option<GitHubThread>,
    last_github_thread: Option<GitHubThread>,
    github_waker: rune::Waker,
    open_menu: bool,
    remote_menu: bool,
    confirmation: Option<(PathBuf, Action)>,
    task: Latest<Update>,
    busy: bool,
}

impl Desk {
    fn new(initial: Option<PathBuf>) -> Self {
        let mut desk = Self {
            workspace: Workspace::default(),
            snapshots: HashMap::new(),
            diffs: HashMap::new(),
            active_diff: None,
            folder_loaded: None,
            readme_loaded: None,
            comparison_loaded: None,
            stats_cache: HashMap::new(),
            branch_pr_cache: HashMap::new(),
            recent: project::load_recent(),
            managing_projects: false,
            managed_project: None,
            github_stats: None,
            stats_task: Latest::default(),
            branch_prs: Vec::new(),
            branch_pr_error: false,
            branch_pr_loading: false,
            branch_pr_task: Latest::default(),
            readme: readme::Readme::default(),
            folder: PathBuf::new(),
            file_search: TextEdit::new(""),
            files: Vec::new(),
            selected_file: None,
            file_lines: Vec::new(),
            opening: true,
            path: TextEdit::new(""),
            branch_name: TextEdit::new(""),
            action_target: None,
            branch_menu: None,
            branch_prompt: None,
            branch_prompt_name: TextEdit::new(""),
            tags: TagForm::default(),
            worktrees: WorktreeForm::default(),
            stash: StashForm::default(),
            github_section: github::Section::default(),
            github_lists: Default::default(),
            github_lists_by_repo: HashMap::new(),
            github_thread: None,
            last_github_thread: None,
            github_waker: Arc::new(|| {}),
            open_menu: false,
            remote_menu: false,
            tab: Tab::Changes,
            draft: TextEdit::new(""),
            drafts: HashMap::new(),
            commit_options: CommitOptions::default(),
            commit_menu_open: false,
            selected_changes: Default::default(),
            patch: Arc::default(),
            diff_pages: 1,
            selected_commit: None,
            history_form: None,
            history_menu: false,
            integration: None,
            comparison: BranchComparison::default(),
            confirmation: None,
            task: Latest::default(),
            busy: false,
        };
        if let Some(root) = initial {
            desk.open(root);
        }
        desk
    }

    fn start(&mut self, message: &str, job: impl FnOnce() -> Update + Send + 'static) {
        if self.busy {
            return;
        }
        self.busy = true;
        self.commit_menu_open = false;
        self.remote_menu = false;
        self.branch_menu = None;
        self.history_menu = false;
        self.workspace.notice = message.to_owned();
        self.task.request((), move |()| job());
    }

    fn open(&mut self, path: PathBuf) {
        if self.busy {
            return;
        }
        if let Some(cached) = self
            .snapshots
            .get(&path)
            .filter(|data| data.fresh(LOCAL_TTL))
        {
            self.finish_open(path, Arc::clone(&cached.value));
            return;
        }
        self.path = TextEdit::new(path.to_string_lossy());
        self.start("Opening repository…", move || {
            Update::Opened(
                git::repository_path(&path)
                    .and_then(|root| git::snapshot(&root).map(|snapshot| (root, snapshot))),
            )
        });
    }

    fn open_input(&mut self) {
        let path = self.path.text.trim().trim_matches('"');
        if !path.is_empty() {
            self.open(PathBuf::from(path));
        }
    }

    fn save_projects(&mut self) {
        if let Err(error) = project::save_recent(&self.recent) {
            self.workspace.notice = error;
        }
    }

    fn move_project(&mut self, index: usize, up: bool) {
        let target = if up {
            index.checked_sub(1)
        } else {
            (index + 1 < self.recent.len()).then_some(index + 1)
        };
        if let Some(target) = target {
            self.recent.swap(index, target);
            self.save_projects();
        }
    }

    fn load_readme(&mut self, refresh: bool) {
        if !refresh && self.readme_loaded.is_some_and(|t| t.elapsed() < LOCAL_TTL) {
            return;
        }
        if self
            .workspace
            .snapshot
            .as_ref()
            .is_some_and(|data| data.bare)
        {
            return;
        }
        if let Some(root) = self.workspace.selected.clone() {
            self.readme.load(root, refresh);
        }
    }

    fn open_readme_link(&mut self, url: &str, tx: &mut Tx) {
        if readme::web_url(url).is_some()
            || url
                .split_once(':')
                .is_some_and(|(scheme, _)| scheme.eq_ignore_ascii_case("mailto"))
        {
            if let Err(error) = tx.open_url(url) {
                self.workspace.notice = error.to_string();
            }
            return;
        }
        let Ok(Some(doc)) = &self.readme.document else {
            return;
        };
        let file = readme::relative_path(&doc.path, url);
        if url.starts_with('#') || file.as_deref() == Some(doc.path.as_path()) {
            match readme::fragment(url) {
                Some(fragment) if !fragment.is_empty() && fragment != "top" => {
                    if let Some(key) = doc
                        .markdown
                        .as_ref()
                        .and_then(|md| md.anchors.get(&fragment))
                    {
                        tx.scroll_key_to(key, 12.0);
                    } else {
                        self.workspace.notice = format!("README heading not found: {fragment}");
                    }
                    return;
                }
                _ => {
                    tx.scroll_to_instant(readme::SCROLL_KEY, 0.0, 0.0);
                    return;
                }
            }
        }
        if let Some(file) = file {
            self.open_readme_file(file);
        } else {
            self.workspace.notice = "This README link could not be opened.".into();
        }
    }

    fn open_readme_file(&mut self, file: PathBuf) {
        let Some(root) = self.workspace.selected.clone() else {
            return;
        };
        self.start("Opening README file…", move || {
            Update::ReadmeLink(project::link_preview(&root, file))
        });
    }

    fn open_folder(&mut self, folder: PathBuf) {
        let Some(root) = self.workspace.selected.clone() else {
            return;
        };
        self.folder = folder.clone();
        self.folder_loaded = None;
        self.file_search = TextEdit::new("");
        self.start("Reading folder?", move || {
            Update::Folder(project::entries(&root, &folder))
        });
    }

    fn search_files(&mut self) {
        let Some(root) = self.workspace.selected.clone() else {
            return;
        };
        let query = self.file_search.text.trim().to_owned();
        self.folder = PathBuf::new();
        self.folder_loaded = None;
        self.start("Searching project?", move || {
            Update::Folder(project::search(&root, &query))
        });
    }

    fn open_file(&mut self, file: PathBuf) {
        let Some(root) = self.workspace.selected.clone() else {
            return;
        };
        self.selected_file = Some(file.clone());
        self.file_lines.clear();
        self.start("Reading file?", move || {
            Update::File(project::read_text(&root, &file).map(|content| {
                let lines = project::highlight(&file, &content);
                (file, lines)
            }))
        });
    }

    fn github_list(&self) -> &GitHubRead<Vec<github::Entry>> {
        &self.github_lists[self.github_section as usize]
    }

    fn select_github_section(&mut self, section: github::Section) {
        self.close_github_thread();
        self.github_section = section;
        self.show_github(false);
    }

    fn show_github(&mut self, force: bool) {
        let Some(repo) = self.workspace.selected.clone() else {
            return;
        };
        let section = self.github_section;
        if let Some(thread) = &mut self.github_thread {
            let url = thread.url.clone();
            if thread.show_diff {
                thread.patch.load(force, move || github::diff(&repo, &url));
            } else {
                thread
                    .conversation
                    .load(force, move || github::conversation(&repo, section, &url));
            }
        } else {
            self.github_lists[section as usize].load(force, move || github::list(&repo, section));
        }
    }

    fn close_github_thread(&mut self) {
        if let Some(thread) = self.github_thread.take() {
            self.last_github_thread = Some(thread);
            self.workspace.notice.clear();
        }
    }

    fn open_github_thread(&mut self, url: String) {
        let Some(entry) = self
            .github_list()
            .data
            .iter()
            .flatten()
            .find(|entry| entry.url == url)
        else {
            return;
        };
        self.github_thread = if self
            .last_github_thread
            .as_ref()
            .is_some_and(|thread| thread.url == url)
        {
            self.last_github_thread.take()
        } else {
            let mut conversation = GitHubRead::default();
            conversation.set_waker(&self.github_waker);
            let mut patch = GitHubRead::default();
            patch.set_waker(&self.github_waker);
            Some(GitHubThread {
                number: entry.number.unwrap_or_default(),
                title: entry.title.clone(),
                url: entry.url.clone(),
                conversation,
                draft: TextEdit::new(""),
                show_diff: false,
                patch,
                diff_pages: 1,
            })
        };
        self.show_github(false);
    }

    fn show_github_diff(&mut self, show_diff: bool) {
        if let Some(thread) = &mut self.github_thread {
            thread.show_diff = show_diff;
            self.show_github(false);
        }
    }

    fn post_github_comment(&mut self) {
        let (Some(repo), Some(thread)) = (&self.workspace.selected, &self.github_thread) else {
            return;
        };
        if thread.draft.text.trim().is_empty() {
            return;
        }
        let (repo, url, body) = (repo.clone(), thread.url.clone(), thread.draft.text.clone());
        let section = self.github_section;
        self.start("Posting comment…", move || {
            Update::GitHubComment(github::comment(&repo, section, &url, &body))
        });
    }

    fn open_external(&mut self, target: ExternalTarget) {
        self.open_menu = false;
        let Some(path) = self.workspace.selected.as_deref() else {
            return;
        };
        self.workspace.notice = launch_external(path, target)
            .err()
            .map(|error| format!("Could not open {}: {error}", target.label()))
            .unwrap_or_default();
    }

    fn load_repo(&mut self, path: PathBuf, action: Option<Action>) {
        if action.is_some() {
            // Linked worktrees can share refs, tags and stashes.
            self.snapshots.clear();
            self.diffs.clear();
            self.active_diff = None;
            self.folder_loaded = None;
            self.readme_loaded = None;
            self.comparison_loaded = None;
        }
        let progress = action.as_ref().map_or("Reading repository…".into(), |a| {
            format!("Running {}…", a.label().to_lowercase())
        });
        self.start(&progress, move || {
            let outcome = action.as_ref().map_or_else(
                || Ok(String::new()),
                |a| a.apply(&path).map(|()| format!("{} complete.", a.label())),
            );
            let completed = action.filter(|_| outcome.is_ok());
            let snapshot = git::snapshot(&path);
            Update::Repository {
                path,
                snapshot,
                outcome,
                completed,
            }
        });
    }

    fn act(&mut self, action: Action) {
        if self.busy || self.opening || self.confirmation.is_some() {
            return;
        }
        if let Some(repo) = self.workspace.selected.clone() {
            if action.confirmation().is_some() {
                self.commit_menu_open = false;
                self.branch_menu = None;
                self.open_menu = false;
                self.remote_menu = false;
                self.confirmation = Some((repo, action));
            } else {
                self.load_repo(repo, Some(action));
            }
        }
    }

    fn confirm_action(&mut self) {
        if !self.busy
            && let Some((repo, action)) = self.confirmation.take()
            && self.workspace.selected.as_ref() == Some(&repo)
        {
            self.load_repo(repo, Some(action));
        }
    }

    fn create_branch(&mut self) {
        let name = self.branch_name.text.trim().to_owned();
        if !name.is_empty() {
            self.act(Action::CreateBranch(name));
        }
    }

    fn prompt_branch(&mut self, prompt: BranchPrompt) {
        self.branch_menu = None;
        self.branch_prompt_name = match &prompt {
            BranchPrompt::Rename(name) => TextEdit::new(name),
            _ => TextEdit::new(""),
        };
        self.branch_prompt = Some(prompt);
        self.workspace.notice.clear();
    }

    fn submit_branch_prompt(&mut self) {
        let name = self.branch_prompt_name.text.trim().to_owned();
        let action = match &self.branch_prompt {
            Some(BranchPrompt::Rename(old)) if !name.is_empty() => {
                Action::RenameBranch(old.clone(), name)
            }
            Some(BranchPrompt::CreateFrom(source)) if !name.is_empty() => {
                Action::CreateBranchFrom(name, source.clone())
            }
            _ => return,
        };
        self.act(action);
    }

    fn toggle_project_management(&mut self) {
        self.managing_projects = !self.managing_projects;
        self.managed_project = if self.managing_projects {
            self.workspace
                .selected
                .as_ref()
                .filter(|path| self.recent.contains(path))
                .or_else(|| self.recent.first())
                .cloned()
        } else {
            None
        };
    }

    fn remove_managed_project(&mut self, index: usize) {
        self.recent.remove(index);
        self.managed_project = self
            .recent
            .get(index)
            .or_else(|| self.recent.last())
            .cloned();
        if self.recent.is_empty() {
            self.managing_projects = false;
        }
        self.save_projects();
    }

    fn show_opener(&mut self) {
        self.managing_projects = false;
        self.managed_project = None;
        self.opening = true;
        self.workspace.notice.clear();
        self.path = TextEdit::new("");
    }

    fn refresh(&mut self) {
        if !self.busy {
            self.load_tab(true);
        }
    }

    fn tabs(&self) -> [(&'static str, Tab); 8] {
        let diff = if self.selected_commit.is_some() {
            DiffMode::Commit
        } else if self
            .workspace
            .snapshot
            .as_ref()
            .is_some_and(|data| data.bare)
        {
            DiffMode::Compare
        } else {
            DiffMode::WorkingTree
        };
        [
            ("Changes", Tab::Changes),
            ("Diff", Tab::Diff(diff)),
            ("History", Tab::History),
            ("Branches", Tab::Branches),
            ("Stashes", Tab::Stashes),
            ("GitHub", Tab::GitHub),
            ("Tags", Tab::Tags),
            ("Worktrees", Tab::Worktrees),
        ]
    }

    fn key(&mut self, event: &KeyEvent, tx: &mut Tx) -> bool {
        if self.busy {
            return false;
        }
        let pressed = |shortcut: &str| {
            Chord::parse(shortcut)
                .expect("valid application shortcut")
                .matches_tx(event, tx)
        };
        if self.opening {
            if self.workspace.selected.is_some() && pressed("escape") {
                self.opening = false;
                self.workspace.notice.clear();
                return true;
            }
            return false;
        }
        if self.confirmation.is_some() {
            if pressed("escape") {
                self.confirmation = None;
            }
            return true;
        }
        if pressed("escape") && self.integration.take().is_some() {
            return true;
        }
        if pressed("escape") && self.history_form.take().is_some() {
            return true;
        }
        if pressed("escape") && self.branch_prompt.is_some() {
            self.branch_prompt = None;
            return true;
        }
        if pressed("escape") && self.tags.publishing.take().is_some() {
            self.tags.remote_picker = false;
            return true;
        }
        if pressed("mod+o") {
            self.show_opener();
            return true;
        }
        if pressed("f5") {
            self.refresh();
            return true;
        }
        let bare = self
            .workspace
            .snapshot
            .as_ref()
            .is_some_and(|data| data.bare);
        for ((_, tab), shortcut) in self.tabs().into_iter().zip([
            "mod+1", "mod+2", "mod+3", "mod+4", "mod+5", "mod+6", "mod+7", "mod+8",
        ]) {
            if !(bare && matches!(tab, Tab::Changes | Tab::Stashes)) && pressed(shortcut) {
                self.select_tab(tab);
                return true;
            }
        }
        false
    }

    fn select_tab(&mut self, tab: Tab) {
        if self.busy {
            return;
        }
        if self.tab != tab {
            self.action_target = None;
            self.branch_menu = None;
        }
        self.history_form = None;
        self.integration = None;
        self.tags.publishing = None;
        self.tags.remote_picker = false;
        self.tags.menu = None;
        self.worktrees.picker = false;
        self.worktrees.start_picker = false;
        self.tab = tab;
        self.comparison.picker = None;
        self.load_tab(false);
    }

    fn load_tab(&mut self, force: bool) {
        let Some(repo) = self.workspace.selected.clone() else {
            return;
        };
        match self.tab {
            Tab::Home => {
                self.load_readme(force);
                self.load_stats(&repo, force);
                self.refresh_snapshot(repo, force);
            }
            Tab::Files => {
                if force || !self.folder_loaded.is_some_and(|t| t.elapsed() < LOCAL_TTL) {
                    if self.file_search.text.trim().is_empty() {
                        self.open_folder(self.folder.clone());
                    } else {
                        self.search_files();
                    }
                }
            }
            Tab::GitHub => self.show_github(force),
            Tab::Diff(DiffMode::Compare) if self.comparison.compared => {
                self.load_comparison(force);
            }
            Tab::Diff(DiffMode::Compare) => {
                if force
                    || !self
                        .comparison_loaded
                        .is_some_and(|t| t.elapsed() < LOCAL_TTL)
                {
                    self.start("Reading branches...", move || {
                        Update::ComparisonBranches(git::comparison_branches(&repo))
                    });
                }
            }
            Tab::Diff(DiffMode::Commit) => {
                if let Some(commit) = &self.selected_commit {
                    self.load_diff(DiffRequest::Commit(commit.id.clone()), force);
                }
            }
            Tab::Diff(mode) => {
                self.load_diff(DiffRequest::WorkingTree(mode == DiffMode::Staged), force)
            }
            _ => {
                if self.tab == Tab::Branches {
                    self.load_branch_prs(&repo, force);
                }
                self.refresh_snapshot(repo, force);
            }
        }
    }

    fn refresh_snapshot(&mut self, repo: PathBuf, force: bool) {
        if force
            || !self
                .snapshots
                .get(&repo)
                .is_some_and(|data| data.fresh(LOCAL_TTL))
        {
            // An explicit refresh also retires reads of mutable working-tree data.
            self.diffs
                .retain(|key, _| matches!(key, DiffRequest::Commit(_)));
            self.comparison_loaded = None;
            self.load_repo(repo, None);
        }
    }

    fn load_stats(&mut self, repo: &Path, force: bool) {
        if !self
            .workspace
            .snapshot
            .as_ref()
            .is_some_and(|data| !data.remotes.is_empty())
            || (!force
                && self
                    .stats_cache
                    .get(repo)
                    .is_some_and(|data| data.fresh(GITHUB_TTL)))
            || self.stats_task.is_pending()
        {
            return;
        }
        let repo = repo.to_owned();
        self.stats_task.request((), move |()| {
            let result = github::stats(&repo);
            (repo, result)
        });
    }

    fn load_branch_prs(&mut self, repo: &Path, force: bool) {
        if self.branch_pr_loading
            || !self
                .workspace
                .snapshot
                .as_ref()
                .is_some_and(|data| !data.remotes.is_empty())
            || (!force
                && self
                    .branch_pr_cache
                    .get(repo)
                    .is_some_and(|data| data.fresh(GITHUB_TTL)))
        {
            return;
        }
        self.branch_pr_error = false;
        self.branch_pr_loading = true;
        let repo = repo.to_owned();
        self.branch_pr_task.request((), move |()| {
            let result = github::branch_pull_requests(&repo);
            (repo, result)
        });
    }

    fn select_commit(&mut self, commit: git::Commit) {
        if !self.busy {
            self.selected_commit = Some(commit);
            self.select_tab(Tab::Diff(DiffMode::Commit));
        }
    }

    fn compare_branches(&mut self) {
        self.load_comparison(true);
    }

    fn load_comparison(&mut self, force: bool) {
        let [Some(base), Some(head)] = self.comparison.selected.clone() else {
            return;
        };
        self.comparison.compared = true;
        self.load_diff(DiffRequest::Compare(base, head), force);
    }

    fn load_diff(&mut self, request: DiffRequest, force: bool) {
        let Some(repo) = self.workspace.selected.clone() else {
            return;
        };
        if self.active_diff.as_ref() != Some(&request) {
            self.active_diff = Some(request.clone());
            self.patch = Arc::default();
            self.diff_pages = 1;
        }
        if let Some(cached) = self.diffs.get(&request) {
            self.patch = Arc::clone(&cached.value);
            if !force && cached.fresh(LOCAL_TTL) {
                return;
            }
        }
        self.diffs.retain(|_, data| data.fresh(LOCAL_TTL));
        self.start("Reading diff...", move || {
            let result = match &request {
                DiffRequest::WorkingTree(staged) => git::diff(&repo, *staged),
                DiffRequest::Commit(id) => git::commit_diff(&repo, id),
                DiffRequest::Compare(base, head) => git::compare_branches(&repo, base, head),
            };
            Update::Diff(request, result)
        });
    }

    fn swap_draft(&mut self, next: Option<&Path>) {
        if self.workspace.selected.as_deref() == next {
            return;
        }
        if let Some(previous) = &self.workspace.selected {
            self.drafts
                .insert(previous.clone(), self.draft.text.clone());
        }
        self.draft = TextEdit::new(next.and_then(|p| self.drafts.remove(p)).unwrap_or_default());
        self.selected_changes = Default::default();
        self.tab = Tab::Changes;
    }

    fn finish_open(&mut self, path: PathBuf, snapshot: Arc<Snapshot>) {
        self.managing_projects = false;
        self.managed_project = None;
        self.swap_draft(Some(&path));
        if self.workspace.selected.as_ref() != Some(&path) {
            let lists = self.github_lists_by_repo.remove(&path).unwrap_or_default();
            let previous = std::mem::replace(&mut self.github_lists, lists);
            if let Some(previous_path) = self.workspace.selected.clone()
                && previous
                    .iter()
                    .any(|list| list.loading || list.checked.is_some())
            {
                self.github_lists_by_repo.insert(previous_path, previous);
            }
            for list in &mut self.github_lists {
                list.set_waker(&self.github_waker);
            }
        }
        if !self.recent.contains(&path) {
            self.recent.push(path.clone());
            self.save_projects();
        }
        self.branch_pr_task.cancel();
        self.branch_pr_loading = false;
        self.branch_prs = self
            .branch_pr_cache
            .get(&path)
            .and_then(|data| data.value.as_ref().ok())
            .cloned()
            .unwrap_or_default();
        self.branch_pr_error = self
            .branch_pr_cache
            .get(&path)
            .is_some_and(|data| data.value.is_err());
        self.stats_task.cancel();
        self.github_stats = self
            .stats_cache
            .get(&path)
            .and_then(|data| data.value.as_ref().ok())
            .cloned();
        self.diffs.clear();
        self.active_diff = None;
        self.patch = Arc::default();
        self.readme_loaded = None;
        self.folder_loaded = None;
        self.comparison_loaded = None;
        self.readme.reset();
        self.folder = PathBuf::new();
        self.file_search = TextEdit::new("");
        self.files.clear();
        self.selected_file = None;
        self.file_lines.clear();
        self.workspace = Workspace {
            selected: Some(path.clone()),
            snapshot: Some(snapshot),
            notice: String::new(),
        };
        self.opening = false;
        self.selected_changes = Default::default();
        self.commit_options = CommitOptions::default();
        self.tags = TagForm::default();
        self.worktrees = WorktreeForm::default();
        self.stash = StashForm::default();
        self.branch_name = TextEdit::new("");
        self.action_target = None;
        self.branch_menu = None;
        self.branch_prompt = None;
        self.remote_menu = false;
        self.github_section = github::Section::default();
        self.github_thread = None;
        self.last_github_thread = None;
        self.comparison = BranchComparison::default();
        self.history_form = None;
        self.integration = None;
        self.selected_commit = None;
        self.tab = Tab::Home;
        self.load_readme(false);
        self.load_stats(&path, false);
    }

    fn poll(&mut self) -> bool {
        let mut github_changed = false;
        for list in &mut self.github_lists {
            github_changed |= list.poll();
        }
        for thread in self
            .github_thread
            .iter_mut()
            .chain(self.last_github_thread.iter_mut())
        {
            github_changed |= thread.conversation.poll();
            if thread.patch.poll() {
                thread.diff_pages = 1;
                github_changed = true;
            }
        }
        let branch_pr_changed = if let Some((path, result)) = self.branch_pr_task.take() {
            if self.workspace.selected.as_ref() == Some(&path) {
                self.branch_pr_loading = false;
                self.branch_pr_error = result.is_err();
                if let Ok(entries) = &result {
                    self.branch_prs = entries.clone();
                }
                self.branch_pr_cache.insert(path, Cached::new(result));
                true
            } else {
                false
            }
        } else {
            false
        };
        let readme_was_loading = self.readme.loading;
        let readme_changed = self.readme.poll();
        if readme_was_loading && !self.readme.loading {
            self.readme_loaded = Some(Instant::now());
        }
        let stats_changed = if let Some((path, result)) = self.stats_task.take() {
            if self.workspace.selected.as_ref() == Some(&path) {
                if let Ok(stats) = &result {
                    self.github_stats = Some(stats.clone());
                }
                self.stats_cache.insert(path, Cached::new(result));
                true
            } else {
                false
            }
        } else {
            false
        };
        let Some(update) = self.task.take() else {
            return stats_changed || readme_changed || branch_pr_changed || github_changed;
        };
        self.busy = false;
        match update {
            Update::Opened(result) => match result {
                Ok((path, snapshot)) => {
                    let snapshot = Arc::new(snapshot);
                    self.snapshots
                        .insert(path.clone(), Cached::new(Arc::clone(&snapshot)));
                    self.finish_open(path, snapshot);
                }
                Err(e) => {
                    self.opening = true;
                    self.workspace.notice = e;
                }
            },
            Update::ReadmeLink(result) => match result {
                Ok(preview) => {
                    self.tab = Tab::Files;
                    self.folder = preview.folder;
                    self.file_search = TextEdit::new("");
                    self.folder_loaded = Some(Instant::now());
                    self.files = preview.entries;
                    (self.selected_file, self.file_lines) = preview
                        .file
                        .map_or_else(Default::default, |(path, lines)| (Some(path), lines));
                    self.workspace.notice.clear();
                }
                Err(error) => self.workspace.notice = error,
            },
            Update::Folder(result) => match result {
                Ok(entries) => {
                    self.folder_loaded = Some(Instant::now());
                    self.files = entries;
                    self.workspace.notice.clear();
                }
                Err(error) => self.workspace.notice = error,
            },
            Update::File(result) => match result {
                Ok((path, lines)) => {
                    self.selected_file = Some(path);
                    self.file_lines = lines;
                    self.workspace.notice.clear();
                }
                Err(error) => self.workspace.notice = error,
            },
            Update::GitHubComment(result) => match result {
                Ok(()) => {
                    if let Some(thread) = &mut self.github_thread {
                        thread.draft = TextEdit::new("");
                        // A load started before posting can contain an older conversation.
                        thread.conversation.task.cancel();
                        thread.conversation.loading = false;
                        self.show_github(true);
                    }
                    self.workspace.notice = "Comment posted.".into();
                }
                Err(error) => self.workspace.notice = error,
            },
            Update::Repository {
                path,
                snapshot,
                outcome,
                completed,
            } => {
                self.swap_draft(Some(&path));
                self.workspace.selected = Some(path.clone());
                if matches!(completed, Some(Action::Commit(..))) {
                    self.draft = TextEdit::new("");
                    self.commit_options = CommitOptions::default();
                }
                if matches!(completed, Some(Action::Stash(..))) {
                    self.stash.message = TextEdit::new("");
                }
                if matches!(completed, Some(Action::AddWorktree { .. })) {
                    self.worktrees = WorktreeForm::default();
                }
                if matches!(completed, Some(Action::CreateBranch(..))) {
                    self.branch_name = TextEdit::new("");
                }
                match &completed {
                    Some(Action::CreateTag { .. }) => self.tags = TagForm::default(),
                    Some(Action::PushTag(..)) => self.tags.publishing = None,
                    _ => {}
                }
                if matches!(
                    completed,
                    Some(Action::RenameBranch(..) | Action::CreateBranchFrom(..))
                ) {
                    self.branch_prompt = None;
                }
                if matches!(completed, Some(Action::Integrate(_))) {
                    self.integration = None;
                }
                self.workspace.notice = outcome.unwrap_or_else(|e| e);
                self.workspace.snapshot = snapshot
                    .map(Arc::new)
                    .map_err(|e| self.workspace.notice.push_str(&format!(" {e}")))
                    .ok();
                self.snapshots.remove(&path);
                if let Some(snapshot) = &self.workspace.snapshot {
                    self.snapshots
                        .insert(path, Cached::new(Arc::clone(snapshot)));
                    if snapshot.operation.is_some()
                        && (self.integration.take().is_some() || self.history_form.is_some())
                    {
                        self.tab = Tab::Changes;
                    }
                    if !snapshot.has_head {
                        self.commit_options.amend = false;
                    }
                    let [working, staged] = &self.selected_changes;
                    let mut remaining = [HashSet::new(), HashSet::new()];
                    for change in &snapshot.changes {
                        if change.unstaged() && working.contains(&change.path) {
                            remaining[0].insert(change.path.clone());
                        }
                        if change.staged() && staged.contains(&change.path) {
                            remaining[1].insert(change.path.clone());
                        }
                    }
                    self.selected_changes = remaining;
                }
                if matches!(completed, Some(Action::History { .. }))
                    || self
                        .workspace
                        .snapshot
                        .as_ref()
                        .is_some_and(|d| d.operation.is_some())
                {
                    self.history_form = None;
                }
                if matches!(self.tab, Tab::Diff(_)) && self.history_form.is_none() {
                    self.tab = Tab::Changes;
                }
            }
            Update::TaggedCommit(result) => match result {
                Ok(commit) => self.select_commit(commit),
                Err(error) => self.workspace.notice = error,
            },
            Update::IntegrationPreview(result) => match result {
                Ok(plan) => {
                    self.integration = Some(plan);
                    self.workspace.notice.clear();
                }
                Err(error) => self.workspace.notice = error,
            },
            Update::Diff(request, result) => match result {
                Ok(patch) => {
                    let patch: Arc<str> = patch.into();
                    if self.patch != patch {
                        self.diff_pages = 1;
                    }
                    self.patch = Arc::clone(&patch);
                    self.diffs.insert(request, Cached::new(patch));
                    self.workspace.notice.clear();
                }
                Err(error) => self.workspace.notice = error,
            },
            Update::ComparisonBranches(result) => {
                self.workspace.notice.clear();
                let branches = result.unwrap_or_else(|error| {
                    self.workspace.notice = error;
                    Vec::new()
                });
                for choice in &mut self.comparison.selected {
                    if choice.as_ref().is_some_and(|name| !branches.contains(name)) {
                        *choice = None;
                    }
                }
                self.comparison_loaded = Some(Instant::now());
                self.comparison.branches = branches;
            }
        }
        true
    }
}

fn main() {
    if let Err(error) = rune::set_app_icon(include_bytes!("../assets/icon.png").as_slice()) {
        eprintln!("Could not load application icon: {error}");
    }
    rune::run(AppSpec {
        min_size: Some(MIN_WINDOW_SIZE),
        setup: Some(|s: &mut Desk, waker| {
            s.task.set_waker(waker.clone());
            s.stats_task.set_waker(waker.clone());
            s.branch_pr_task.set_waker(waker.clone());
            s.github_waker = waker.clone();
            for list in &mut s.github_lists {
                list.set_waker(&waker);
            }
            s.readme.set_waker(waker);
        }),
        poll: Some(|s: &mut Desk, _, _| s.poll()),
        on_key: Some(Desk::key),
        ..AppSpec::new(
            "GitDesk",
            (1000.0, 640.0),
            || Desk::new(rune::extra_args().first().map(PathBuf::from)),
            view::view,
        )
    });
}
