//! Native parsing against a local or HTTP(S) Geolonia v2 dataset.
mod dataset;
mod detail;
mod source;
pub use dataset::MachiAza;
pub use source::DEFAULT_V2_URL;
use source::Source;

use crate::domain::geolonia::entity::Address;
use crate::domain::geolonia::error::{Error, ParseErrorKind};
use crate::tokenizer::{End, Tokenizer};
use dataset::{Place, Prefecture};
use detail::DetailCache;
use serde::Serialize;
use serde_json::Value;
use std::{
    collections::HashMap,
    io,
    path::Path,
    sync::{Arc, LazyLock},
};

/// WGS84 coordinates and the dataset level that supplied them.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Point {
    pub lat: f64,
    pub lng: f64,
    pub level: u8,
}

#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Metadata {
    pub input: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub prefecture: Option<Arc<Value>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub city: Option<Arc<Value>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub machi_aza: Option<Arc<MachiAza>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rsdt: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chiban: Option<Value>,
}

/// The deepest matched address, its coordinates, and the source records.
#[derive(Debug, Default, Serialize)]
pub struct NormalizedAddress {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pref: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub city: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub town: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub addr: Option<String>,
    pub other: String,
    pub level: u8,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub point: Option<Point>,
    pub metadata: Metadata,
}

/// The existing town/rest split alongside the normalized v2 address.
#[derive(Debug, Serialize)]
pub struct V2ParseResult {
    pub address: Address,
    pub error: Option<Error>,
    pub normalized: NormalizedAddress,
}

/// Result type used by the local v2 API.
pub type LocalParseResult = V2ParseResult;

impl NormalizedAddress {
    fn finish(mut self, tokenizer: Tokenizer<End>, error: Option<ParseErrorKind>) -> V2ParseResult {
        let address = Address::from(tokenizer);
        if self.level < 3 {
            self.other = address.rest.clone();
        }
        V2ParseResult {
            address,
            error: error.map(Error::new_parse_error),
            normalized: self,
        }
    }

    fn set_point(&mut self, place: &Place) {
        self.point = place.point.or(self.point);
    }
}

/// A v2 parser that shares decoded municipality data and cached detail sections across calls.
pub struct V2Parser {
    source: Source,
    prefs: HashMap<String, Prefecture>,
    details: DetailCache,
}

/// The original name for a v2 parser opened from a local directory.
pub type LocalParser = V2Parser;

impl V2Parser {
    /// Load ja.json and the town files of all listed municipalities.
    pub fn open(root: impl AsRef<Path>) -> io::Result<Self> {
        Self::from_source(Source::Directory(root.as_ref().canonicalize()?))
    }

    /// Fetch the national v2 index. Municipality lists and detail ranges are loaded
    /// on demand and cached across calls. Use a blocking thread in an async runtime.
    pub fn from_url(url: &str) -> io::Result<Self> {
        Self::from_source(Source::from_url(url)?)
    }

    fn from_source(mut source: Source) -> io::Result<Self> {
        Ok(Self {
            prefs: dataset::load(&mut source)?,
            source,
            details: DetailCache::default(),
        })
    }

    /// Parse through house/parcel level when the snapshot advertises detail records.
    pub fn parse(&self, address: &str) -> io::Result<V2ParseResult> {
        self.parse_with_level(address, 8)
    }

    /// Return the flat normalize-japanese-addresses result at the requested maximum level.
    pub fn normalize(&self, address: &str, level: u8) -> io::Result<NormalizedAddress> {
        Ok(self.parse_with_level(address, level)?.normalized)
    }

    /// Parse up to level 1 (prefecture), 2 (municipality), 3 (town), or 8 (house or parcel).
    pub fn parse_with_level(&self, address: &str, level: u8) -> io::Result<V2ParseResult> {
        if !matches!(level, 1 | 2 | 3 | 8) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "level must be 1, 2, 3 or 8",
            ));
        }
        let mut result = NormalizedAddress::default();
        result.metadata.input = address.to_owned();
        let (pref_name, tokenizer) = match Tokenizer::new(address).read_prefecture() {
            Ok(found) => found,
            Err(end) => return Ok(result.finish(end, Some(ParseErrorKind::Prefecture))),
        };
        let name = pref_name.name_ja();
        let pref = self.prefs.get(name).ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::NotFound,
                format!("prefecture {name} is outside this snapshot"),
            )
        })?;
        result.pref = Some(name.to_owned());
        result.level = 1;
        result.set_point(&pref.place);
        result.metadata.prefecture = Some(pref.place.metadata.clone());
        if level == 1 {
            return Ok(result.finish(tokenizer.finish(), None));
        }
        let city_match = tokenizer.read_city(&pref.names).or_else(|unmatched| {
            #[cfg(feature = "city-name-correction")]
            {
                unmatched.read_city_with_county_name_completion(&pref.names)
            }
            #[cfg(not(feature = "city-name-correction"))]
            {
                Err(unmatched.finish())
            }
        });
        let (name, tokenizer) = match city_match {
            Ok(found) => found,
            Err(end) => return Ok(result.finish(end, Some(ParseErrorKind::City))),
        };
        let city = &pref.cities[&name];
        result.city = Some(name);
        result.level = 2;
        result.set_point(&city.place);
        result.metadata.city = Some(city.place.metadata.clone());
        if level == 2 {
            return Ok(result.finish(tokenizer.finish(), None));
        }
        let town_index = city.towns(&self.source)?;
        let (town, mut tokenizer) = match tokenizer.read_town_with(|s| town_index.find(s)) {
            Ok(found) => found,
            Err(end) => return Ok(result.finish(end, Some(ParseErrorKind::Town))),
        };
        result.level = 3;
        let base = town.base;
        let towns = &town_index.towns[&base];
        let raw_rest = tokenizer.rest.as_str();
        let matched = match town.street_row {
            Some(index) => Some((&towns[index], raw_rest)),
            None => towns
                .iter()
                .find_map(|row| row.after_koaza(raw_rest).map(|rest| (row, rest))),
        };
        let (full_name, rest) = match matched {
            Some((row, rest)) => {
                result.metadata.machi_aza = Some(row.metadata.clone());
                let point = row.metadata.point.or_else(|| {
                    towns
                        .iter()
                        .find(|parent| parent.suffix.is_empty())
                        .and_then(|parent| parent.metadata.point)
                });
                if let Some([lng, lat]) = point {
                    result.point = Some(Point { lng, lat, level: 3 });
                }
                (format!("{base}{}", row.suffix), rest)
            }
            None => (base, raw_rest),
        };
        let AddressNumber {
            number,
            suffix,
            formatted,
        } = address_number(rest);
        result.other = format!("{number}{suffix}");
        if let Some((row, _)) = matched.filter(|_| level == 8 && !number.is_empty()) {
            for (kind, range) in [("住居表示", row.residential), ("地番", row.parcel)] {
                let Some(range) = range else { continue };
                let Some(detail) = self.details.lookup(
                    &self.source,
                    &city.path,
                    kind,
                    &full_name,
                    range,
                    &number,
                )?
                else {
                    continue;
                };
                result.level = 8;
                result.point = detail.point.or(result.point);
                result.addr = Some(number);
                result.other = suffix.to_owned();
                if kind == "住居表示" {
                    result.metadata.rsdt = Some(detail.metadata);
                } else {
                    result.metadata.chiban = Some(detail.metadata);
                }
                break;
            }
        }
        if let Some(formatted) = formatted {
            let start = raw_rest.len() - rest.trim_start().len();
            let end = raw_rest.len() - suffix.len();
            tokenizer.rest.replace_range(start..end, &formatted);
        }
        result.town = Some(full_name);
        Ok(result.finish(tokenizer.finish(), None))
    }
}

fn japanese_number(text: &str) -> Option<u32> {
    if text.is_empty() {
        return None;
    }
    let mut total: u32 = 0;
    let mut digits: u32 = 0;
    for c in text.chars() {
        match c {
            '千' | '百' | '十' => {
                let unit = match c {
                    '千' => 1000,
                    '百' => 100,
                    _ => 10,
                };
                total = total.checked_add(digits.max(1).checked_mul(unit)?)?;
                digits = 0;
            }
            _ => {
                let digit = "〇一二三四五六七八九".chars().position(|x| x == c)? as u32;
                digits = digits.checked_mul(10)?.checked_add(digit)?;
            }
        }
    }
    total.checked_add(digits)
}

const HYPHENS: &str = "-－﹣−‐⁃‑‒–—﹘―⎯⏤ーｰ─━";

struct AddressNumber<'a> {
    number: String,
    suffix: &'a str,
    formatted: Option<String>,
}

fn address_number(rest: &str) -> AddressNumber<'_> {
    static NUMBER: LazyLock<regex::Regex> = LazyLock::new(|| {
        let digits = r"([0-9]+|[〇一二三四五六七八九十百千]+)";
        let separator = format!("(?:番地?の?|の|[{HYPHENS}])");
        regex::Regex::new(&format!(
            "^[{HYPHENS}]?{digits}(?:{separator}{digits})?(?:{separator}{digits})?(?:番地?|号)?"
        ))
        .unwrap()
    });
    let rest = rest.trim_start();
    let Some(m) = NUMBER.captures(rest) else {
        return AddressNumber {
            number: String::new(),
            suffix: rest,
            formatted: None,
        };
    };
    let components = (1..=3)
        .filter_map(|i| {
            m.get(i).map(|s| {
                japanese_number(s.as_str())
                    .map(|n| n.to_string())
                    .unwrap_or_else(|| s.as_str().to_owned())
            })
        })
        .collect::<Vec<_>>();
    let end = m.get(0).unwrap().end();
    let formatted = match components.as_slice() {
        [block, house, ..] if cfg!(feature = "format-house-number") => {
            // Keep the third component's original separator, digits and suffix (e.g. -101号).
            let tail = if m.get(3).is_some() {
                &rest[m.get(2).unwrap().end()..end]
            } else {
                ""
            };
            Some(format!("{block}番{house}号{tail}"))
        }
        _ => None,
    };
    AddressNumber {
        number: components.join("-"),
        suffix: &rest[end..],
        formatted,
    }
}
