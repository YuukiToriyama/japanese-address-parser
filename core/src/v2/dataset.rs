use super::source::Source;
use crate::tokenizer::read_town::TOWN_VARIANTS;
use once_cell::sync::OnceCell;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::Value;
use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock};

use super::detail::Range;
use super::{Point, japanese_number};

pub(super) struct Place {
    pub metadata: Arc<Value>,
    pub point: Option<Point>,
}

impl Place {
    fn new(metadata: Value, level: u8) -> io::Result<Self> {
        let coordinates: Option<[f64; 2]> = serde_json::from_value(metadata["point"].clone())?;
        Ok(Self {
            metadata: Arc::new(metadata),
            point: coordinates.map(|[lng, lat]| Point { lat, lng, level }),
        })
    }
}

#[derive(Debug, Deserialize, Serialize)]
pub struct MachiAza {
    pub machiaza_id: Box<str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub oaza_cho: Option<Box<str>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub oaza_cho_k: Option<Box<str>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub oaza_cho_r: Option<Box<str>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chome: Option<Box<str>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub koaza: Option<Box<str>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub koaza_k: Option<Box<str>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub koaza_r: Option<Box<str>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chome_n: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rsdt: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(serialize_with = "serialize_coordinates")]
    pub point: Option<[f64; 2]>,
}

// A coordinate pair is a JSON array, including in the native Python dictionary.
fn serialize_coordinates<S: serde::Serializer>(
    point: &Option<[f64; 2]>,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    point
        .as_ref()
        .map(|pair| pair.as_slice())
        .serialize(serializer)
}

#[derive(Deserialize)]
struct TownInput {
    #[serde(flatten)]
    metadata: MachiAza,
    #[serde(default)]
    csv_ranges: HashMap<String, Range>,
}

pub(super) struct Town {
    pub metadata: Arc<MachiAza>,
    pub suffix: String,
    pub residential: Option<Range>,
    pub parcel: Option<Range>,
}

impl Town {
    pub fn after_koaza<'a>(&self, rest: &'a str) -> Option<&'a str> {
        if let Some(tail) = rest.strip_prefix(&self.suffix) {
            return Some(tail);
        }
        let mut chars = rest.chars();
        for c in self.suffix.chars() {
            if fold(chars.next()?) != fold(c) {
                return None;
            }
        }
        Some(chars.as_str())
    }
}

pub(super) struct City {
    pub place: Place,
    pub path: PathBuf,
    towns: OnceCell<TownIndex>,
}

pub(super) struct TownName {
    pub base: String,
    // A street-first Kyoto alias has already consumed this row's koaza.
    pub street_row: Option<usize>,
}

impl AsRef<str> for TownName {
    fn as_ref(&self) -> &str {
        &self.base
    }
}

pub(super) struct TownIndex {
    // Several koaza can share the same legacy town. Pick the longest matching suffix.
    pub towns: HashMap<String, Vec<Town>>,
    aliases: HashMap<String, TownName>,
    max_name_chars: usize,
}

pub(super) struct Prefecture {
    pub place: Place,
    pub cities: HashMap<String, City>,
    pub names: Vec<String>,
}

#[derive(Deserialize)]
struct FileData<T> {
    meta: Option<Version>,
    data: Vec<T>,
}

#[derive(Deserialize)]
struct Version {
    updated: Option<u64>,
}

fn invalid(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.into())
}

fn read<T: DeserializeOwned>(source: &Source, path: &Path) -> io::Result<FileData<T>> {
    let contents = source
        .read(path)
        .map_err(|e| io::Error::new(e.kind(), format!("{}: {e}", path.display())))?;
    serde_json::from_slice(&contents).map_err(|e| invalid(format!("{}: {e}", path.display())))
}

fn component(name: &str) -> io::Result<&str> {
    if name.is_empty() || matches!(name, "." | "..") || name.contains(['/', '\\', '\0']) {
        return Err(invalid(format!("invalid v2 place name {name:?}")));
    }
    Ok(name)
}

fn field<'a>(record: &'a Value, key: &str) -> io::Result<&'a str> {
    match record.get(key) {
        None => Ok(""),
        Some(v) => v
            .as_str()
            .ok_or_else(|| invalid(format!("invalid v2 field {key}"))),
    }
}

pub(super) fn load(source: &mut Source) -> io::Result<HashMap<String, Prefecture>> {
    let mut prefs = HashMap::new();
    let index = read::<Value>(source, Path::new("ja.json"))?;
    source.set_version(index.meta.and_then(|v| v.updated));
    for mut row in index.data {
        let name = component(field(&row, "pref")?)?.to_owned();
        let city_rows = row
            .as_object_mut()
            .and_then(|obj| obj.remove("cities"))
            .ok_or_else(|| invalid(format!("missing cities for {name}")))?;
        let mut cities = HashMap::new();
        let mut names = Vec::new();
        for city in serde_json::from_value::<Vec<Value>>(city_rows)? {
            let city_name = format!(
                "{}{}{}",
                field(&city, "county")?,
                component(field(&city, "city")?)?,
                field(&city, "ward")?
            );
            let path = Path::new("ja")
                .join(&name)
                .join(format!("{}.json", component(&city_name)?));
            let entry = City {
                place: Place::new(city, 2)?,
                path,
                towns: OnceCell::new(),
            };
            if matches!(source, Source::Directory(_)) {
                entry.towns(source)?;
            }
            if cities.insert(city_name.clone(), entry).is_some() {
                return Err(invalid(format!("duplicate city {name}{city_name}")));
            }
            names.push(city_name);
        }
        names.sort_by_key(|name| std::cmp::Reverse(name.len()));
        let pref = Prefecture {
            place: Place::new(row, 1)?,
            cities,
            names,
        };
        if prefs.insert(name.clone(), pref).is_some() {
            return Err(invalid(format!("duplicate prefecture {name}")));
        }
    }
    if prefs.is_empty() {
        return Err(invalid("empty v2 prefecture index"));
    }
    Ok(prefs)
}

fn fold(c: char) -> char {
    if ('０'..='９').contains(&c) {
        return char::from(b'0' + (u32::from(c) - u32::from('０')) as u8);
    }
    static VARIANTS: LazyLock<HashMap<char, char>> = LazyLock::new(|| {
        TOWN_VARIANTS
            .iter()
            .flat_map(|variant| variant.value().iter().map(|&c| (c, variant.value()[0])))
            .collect()
    });
    VARIANTS.get(&c).copied().unwrap_or(c)
}

impl City {
    pub fn towns(&self, source: &Source) -> io::Result<&TownIndex> {
        self.towns.get_or_try_init(|| {
            TownIndex::load(source, &self.path, self.place.metadata["city"] == "京都市")
        })
    }
}

impl TownIndex {
    fn load(source: &Source, path: &Path, kyoto: bool) -> io::Result<Self> {
        let mut towns: HashMap<String, Vec<Town>> = HashMap::new();
        let mut aliases = HashMap::new();
        let mut max_name_chars = 0;
        for input in read::<TownInput>(source, path)?.data {
            let meta = input.metadata;
            let mut base = format!(
                "{}{}",
                meta.oaza_cho.as_deref().unwrap_or(""),
                meta.chome.as_deref().unwrap_or("")
            );
            let mut suffix = meta.koaza.as_deref().unwrap_or("").to_owned();
            if base.is_empty() {
                base = std::mem::take(&mut suffix);
            } else if suffix
                .split_once("丁目")
                .is_some_and(|(n, _)| japanese_number(n).is_some())
            {
                // Sapporo also encodes directional chome (e.g. 一丁目南) in the koaza field.
                base.push_str(&suffix);
                suffix.clear();
            }
            if base.is_empty() {
                continue;
            }
            let residential = input
                .csv_ranges
                .get("住居表示")
                .copied()
                .filter(|_| meta.rsdt == Some(true));
            towns.entry(base).or_default().push(Town {
                metadata: Arc::new(meta),
                suffix,
                residential,
                parcel: input.csv_ranges.get("地番").copied(),
            });
        }
        for rows in towns.values_mut() {
            rows.sort_by_key(|r| std::cmp::Reverse(r.suffix.len()));
        }
        let mut names: Vec<_> = towns.keys().collect();
        names.sort();
        for base in names {
            max_name_chars = max_name_chars.max(base.chars().count());
            aliases
                .entry(base.chars().map(fold).collect())
                .or_insert_with(|| TownName {
                    base: base.clone(),
                    street_row: None,
                });
            if kyoto {
                for (i, row) in towns[base]
                    .iter()
                    .enumerate()
                    .filter(|(_, row)| !row.suffix.is_empty())
                {
                    let street_first = format!("{}{base}", row.suffix);
                    max_name_chars = max_name_chars.max(street_first.chars().count());
                    aliases
                        .entry(street_first.chars().map(fold).collect())
                        .or_insert_with(|| TownName {
                            base: base.clone(),
                            street_row: Some(i),
                        });
                }
            }
        }
        Ok(Self {
            towns,
            aliases,
            max_name_chars,
        })
    }

    pub fn find(&self, input: &str) -> Option<(TownName, String)> {
        use crate::formatter::informal_town_name_notation::format_informal_town_name_notation;
        use crate::util::converter::JapaneseNumber;
        static JO: LazyLock<regex::Regex> =
            LazyLock::new(|| regex::Regex::new(r"^([東西南北]?)([0-9]+)条").unwrap());
        let grid = JO.replace_all(input, |m: &regex::Captures| {
            m[2].parse::<i8>()
                .ok()
                .and_then(|n| n.to_japanese_form())
                .map(|s| format!("{}{s}条", &m[1]))
                .unwrap_or_else(|| m[0].to_owned())
        });
        let mut direct = self.prefix(&grid);
        // A koaza-only name can coincide with an abbreviated official oaza. Prefer
        // that oaza, and still allow a more specific numbered chome below.
        let standalone = direct.as_ref().is_some_and(|(name, _)| {
            self.towns[&name.base]
                .iter()
                .all(|r| r.metadata.oaza_cho.is_none() && r.metadata.chome.is_none())
        });
        if standalone {
            if let Some((name, _)) = &mut direct {
                for prefix in ["大字", "字"] {
                    let qualified = format!("{prefix}{}", name.base);
                    if self.towns.contains_key(&qualified) {
                        name.base = qualified;
                        break;
                    }
                }
            }
        }
        if let Some((parent, rest)) = &direct {
            if !standalone && (rest.is_empty() || rest.starts_with(|c: char| c.is_ascii_digit())) {
                // Keep a two-part house number in the parent town. In N-B-H,
                // N can be a chome when the dataset lists that child.
                return self.abbreviated_chome(parent, rest).or(direct);
            }
        }
        if let Some(formatted) = format_informal_town_name_notation(&grid) {
            if let Some(found) = self.prefix(&formatted) {
                if found.0.base.contains("丁目")
                    && direct
                        .as_ref()
                        .is_none_or(|old| old.0.base.len() < found.0.base.len())
                {
                    return Some(found);
                }
            }
        }
        direct
    }

    fn abbreviated_chome(&self, parent: &TownName, rest: &str) -> Option<(TownName, String)> {
        use crate::util::converter::JapaneseNumber;
        static CHOME: LazyLock<regex::Regex> = LazyLock::new(|| {
            let hyphens = super::HYPHENS;
            regex::Regex::new(&format!("^([0-9]+)[{hyphens}]([0-9]+[{hyphens}][0-9]+)")).unwrap()
        });
        if parent.street_row.is_some() {
            return None;
        }
        let captures = CHOME.captures(rest)?;
        let chome = captures[1].parse::<i8>().ok()?.to_japanese_form()?;
        let base = format!("{}{chome}丁目", parent.base);
        self.towns.contains_key(&base).then(|| {
            let rest = &rest[captures.get(2).unwrap().start()..];
            (
                TownName {
                    base,
                    street_row: None,
                },
                rest.to_owned(),
            )
        })
    }

    fn prefix(&self, input: &str) -> Option<(TownName, String)> {
        let mut key = String::new();
        let mut best = None;
        for (offset, c) in input.char_indices().take(self.max_name_chars) {
            key.push(fold(c));
            let end = offset + c.len_utf8();
            let prefix = &input[..end];
            if let Some((name, _)) = self.towns.get_key_value(prefix) {
                best = Some((name, None, end));
            } else if let Some(name) = self.aliases.get(&key) {
                best = Some((&name.base, name.street_row, end));
            }
        }
        best.map(|(name, street_row, end)| {
            (
                TownName {
                    base: name.clone(),
                    street_row,
                },
                input[end..].to_owned(),
            )
        })
    }
}
