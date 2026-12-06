use super::Point;
use super::source::Source;
use lru::LruCache;
use memchr::memmem;
use serde::Deserialize;
use serde_json::{Map, Value};
use std::collections::HashSet;
use std::io;
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex};

#[derive(Clone, Copy, Deserialize, PartialEq, Eq, Hash)]
pub(super) struct Range {
    pub(super) start: u64,
    pub(super) length: u64,
}

pub(super) struct Detail {
    pub metadata: Value,
    pub point: Option<Point>,
}

type SectionKey = (PathBuf, Range);

struct Cache {
    entries: LruCache<SectionKey, Arc<String>>,
    bytes: usize,
    loading: HashSet<SectionKey>,
}

impl Default for Cache {
    fn default() -> Self {
        Self {
            entries: LruCache::new(NonZeroUsize::new(1024).unwrap()),
            bytes: 0,
            loading: HashSet::new(),
        }
    }
}

/// Keep only recently used town sections. Even a nationwide level-8 job need
/// never hold the national house/parcel tables or their decoded JSON in RAM.
#[derive(Default)]
pub(super) struct DetailCache {
    cache: Mutex<Cache>,
    ready: Condvar,
}

impl DetailCache {
    fn section(
        &self,
        source: &Source,
        path: PathBuf,
        kind: &str,
        name: &str,
        range: Range,
    ) -> io::Result<Arc<String>> {
        const MAX_BYTES: usize = 32 * 1024 * 1024;
        let mut cache = self.cache.lock().unwrap_or_else(|e| e.into_inner());
        let key = (path, range);
        loop {
            if let Some(cached) = cache.entries.get(&key) {
                let data = Arc::clone(cached);
                drop(cache);
                validate_town_header(&data, kind, name)?;
                return Ok(data);
            }
            if cache.loading.insert(key.clone()) {
                break;
            }
            cache = self.ready.wait(cache).unwrap_or_else(|e| e.into_inner());
        }
        drop(cache);

        let result = source
            .read_range(&key.0, range)
            .and_then(|text| {
                validate_header(&text, kind, name)?;
                Ok(Arc::new(text))
            })
            .map_err(|e| {
                io::Error::new(
                    e.kind(),
                    format!("{} at {}: {e}", key.0.display(), range.start),
                )
            });

        let mut cache = self.cache.lock().unwrap_or_else(|e| e.into_inner());
        cache.loading.remove(&key);
        if let Ok(data) = &result {
            if data.len() <= MAX_BYTES {
                while cache.bytes + data.len() > MAX_BYTES {
                    cache.bytes -= cache.entries.pop_lru().unwrap().1.len();
                }
                cache.bytes += data.len();
                if let Some((_, evicted)) = cache.entries.push(key, data.clone()) {
                    cache.bytes -= evicted.len();
                }
            }
        }
        self.ready.notify_all();
        result
    }

    pub fn lookup(
        &self,
        source: &Source,
        city_file: &Path,
        kind: &str,
        name: &str,
        range: Range,
        number: &str,
    ) -> io::Result<Option<Detail>> {
        let city = city_file.file_stem().unwrap().to_string_lossy();
        let path = city_file.with_file_name(format!("{city}-{kind}.txt"));
        let data = self.section(source, path, kind, name, range)?;
        let mut parts = number.split('-');
        let first = parts.next().unwrap();
        let second = parts.next();
        let third = parts.next();
        // Empty components are omitted in addr. Search complete CSV columns,
        // including their delimiters, so 1-2 cannot match 1-20 or 1-2-3.
        let patterns = match (second, third) {
            (Some(b), Some(c)) => vec![format!("\n{first},{b},{c},")],
            (Some(b), None) => vec![
                format!("\n{first},{b},,"),
                format!("\n,{first},{b},"),
                format!("\n{first},,{b},"),
            ],
            _ => vec![
                format!("\n{first},,,"),
                format!("\n,{first},,"),
                format!("\n,,{first},"),
            ],
        };
        let offset = patterns
            .iter()
            .filter_map(|pattern| memmem::find(data.as_bytes(), pattern.as_bytes()))
            .min();
        let Some(offset) = offset else {
            return Ok(None);
        };
        let line = data[offset + 1..].lines().next().unwrap();
        let mut fields = line.split(',');
        let mut meta = Map::new();
        for key in columns(kind) {
            let field = fields
                .next()
                .ok_or_else(|| invalid("missing detail column"))?;
            meta.insert(key.into(), Value::from(field));
        }
        let point = match (fields.next(), fields.next(), fields.next()) {
            (Some(""), Some(""), None) => None,
            (Some(x), Some(y), None) => {
                let lng = x.parse::<f64>().map_err(|_| invalid("invalid longitude"))?;
                let lat = y.parse::<f64>().map_err(|_| invalid("invalid latitude"))?;
                if !lng.is_finite() || !lat.is_finite() {
                    return Err(invalid("invalid detail point"));
                }
                meta.insert("point".into(), serde_json::json!([lng, lat]));
                Some(Point { lng, lat, level: 8 })
            }
            _ => return Err(invalid("invalid detail row")),
        };
        Ok(Some(Detail {
            metadata: Value::Object(meta),
            point,
        }))
    }
}

fn columns(kind: &str) -> [&'static str; 3] {
    if kind == "住居表示" {
        ["blk_num", "rsdt_num", "rsdt_num2"]
    } else {
        ["prc_num1", "prc_num2", "prc_num3"]
    }
}

fn invalid(msg: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, msg)
}

fn validate_town_header(text: &str, kind: &str, name: &str) -> io::Result<()> {
    if text.lines().next().and_then(|l| l.split_once(',')) != Some((kind, name)) {
        return Err(invalid("detail range belongs to a different town"));
    }
    Ok(())
}

fn validate_header(text: &str, kind: &str, name: &str) -> io::Result<()> {
    validate_town_header(text, kind, name)?;
    let header = format!("{},lng,lat", columns(kind).join(","));
    if text.lines().nth(1) != Some(header.as_str()) {
        return Err(invalid("invalid detail column header"));
    }
    Ok(())
}
