use serde::{Deserialize, Serialize};

/// The one shape every screen reads. Kinds of origin:
/// `radio-browser` (server uuid), `curated:<country>-<slug>`, `custom:<slug>`.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Station {
    pub id: String,
    pub name: String,
    pub tagline: String,
    pub genre: String,
    pub tags: Vec<String>,
    pub country: String,
    pub country_code: String,
    pub city: String,
    pub stream_url: String,
    pub bitrate: String,
    pub codec: String,
    pub homepage: String,
    pub favicon: String,
    pub votes: u32,
}

impl Station {
    pub fn new(id: impl Into<String>, name: impl Into<String>) -> Self {
        let id = id.into();
        let name = name.into();
        Self {
            id,
            name,
            tagline: String::new(),
            genre: String::new(),
            tags: Vec::new(),
            country: String::new(),
            country_code: String::new(),
            city: String::new(),
            stream_url: String::new(),
            bitrate: String::new(),
            codec: String::new(),
            homepage: String::new(),
            favicon: String::new(),
            votes: 0,
        }
    }

    /// "Jazz · Kigali, Rwanda" without empty separators.
    pub fn subtitle(&self) -> String {
        let mut parts: Vec<String> = Vec::new();
        if !self.genre.is_empty() {
            parts.push(self.genre.clone());
        }
        let place: Vec<&str> = [self.city.as_str(), self.country.as_str()]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect();
        if !place.is_empty() {
            parts.push(place.join(", "));
        }
        if parts.is_empty() {
            self.country.clone()
        } else {
            parts.join(" · ")
        }
    }

    pub fn quality(&self) -> String {
        match (self.codec.is_empty(), self.bitrate.is_empty()) {
            (false, false) => format!("{} · {}", self.codec, self.bitrate),
            (false, true) => self.codec.clone(),
            (true, false) => self.bitrate.clone(),
            (true, true) => "Live stream".into(),
        }
    }

    /// Codecs rodio + symphonia can decode. AAC has no pure-Rust decoder.
    pub fn is_playable_codec(codec: &str) -> bool {
        let codec = codec.to_ascii_lowercase();
        if codec.is_empty() || codec == "unknown" {
            return true;
        }
        ["mp3", "mpeg", "ogg", "vorbis", "flac", "wav", "pcm"]
            .iter()
            .any(|ok| codec.contains(ok))
    }

    pub fn is_playable(&self) -> bool {
        (self.stream_url.starts_with("http://") || self.stream_url.starts_with("https://"))
            && !self.stream_url.contains("onlineradiobox")
            && Self::is_playable_codec(&self.codec)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Genre {
    pub id: String,
    pub label: String,
    pub count: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Country {
    pub code: String,
    pub name: String,
    pub count: u32,
}

/// Curated stream list shipped inside the binary.
#[derive(Deserialize)]
pub struct CuratedFile {
    pub regions: Vec<CuratedRegion>,
}

#[derive(Deserialize)]
pub struct CuratedRegion {
    pub countries: Vec<CuratedCountry>,
}

#[derive(Deserialize)]
pub struct CuratedCountry {
    pub code: String,
    pub name: String,
    pub stations: Vec<CuratedStation>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CuratedStation {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub city: String,
    #[serde(default)]
    pub genre: String,
    #[serde(default)]
    pub tags: Vec<String>,
    pub stream_url: String,
    #[serde(default)]
    pub codec: String,
    #[serde(default)]
    pub bitrate: String,
    #[serde(default)]
    pub homepage: String,
    #[serde(default)]
    pub favicon: String,
}

impl CuratedStation {
    pub fn into_station(self, country: &CuratedCountry) -> Station {
        let mut station = Station::new(self.id, self.name);
        station.tagline = [self.genre.clone(), self.city.clone()]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" · ");
        station.genre = self.genre;
        station.tags = self.tags;
        station.country = country.name.clone();
        station.country_code = country.code.clone();
        station.city = self.city;
        station.stream_url = self.stream_url;
        station.codec = self.codec;
        station.bitrate = self.bitrate;
        station.homepage = self.homepage;
        station.favicon = self.favicon;
        station
    }
}
