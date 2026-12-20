use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
};
use syntect::{easy::HighlightLines, highlighting::ThemeSet, parsing::SyntaxSet};

const LIMIT: u64 = 512 * 1024;

#[cfg(not(test))]
fn config_path() -> Option<PathBuf> {
    #[cfg(windows)]
    let base = std::env::var_os("APPDATA").map(PathBuf::from);
    #[cfg(target_os = "macos")]
    let base =
        std::env::var_os("HOME").map(|p| PathBuf::from(p).join("Library/Application Support"));
    #[cfg(all(unix, not(target_os = "macos")))]
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|p| PathBuf::from(p).join(".config")));
    base.map(|p| p.join("gitdesk").join("projects.json"))
}

#[cfg(not(test))]
pub fn load_recent() -> Vec<PathBuf> {
    config_path()
        .and_then(|p| fs::read(p).ok())
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}
#[cfg(test)]
pub fn load_recent() -> Vec<PathBuf> {
    Vec::new()
}
#[cfg(test)]
pub fn save_recent(_: &[PathBuf]) -> Result<(), String> {
    Ok(())
}
#[cfg(not(test))]
pub fn save_recent(paths: &[PathBuf]) -> Result<(), String> {
    let path = config_path().ok_or("Could not locate the configuration directory")?;
    fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
    let bytes = serde_json::to_vec(paths).map_err(|e| e.to_string())?;
    fs::write(path, bytes).map_err(|e| format!("Could not save projects: {e}"))
}

#[derive(Clone)]
pub struct Entry {
    pub path: PathBuf,
    pub name: String,
    pub directory: bool,
}
pub fn entries(root: &Path, dir: &Path) -> Result<Vec<Entry>, String> {
    let actual = safe_path(root, dir)?;
    if !actual.is_dir() {
        return Err("Not a folder".into());
    }
    let mut out = Vec::new();
    for item in fs::read_dir(actual).map_err(|e| e.to_string())? {
        let item = item.map_err(|e| e.to_string())?;
        let os_name = item.file_name();
        let name = os_name.to_string_lossy().into_owned();
        if name == ".git" {
            continue;
        }
        let ty = item.file_type().map_err(|e| e.to_string())?;
        if ty.is_symlink() {
            continue;
        }
        if ty.is_dir() || ty.is_file() {
            out.push(Entry {
                path: dir.join(os_name),
                name,
                directory: ty.is_dir(),
            });
        }
    }
    out.sort_by(|a, b| {
        b.directory
            .cmp(&a.directory)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    Ok(out)
}
pub(crate) fn safe_path(root: &Path, relative: &Path) -> Result<PathBuf, String> {
    if relative
        .components()
        .any(|c| !matches!(c, std::path::Component::Normal(_)))
    {
        return Err("Invalid project path".into());
    }
    let root = root.canonicalize().map_err(|e| e.to_string())?;
    let target = root
        .join(relative)
        .canonicalize()
        .map_err(|e| e.to_string())?;
    if !target.starts_with(&root) {
        return Err("Path is outside the project".into());
    }
    Ok(target)
}
pub fn read_text(root: &Path, relative: &Path) -> Result<String, String> {
    let path = safe_path(root, relative)?;
    let file = fs::File::open(path).map_err(|e| e.to_string())?;
    if file.metadata().map_err(|e| e.to_string())?.len() > LIMIT {
        return Err("File is larger than 512 KB".into());
    }
    let mut bytes = Vec::new();
    file.take(LIMIT + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > LIMIT {
        return Err("File is larger than 512 KB".into());
    }
    if bytes.contains(&0) {
        return Err("Binary files cannot be previewed".into());
    }
    String::from_utf8(bytes).map_err(|_| "File is not UTF-8 text".into())
}
pub type Highlighted = Vec<Vec<(String, String)>>;

pub struct LinkPreview {
    pub folder: PathBuf,
    pub entries: Vec<Entry>,
    pub file: Option<(PathBuf, Highlighted)>,
}

pub fn link_preview(root: &Path, path: PathBuf) -> Result<LinkPreview, String> {
    let target = safe_path(root, &path)?;
    let (folder, file) = if target.is_dir() {
        (path, None)
    } else if target.is_file() {
        let folder = path.parent().unwrap_or(Path::new("")).to_path_buf();
        let content = read_text(root, &path)?;
        let lines = highlight(&path, &content);
        (folder, Some((path, lines)))
    } else {
        return Err("The linked path is not a file or folder".into());
    };
    let entries = entries(root, &folder)?;
    Ok(LinkPreview {
        folder,
        entries,
        file,
    })
}

pub fn highlight(path: &Path, content: &str) -> Highlighted {
    static SYNTAXES: std::sync::OnceLock<SyntaxSet> = std::sync::OnceLock::new();
    static THEMES: std::sync::OnceLock<ThemeSet> = std::sync::OnceLock::new();
    let syntaxes = SYNTAXES.get_or_init(SyntaxSet::load_defaults_newlines);
    let themes = THEMES.get_or_init(ThemeSet::load_defaults);
    let syntax = path
        .extension()
        .and_then(|e| e.to_str())
        .and_then(|e| syntaxes.find_syntax_by_extension(e))
        .unwrap_or_else(|| syntaxes.find_syntax_plain_text());
    let mut highlighter = HighlightLines::new(syntax, &themes.themes["InspiredGitHub"]);
    let mut result: Highlighted = content
        .lines()
        .take(2000)
        .map(|line| {
            highlighter
                .highlight_line(line, syntaxes)
                .unwrap_or_default()
                .into_iter()
                .map(|(style, text)| {
                    (
                        text.to_owned(),
                        format!(
                            "#{:02x}{:02x}{:02x}",
                            style.foreground.r, style.foreground.g, style.foreground.b
                        ),
                    )
                })
                .collect()
        })
        .collect();
    if content.lines().count() > 2000 {
        result.push(vec![(
            "Preview limited to 2000 lines".into(),
            "#526278".into(),
        )]);
    }
    result
}

// Bound the amount of work and never follow symlinks while searching a project.
pub fn search(root: &Path, query: &str) -> Result<Vec<Entry>, String> {
    let needle = query.to_lowercase();
    if needle.is_empty() {
        return entries(root, Path::new(""));
    }
    let mut pending = vec![PathBuf::new()];
    let mut matches = Vec::new();
    let mut visited = 0usize;
    while let Some(dir) = pending.pop() {
        visited += 1;
        if visited > 10_000 || matches.len() >= 500 {
            break;
        }
        for mut entry in entries(root, &dir)? {
            if entry.directory {
                pending.push(entry.path);
            } else if entry
                .path
                .to_string_lossy()
                .to_lowercase()
                .contains(&needle)
            {
                entry.name = entry.path.display().to_string();
                matches.push(entry);
                if matches.len() >= 500 {
                    break;
                }
            }
        }
    }
    Ok(matches)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn project_files_are_bounded_and_searchable() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir(dir.path().join("src")).unwrap();
        fs::create_dir(dir.path().join(".git")).unwrap();
        fs::write(dir.path().join("src/main.rs"), "fn main() {}\n").unwrap();
        fs::write(dir.path().join("image"), b"a\0b").unwrap();
        fs::write(dir.path().join("large"), vec![b'a'; LIMIT as usize + 1]).unwrap();
        assert!(
            entries(dir.path(), Path::new(""))
                .unwrap()
                .iter()
                .all(|e| e.name != ".git")
        );
        assert_eq!(
            read_text(dir.path(), Path::new("src/main.rs")).unwrap(),
            "fn main() {}\n"
        );
        assert!(read_text(dir.path(), Path::new("../outside")).is_err());
        assert!(read_text(dir.path(), Path::new("image")).is_err());
        assert!(read_text(dir.path(), Path::new("large")).is_err());
        let matches = search(dir.path(), "MAIN.RS").unwrap();
        assert_eq!(matches.len(), 1);
        assert_eq!(matches[0].path, Path::new("src/main.rs"));
        assert!(!highlight(&matches[0].path, "fn main() {}\n").is_empty());
    }
    #[cfg(unix)]
    #[test]
    fn symlinks_cannot_escape_the_project() {
        use std::os::unix::fs::symlink;
        let dir = tempfile::tempdir().unwrap();
        let other = tempfile::tempdir().unwrap();
        fs::write(other.path().join("secret"), "secret").unwrap();
        symlink(other.path(), dir.path().join("link")).unwrap();
        assert!(entries(dir.path(), Path::new("")).unwrap().is_empty());
        assert!(read_text(dir.path(), Path::new("link/secret")).is_err());
    }
}
