use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex, OnceLock};

use gpui::RenderImage;
use image::Frame;

/// Station art is fetched once, decoded to a small bitmap and kept in memory.
/// One worker thread does the network and decode work, so the UI thread never
/// blocks on an image. Files are also cached on disk, so a second launch shows
/// the same art without a request.
struct Art {
    cache: Arc<Mutex<HashMap<String, Entry>>>,
    tx: Sender<String>,
}

/// One URL is in exactly one of these states, so a failed download can fall
/// through to the next source instead of retrying forever.
#[derive(Clone)]
pub enum State {
    /// Nobody asked for this URL yet.
    Unknown,
    /// The worker is fetching or decoding it now.
    Pending,
    Ready(Arc<RenderImage>),
    /// The request or the decode failed. Do not try again.
    Failed,
}

#[derive(Clone)]
enum Entry {
    Pending,
    Ready(Arc<RenderImage>),
    Failed,
}

static ART: OnceLock<Art> = OnceLock::new();
static GENERATION: AtomicU64 = AtomicU64::new(0);
static ENABLED: AtomicBool = AtomicBool::new(true);

const MAX_BYTES: u64 = 2_000_000;
const MAX_SIDE: u32 = 256;

pub fn init() {
    let cache = Arc::new(Mutex::new(HashMap::new()));
    let (tx, rx) = mpsc::channel::<String>();
    let worker_cache = cache.clone();
    std::thread::Builder::new()
        .name("radiyo-art".into())
        .spawn(move || {
            while let Ok(url) = rx.recv() {
                let image = load(&url);
                let entry = match image {
                    Some(image) => Entry::Ready(image),
                    None => Entry::Failed,
                };
                if let Ok(mut cache) = worker_cache.lock() {
                    cache.insert(url, entry);
                }
                GENERATION.fetch_add(1, Ordering::Relaxed);
            }
        })
        .ok();
    let _ = ART.set(Art { cache, tx });
}

/// Where a URL stands: unknown, in flight, decoded or failed.
pub fn state(url: &str) -> State {
    let Some(art) = ART.get() else {
        return State::Unknown;
    };
    let Ok(cache) = art.cache.lock() else {
        return State::Unknown;
    };
    match cache.get(url) {
        Some(Entry::Ready(image)) => State::Ready(image.clone()),
        Some(Entry::Pending) => State::Pending,
        Some(Entry::Failed) => State::Failed,
        None => State::Unknown,
    }
}

/// Ask for a URL once. A second call while the first is in flight does nothing.
pub fn request(url: &str) {
    if !ENABLED.load(Ordering::Relaxed) {
        return;
    }
    let Some(art) = ART.get() else {
        return;
    };
    let Ok(mut cache) = art.cache.lock() else {
        return;
    };
    if cache.contains_key(url) {
        return;
    }
    cache.insert(url.to_string(), Entry::Pending);
    drop(cache);
    let _ = art.tx.send(url.to_string());
}

/// Bumped after every finished download, so the UI can repaint.
pub fn generation() -> u64 {
    GENERATION.load(Ordering::Relaxed)
}

pub fn set_enabled(enabled: bool) {
    ENABLED.store(enabled, Ordering::Relaxed);
}

pub fn enabled() -> bool {
    ENABLED.load(Ordering::Relaxed)
}

/// Drops the memory cache and the files on disk.
pub fn clear() {
    if let Some(art) = ART.get() {
        if let Ok(mut cache) = art.cache.lock() {
            cache.clear();
        }
    }
    let dir = crate::storage::cache_dir();
    if let Ok(entries) = std::fs::read_dir(&dir) {
        for entry in entries.flatten() {
            let _ = std::fs::remove_file(entry.path());
        }
    }
    GENERATION.fetch_add(1, Ordering::Relaxed);
}

fn load(url: &str) -> Option<Arc<RenderImage>> {
    let path = crate::storage::cache_dir().join(format!("{}.img", key(url)));
    let bytes = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(_) => {
            let bytes = fetch(url)?;
            let _ = std::fs::write(&path, &bytes);
            bytes
        }
    };
    decode(&bytes)
}

fn fetch(url: &str) -> Option<Vec<u8>> {
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(std::time::Duration::from_secs(6))
        .timeout(std::time::Duration::from_secs(10))
        .build();
    let response = agent
        .get(url)
        .set("User-Agent", "Radiyo/1.0 (desktop)")
        .call()
        .ok()?;
    let mut bytes = Vec::new();
    use std::io::Read;
    response
        .into_reader()
        .take(MAX_BYTES)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.is_empty() { None } else { Some(bytes) }
}

fn decode(bytes: &[u8]) -> Option<Arc<RenderImage>> {
    let image = image::load_from_memory(bytes).ok()?;
    let small = image.thumbnail(MAX_SIDE, MAX_SIDE).to_rgba8();
    let frame = Frame::new(small);
    Some(Arc::new(RenderImage::new(vec![frame])))
}

fn key(url: &str) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    url.hash(&mut hasher);
    hasher.finish()
}

#[cfg(test)]
mod tests {
    #[test]
    fn decodes_a_png_to_a_render_image() {
        let bytes = include_bytes!("../assets/branding/icon.png");
        let image = super::decode(bytes).expect("decode png");
        let size = image.size(0);
        assert!(size.width.0 > 0 && size.height.0 > 0);
        assert!(size.width.0 <= super::MAX_SIDE as i32);
    }

    #[test]
    fn rejects_garbage() {
        assert!(super::decode(b"not an image").is_none());
    }
}

#[cfg(test)]
mod live_tests {
    #[test]
    #[ignore = "needs the network"]
    fn fetches_and_decodes_a_station_logo() {
        let image = super::load("https://icecast.walmradio.com:8443/classic.jpg");
        assert!(image.is_some(), "logo did not load");
    }

    #[test]
    #[ignore = "needs the network"]
    fn fetches_a_curated_cover_from_the_cdn() {
        let mut station =
            crate::model::Station::new("13f26139-b4eb-44b6-8296-dbf973b8ab8e", "Antenna");
        station.country_code = "RW".into();
        let url = crate::cdn::url_for(&station).expect("cover url");
        let image = super::load(&url);
        assert!(image.is_some(), "cover did not load from {url}");
    }
}
