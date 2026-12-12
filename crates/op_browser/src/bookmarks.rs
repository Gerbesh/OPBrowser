//! Only explicit bookmarks are persisted. Each entry is one validated web
//! address. Never overwrite an unreadable or concurrently modified list.
use std::io::{self, Write};
use std::path::PathBuf;

const HEADER: &str = "OPBrowser bookmarks v1\n";
const LIMIT: usize = 128;

#[derive(Default)]
pub struct Bookmarks {
    path: Option<PathBuf>,
    original: Option<String>,
    pub urls: Vec<String>,
}

fn valid(url: &str) -> bool {
    url.len() <= 4096
        && !url.chars().any(char::is_control)
        && op_net::resolve_link(None, url).is_ok()
}

impl Bookmarks {
    pub fn load() -> Self {
        std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .map(|dir| Self::open(dir.join("OPBrowser").join("bookmarks.txt")))
            .unwrap_or_default()
    }

    fn open(path: PathBuf) -> Self {
        let mut result = Self::default();
        match std::fs::metadata(&path) {
            Ok(m) if m.is_file() && m.len() <= 600_000 => {
                let Ok(text) = std::fs::read_to_string(&path) else {
                    return result;
                };
                let Some(entries) = text.strip_prefix(HEADER) else {
                    return result;
                };
                let urls: Vec<_> = entries.lines().map(String::from).collect();
                if urls.len() > LIMIT || urls.iter().any(|url| !valid(url)) {
                    return result;
                }
                result.urls = urls;
                result.original = Some(text);
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            _ => return result,
        }
        result.path = Some(path);
        result
    }

    fn write(&mut self, data: &str) -> io::Result<()> {
        let path = self
            .path
            .as_ref()
            .ok_or_else(|| io::Error::other("bookmarks unavailable"))?;
        std::fs::create_dir_all(path.parent().unwrap())?;
        let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
        let mut file = std::fs::File::create_new(&tmp)?;
        let result = (|| {
            file.write_all(data.as_bytes())?;
            file.sync_all()?;
            drop(file);
            match (std::fs::read_to_string(path), self.original.as_ref()) {
                (Ok(current), Some(previous)) if &current == previous => {}
                (Err(e), None) if e.kind() == io::ErrorKind::NotFound => {}
                _ => return Err(io::Error::other("bookmarks changed")),
            }
            std::fs::rename(&tmp, path)
        })();
        if result.is_err() {
            let _ = std::fs::remove_file(tmp);
        }
        result
    }

    pub fn toggle(&mut self, url: &str) -> Result<(), &'static str> {
        if !valid(url) {
            return Err("В закладки можно добавить открытый сайт HTTP или HTTPS");
        }
        let mut next = self.urls.clone();
        if let Some(i) = next.iter().position(|u| u == url) {
            next.remove(i);
        } else if next.len() >= LIMIT {
            return Err("В списке уже 128 закладок");
        } else {
            next.insert(0, url.into());
        }
        let mut data = String::from(HEADER);
        for link in &next {
            data.push_str(link);
            data.push('\n');
        }
        self.write(&data).map_err(
            |_| "Не удалось сохранить закладки. Проверьте файл или перезапустите браузер",
        )?;
        self.original = Some(data);
        self.urls = next;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_explicit_web_addresses_persist_and_foreign_edits_survive() {
        let path = std::env::temp_dir().join(format!(
            "op-bookmarks-{}-{}.txt",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let mut saved = Bookmarks::open(path.clone());
        assert!(saved.toggle("data:text/html,test").is_err());
        assert!(saved.toggle("https://user:pass@example.com/").is_err());
        assert!(saved.toggle("https://a.com/\nhttps://b.com/").is_err());
        saved.toggle("https://example.org/").unwrap();
        let mut other = Bookmarks::open(path.clone());
        assert_eq!(other.urls, saved.urls);
        other.toggle("https://example.org/").unwrap();
        assert!(saved.toggle("https://other.example/").is_err());
        assert!(Bookmarks::open(path.clone()).urls.is_empty());
        std::fs::remove_file(path).unwrap();
    }
}
