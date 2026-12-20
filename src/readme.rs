mod markdown;
pub use markdown::fragment;

use crate::project;
use percent_encoding::percent_decode_str;
use rune::{Image, ImageCache, Latest, Waker};
use std::{
    collections::HashMap,
    fs,
    io::{self, Read},
    path::{Path, PathBuf},
    sync::{Arc, Weak, mpsc},
    time::Duration,
};

const NAMES: &[&str] = &[
    "README.md",
    "README.markdown",
    "README.mdown",
    "README.mkdn",
    "README.mkd",
    "README",
    "README.txt",
];
const MAX_IMAGES: usize = 48;
const MAX_IMAGE_BYTES: u64 = 4 * 1024 * 1024;
pub const SCROLL_KEY: &str = "overview-scroll";

pub struct Document {
    pub path: PathBuf,
    pub source: String,
    pub markdown: Option<markdown::Document>,
}

type Images = HashMap<String, Image>;
type Load = Result<Option<(Arc<Document>, Option<Images>)>, String>;

struct IncomingImages {
    receive: mpsc::Receiver<(String, Image)>,
    active: Arc<()>,
}

pub struct Readme {
    pub document: Result<Option<Arc<Document>>, String>,
    pub images: Arc<Images>,
    pub version: u64,
    pub loading: bool,
    pub remote: RemoteImages,
    ready_images: usize,
    cache: Arc<ImageCache>,
    wake: Waker,
    load: Latest<Load>,
    download: Latest<usize>,
    incoming_images: Option<IncomingImages>,
}

#[derive(Default)]
pub enum RemoteImages {
    #[default]
    Available,
    Loading,
    Loaded(usize),
}

impl Default for Readme {
    fn default() -> Self {
        Self {
            document: Ok(None),
            images: Arc::default(),
            version: 0,
            loading: false,
            remote: RemoteImages::Available,
            ready_images: 0,
            cache: Arc::new(ImageCache::new(Arc::new(|| {}))),
            wake: Arc::new(|| {}),
            load: Latest::default(),
            download: Latest::default(),
            incoming_images: None,
        }
    }
}

impl Readme {
    pub fn set_waker(&mut self, wake: Waker) {
        self.cache = Arc::new(ImageCache::new(wake.clone()));
        self.load.set_waker(wake.clone());
        self.download.set_waker(wake.clone());
        self.wake = wake;
    }

    pub fn reset(&mut self) {
        self.load.cancel();
        self.cancel_download();
        self.loading = false;
        self.document = Ok(None);
        self.images = Arc::default();
        self.ready_images = 0;
        self.version += 1;
    }

    pub fn load(&mut self, root: PathBuf, refresh: bool) {
        if self.loading && !refresh {
            return;
        }
        self.loading = true;
        let previous = self
            .document
            .as_ref()
            .ok()
            .and_then(Option::as_ref)
            .cloned();
        let cache = self.cache.clone();
        self.load
            .request((root, previous), move |(root, previous)| {
                let Some(path) = find(&root)? else {
                    return Ok(None);
                };
                let source = project::read_text(&root, &path)?;
                if let Some(previous) =
                    previous.filter(|doc| doc.path == path && doc.source == source)
                {
                    let images = refresh.then(|| local_images(&root, &previous, &cache));
                    return Ok(Some((previous, images)));
                }
                let markdown = (path
                    .extension()
                    .is_some_and(|ext| !ext.eq_ignore_ascii_case("txt")))
                .then(|| markdown::prepare(&source));
                let document = Arc::new(Document {
                    path,
                    source,
                    markdown,
                });
                let images = local_images(&root, &document, &cache);
                Ok(Some((document, Some(images))))
            });
        if refresh {
            self.cancel_download();
        }
    }

    pub fn load_remote(&mut self) {
        if self.loading || !matches!(self.remote, RemoteImages::Available) {
            return;
        }
        let Ok(Some(doc)) = &self.document else {
            return;
        };
        let Some(markdown) = &doc.markdown else {
            return;
        };
        let mut sources = markdown.remote_images();
        let urls: Vec<_> = sources
            .by_ref()
            .take(MAX_IMAGES)
            .map(str::to_owned)
            .collect();
        if urls.is_empty() {
            return;
        }
        let skipped = sources.count();
        self.remote = RemoteImages::Loading;
        let (send, receive) = mpsc::channel();
        let incoming = IncomingImages {
            receive,
            active: Arc::new(()),
        };
        let active = Arc::downgrade(&incoming.active);
        self.incoming_images = Some(incoming);
        let cache = self.cache.clone();
        let wake = self.wake.clone();
        self.download.request(urls, move |urls| {
            skipped + download_images(urls, &cache, &send, &wake, &active)
        });
    }

    pub fn poll(&mut self) -> bool {
        let mut changed = false;
        if let Some(result) = self.load.take() {
            self.loading = false;
            let (document, images) = match result {
                Ok(Some((document, images))) => (Ok(Some(document)), images),
                Ok(None) => (Ok(None), Some(Images::new())),
                Err(error) => (Err(error), Some(Images::new())),
            };
            let same_document = matches!((&self.document, &document), (Ok(Some(a)), Ok(Some(b))) if Arc::ptr_eq(a, b));
            if !same_document {
                self.cancel_download();
            }
            if let Some(images) = images {
                self.images = Arc::new(images);
                self.version += 1;
            }
            self.document = document;
            changed = true;
        }
        let finished = self.download.take();
        if let Some(incoming) = &self.incoming_images {
            for (url, image) in incoming.receive.try_iter() {
                Arc::make_mut(&mut self.images).insert(url, image);
                self.version += 1;
                changed = true;
            }
        }
        if let Some(failed) = finished {
            self.incoming_images = None;
            self.remote = RemoteImages::Loaded(failed);
            changed = true;
        }
        let ready = self
            .images
            .values()
            .filter(|image| image.is_ready())
            .count();
        if ready != self.ready_images {
            self.ready_images = ready;
            self.version += 1;
            changed = true;
        }
        changed
    }

    fn cancel_download(&mut self) {
        self.download.cancel();
        self.incoming_images = None;
        self.remote = RemoteImages::Available;
    }
}

fn find(root: &Path) -> Result<Option<PathBuf>, String> {
    for folder in [".github", "", "docs"] {
        let dir = root.join(folder);
        if !folder.is_empty() && !fs::symlink_metadata(&dir).is_ok_and(|m| m.is_dir()) {
            continue;
        }
        if fs::symlink_metadata(dir.join(NAMES[0])).is_ok_and(|m| m.is_file()) {
            return Ok(Some(Path::new(folder).join(NAMES[0])));
        }
        let mut best: Option<(usize, std::ffi::OsString)> = None;
        for entry in fs::read_dir(&dir).map_err(|e| e.to_string())? {
            let entry = entry.map_err(|e| e.to_string())?;
            let name = entry.file_name();
            let Some(rank) = name
                .to_str()
                .and_then(|name| NAMES.iter().position(|n| name.eq_ignore_ascii_case(n)))
            else {
                continue;
            };
            if entry.file_type().is_ok_and(|ty| ty.is_file())
                && best
                    .as_ref()
                    .is_none_or(|best| (rank, &name) < (best.0, &best.1))
            {
                best = Some((rank, name));
            }
        }
        if let Some((_, name)) = best {
            return Ok(Some(Path::new(folder).join(name)));
        }
    }
    Ok(None)
}

pub fn web_url(target: &str) -> Option<&str> {
    let (scheme, address) = target.split_once("://")?;
    let authority = address.split(['/', '?', '#']).next()?;
    if (scheme.eq_ignore_ascii_case("https") || scheme.eq_ignore_ascii_case("http"))
        && !authority.is_empty()
        && !authority.contains('@')
        && !target.contains('\\')
        && !target.chars().any(|c| c.is_control() || c.is_whitespace())
    {
        Some(target)
    } else {
        None
    }
}

pub fn relative_path(readme: &Path, target: &str) -> Option<PathBuf> {
    let raw_path = target.split(['?', '#']).next()?;
    if raw_path.is_empty() || raw_path.starts_with("//") {
        return None;
    }
    let path = percent_decode_str(raw_path).decode_utf8().ok()?;
    if path.contains([':', '\\', '\0']) || path.starts_with("//") {
        return None;
    }
    let mut result = if path.starts_with('/') {
        PathBuf::new()
    } else {
        readme.parent()?.to_path_buf()
    };
    for part in path.split('/') {
        match part {
            "." | "" => {}
            ".." if !result.pop() => return None,
            ".." => {}
            name if name.eq_ignore_ascii_case(".git") => return None,
            name => result.push(name),
        }
    }
    Some(result)
}

fn local_images(root: &Path, doc: &Document, cache: &ImageCache) -> Images {
    let Some(markdown) = &doc.markdown else {
        return Images::new();
    };
    markdown
        .image_sources
        .iter()
        .filter_map(|src| Some((src, relative_path(&doc.path, src)?)))
        .take(MAX_IMAGES)
        .filter_map(|(src, path)| {
            let actual = project::safe_path(root, &path).ok()?;
            if !fs::metadata(&actual).ok()?.is_file() {
                return None;
            }
            let bytes = image_bytes(fs::File::open(actual).ok()?).ok()?;
            Some((src.clone(), cache.load(bytes)))
        })
        .collect()
}

fn image_bytes(reader: impl Read) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    reader.take(MAX_IMAGE_BYTES + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_IMAGE_BYTES {
        return Err(io::Error::other("Image is larger than 4 MB"));
    }
    Ok(bytes)
}

fn download_images(
    urls: Vec<String>,
    cache: &ImageCache,
    send: &mpsc::Sender<(String, Image)>,
    wake: &Waker,
    active: &Weak<()>,
) -> usize {
    let count = urls.len();
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(5)))
        .max_redirects(4)
        .build()
        .into();
    let loaded = std::thread::scope(|scope| {
        let mut workers = Vec::new();
        let urls = &urls;
        let agent = &agent;
        for index in 0..count.min(4) {
            workers.push(scope.spawn(move || {
                let mut loaded = 0;
                for url in urls.iter().skip(index).step_by(4) {
                    if active.upgrade().is_none() {
                        break;
                    }
                    let Ok(response) = agent.get(url).call() else {
                        continue;
                    };
                    let Ok(bytes) = image_bytes(response.into_body().into_reader()) else {
                        continue;
                    };
                    if send.send((url.clone(), cache.load(bytes))).is_err() {
                        break;
                    }
                    loaded += 1;
                    wake();
                }
                loaded
            }));
        }
        workers
            .into_iter()
            .map(|worker| worker.join().unwrap_or(0))
            .sum::<usize>()
    });
    count - loaded
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remote_image_is_downloaded_and_decoded() {
        use std::{
            io::{BufRead, BufReader, Write},
            net::TcpListener,
            thread,
            time::Instant,
        };

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let url = format!("http://{}/icon.png", listener.local_addr().unwrap());
        let server = thread::spawn(move || {
            let deadline = Instant::now() + Duration::from_secs(5);
            let mut stream = loop {
                match listener.accept() {
                    Ok((stream, _)) => break stream,
                    Err(e)
                        if e.kind() == io::ErrorKind::WouldBlock && Instant::now() < deadline =>
                    {
                        thread::sleep(Duration::from_millis(5));
                    }
                    Err(e) => panic!("Image request did not arrive: {e}"),
                }
            };
            stream
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            let mut reader = BufReader::new(&mut stream);
            let mut line = String::new();
            loop {
                line.clear();
                if reader.read_line(&mut line).unwrap() == 0 || line == "\r\n" {
                    break;
                }
            }
            let bytes = include_bytes!("../assets/icon.png");
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                bytes.len()
            )
            .unwrap();
            stream.write_all(bytes).unwrap();
        });
        let root = tempfile::tempdir().unwrap();
        fs::write(root.path().join("README.md"), format!("![Icon]({url})")).unwrap();
        let mut readme = Readme::default();
        readme.load(root.path().to_owned(), false);
        let until = |readme: &mut Readme, done: fn(&Readme) -> bool| {
            let deadline = Instant::now() + Duration::from_secs(6);
            while !done(readme) {
                assert!(Instant::now() < deadline, "Image load timed out");
                readme.poll();
                thread::sleep(Duration::from_millis(5));
            }
        };
        until(&mut readme, |readme| !readme.loading);
        assert!(readme.images.is_empty());
        readme.load_remote();
        until(&mut readme, |readme| {
            matches!(readme.remote, RemoteImages::Loaded(_))
        });
        server.join().unwrap();
        assert!(matches!(readme.remote, RemoteImages::Loaded(0)));
        assert!(readme.images[&url].wait().is_ok());
    }

    #[test]
    fn readme_discovery_and_links_follow_repository_paths() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::create_dir(root.join("docs")).unwrap();
        fs::write(root.join("docs/readme.markdown"), "# Docs").unwrap();
        assert_eq!(
            find(root).unwrap(),
            Some(PathBuf::from("docs/readme.markdown"))
        );
        fs::write(root.join("README"), "Plain text").unwrap();
        assert_eq!(find(root).unwrap(), Some(PathBuf::from("README")));
        fs::create_dir(root.join(".github")).unwrap();
        fs::write(root.join(".github/README.md"), "# GitHub").unwrap();
        let path = find(root).unwrap().unwrap();
        assert_eq!(path, Path::new(".github/README.md"));
        assert_eq!(
            relative_path(&path, "../docs/hello%20world.md#example"),
            Some(PathBuf::from("docs/hello world.md"))
        );
        for target in [
            "../../private",
            "%2e%2e/%2e%2e/private",
            "/.git/config",
            "C:/Windows",
            "//example.com/file",
            "file:///tmp/file",
            "..%5c..%5cfile",
        ] {
            assert!(relative_path(&path, target).is_none(), "{target}");
        }
    }
}
