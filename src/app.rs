use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};

use gpui::{App, AsyncApp, Context, FocusHandle, ScrollHandle, Task, WeakEntity, point, px};

use crate::audio::{Audio, Phase};
use crate::data::{self, ListSort, StationPage};
use crate::model::{Country, Genre, Station};
use crate::storage::{self, HistoryEntry, Prefs};
use crate::theme::{ACCENTS, AccentKey, Palette, ThemeMode};

#[derive(Clone, PartialEq, Debug)]
pub enum Route {
    Discover,
    Browse,
    Genre { id: String, label: String },
    Country { code: String, name: String },
    Countries,
    Saved,
    Settings,
    History,
    Station,
    AddStation,
    Legal { privacy: bool },
}

impl Route {
    pub fn nav_key(&self) -> &'static str {
        match self {
            Route::Discover => "discover",
            Route::Browse | Route::Genre { .. } | Route::Countries | Route::Country { .. } => {
                "browse"
            }
            Route::Saved | Route::AddStation => "saved",
            Route::Settings | Route::Legal { .. } => "settings",
            Route::History => "history",
            Route::Station => "discover",
        }
    }

    pub fn title(&self) -> String {
        match self {
            Route::Discover => "Discover".into(),
            Route::Browse => "Browse".into(),
            Route::Genre { label, .. } => label.clone(),
            Route::Country { name, .. } => name.clone(),
            Route::Countries => "Countries".into(),
            Route::Saved => "Saved".into(),
            Route::Settings => "Settings".into(),
            Route::History => "Recently played".into(),
            Route::Station => "Station".into(),
            Route::AddStation => "Add station".into(),
            Route::Legal { privacy } => {
                if *privacy {
                    "Privacy policy".into()
                } else {
                    "Terms & conditions".into()
                }
            }
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Load<T> {
    pub data: Option<T>,
    pub loading: bool,
    pub error: Option<String>,
}

impl<T> Load<T> {
    pub fn start(&mut self) {
        self.loading = true;
        self.error = None;
    }

    pub fn fail(&mut self, message: String) {
        self.loading = false;
        self.error = Some(message);
    }

    pub fn ready(&mut self, data: T) {
        self.loading = false;
        self.error = None;
        self.data = Some(data);
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Dialog {
    ClearHistory,
    ClearSaved,
    ResetSettings,
    AddStation,
}

enum Msg {
    Popular(Result<Vec<Station>, String>),
    Genres(Result<Vec<Genre>, String>),
    Countries(Result<Vec<Country>, String>),
    List(String, Result<StationPage, String>),
    More(String, Result<StationPage, String>),
    Search(String, Result<Vec<Station>, String>),
    Added(Result<Station, String>),
}

pub struct Radiyo {
    pub focus: FocusHandle,
    pub focused_once: bool,
    pub palette: Palette,
    pub dark: bool,
    pub theme_mode: ThemeMode,
    pub accent_key: AccentKey,
    pub route: Route,
    pub back_stack: Vec<Route>,
    pub prefs: Prefs,
    pub saved: Vec<Station>,
    pub history: Vec<HistoryEntry>,
    pub popular: Load<Vec<Station>>,
    pub genres: Load<Vec<Genre>>,
    pub countries: Load<Vec<Country>>,
    pub list: Load<Vec<Station>>,
    pub list_key: String,
    /// The list has another page on the directory.
    pub list_has_more: bool,
    /// A page request is in flight.
    pub list_more: bool,
    /// Pages asked from the directory so far. The offset counts directory rows,
    /// not the rows left after the playable filter.
    pub list_pages: usize,
    pub list_sort: ListSort,
    pub scroll: ScrollHandle,
    pub query: String,
    pub countries_query: String,
    pub search: Load<Vec<Station>>,
    pub search_query: String,
    pub search_shown: bool,
    pub search_pending: Option<Instant>,
    pub station: Option<Station>,
    pub queue: Vec<Station>,
    pub panel_open: bool,
    /// The window has the system focus. A window that leaves pauses the stream
    /// unless the listener asked for background playback.
    pub window_active: bool,
    /// This app paused the stream because the window left. It starts again
    /// only for the pause it made itself.
    pub paused_by_background: bool,
    pub audio: Audio,
    pub phase: Phase,
    pub phase_station: Option<String>,
    pub started_at: Instant,
    pub sleep_until: Option<Instant>,
    pub volume: f32,
    pub toasts: Vec<(String, Instant)>,
    pub dialog: Option<Dialog>,
    pub add_url: String,
    pub add_name: String,
    pub add_error: Option<String>,
    pub add_busy: bool,
    pub editing: Option<Field>,
    /// The window material last given to the OS, so it is set only on a change.
    pub glass_applied: Option<bool>,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    signature: String,
    _ticker: Option<Task<()>>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Field {
    Search,
    Countries,
    AddUrl,
    AddName,
}

impl Radiyo {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let appearance = storage::load_appearance();
        let prefs = storage::load_prefs();
        let volume = launch_volume(&prefs);
        let (tx, rx) = mpsc::channel();
        let mut app = Self {
            prefs,
            focus: cx.focus_handle(),
            focused_once: false,
            palette: crate::theme::light(),
            dark: false,
            theme_mode: appearance.theme,
            accent_key: appearance.accent,
            route: Route::Discover,
            back_stack: Vec::new(),
            list_has_more: false,
            list_more: false,
            list_pages: 0,
            list_sort: ListSort::Plays,
            scroll: ScrollHandle::new(),
            glass_applied: None,
            saved: storage::load_saved(),
            history: storage::load_history(),
            popular: Load::default(),
            genres: Load::default(),
            countries: Load::default(),
            list: Load::default(),
            list_key: String::new(),
            query: String::new(),
            countries_query: String::new(),
            search: Load::default(),
            search_query: String::new(),
            search_shown: false,
            search_pending: None,
            station: None,
            queue: Vec::new(),
            panel_open: false,
            window_active: true,
            paused_by_background: false,
            audio: Audio::new(volume),
            phase: Phase::Idle,
            phase_station: None,
            started_at: Instant::now(),
            sleep_until: None,
            volume,
            toasts: Vec::new(),
            dialog: None,
            add_url: String::new(),
            add_name: String::new(),
            add_error: None,
            add_busy: false,
            editing: None,
            tx,
            rx,
            signature: String::new(),
            _ticker: None,
        };
        app.apply_theme();
        if app.prefs.resume_last {
            app.station = storage::load_last_station();
        }
        app.load_initial();
        app.start_ticker(cx);
        app
    }

    pub fn apply_theme(&mut self) {
        let system_dark = system_is_dark();
        self.dark = match self.theme_mode {
            ThemeMode::System => system_dark,
            ThemeMode::Light => false,
            ThemeMode::Dark => true,
        };
        self.palette = if self.dark { crate::theme::dark() } else { crate::theme::light() };
        // Liquid Glass: the window itself is blurred, so the large surfaces let
        // the desktop show through. Text keeps full contrast.
        #[cfg(target_os = "macos")]
        if self.prefs.glass {
            self.palette.paper.a = 0.74;
            self.palette.sidebar.a = 0.44;
            self.palette.surface.a = 0.97;
            self.palette.raised.a = 0.66;
        }
        crate::art::set_enabled(self.prefs.show_art);
    }

    pub fn accent_ink(&self) -> gpui::Rgba {
        let accent = crate::theme::accent(self.accent_key);
        if self.dark {
            accent.ink_dark
        } else {
            accent.ink_light
        }
    }

    pub fn accent_fill(&self) -> gpui::Rgba {
        crate::theme::accent(self.accent_key).value
    }

    pub fn on_accent(&self) -> gpui::Rgba {
        crate::theme::accent(self.accent_key).on
    }

    pub fn set_theme(&mut self, mode: ThemeMode) {
        self.theme_mode = mode;
        self.apply_theme();
        storage::save_appearance(self.accent_key, self.theme_mode);
    }

    pub fn set_accent(&mut self, key: AccentKey) {
        self.accent_key = key;
        storage::save_appearance(self.accent_key, self.theme_mode);
    }

    pub fn set_pref(&mut self, f: impl FnOnce(&mut Prefs)) {
        f(&mut self.prefs);
        storage::save_prefs(&self.prefs);
    }

    fn spawn<F>(&self, work: F)
    where
        F: FnOnce() -> Msg + Send + 'static,
    {
        let tx = self.tx.clone();
        std::thread::Builder::new()
            .name("radiyo-load".into())
            .spawn(move || {
                let _ = tx.send(work());
            })
            .ok();
    }

    pub fn load_initial(&mut self) {
        if self.popular.data.is_none() && !self.popular.loading {
            self.reload_popular();
        }
        if self.genres.data.is_none() && !self.genres.loading {
            self.reload_genres();
        }
        if self.countries.data.is_none() && !self.countries.loading {
            self.reload_countries();
        }
    }

    pub fn reload_popular(&mut self) {
        self.popular.start();
        self.spawn(|| Msg::Popular(data::popular(48)));
    }

    pub fn reload_genres(&mut self) {
        self.genres.start();
        self.spawn(|| Msg::Genres(data::genres()));
    }

    pub fn reload_countries(&mut self) {
        self.countries.start();
        self.spawn(|| Msg::Countries(data::countries()));
    }

    pub fn navigate(&mut self, route: Route) {
        if route == self.route {
            return;
        }
        self.back_stack.push(self.route.clone());
        if self.back_stack.len() > 24 {
            self.back_stack.remove(0);
        }
        let key = route.clone();
        self.route = route;
        self.reset_scroll();
        match &key {
            Route::Genre { id, .. } => self.load_list(id.clone(), key.clone()),
            Route::Country { code, .. } => self.load_list(code.clone(), key.clone()),
            Route::Countries => {
                if self.countries.data.is_none() {
                    self.reload_countries();
                }
            }
            Route::Station | Route::AddStation | Route::Legal { .. } => {}
            _ => {}
        }
    }

    fn load_list(&mut self, key: String, route: Route) {
        if self.list_key == key && self.list.data.is_some() {
            return;
        }
        self.list_key = key.clone();
        self.list.start();
        self.list_has_more = false;
        self.list_more = false;
        self.list_pages = 0;
        let cached_key = key.clone();
        let sort = self.list_sort;
        match route {
            Route::Genre { .. } => {
                self.spawn(move || {
                    Msg::List(
                        cached_key.clone(),
                        data::tag_page(&cached_key, sort, 0, data::PAGE_SIZE),
                    )
                });
            }
            Route::Country { .. } => {
                self.spawn(move || {
                    Msg::List(
                        cached_key.clone(),
                        data::country_page(&cached_key, sort, 0, data::PAGE_SIZE),
                    )
                });
            }
            _ => {}
        }
    }

    pub fn reload_list(&mut self) {
        let key = self.list_key.clone();
        let route = self.route.clone();
        let sort = self.list_sort;
        self.list.start();
        self.list_has_more = false;
        self.list_more = false;
        self.list_pages = 0;
        match route {
            Route::Genre { .. } => {
                self.spawn(move || Msg::List(key.clone(), data::tag_page(&key, sort, 0, data::PAGE_SIZE)));
            }
            Route::Country { .. } => {
                self.spawn(move || {
                    Msg::List(key.clone(), data::country_page(&key, sort, 0, data::PAGE_SIZE))
                });
            }
            _ => {}
        }
    }

    /// Ask for the next page of the list on screen. Only a genre page and a
    /// country page hold a list: any other page that scrolls, such as a station
    /// page, must not ask the directory for rows and must not touch the list
    /// flags.
    pub fn load_more_list(&mut self, cx: &mut Context<Self>) {
        let on_list = matches!(self.route, Route::Genre { .. } | Route::Country { .. });
        if !on_list || self.list_more || !self.list_has_more {
            return;
        }
        let key = self.list_key.clone();
        let offset = self.list_pages * data::PAGE_SIZE;
        if key.is_empty() || offset == 0 {
            return;
        }
        let route = self.route.clone();
        let sort = self.list_sort;
        self.list_more = true;
        // The page carries its key, so a page that comes back after the
        // listener moved on cannot land in the list now on screen.
        self.spawn(move || match route {
            Route::Country { .. } => {
                Msg::More(key.clone(), data::country_page(&key, sort, offset, data::PAGE_SIZE))
            }
            _ => Msg::More(key.clone(), data::tag_page(&key, sort, offset, data::PAGE_SIZE)),
        });
        cx.notify();
    }

    /// A–Z puts the rows in name order, trimmed, so a stray leading space in a
    /// station name does not push it to the top.
    fn sort_list_rows(&mut self) {
        if self.list_sort != ListSort::Name {
            return;
        }
        if let Some(list) = self.list.data.as_mut() {
            list.sort_by(|a, b| {
                a.name
                    .trim()
                    .to_lowercase()
                    .cmp(&b.name.trim().to_lowercase())
            });
        }
    }

    /// The list loads its next page when the page is scrolled near its end.
    pub fn maybe_load_more(&mut self, cx: &mut Context<Self>) {
        let max = self.scroll.max_offset().y;
        if max <= px(0.) {
            return;
        }
        // The offset is negative once the page is scrolled down, so the space
        // left below the window is the maximum plus the offset.
        let left = max + self.scroll.offset().y;
        if left <= px(500.) {
            self.load_more_list(cx);
        }
    }

    /// Move the page by `distance` pixels for the keyboard: Down, Up, Page
    /// Down and Page Up. The page stops at its top and at its end, and the
    /// check for the next page of the list runs as it does for a wheel scroll.
    pub fn scroll_page(&mut self, distance: f32, cx: &mut Context<Self>) {
        let max = self.scroll.max_offset().y.as_f32();
        if max <= 0.0 {
            return;
        }
        let offset = self.scroll.offset();
        let next = (offset.y.as_f32() - distance).clamp(-max, 0.0);
        if next == offset.y.as_f32() {
            return;
        }
        self.scroll.set_offset(point(offset.x, px(next)));
        self.maybe_load_more(cx);
        cx.notify();
    }

    /// How far Page Down and Page Up move: one window, less a few rows of
    /// overlap so the listener does not lose their place.
    pub fn page_step(&self) -> f32 {
        let height = self.scroll.bounds().size.height.as_f32();
        (height - 80.0).max(120.0)
    }

    /// Switch the list between most played and A–Z. The list starts again from
    /// the first page, so the order is the same on every page.
    pub fn set_list_sort(&mut self, sort: ListSort, cx: &mut Context<Self>) {
        if self.list_sort == sort {
            return;
        }
        self.list_sort = sort;
        let key = self.list_key.clone();
        let route = self.route.clone();
        if key.is_empty() {
            return;
        }
        self.list.start();
        self.list_has_more = false;
        self.list_more = false;
        self.list_pages = 0;
        self.reset_scroll();
        self.spawn(move || match route {
            Route::Genre { .. } => Msg::List(key.clone(), data::tag_page(&key, sort, 0, data::PAGE_SIZE)),
            _ => Msg::List(key.clone(), data::country_page(&key, sort, 0, data::PAGE_SIZE)),
        });
        cx.notify();
    }

    pub fn back(&mut self) {
        if let Some(previous) = self.back_stack.pop() {
            self.route = previous;
        } else {
            self.route = Route::Discover;
        }
        self.reset_scroll();
        // A list page builds its rows from its own key, so the list has to load
        // again for the page that comes back. Without this the rows of the page
        // just left stay on screen.
        match self.route.clone() {
            Route::Genre { id, .. } => {
                self.list_key = id;
                self.reload_list();
            }
            Route::Country { code, .. } => {
                self.list_key = code;
                self.reload_list();
            }
            Route::Countries => {
                if self.countries.data.is_none() {
                    self.reload_countries();
                }
            }
            _ => {}
        }
    }

    // ---------------------------------------------------------------- playback

    pub fn current_id(&self) -> Option<&str> {
        match (self.phase.clone(), self.phase_station.as_deref()) {
            (Phase::Idle, _) | (Phase::Failed(_), None) => None,
            (_, id) => id,
        }
    }

    pub fn playing(&self) -> bool {
        matches!(self.phase, Phase::Playing)
    }

    pub fn show_pause(&self) -> bool {
        matches!(self.phase, Phase::Playing | Phase::Connecting | Phase::Retrying(_))
    }

    pub fn toggle_station(&mut self, station: Station, queue: Vec<Station>) {
        let is_current = self
            .station
            .as_ref()
            .map(|s| s.id == station.id)
            .unwrap_or(false);
        if is_current {
            match self.phase {
                Phase::Failed(_) | Phase::Idle => self.audio.resume(),
                _ => self.audio.toggle(),
            }
            return;
        }
        self.start_station(station, queue);
    }

    /// Start or stop a WAV recording of the decoded stream.
    pub fn toggle_recording(&mut self) {
        if self.station.is_none() {
            self.toast("Start a station first".into());
            return;
        }
        let on = !self.audio.recording();
        self.audio.set_recording(on);
        if on {
            self.toast(format!(
                "Recording to {}",
                storage::recordings_dir().display()
            ));
        } else {
            self.toast("Recording stopped".into());
        }
    }

    pub fn start_station(&mut self, station: Station, queue: Vec<Station>) {
        self.queue = if queue.len() > 1 {
            queue
        } else {
            vec![station.clone()]
        };
        self.station = Some(station.clone());
        self.phase = Phase::Connecting;
        self.phase_station = Some(station.id.clone());
        self.audio.play(station.clone());
        if self.prefs.record_sessions {
            self.audio.set_recording(true);
        }
        storage::save_last_station(&station);
        self.remember(&station);
        data::count_click(&station.id);
    }

    fn remember(&mut self, station: &Station) {
        self.history.retain(|entry| entry.station.id != station.id);
        self.history.insert(
            0,
            HistoryEntry {
                station: station.clone(),
                played_at: storage::now_seconds(),
            },
        );
        self.history.truncate(30);
        storage::save_history(&self.history);
    }

    pub fn toggle(&mut self) {
        if self.station.is_none() {
            return;
        }
        match self.phase {
            Phase::Failed(_) => {
                if let Some(station) = self.station.clone() {
                    self.start_station(station, self.queue.clone());
                }
            }
            Phase::Idle => self.audio.resume(),
            _ => self.audio.toggle(),
        }
    }

    pub fn skip(&mut self, delta: i32) {
        if self.queue.len() < 2 {
            return;
        }
        let current = self
            .station
            .as_ref()
            .map(|s| s.id.clone())
            .unwrap_or_default();
        let index = self
            .queue
            .iter()
            .position(|s| s.id == current)
            .unwrap_or(0) as i32;
        let len = self.queue.len() as i32;
        let next = (index + delta).rem_euclid(len) as usize;
        let station = self.queue[next].clone();
        self.start_station(station, self.queue.clone());
    }

    pub fn retry(&mut self) {
        if let Some(station) = self.station.clone() {
            self.start_station(station, self.queue.clone());
        }
    }

    pub fn set_volume(&mut self, volume: f32) {
        self.volume = volume.clamp(0.0, 1.0);
        self.audio.set_volume(self.volume);
        // "Volume on launch" off: the level of this session is not written to
        // the settings file, so the next launch starts at the default level.
        if self.prefs.remember_volume {
            self.prefs.volume = self.volume;
            storage::save_prefs(&self.prefs);
        }
    }

    /// Switch "Volume on launch". While it is on, the level is kept at once,
    /// so turning it off later does not lose the level on screen.
    pub fn set_remember_volume(&mut self, remember: bool) {
        self.prefs.remember_volume = remember;
        if remember {
            self.prefs.volume = self.volume;
        }
        storage::save_prefs(&self.prefs);
    }

    /// The window left or got the system focus. With "Background playback"
    /// off, the stream pauses while the window is away and starts again when
    /// it comes back. A pause the listener made stays.
    pub fn set_window_active(&mut self, active: bool) {
        if active == self.window_active {
            return;
        }
        self.window_active = active;
        if active {
            if self.paused_by_background {
                self.paused_by_background = false;
                self.audio.resume();
            }
        } else if !self.prefs.background_playback && self.playing() {
            self.paused_by_background = true;
            self.audio.pause();
        }
    }

    /// A new page starts at its top. The scroll handle keeps its offset across
    /// pages, so a list would open halfway down. Pixels move down, so the top
    /// is zero.
    fn reset_scroll(&mut self) {
        self.scroll.set_offset(point(px(0.), px(0.)));
    }

    pub fn start_sleep(&mut self, minutes: u32) {
        self.sleep_until = Some(Instant::now() + Duration::from_secs(minutes as u64 * 60));
        self.toast(format!("Sleep timer: {minutes} minutes"));
    }

    pub fn cancel_sleep(&mut self) {
        self.sleep_until = None;
        self.toast("Sleep timer off".into());
    }

    pub fn sleep_left(&self) -> Option<u32> {
        self.sleep_until
            .map(|at| at.saturating_duration_since(Instant::now()).as_secs().div_ceil(60) as u32)
    }

    // ----------------------------------------------------------------- library

    pub fn is_saved(&self, id: &str) -> bool {
        self.saved.iter().any(|s| s.id == id)
    }

    pub fn toggle_saved(&mut self, station: &Station) {
        if self.is_saved(&station.id) {
            self.saved.retain(|s| s.id != station.id);
            self.toast("Removed from Saved".into());
        } else {
            self.saved.insert(0, station.clone());
            self.toast("Saved".into());
        }
        storage::save_saved(&self.saved);
    }

    pub fn clear_history(&mut self) {
        self.history.clear();
        storage::save_history(&self.history);
        self.toast("History cleared".into());
    }

    pub fn clear_saved(&mut self) {
        self.saved.clear();
        storage::save_saved(&self.saved);
        self.toast("Saved stations cleared".into());
    }

    pub fn reset_settings(&mut self) {
        self.prefs = Prefs::default();
        storage::save_prefs(&self.prefs);
        self.set_volume(self.prefs.volume);
        self.set_theme(ThemeMode::System);
        self.set_accent(AccentKey::Sage);
        self.toast("Settings reset".into());
    }

    pub fn toast(&mut self, text: String) {
        self.toasts.push((text, Instant::now()));
        if self.toasts.len() > 3 {
            self.toasts.remove(0);
        }
    }

    // ----------------------------------------------------------------- search

    pub fn open_search(&mut self) {
        self.search_shown = true;
        self.editing = Some(Field::Search);
        if !self.search_query.is_empty() {
            self.search_pending = Some(Instant::now());
        }
    }

    pub fn close_search(&mut self) {
        self.search_shown = false;
        self.editing = None;
    }

    pub fn type_char(&mut self, text: &str) {
        match self.editing {
            Some(Field::Search) => {
                self.search_query.push_str(text);
                self.search_pending = Some(Instant::now());
            }
            Some(Field::Countries) => self.countries_query.push_str(text),
            Some(Field::AddUrl) => self.add_url.push_str(text),
            Some(Field::AddName) => self.add_name.push_str(text),
            None => {}
        }
    }

    pub fn backspace(&mut self) {
        match self.editing {
            Some(Field::Search) => {
                self.search_query.pop();
                self.search_pending = Some(Instant::now());
            }
            Some(Field::Countries) => {
                self.countries_query.pop();
            }
            Some(Field::AddUrl) => {
                self.add_url.pop();
            }
            Some(Field::AddName) => {
                self.add_name.pop();
            }
            None => {}
        }
    }

    pub fn clear_query(&mut self) {
        self.search_query.clear();
        self.search.data = None;
    }

    fn run_search(&mut self, query: String) {
        self.search.start();
        self.spawn(move || {
            let mut results = data::curated_search(&query);
            match data::search(&query) {
                Ok(mut remote) => {
                    results.append(&mut remote);
                    results.dedup_by(|a, b| a.id == b.id);
                    Msg::Search(query, Ok(results))
                }
                Err(_) if !results.is_empty() => Msg::Search(query, Ok(results)),
                Err(err) => Msg::Search(query, Err(err)),
            }
        });
    }

    pub fn submit_add_station(&mut self) {
        let url = self.add_url.trim().to_string();
        if !(url.starts_with("http://") || url.starts_with("https://")) {
            self.add_error = Some("Enter a stream URL that starts with http:// or https://".into());
            return;
        }
        let name = if self.add_name.trim().is_empty() {
            "My station".to_string()
        } else {
            self.add_name.trim().to_string()
        };
        self.add_error = None;
        self.add_busy = true;
        self.spawn(move || {
            let result = data::check_stream(&url).map(|(codec, bitrate)| {
                let mut station = Station::new(format!("custom:{}", slug(&name)), name);
                station.stream_url = url;
                station.codec = codec;
                station.bitrate = bitrate;
                station.genre = "Custom".into();
                station.tagline = "Own stream".into();
                station
            });
            Msg::Added(result)
        });
    }

    // ------------------------------------------------------------------- tick

    /// Stops the timer loop. Tests drive the app themselves, so they must not
    /// wait on a loop that keeps a clock running.
    #[cfg(test)]
    pub fn stop_ticker(&mut self) {
        self._ticker = None;
    }

    fn start_ticker(&mut self, cx: &mut Context<Self>) {
        let this: WeakEntity<Self> = cx.entity().downgrade();
        let ticker = cx.spawn(async move |_weak: WeakEntity<Self>, cx: &mut AsyncApp| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(250))
                    .await;
                let alive = this
                    .update(cx, |this: &mut Self, cx: &mut Context<Self>| this.tick(cx))
                    .is_ok();
                if !alive {
                    break;
                }
            }
        });
        self._ticker = Some(ticker);
    }

    fn tick(&mut self, cx: &mut Context<Self>) {
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                Msg::Popular(result) => match result {
                    Ok(list) => self.popular.ready(list),
                    Err(err) => self.popular.fail(err),
                },
                Msg::Genres(result) => match result {
                    Ok(list) => self.genres.ready(list),
                    Err(err) => self.genres.fail(err),
                },
                Msg::Countries(result) => match result {
                    Ok(list) => self.countries.ready(list),
                    Err(err) => self.countries.fail(err),
                },
                Msg::List(key, result) => {
                    if key == self.list_key {
                        self.list_more = false;
                        match result {
                            Ok(page) => {
                                self.list_has_more = page.has_more;
                                self.list_pages = 1;
                                self.list.ready(page.stations);
                                self.sort_list_rows();
                            }
                            Err(err) => self.list.fail(err),
                        }
                    }
                }
                Msg::More(key, result) => {
                    // Another list is on screen now: drop this page and leave
                    // the flags of the list that asked for it alone.
                    if key != self.list_key {
                        continue;
                    }
                    self.list_more = false;
                    if let Ok(page) = result {
                        self.list_has_more = page.has_more;
                        self.list_pages += 1;
                        if let Some(list) = self.list.data.as_mut() {
                            let known: std::collections::HashSet<String> =
                                list.iter().map(|s| s.id.clone()).collect();
                            list.extend(page.stations.into_iter().filter(|s| !known.contains(&s.id)));
                        } else {
                            self.list.ready(page.stations);
                        }
                        self.sort_list_rows();
                    }
                }
                Msg::Search(query, result) => {
                    if query == self.search_query {
                        match result {
                            Ok(list) => self.search.ready(list),
                            Err(err) => self.search.fail(err),
                        }
                    }
                }
                Msg::Added(result) => {
                    self.add_busy = false;
                    match result {
                        Ok(station) => {
                            self.saved.insert(0, station);
                            storage::save_saved(&self.saved);
                            self.dialog = None;
                            self.add_url.clear();
                            self.add_name.clear();
                            self.editing = None;
                            self.toast("Station added".into());
                        }
                        Err(err) => self.add_error = Some(err),
                    }
                }
            }
        }

        // A short page fills the window; when it still cannot scroll, take the
        // next page so the list never stops on a few rows.
        let on_list = matches!(self.route, Route::Genre { .. } | Route::Country { .. });
        if on_list
            && self.list_has_more
            && !self.list_more
            && self.list.data.is_some()
            && self.scroll.max_offset().y <= px(0.)
        {
            self.load_more_list(cx);
        }

        if let Some(pending) = self.search_pending {
            if pending.elapsed() >= Duration::from_millis(300) {
                self.search_pending = None;
                let query = self.search_query.trim().to_string();
                if query.is_empty() {
                    self.search.data = None;
                } else if query != self.search_query {
                    self.run_search(query);
                } else {
                    self.run_search(query);
                }
            }
        }

        let snapshot = self.audio.snapshot();
        self.phase = snapshot.phase;
        if snapshot.station_id.is_some() {
            self.phase_station = snapshot.station_id;
        }

        if let Some(at) = self.sleep_until {
            if Instant::now() >= at {
                self.sleep_until = None;
                self.audio.stop();
                self.toast("Sleep timer ended".into());
            }
        }

        self.toasts
            .retain(|(_, at)| at.elapsed() < Duration::from_secs(3));

        let left = self.sleep_left().unwrap_or(0);
        // Every visible change must be in here, or the window keeps the old
        // frame. Data loads change only the list lengths and the loading flags.
        let signature = format!(
            "{:?}|{:?}|{}|{}|{}|{}|{}|{}|{}|{}|{:?}|{:?}|{:?}|{:?}|{:?}",
            self.phase,
            self.route,
            self.station.as_ref().map(|s| s.id.clone()).unwrap_or_default(),
            self.saved.len(),
            self.history.len(),
            self.toasts.len(),
            left,
            self.volume,
            crate::art::generation(),
            self.audio.recording(),
            (self.popular.loading, self.popular.data.as_ref().map(Vec::len)),
            (self.genres.loading, self.genres.data.as_ref().map(Vec::len)),
            (self.countries.loading, self.countries.data.as_ref().map(Vec::len)),
            (self.list.loading, self.list.data.as_ref().map(Vec::len)),
            (self.search.loading, self.search.data.as_ref().map(Vec::len)),
        );
        if signature != self.signature {
            self.signature = signature;
            cx.notify();
        }
    }
}

/// The level the app starts at. The volume level is kept between launches
/// only when "Volume on launch" is on; otherwise the default level is used.
pub fn launch_volume(prefs: &Prefs) -> f32 {
    if prefs.remember_volume {
        prefs.volume
    } else {
        Prefs::default().volume
    }
}

fn slug(text: &str) -> String {
    text.to_ascii_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect::<String>()
        .trim_matches('-')
        .to_string()
}

/// The value of a `REG_DWORD` line from `reg query`. A missing value gives
/// `None`, which the caller reads as the light theme.
#[cfg(any(target_os = "windows", test))]
fn reg_dword(output: &str) -> Option<u32> {
    for line in output.lines() {
        let mut parts = line.split_whitespace();
        while let Some(part) = parts.next() {
            if part.eq_ignore_ascii_case("REG_DWORD") {
                let raw = parts.next()?;
                let hex = raw.trim_start_matches("0x").trim_start_matches("0X");
                return u32::from_str_radix(hex, 16).ok();
            }
        }
    }
    None
}

fn system_is_dark() -> bool {
    // A small, dependency-free read of the desktop preference. Unreadable means
    // light, which is the app's default.
    #[cfg(target_os = "macos")]
    {
        if let Ok(output) = std::process::Command::new("defaults")
            .args(["read", "-g", "AppleInterfaceStyle"])
            .output()
        {
            return String::from_utf8_lossy(&output.stdout)
                .to_ascii_lowercase()
                .contains("dark");
        }
    }
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        // No console window may flash when the theme is read.
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        if let Ok(output) = std::process::Command::new("reg")
            .creation_flags(CREATE_NO_WINDOW)
            .args([
                "query",
                r"HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize",
                "/v",
                "AppsUseLightTheme",
            ])
            .output()
        {
            // 0 is the dark theme. Substring matching would also find the
            // value 0x00000001, so the number is read, not searched.
            if let Some(apps_use_light) = reg_dword(&String::from_utf8_lossy(&output.stdout)) {
                return apps_use_light == 0;
            }
        }
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        if let Ok(output) = std::process::Command::new("gsettings")
            .args(["get", "org.gnome.desktop.interface", "color-scheme"])
            .output()
        {
            return String::from_utf8_lossy(&output.stdout).contains("dark");
        }
    }
    false
}

pub fn accent_keys() -> [AccentKey; 7] {
    ACCENTS
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::TestAppContext;

    /// Windows stores the theme as a DWORD under HKCU. Only the value 0 means
    /// dark; a missing key stays light.
    #[test]
    fn the_windows_theme_value_is_read_from_the_registry_output() {
        let dark = "HKEY_CURRENT_USER\\Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize\n    AppsUseLightTheme    REG_DWORD    0x0\n\n";
        assert_eq!(reg_dword(dark), Some(0));
        let light = "    AppsUseLightTheme    REG_DWORD    0x00000001\n";
        assert_eq!(reg_dword(light), Some(1));
        let missing = "ERROR: The system was unable to find the specified registry key or value.\n";
        assert_eq!(reg_dword(missing), None);
    }

    /// "Volume on launch" off: the app starts at the default level even when
    /// the settings file holds another level.
    #[test]
    fn the_launch_volume_follows_the_setting() {
        let mut prefs = Prefs {
            volume: 0.25,
            remember_volume: true,
            ..Prefs::default()
        };
        assert_eq!(launch_volume(&prefs), 0.25);
        prefs.remember_volume = false;
        assert_eq!(launch_volume(&prefs), Prefs::default().volume);
    }

    /// A page that comes back after the listener moved to another list must be
    /// dropped: the rows and the flags of the list on screen stay.
    #[test]
    fn a_page_in_flight_does_not_land_in_another_list() {
        let mut app = TestAppContext::single();
        let (view, cx) = app.add_window_view(|_window, cx| {
            let mut radiyo = Radiyo::new(cx);
            radiyo.stop_ticker();
            radiyo
        });

        cx.cx.update(|app| {
            view.update(app, |this, cx| {
                // Rock asked for its second page.
                this.route = Route::Genre {
                    id: "rock".to_string(),
                    label: "Rock".to_string(),
                };
                this.list_key = "rock".to_string();
                this.list.ready(vec![Station::new("r1", "Rock one")]);
                this.list_pages = 1;
                this.list_has_more = true;
                this.list_more = true;
                this.tx
                    .send(Msg::More(
                        "rock".to_string(),
                        Ok(StationPage {
                            stations: vec![Station::new("r2", "Rock two")],
                            has_more: false,
                        }),
                    ))
                    .ok();

                // The listener is on Jazz when it arrives.
                this.route = Route::Genre {
                    id: "jazz".to_string(),
                    label: "Jazz".to_string(),
                };
                this.list_key = "jazz".to_string();
                this.list.ready(vec![Station::new("j1", "Jazz one")]);
                this.list_pages = 0;
                this.list_has_more = false;
                this.list_more = false;

                this.tick(cx);

                let ids: Vec<String> = this
                    .list
                    .data
                    .as_ref()
                    .expect("the list has rows")
                    .iter()
                    .map(|s| s.id.clone())
                    .collect();
                assert_eq!(
                    ids,
                    vec!["j1".to_string()],
                    "the page of the Rock list landed in the Jazz list"
                );
                assert_eq!(this.list_pages, 0, "the late page moved the page count");
                assert!(!this.list_has_more, "the late page changed the list flag");
            })
        });
    }
}

pub fn _unused_app(_: &mut App) {}
