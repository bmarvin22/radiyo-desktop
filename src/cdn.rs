//! Curated cover art from the same jsDelivr CDN the mobile app uses.
//!
//! `assets/data/artwork.tsv` is generated from the mobile app's
//! `assets/stations/{de,rw}/stations.json`: the directory id and station name
//! maps that also publish the covers. Sections are sorted, so a lookup is a
//! binary search over the embedded text and needs no extra request.

use std::sync::OnceLock;

use crate::model::Station;

/// The artwork repo and ref, as in the mobile app's `artwork.config.json`.
const BASE: &str = "https://cdn.jsdelivr.net/gh/bmarvin22/radiyo-artwork@main";

const DATA: &str = include_str!("../assets/data/artwork.tsv");

type Rows = Vec<(&'static str, &'static str)>;

#[derive(Default)]
struct Tables {
    de_covers: Rows,
    de_names: Rows,
    rw_covers: Rows,
    rw_names: Rows,
}

/// The tables are built on the first cover draw, so launch stays as fast as it
/// is today.
fn tables() -> &'static Tables {
    static TABLES: OnceLock<Tables> = OnceLock::new();
    TABLES.get_or_init(|| {
        let mut tables = Tables::default();
        let mut rows = &mut tables.de_covers;
        for line in DATA.lines() {
            if let Some(section) = line.strip_prefix("## ") {
                rows = match section.trim() {
                    "de/covers" => &mut tables.de_covers,
                    "de/names" => &mut tables.de_names,
                    "rw/covers" => &mut tables.rw_covers,
                    _ => &mut tables.rw_names,
                };
                continue;
            }
            if line.starts_with('#') {
                continue;
            }
            if let Some((key, file)) = line.split_once('\t') {
                if !key.is_empty() && !file.is_empty() {
                    rows.push((key, file));
                }
            }
        }
        tables
    })
}

fn find<'a>(rows: &'a Rows, key: &str) -> Option<&'a str> {
    if rows.is_empty() || key.is_empty() {
        return None;
    }
    let index = rows.binary_search_by(|(k, _)| (*k).cmp(key)).ok()?;
    Some(rows[index].1)
}

/// The same folding the mobile app applies: accents and punctuation become a
/// single space, so "92.8 Radio O" and "92 8 radio o" are one name.
fn normalize(name: &str) -> String {
    let mut raw = String::with_capacity(name.len());
    for ch in name.to_lowercase().chars() {
        raw.push(if ch.is_alphanumeric() { ch } else { ' ' });
    }
    raw.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn german_file(station: &Station) -> Option<&'static str> {
    let tables = tables();
    if let Some(file) = find(&tables.de_covers, &station.id) {
        return Some(file);
    }
    let file = find(&tables.de_names, &normalize(&station.name))?;
    if station.country_code.eq_ignore_ascii_case("DE") {
        return Some(file);
    }
    // Some RADIO PSR feeds carry a non-German country in the directory; the
    // network prefix still identifies the stream, so use its curated tile.
    let name = station.name.to_ascii_lowercase();
    if name.starts_with("psr") || name.starts_with("radio psr") {
        return Some(file);
    }
    None
}

fn rwandan_file(station: &Station) -> Option<&'static str> {
    let tables = tables();
    if let Some(file) = find(&tables.rw_covers, &station.id) {
        return Some(file);
    }
    if !station.country_code.eq_ignore_ascii_case("RW") {
        return None;
    }
    find(&tables.rw_names, &normalize(&station.name))
}

/// The cover path inside the artwork repo, for example `rw/radio-rwanda.webp`.
fn file_for(station: &Station) -> Option<String> {
    if let Some(file) = german_file(station) {
        return Some(format!("de/{file}"));
    }
    rwandan_file(station).map(|file| format!("rw/{file}"))
}

/// The curated cover URL for a station, or None when it has no curated art.
pub fn url_for(station: &Station) -> Option<String> {
    file_for(station).map(|file| format!("{BASE}/{file}"))
}

/// Art to try for a station, best first: the curated cover, then the favicon
/// the directory lists. Only planned copies are used, never a fetched one.
pub fn candidates(station: &Station) -> Vec<String> {
    let mut out = Vec::with_capacity(2);
    if let Some(url) = url_for(station) {
        out.push(url);
    }
    let favicon = station.favicon.trim();
    if favicon.starts_with("http") {
        out.push(favicon.to_string());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn station(id: &str, name: &str, country: &str) -> Station {
        let mut station = Station::new(id, name);
        station.country_code = country.into();
        station
    }

    #[test]
    fn ids_resolve_to_a_cdn_url() {
        let url = url_for(&station(
            "13f26139-b4eb-44b6-8296-dbf973b8ab8e",
            "Anything",
            "RW",
        ));
        assert_eq!(
            url.as_deref(),
            Some("https://cdn.jsdelivr.net/gh/bmarvin22/radiyo-artwork@main/rw/antenna-web-kigali.webp")
        );
    }

    #[test]
    fn curated_rwandan_rows_fall_back_to_the_name() {
        let url = url_for(&station("curated:rw-magic-fm", "Magic FM", "RW"));
        assert!(url.is_some_and(|url| url.ends_with("/rw/magic-fm.webp")));
    }

    #[test]
    fn german_names_only_match_german_rows() {
        assert!(url_for(&station("x", "Antenne AC", "DE")).is_some());
        assert!(url_for(&station("x", "Antenne AC", "AT")).is_none());
    }

    #[test]
    fn a_station_without_art_gets_its_favicon_only() {
        let mut local = station("x", "Some Local Radio", "FR");
        assert!(candidates(&local).is_empty());
        local.favicon = "https://example.com/logo.png".into();
        assert_eq!(candidates(&local), vec!["https://example.com/logo.png"]);
    }
}
