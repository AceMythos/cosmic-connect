use ashpd::url::Url;
use std::time::SystemTime;

#[derive(Clone, Debug, PartialEq)]
pub struct Source {
    pub uri: String,
    pub name: String,
    pub bytes: u64,
    modified: SystemTime,
}

impl Source {
    pub fn local(uri: &str) -> Result<Self, String> {
        let url = Url::parse(uri).map_err(|_| "Invalid file address")?;
        if url.scheme() != "file" || url.host().is_some() || url.query().is_some() || url.fragment().is_some() {
            return Err("Choose local files only".into());
        }
        let path = url.to_file_path().map_err(|_| "Invalid local path")?;
        let meta = path.symlink_metadata().map_err(|e| e.to_string())?;
        if !meta.is_file() {
            return Err("Only regular files can be sent".into());
        }
        Ok(Self {
            uri: url.to_string(),
            name: path.file_name().ok_or("Missing filename")?.to_string_lossy().into_owned(),
            bytes: meta.len(),
            modified: meta.modified().map_err(|e| e.to_string())?,
        })
    }
}

pub fn dropped(data: &[u8]) -> Result<Vec<String>, String> {
    let text = std::str::from_utf8(data).map_err(|_| "Invalid file list")?;
    let files: Vec<_> = text.lines().map(str::trim)
        .filter(|s| !s.is_empty() && !s.starts_with('#')).map(str::to_owned).collect();
    if files.is_empty() { return Err("No files dropped".into()); }
    Ok(files)
}

#[derive(Debug, PartialEq)]
pub enum State {
    Queued,
    Sending(u64),
    Sent,
    Failed,
    Unconfirmed,
}

pub struct Upload {
    pub id: String,
    pub source: Source,
    pub state: State,
}

impl Upload {
    pub fn update(&mut self, sent: u64, total: u64, state: &str) {
        if matches!(self.state, State::Sent | State::Failed) { return; }
        self.state = match state {
            "failed" => State::Failed,
            "unconfirmed" if self.state == State::Queued => State::Unconfirmed,
            "sent" if sent == total && total == self.source.bytes => State::Sent,
            "sending" if total == self.source.bytes && sent <= total => {
                if matches!(self.state, State::Sending(previous) if previous > sent) { return; }
                State::Sending(sent)
            }
            _ => return,
        };
    }

    pub fn label(&self) -> String {
        match self.state {
            State::Queued => "Queued".into(),
            State::Sending(n) => format!("{}%", (n as u128 * 100) / self.source.bytes.max(1) as u128),
            State::Sent => "Sent".into(),
            State::Failed => "Failed".into(),
            State::Unconfirmed => "Unconfirmed".into(),
        }
    }
}

pub async fn screenshot() -> Result<Vec<String>, String> {
    let image = ashpd::desktop::screenshot::Screenshot::request()
        .interactive(true).send().await.map_err(|e| e.to_string())?
        .response().map_err(|e| e.to_string())?;
    Ok(vec![image.uri().to_string()])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validate_drop_and_reject_non_files() {
        assert_eq!(dropped(b"# list\r\nfile:///a\r\nfile:///b\r\n").unwrap(), ["file:///a", "file:///b"]);
        for uri in ["https://example.org", "file://remote/path", "file:///tmp", "file:///dev/null"] {
            assert!(Source::local(uri).is_err());
        }
    }

    #[test]
    fn progress_is_monotonic_and_terminal_results_win() {
        let uri = Url::from_file_path(std::env::current_exe().unwrap()).unwrap();
        let source = Source::local(uri.as_str()).unwrap();
        let total = source.bytes;
        let mut job = Upload { id: "a".into(), source, state: State::Queued };
        job.update(10, total, "sending");
        job.update(2, total, "sending");
        job.update(0, 0, "unconfirmed");
        job.update(10, total, "sent");
        assert_eq!(job.state, State::Sending(10));
        job.update(total, total, "sent");
        job.update(0, 0, "failed");
        assert_eq!(job.state, State::Sent);
    }
}
