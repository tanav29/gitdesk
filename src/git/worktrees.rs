use super::*;

#[derive(Clone, Default)]
pub struct Worktree {
    pub path: PathBuf,
    pub branch: Option<String>,
    pub head: String,
    pub bare: bool,
    pub main: bool,
    pub current: bool,
    pub locked: Option<String>,
    pub prunable: Option<String>,
}

#[derive(Clone, Copy, Default, PartialEq)]
pub enum WorktreeMode {
    #[default]
    NewBranch,
    Existing,
    Detached,
}

pub(super) fn list(repo: &Path) -> Result<Vec<Worktree>> {
    let bytes = git(
        repo,
        &[
            "worktree".as_ref(),
            "list".as_ref(),
            "--porcelain".as_ref(),
            "-z".as_ref(),
        ],
    )?;
    let current = repo.canonicalize().map_err(|e| e.to_string())?;
    let mut trees = Vec::new();
    for field in bytes.split(|&b| b == 0).filter(|f| !f.is_empty()) {
        if let Some(path) = field.strip_prefix(b"worktree ") {
            let path = PathBuf::from(file_name(path)?);
            trees.push(Worktree {
                current: path.canonicalize().as_ref().ok() == Some(&current),
                path,
                main: trees.is_empty(),
                ..Default::default()
            });
            continue;
        }
        let tree = trees.last_mut().ok_or("Incomplete Git worktree record.")?;
        let field = String::from_utf8_lossy(field);
        let (key, value) = field.split_once(' ').unwrap_or((&field, ""));
        match key {
            "HEAD" => tree.head = value.to_owned(),
            "branch" => tree.branch = Some(value.trim_start_matches("refs/heads/").to_owned()),
            "bare" => tree.bare = true,
            "locked" => tree.locked = Some(value.to_owned()),
            "prunable" => tree.prunable = Some(value.to_owned()),
            _ => {}
        }
    }
    Ok(trees)
}

pub(super) fn add(repo: &Path, mode: WorktreeMode, branch: &str, start: &str) -> Result<()> {
    let mut args: Vec<&OsStr> = vec!["worktree".as_ref(), "add".as_ref()];
    let new_branch;
    let (target, folder) = if mode == WorktreeMode::Existing {
        output(
            repo,
            &["show-ref", "--verify", &format!("refs/heads/{branch}")],
        )?;
        (branch.to_owned(), branch.replace('/', "-"))
    } else {
        let start = if start.is_empty() { "HEAD" } else { start };
        let target = output(
            repo,
            &[
                "rev-parse",
                "--verify",
                "--end-of-options",
                &format!("{start}^{{commit}}"),
            ],
        )?;
        let folder = if mode == WorktreeMode::Detached {
            args.push("--detach".as_ref());
            format!("detached-{}", target.chars().take(8).collect::<String>())
        } else {
            new_branch = output(repo, &["check-ref-format", "--branch", branch])?;
            args.extend([OsStr::new("-b"), new_branch.as_ref()]);
            new_branch.replace('/', "-")
        };
        (target, folder)
    };

    let mut components = Path::new(&folder).components();
    if !matches!(components.next(), Some(std::path::Component::Normal(_)))
        || components.next().is_some()
    {
        return Err(format!("Invalid worktree folder name: {folder}"));
    }
    let main = list(repo)?
        .into_iter()
        .find(|tree| tree.main)
        .ok_or("Could not find the main worktree.")?;
    let parent = main
        .path
        .parent()
        .ok_or("The main repository has no parent folder.")?;
    let path = parent.join(folder);
    // Reserve the destination so simultaneous requests cannot reuse the same folder.
    std::fs::create_dir(&path)
        .map_err(|error| format!("Could not create {}: {error}", path.display()))?;

    args.extend(["--".as_ref(), path.as_os_str(), target.as_ref()]);
    if let Err(error) = git(repo, &args) {
        // Git may already have cleaned up. Remove only an empty reservation.
        let _ = std::fs::remove_dir(&path);
        return Err(error);
    }
    Ok(())
}

pub(super) fn manage(repo: &Path, command: &str, path: &Path) -> Result<()> {
    let tree = list(repo)?
        .into_iter()
        .find(|t| t.path == path)
        .ok_or("This worktree is no longer registered.")?;
    if tree.main || (command == "remove" && tree.current) {
        return Err("Select a different linked worktree.".into());
    }
    git(
        repo,
        &[
            "worktree".as_ref(),
            command.as_ref(),
            "--".as_ref(),
            path.as_os_str(),
        ],
    )
    .map(drop)
}
