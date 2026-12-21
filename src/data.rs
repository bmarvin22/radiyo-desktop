use std::collections::HashMap;

use serde::Deserialize;

use crate::model::{Country, CuratedFile, Genre, Station};

/// Tags the Browse screen offers. Real counts come from Radio Browser, so the
/// list stays useful instead of full of `usa` / `pop` noise.
pub const CURATED_TAGS: [(&str, &str); 10] = [
    ("jazz", "Jazz"),
    ("classical", "Classical"),
    ("ambient", "Ambient"),
    ("electronic", "Electronic"),
    ("rock", "Rock"),
    ("pop", "Pop"),
    ("hip-hop", "Hip-hop"),
    ("news", "News"),
    ("chillout", "Chillout"),
    ("blues", "Blues"),
];

const HOSTS: [&str; 3] = [
    "https://de2.api.radio-browser.info",
    "https://de1.api.radio-browser.info",
    "https://nl1.api.radio-browser.info",
];

const USER_AGENT: &str = "Radiyo/1.0 (desktop)";

fn get_json(path: &str) -> Result<serde_json::Value, String> {
    let mut last_error = String::from("No Radio Browser server answered");
    for host in HOSTS {
        let url = format!("{host}{path}");
        match ureq::get(&url)
            .set("User-Agent", USER_AGENT)
            .timeout(std::time::Duration::from_secs(12))
            .call()
        {
            Ok(response) => match response.into_json::<serde_json::Value>() {
                Ok(value) => return Ok(value),
                Err(err) => {
                    last_error = format!("Bad reply from Radio Browser: {err}");
                }
            },
            Err(err) => {
                eprintln!("Radio Browser request failed for {url}: {err}");
                last_error = format!("Could not reach Radio Browser: {err}");
            }
        }
    }
    Err(last_error)
}

/// Radio Browser sends `null` for fields such as `city`. Treat it as empty so
/// one missing value cannot drop the whole page.
fn null_as_empty<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<String, D::Error> {
    Ok(Option::<String>::deserialize(deserializer)?.unwrap_or_default())
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
struct RawStation {
    #[serde(default, deserialize_with = "null_as_empty")]
    stationuuid: String,
    #[serde(default, deserialize_with = "null_as_empty")]
    name: String,
    #[serde(default, deserialize_with = "null_as_empty")]
    tags: String,
    #[serde(default, deserialize_with = "null_as_empty")]
    country: String,
    #[serde(default, deserialize_with = "null_as_empty")]
    countrycode: String,
    #[serde(default, deserialize_with = "null_as_empty")]
    state: String,
    #[serde(default, deserialize_with = "null_as_empty")]
    city: String,
    #[serde(default, deserialize_with = "null_as_empty")]
    url_resolved: String,
    #[serde(default, deserialize_with = "null_as_empty")]
    url: String,
    #[serde(default, deserialize_with = "null_as_empty")]
    homepage: String,
    #[serde(default, deserialize_with = "null_as_empty")]
    favicon: String,
    #[serde(default, deserialize_with = "null_as_empty")]
    codec: String,
    #[serde(default)]
    bitrate: u32,
    #[serde(default)]
    votes: u32,
    #[serde(default)]
    clickcount: u32,
}

fn map_station(raw: RawStation) -> Option<Station> {
    let stream_url = if raw.url_resolved.is_empty() {
        raw.url.clone()
    } else {
        raw.url_resolved.clone()
    };
    if raw.name.trim().is_empty() || stream_url.is_empty() {
        return None;
    }
    let tags: Vec<String> = raw
        .tags
        .split(',')
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty())
        .take(8)
        .collect();
    let genre = tags
        .first()
        .map(|t| title_case(t))
        .unwrap_or_else(|| "Radio".into());
    let place = if raw.city.is_empty() {
        raw.state.clone()
    } else {
        raw.city.clone()
    };
    let mut station = Station::new(raw.stationuuid.clone(), raw.name.trim().to_string());
    station.tagline = [genre.clone(), place.clone(), raw.country.clone()]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" · ");
    station.genre = genre;
    station.tags = tags;
    station.country = display_country(&raw.country);
    station.country_code = raw.countrycode;
    station.city = place;
    station.stream_url = stream_url;
    station.codec = raw.codec.to_uppercase();
    station.bitrate = if raw.bitrate > 0 {
        format!("{} kbps", raw.bitrate)
    } else {
        String::new()
    };
    station.homepage = raw.homepage;
    station.favicon = raw.favicon;
    station.votes = raw.votes;
    Some(station)
}

fn title_case(text: &str) -> String {
    let mut out = String::new();
    for (index, word) in text.split_whitespace().enumerate() {
        if index > 0 {
            out.push(' ');
        }
        let mut chars = word.chars();
        if let Some(first) = chars.next() {
            out.extend(first.to_uppercase());
            out.push_str(chars.as_str());
        }
    }
    if out.is_empty() { text.to_string() } else { out }
}

fn stations_from(value: serde_json::Value) -> Vec<Station> {
    let serde_json::Value::Array(items) = value else {
        return Vec::new();
    };
    let mut seen = std::collections::HashSet::new();
    let out: Vec<Station> = items
        .into_iter()
        .filter_map(|item| match serde_json::from_value::<RawStation>(item) {
            Ok(raw) => Some(raw),
            Err(err) => {
                None
            }
        })
        .filter_map(map_station)
        .filter(|station| station.is_playable())
        .filter(|station| seen.insert(station.id.clone()))
        .collect();
    out
}

/// Most played stations overall. One request feeds the Discover list and its
/// country and genre tags.
pub fn popular(limit: usize) -> Result<Vec<Station>, String> {
    let value = get_json(&format!(
        "/json/stations/search?limit={limit}&order=clickcount&reverse=true&hidebroken=true"
    ))?;
    Ok(stations_from(value))
}

/// Stations per page. The mobile app asks for 30 at a time; a desktop window
/// shows more rows at once, so it asks for 60.
pub const PAGE_SIZE: usize = 60;

/// How a station list is ordered. The directory sorts on its side, so every
/// page comes in the same order.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ListSort {
    Plays,
    Name,
}

impl ListSort {
    fn query(self) -> &'static str {
        match self {
            ListSort::Plays => "order=clickcount&reverse=true",
            ListSort::Name => "order=name&reverse=false",
        }
    }
}

/// One page of a station list, and whether the directory has another page.
pub struct StationPage {
    pub stations: Vec<Station>,
    pub has_more: bool,
}

/// The request asks for one row more than the page. A full page therefore
/// means there is another page, the same trick the mobile app uses.
fn page_from(value: serde_json::Value, limit: usize) -> StationPage {
    // Count the rows the directory sent, before the playable filter drops any:
    // a dropped row must not make the last page look like the end.
    let rows = match &value {
        serde_json::Value::Array(items) => items.len(),
        _ => 0,
    };
    let mut stations = stations_from(value);
    let has_more = rows > limit;
    stations.truncate(limit);
    StationPage { stations, has_more }
}

pub fn tag_page(
    tag: &str,
    sort: ListSort,
    offset: usize,
    limit: usize,
) -> Result<StationPage, String> {
    let value = get_json(&format!(
        "/json/stations/bytagexact/{}?limit={}&offset={}&{}&hidebroken=true",
        urlencode(tag),
        limit + 1,
        offset,
        sort.query()
    ))?;
    Ok(page_from(value, limit))
}

pub fn country_page(
    code: &str,
    sort: ListSort,
    offset: usize,
    limit: usize,
) -> Result<StationPage, String> {
    let value = get_json(&format!(
        "/json/stations/bycountrycodeexact/{}?limit={}&offset={}&{}&hidebroken=true",
        urlencode(code),
        limit + 1,
        offset,
        sort.query()
    ))?;
    Ok(page_from(value, limit))
}

pub fn search(name: &str) -> Result<Vec<Station>, String> {
    if name.trim().is_empty() {
        return Ok(Vec::new());
    }
    let value = get_json(&format!(
        "/json/stations/search?name={}&limit=60&order=clickcount&reverse=true&hidebroken=true",
        urlencode(name.trim())
    ))?;
    Ok(stations_from(value))
}

#[derive(Deserialize)]
struct RawCountry {
    #[serde(default, deserialize_with = "null_as_empty")]
    name: String,
    #[serde(default)]
    iso_3166_1: String,
    #[serde(default)]
    stationcount: u32,
}

pub fn countries() -> Result<Vec<Country>, String> {
    let value = get_json(
        "/json/countries?order=stationcount&reverse=true&hidebroken=true&limit=400",
    )?;
    let raws: Vec<RawCountry> = serde_json::from_value(value).unwrap_or_default();
    let mut out: Vec<Country> = raws
        .into_iter()
        .filter(|c| !c.name.is_empty() && !c.iso_3166_1.is_empty())
        .map(|c| Country {
            code: c.iso_3166_1,
            name: c.name,
            count: c.stationcount,
        })
        .collect();

    // The curated list adds countries the directory omits (for example Rwanda
    // counts here stay honest: directory count plus curated rows).
    for country in curated_countries() {
        match out.iter_mut().find(|c| c.code == country.0) {
            Some(existing) => existing.count += country.2,
            None => out.push(Country {
                code: country.0,
                name: country.1,
                count: country.2,
            }),
        }
    }
    out.sort_by(|a, b| b.count.cmp(&a.count));
    Ok(out)
}

#[derive(Deserialize)]
struct RawTag {
    #[serde(default, deserialize_with = "null_as_empty")]
    name: String,
    #[serde(default)]
    stationcount: u32,
}

pub fn genres() -> Result<Vec<Genre>, String> {
    let value = get_json("/json/tags?order=stationcount&reverse=true&hidebroken=true&limit=500")?;
    let raws: Vec<RawTag> = serde_json::from_value(value).unwrap_or_default();
    let mut counts: HashMap<String, u32> = HashMap::new();
    for raw in raws {
        counts.insert(raw.name.to_ascii_lowercase(), raw.stationcount);
    }
    Ok(CURATED_TAGS
        .iter()
        .map(|(id, label)| Genre {
            id: (*id).into(),
            label: (*label).into(),
            count: *counts.get(*id).unwrap_or(&0),
        })
        .collect())
}

/// The verified East and Central African streams, compiled into the binary.
pub fn curated_stations() -> Vec<Station> {
    let file: CuratedFile =
        serde_json::from_str(include_str!("../assets/data/east-central-africa.json"))
            .unwrap_or(CuratedFile { regions: vec![] });
    let mut out = Vec::new();
    for region in file.regions {
        for country in region.countries {
            let meta = crate::model::CuratedCountry {
                code: country.code.clone(),
                name: country.name.clone(),
                stations: Vec::new(),
            };
            for station in country.stations {
                out.push(station.into_station(&meta));
            }
        }
    }
    out
}

/// (code, name, count) for the curated set, merged into the country list.
pub fn curated_countries() -> Vec<(String, String, u32)> {
    let file: CuratedFile =
        serde_json::from_str(include_str!("../assets/data/east-central-africa.json"))
            .unwrap_or(CuratedFile { regions: vec![] });
    let mut out = Vec::new();
    for region in file.regions {
        for country in region.countries {
            if country.stations.is_empty() {
                continue;
            }
            out.push((country.code, country.name, country.stations.len() as u32));
        }
    }
    out
}

pub fn curated_for_country(code: &str) -> Vec<Station> {
    curated_stations()
        .into_iter()
        .filter(|s| s.country_code.eq_ignore_ascii_case(code))
        .collect()
}

/// Curated rows also answer name searches.
pub fn curated_search(query: &str) -> Vec<Station> {
    let query = query.to_ascii_lowercase();
    curated_stations()
        .into_iter()
        .filter(|s| {
            s.name.to_ascii_lowercase().contains(&query)
                || s.city.to_ascii_lowercase().contains(&query)
                || s.tags.iter().any(|t| t.to_ascii_lowercase().contains(&query))
        })
        .collect()
}

pub fn urlencode(text: &str) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char)
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

/// The API asks clients to report plays so popularity ordering stays useful.
pub fn count_click(uuid: &str) {
    if uuid.is_empty() || uuid.starts_with("curated:") || uuid.starts_with("custom:") {
        return;
    }
    let path = format!("/json/url/{}", urlencode(uuid));
    let _ = std::thread::Builder::new()
        .name("radiyo-click".into())
        .spawn(move || {
            let _ = get_json(&path);
        });
}

/// Open a stream once before saving it, so a dead link cannot land in Saved.
/// Returns the codec and bitrate label the stream reports.
pub fn check_stream(url: &str) -> Result<(String, String), String> {
    let response = ureq::get(url)
        .set("User-Agent", USER_AGENT)
        .timeout(std::time::Duration::from_secs(10))
        .call()
        .map_err(|err| format!("The stream did not answer: {err}"))?;
    let content_type = response
        .header("content-type")
        .unwrap_or("")
        .to_ascii_lowercase();
    let codec = if content_type.contains("mpeg") {
        "MP3"
    } else if content_type.contains("ogg") {
        "OGG"
    } else if content_type.contains("flac") {
        "FLAC"
    } else if content_type.contains("wav") {
        "WAV"
    } else if content_type.contains("aac") || content_type.contains("mp4") {
        return Err("This stream is AAC, which this build cannot decode. Try an MP3 stream.".into());
    } else {
        "MP3"
    };
    Ok((codec.to_string(), String::new()))
}

/// Radio Browser writes some names in long form. Shorten them for the UI.
pub fn display_country(name: &str) -> String {
    match name {
        "The United States Of America" => "United States".into(),
        "The Russian Federation" => "Russia".into(),
        other => other
            .strip_prefix("The ")
            .unwrap_or(other)
            .to_string(),
    }
}

pub fn format_count(count: u32) -> String {
    let digits = count.to_string();
    let mut out = String::new();
    for (index, ch) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index) % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

pub fn format_plays(count: u32) -> String {
    if count >= 10_000 {
        format!("{:.1}k", count as f32 / 1000.0)
    } else if count >= 1_000 {
        format!("{:.1}k", count as f32 / 1000.0)
    } else {
        count.to_string()
    }
}

#[cfg(test)]
mod live_tests {
    #[test]
    #[ignore = "needs the network"]
    fn live_popular() {
        match super::popular(5) {
            Ok(list) => println!("LIVE OK: {} stations, first={:?}", list.len(), list.first().map(|s| (&s.name, &s.favicon))),
            Err(err) => println!("LIVE ERR: {err}"),
        }
    }
}
