//! The same relative resource names are used for an API directory and an HTTP origin.
use super::detail::Range;
use reqwest::blocking::{Client, Response};
use reqwest::{StatusCode, Url, header};
use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Geolonia's public Japanese v2 API base.
pub const DEFAULT_V2_URL: &str = "https://japanese-addresses-v2.geoloniamaps.com/api/ja";

pub(super) enum Source {
    Directory(PathBuf),
    Http(HttpSource),
}

pub(super) struct HttpSource {
    client: Client,
    root: Url,
    version: Option<u64>,
}

impl Source {
    pub fn from_url(url: &str) -> io::Result<Self> {
        let mut root = Url::parse(url.trim_end_matches('/'))
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
        if !matches!(root.scheme(), "http" | "https")
            || root.query().is_some()
            || root.fragment().is_some()
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "expected an HTTP(S) v2 API URL without a query or fragment",
            ));
        }
        // Accept both the API directory and the upstream normalizer's /api/ja base.
        let ends_in_index = matches!(root.path().rsplit('/').next(), Some("ja" | "ja.json"));
        if ends_in_index {
            root.path_segments_mut()
                .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "invalid API base URL"))?
                .pop();
        }
        let client = Client::builder()
            .https_only(root.scheme() == "https")
            .user_agent(concat!(
                env!("CARGO_PKG_NAME"),
                "/",
                env!("CARGO_PKG_VERSION")
            ))
            .timeout(Duration::from_secs(30))
            .build()
            .map_err(io::Error::other)?;
        Ok(Self::Http(HttpSource {
            client,
            root,
            version: None,
        }))
    }

    pub fn set_version(&mut self, updated: Option<u64>) {
        if let Self::Http(http) = self {
            http.version = updated;
        }
    }

    pub fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        match self {
            Self::Directory(root) => fs::read(root.join(path)),
            Self::Http(http) => {
                let response = http.get(path, None)?;
                if response.status() != StatusCode::OK {
                    return Err(invalid("expected a complete JSON response"));
                }
                response
                    .bytes()
                    .map(|body| body.to_vec())
                    .map_err(io::Error::other)
            }
        }
    }

    pub fn read_range(&self, path: &Path, range: Range) -> io::Result<String> {
        let end = range
            .start
            .checked_add(range.length)
            .filter(|_| range.length > 0)
            .ok_or_else(|| invalid("invalid detail range"))?;
        match self {
            Self::Directory(root) => {
                let mut file = File::open(root.join(path))?;
                if end > file.metadata()?.len() {
                    return Err(invalid("detail range outside file"));
                }
                file.seek(SeekFrom::Start(range.start))?;
                read_text(file.take(range.length), range.length)
            }
            Self::Http(http) => {
                let mut response = http.get(path, Some((range.start, end - 1)))?;
                match response.status() {
                    StatusCode::PARTIAL_CONTENT => {
                        let interval = format!("bytes {}-{}/", range.start, end - 1);
                        let total = response
                            .headers()
                            .get(header::CONTENT_RANGE)
                            .and_then(|v| v.to_str().ok())
                            .and_then(|v| v.strip_prefix(&interval));
                        if !total
                            .is_some_and(|v| v == "*" || v.parse::<u64>().is_ok_and(|n| n >= end))
                        {
                            return Err(invalid("unexpected Content-Range for v2 detail section"));
                        }
                        read_text(response.take(range.length.saturating_add(1)), range.length)
                    }
                    StatusCode::OK => {
                        // Some static hosts ignore Range. Skip the prefix without buffering
                        // the entire municipality file and validate the section header below.
                        let skipped =
                            io::copy(&mut (&mut response).take(range.start), &mut io::sink())?;
                        if skipped != range.start {
                            return Err(invalid("detail range outside response"));
                        }
                        read_text(response.take(range.length), range.length)
                    }
                    _ => Err(invalid("unexpected HTTP status for detail range")),
                }
            }
        }
    }
}

impl HttpSource {
    fn get(&self, path: &Path, range: Option<(u64, u64)>) -> io::Result<Response> {
        let mut url = self.root.clone();
        {
            let mut parts = url.path_segments_mut().expect("validated HTTP URL");
            parts.pop_if_empty();
            for part in path.iter() {
                parts.push(part.to_str().expect("resource names come from JSON"));
            }
        }
        if let Some(version) = self.version {
            url.query_pairs_mut().append_pair("v", &version.to_string());
        }
        let mut request = self.client.get(url);
        if let Some((start, end)) = range {
            request = request
                .header(header::ACCEPT_ENCODING, "identity")
                .header(header::RANGE, format!("bytes={start}-{end}"));
        }
        request
            .send()
            .and_then(Response::error_for_status)
            .map_err(io::Error::other)
    }
}

fn read_text(mut reader: impl Read, length: u64) -> io::Result<String> {
    let mut text = String::new();
    reader.read_to_string(&mut text)?;
    if text.len() as u64 != length {
        return Err(invalid("unexpected detail range length"));
    }
    Ok(text)
}

fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}
