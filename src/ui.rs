use std::sync::atomic::{AtomicU64, Ordering};

use gpui::prelude::*;
use gpui::{
    App, ClickEvent, Context, Div, FontWeight, Hsla, KeyDownEvent, MAX_BUTTONS_PER_SIDE, Modifiers, Rgba,
    SharedString, Window, WindowButton, WindowButtonLayout, WindowControlArea, WindowControls, div, img,
    px, rgb,
};
#[cfg(not(target_os = "windows"))]
use gpui::MouseButton;

/// `Div::on_click` needs an element id. The app builds rows in loops, so this
/// helper names each interactive element on the fly.
static CLICK_IDS: AtomicU64 = AtomicU64::new(0);

trait Clickable: Sized {
    fn on_click_auto(
        self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> gpui::Stateful<Div>;
}

/// Element ids come from one counter. It restarts on every frame, so an element
/// keeps the same id from one paint to the next. gpui keeps a pending mouse
/// press on that id and looks it up again on release: an id that grows on every
/// frame means every click is dropped, while scrolling still works.
fn reset_click_ids() {
    CLICK_IDS.store(0, Ordering::Relaxed);
}

impl Clickable for Div {
    fn on_click_auto(
        self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> gpui::Stateful<Div> {
        let id = CLICK_IDS.fetch_add(1, Ordering::Relaxed);
        let clickable = self.id(SharedString::from(format!("click-{id}")));
        clickable.on_click(handler)
    }
}

use crate::app::{Dialog, Field, Radiyo, Route};
use crate::data::{self, display_country, format_count, format_plays};
use crate::model::{Country, Genre, Station};
use crate::storage;
use crate::theme::{
    self, AccentKey, Palette, RADIUS_ART, RADIUS_CARD, ThemeMode,
};

const SIDEBAR: f32 = 236.0;
const PANEL: f32 = 352.0;
const BAR: f32 = 82.0;
/// The cover on the station page. The transport row uses the same width, so
/// the play button stays on the cover's centre line.
const STATION_ART: f32 = 400.0;
const PLAY_SIZE: f32 = 72.0;
const STEP_SIZE: f32 = 50.0;
/// The app-drawn title bar. It holds the window buttons on every system.
const TITLEBAR_HEIGHT: f32 = 38.0;
const WINDOW_BUTTON_WIDTH: f32 = 46.0;

impl Render for Radiyo {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        reset_click_ids();
        // Liquid Glass: the window material follows the setting at once, so the
        // switch in Settings changes the window without a restart.
        #[cfg(target_os = "macos")]
        if self.glass_applied != Some(self.prefs.glass) {
            window.set_background_appearance(if self.prefs.glass {
                gpui::WindowBackgroundAppearance::Blurred
            } else {
                gpui::WindowBackgroundAppearance::Opaque
            });
            self.glass_applied = Some(self.prefs.glass);
        }
        if !self.focused_once {
            self.focused_once = true;
            self.focus.focus(window, cx);
        }
        // The window reports the system focus on every activation change, so
        // "Background playback" takes effect from here.
        self.set_window_active(window.is_window_active());
        let p = self.palette;
        let focus = self.focus.clone();
        let custom_titlebar = Self::shows_custom_titlebar(window);
        let mut root = div()
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .bg(p.paper)
            .text_color(p.text)
            .font_family(theme::FONT_UI)
            .text_size(px(13.))
            .track_focus(&focus)
            .on_key_down(
                cx.listener(|this, event: &KeyDownEvent, window, cx| {
                    this.on_key(event, window, cx)
                }),
            );
        if custom_titlebar {
            root = root.child(self.titlebar(window, cx));
        }
        let mut body = div()
            .relative()
            .flex()
            .flex_col()
            .flex_1()
            .min_h(px(0.))
            .child(self.shell(cx))
            .child(self.player_bar(cx));

        if self.search_shown {
            body = body.child(self.search_overlay(cx));
        }
        if self.dialog.is_some() {
            body = body.child(self.dialog_overlay(cx));
        }
        root = root.child(body.child(self.toasts()));
        #[cfg(any(target_os = "linux", target_os = "freebsd"))]
        if custom_titlebar {
            root = root.child(window_resize_handles(window));
        }
        root
    }
}

impl Radiyo {
    // --------------------------------------------------------------- titlebar

    /// The app draws its own window buttons on every system. On Linux the
    /// desktop may keep its own frame when client-side decorations are not
    /// available, so the native buttons are used there instead.
    fn shows_custom_titlebar(window: &Window) -> bool {
        if cfg!(any(target_os = "linux", target_os = "freebsd")) {
            !matches!(window.window_decorations(), gpui::Decorations::Server)
        } else {
            let _ = window;
            true
        }
    }

    fn titlebar(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let p = self.palette;
        let is_mac = cfg!(target_os = "macos");
        let active = window.is_window_active();
        let maximized = window.is_maximized();
        let layout = if is_mac {
            default_window_button_layout(true)
        } else {
            cx.button_layout()
                .unwrap_or_else(|| default_window_button_layout(false))
        };
        let layout = supported_window_button_layout(layout, window.window_controls());
        let mut bar = div()
            .flex()
            .items_center()
            .h(px(TITLEBAR_HEIGHT))
            .flex_shrink_0()
            .bg(p.paper)
            .border_b_1()
            .border_color(p.border);

        let left: Vec<WindowButton> = layout.left.iter().flatten().copied().collect();
        if !left.is_empty() {
            let mut group = div().flex().items_center().h_full().flex_shrink_0();
            if is_mac {
                group = group.pl(px(12.)).gap(px(1.));
            }
            for button in left {
                group = group.child(window_button(p, button, is_mac, active, maximized, cx));
            }
            bar = bar.child(group);
        }

        #[allow(unused_mut)]
        let mut drag = div()
            .id("window-drag")
            .flex()
            .flex_1()
            .h_full()
            .min_w(px(0.))
            .items_center()
            .pl(px(if is_mac { 4. } else { 14. }))
            .window_control_area(WindowControlArea::Drag)
            .debug_selector(|| "window-drag".to_string())
            .child(
                div()
                    .text_size(px(12.5))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(p.muted)
                    .child("Radiyo"),
            );
        #[cfg(not(target_os = "windows"))]
        {
            drag = drag.on_mouse_down(MouseButton::Left, |event, window, _cx| {
                // The top edge is part of the drag area, so it resizes here
                // instead of through an overlay that would cover the buttons.
                #[cfg(any(target_os = "linux", target_os = "freebsd"))]
                {
                    let top_tiled = match window.window_decorations() {
                        gpui::Decorations::Client { tiling } => tiling.top,
                        gpui::Decorations::Server => true,
                    };
                    if event.position.y < px(4.)
                        && !window.is_maximized()
                        && !window.is_fullscreen()
                        && !top_tiled
                    {
                        window.start_window_resize(gpui::ResizeEdge::Top);
                        return;
                    }
                }
                if event.click_count == 2 {
                    window.zoom_window();
                } else {
                    window.start_window_move();
                }
            });
        }
        #[cfg(any(target_os = "linux", target_os = "freebsd"))]
        if window.window_controls().window_menu {
            drag = drag.on_mouse_down(MouseButton::Right, |event, window, _cx| {
                window.show_window_menu(event.position);
            });
        }
        bar = bar.child(drag);

        let right: Vec<WindowButton> = layout.right.iter().flatten().copied().collect();
        if !right.is_empty() {
            let mut group = div().flex().items_center().h_full().flex_shrink_0();
            for button in right {
                group = group.child(window_button(p, button, is_mac, active, maximized, cx));
            }
            bar = bar.child(group);
        }
        bar
    }

    // ------------------------------------------------------------------ shell

    fn shell(&mut self, cx: &mut Context<Self>) -> Div {
        let mut row = div()
            .flex()
            .flex_1()
            .min_h(px(0.))
            .child(self.sidebar(cx))
            .child(self.content(cx));
        if self.panel_open && self.station.is_some() {
            row = row.child(self.now_panel(cx));
        }
        row
    }

    fn sidebar(&mut self, cx: &mut Context<Self>) -> Div {
        let p = self.palette;
        let route = self.route.nav_key();
        let item = |key: &'static str, label: &'static str, count: Option<String>| {
            let active = route == key;
            let mut row = div()
                .flex()
                .items_center()
                .gap_2()
                .h(px(34.))
                .px(px(10.))
                .rounded(px(9.))
                .text_size(px(13.))
                .text_color(if active { p.text } else { p.muted })
                .cursor_pointer()
                .hover(|style| style.bg(p.hover));
            if active {
                row = row.bg(p.hover).font_weight(FontWeight::SEMIBOLD);
            }
            row = row.child(
                div()
                    .w(px(3.))
                    .h(px(16.))
                    .rounded(px(2.))
                    .bg(if active { self.accent_ink() } else { p.sidebar }),
            )
            .child(div().flex_1().child(label));
            if let Some(count) = count {
                row = row.child(div().text_size(px(11.)).text_color(p.faint).child(count));
            }
            row
        };

        let saved_items = self.saved.iter().take(3).cloned().collect::<Vec<_>>();
        let mut library = div().flex().flex_col().gap(px(2.));
        for station in saved_items {
            let id = station.id.clone();
            library = library.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(9.))
                    .px(px(8.))
                    .py(px(5.))
                    .rounded(px(8.))
                    .cursor_pointer()
                    .hover(|style| style.bg(p.hover))
                    .on_click_auto(cx.listener(move |this, _: &ClickEvent, _window, cx| {
                        this.navigate(Route::Saved);
                        cx.notify();
                        let _ = id;
                    }))
                    .child(cover(&station, 26.0, 4.0))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .min_w(px(0.))
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_ellipsis()
                                    .child(station.name.clone()),
                            )
                            .child(
                                div()
                                    .text_size(px(10.5))
                                    .text_color(p.faint)
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_ellipsis()
                                    .child(if station.genre.is_empty() {
                                        station.country.clone()
                                    } else {
                                        station.genre.clone()
                                    }),
                            ),
                    ),
            );
        }

        div()
            .w(px(SIDEBAR))
            .flex_shrink_0()
            .h_full()
            .flex()
            .flex_col()
            .gap(px(4.))
            .px(px(12.))
            .pt(px(16.))
            .pb(px(10.))
            .bg(p.sidebar)
            .border_r_1()
            .border_color(p.border)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(9.))
                    .px(px(8.))
                    .pb(px(16.))
                    .child(mark(p))
                    .child(div().text_size(px(17.)).font_weight(FontWeight::SEMIBOLD).child("Radiyo")),
            )
            .child(
                item("discover", "Discover", None).on_click_auto(cx.listener(
                    |this, _: &ClickEvent, _window, cx| {
                        this.navigate(Route::Discover);
                        cx.notify();
                    },
                )),
            )
            .child(
                item("browse", "Browse", None)
                    .on_click_auto(cx.listener(|this, _: &ClickEvent, _window, cx| {
                        this.navigate(Route::Browse);
                        cx.notify();
                    }))
                    .debug_selector(|| "nav-browse".to_string()),
            )
            .child(
                item("saved", "Saved", Some(format!("{}", self.saved.len())))
                    .on_click_auto(cx.listener(|this, _: &ClickEvent, _window, cx| {
                        this.navigate(Route::Saved);
                        cx.notify();
                    }))
                    .debug_selector(|| "nav-saved".to_string()),
            )
            .child(
                item("history", "Recently played", None).on_click_auto(cx.listener(
                    |this, _: &ClickEvent, _window, cx| {
                        this.navigate(Route::History);
                        cx.notify();
                    },
                )),
            )
            .child(
                item("settings", "Settings", None)
                    .on_click_auto(cx.listener(|this, _: &ClickEvent, _window, cx| {
                        this.navigate(Route::Settings);
                        cx.notify();
                    }))
                    .debug_selector(|| "nav-settings".to_string()),
            )
            .child(div().h(px(14.)))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px(px(10.))
                    .pb(px(8.))
                    .child(caption("Library", p))
                    .child(
                        div()
                            .text_size(px(11.5))
                            .text_color(p.muted)
                            .cursor_pointer()
                            .on_click_auto(cx.listener(|this, _: &ClickEvent, _window, cx| {
                                this.dialog = Some(Dialog::AddStation);
                                this.editing = Some(Field::AddUrl);
                                cx.notify();
                            }))
                            .debug_selector(|| "add-station".to_string())
                            .child("Add station"),
                    ),
            )
            .child(library)
            .child(div().flex_1())
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(self.theme_switch(cx))
                    .child(
                        div()
                            .flex()
                            .justify_between()
                            .px(px(4.))
                            .text_size(px(10.5))
                            .text_color(p.faint)
                            .child("Radiyo 1.0.0")
                            .child("Rust · GPUI"),
                    ),
            )
    }

    fn theme_switch(&mut self, cx: &mut Context<Self>) -> Div {
        let p = self.palette;
        let mut seg = div()
            .flex()
            .p(px(2.))
            .gap(px(2.))
            .rounded(px(8.))
            .bg(p.raised);
        for mode in [ThemeMode::System, ThemeMode::Light, ThemeMode::Dark] {
            let active = self.theme_mode == mode;
            let mut item = div()
                .flex_1()
                .flex()
                .justify_center()
                .py(px(4.))
                .rounded(px(6.))
                .text_size(px(10.5))
                .text_color(if active { p.text } else { p.faint })
                .cursor_pointer()
                .child(mode.label());
            if active {
                item = item.bg(p.surface).font_weight(FontWeight::SEMIBOLD);
            }
            seg = seg.child(item.on_click_auto(cx.listener(
                move |this, _: &ClickEvent, _window, cx| {
                    this.set_theme(mode);
                    cx.notify();
                },
            )));
        }
        seg
    }

    fn content(&mut self, cx: &mut Context<Self>) -> Div {
        let mut body = div()
            .id("page-scroll")
            .debug_selector(|| "page-scroll".to_string())
            .flex_1()
            .min_h(px(0.))
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .on_scroll(cx.listener(|this, _: &gpui::ScrollEvent, _window, cx| {
                this.maybe_load_more(cx);
            }));
        body = body.child(self.page(cx));
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w(px(0.))
            .child(self.topbar(cx))
            .child(body)
    }

    fn topbar(&mut self, cx: &mut Context<Self>) -> Div {
        let p = self.palette;
        let live = self.station.clone();
        let can_back = !self.back_stack.is_empty();
        let mut bar = div()
            .flex()
            .items_center()
            .gap(px(10.))
            .h(px(54.))
            .px(px(26.))
            .flex_shrink_0()
            // Back goes to the page the listener came from. It stays in place
            // and fades out when there is nowhere to go back to.
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .w(px(32.))
                    .h(px(32.))
                    .rounded(px(9.))
                    .bg(p.raised)
                    .border_1()
                    .border_color(p.border)
                    .text_size(px(16.))
                    .text_color(if can_back { p.muted } else { p.faint })
                    .cursor_pointer()
                    .hover(|style| style.bg(p.hover))
                    .on_click_auto(cx.listener(|this, _: &ClickEvent, _window, cx| {
                        this.back();
                        cx.notify();
                    }))
                    .debug_selector(|| "nav-back".to_string())
                    .child("‹"),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(9.))
                    .h(px(32.))
                    .w(px(320.))
                    .px(px(10.))
                    .rounded(px(9.))
                    .bg(p.raised)
                    .text_size(px(12.5))
                    .text_color(p.faint)
                    .cursor_pointer()
                    .on_click_auto(cx.listener(|this, _: &ClickEvent, window, cx| {
                        this.open_search();
                        this.focus.focus(window, cx);
                        cx.notify();
                    }))
                    .debug_selector(|| "open-palette".to_string())
                    .child(div().flex_1().child("Search stations, genres, countries"))
                    .child(
                        div()
                            .px(px(5.))
                            .py(px(1.))
                            .rounded(px(4.))
                            .border_1()
                            .border_color(p.border)
                            .bg(p.surface)
                            .text_size(px(10.5))
                            .child(search_hint(cfg!(target_os = "macos"))),
                    ),
            )
            .child(div().flex_1());
        if let Some(station) = live {
            bar = bar.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .h(px(28.))
                    .px(px(10.))
                    .rounded(px(999.))
                    .bg(p.raised)
                    .text_size(px(11.5))
                    .text_color(p.muted)
                    .child(live_meter(p.live, 11.0))
                    .child(format!("Live · {}", station.name)),
            );
        }
        bar
    }

    fn page(&mut self, cx: &mut Context<Self>) -> Div {
        match self.route.clone() {
            Route::Discover => self.discover(cx),
            Route::Browse => self.browse(cx),
            Route::Genre { label, .. } => self.station_list(label, "Genres", cx),
            Route::Country { name, .. } => self.station_list(name, "Countries", cx),
            Route::Countries => self.countries_page(cx),
            Route::Saved => self.saved_page(cx),
            Route::Settings => self.settings_page(cx),
            Route::History => self.history_page(cx),
            Route::Station => self.station_page(cx),
            Route::AddStation => self.saved_page(cx),
            Route::Legal { privacy } => self.legal_page(privacy, cx),
        }
    }

    // --------------------------------------------------------------- discover

    fn discover(&mut self, cx: &mut Context<Self>) -> Div {
        let p = self.palette;
        let popular = self.popular.data.clone().unwrap_or_default();
        // The page opens on the station the listener had last, not on the most
        // played one.
        let last = self.history.first().map(|entry| entry.station.clone());
        let playing_id = self.current_id().map(|s| s.to_string());
        let playing = self.playing();

        let mut left = div().flex().flex_col().gap(px(20.)).min_w(px(0.));
        left = left.child(
            div()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(12.))
                        .child(div().text_size(px(15.5)).font_weight(FontWeight::SEMIBOLD).child("Genres"))
                        .child(
                            div()
                                .text_size(px(12.))
                                .text_color(self.accent_ink())
                                .cursor_pointer()
                                .on_click_auto(cx.listener(|this, _: &ClickEvent, _window, cx| {
                                    this.navigate(Route::Browse);
                                    cx.notify();
                                }))
                                .child("See all"),
                        ),
                )
                .child(self.genre_chips(cx)),
        );
        left = left.child(
            div()
                .flex()
                .flex_col()
                .gap(px(9.))
                .child(section_head(
                    p,
                    "Popular now",
                    Some("By plays, mixed across genres"),
                    None,
                    self.accent_ink(),
                ))
                .child(self.station_table(&popular, &playing_id, playing, 14, cx)),
        );

        let mut right = div().flex().flex_col().gap(px(14.)).w(px(340.)).flex_shrink_0();
        right = right.child(self.countries_card(cx));
        right = right.child(self.recent_card(cx));
        right = right.child(
            div()
                .flex()
                .items_center()
                .gap(px(10.))
                .p(px(14.))
                .rounded(px(RADIUS_CARD))
                .bg(p.surface)
                .border_1()
                .border_color(p.border)
                .text_size(px(11.5))
                .text_color(p.muted)
                .child("Data from radio-browser, a free public station directory."),
        );

        let mut page = div()
            .flex()
            .flex_col()
            .gap(px(22.))
            .px(px(26.))
            .pt(px(2.))
            .pb(px(20.))
            .child(page_head(
                p,
                "Radio, live.",
                Some("Live stations, tuned in — 48 picked by plays"),
                true,
            ));
        page = page.child(self.last_played_card(last, &playing_id, playing, cx));
        page = page.child(
            div()
                .flex()
                .gap(px(20.))
                .items_start()
                .child(left.flex_1())
                .child(right),
        );
        page
    }

    /// The last station the listener played, ready to start again. The queue is
    /// the recent list, so next and previous move through what they heard.
    fn last_played_card(
        &mut self,
        last: Option<Station>,
        playing_id: &Option<String>,
        playing: bool,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let p = self.palette;
        let Some(station) = last else {
            return div()
                .p(px(16.))
                .rounded(px(RADIUS_CARD))
                .bg(p.surface)
                .border_1()
                .border_color(p.border)
                .text_color(p.muted)
                .child("No station played yet. Pick one below and it lands here.")
                .into_any_element();
        };
        let active = playing_id.as_deref() == Some(station.id.as_str());
        let queue: Vec<Station> = self
            .history
            .iter()
            .map(|entry| entry.station.clone())
            .collect();
        let click_station = station.clone();
        let accent = self.accent_fill();
        let on_accent = self.on_accent();
        let accent_ink = self.accent_ink();

        div()
            .flex()
            .items_center()
            .gap(px(16.))
            .p(px(16.))
            .rounded(px(RADIUS_CARD))
            .bg(p.surface)
            .border_1()
            .border_color(p.border)
            .cursor_pointer()
            .on_click_auto(cx.listener(move |this, _: &ClickEvent, _window, cx| {
                this.toggle_station(click_station.clone(), queue.clone());
                cx.notify();
            }))
            .child(cover(&station, 76.0, RADIUS_ART))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(3.))
                    .min_w(px(0.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .child(
                                div()
                                    .w(px(6.))
                                    .h(px(6.))
                                    .rounded_full()
                                    .bg(if active && playing { p.live } else { p.muted }),
                            )
                            .child(
                                div()
                                    .text_size(px(10.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(if active && playing { p.live_ink } else { accent_ink })
                                    .child(if active && playing { "ON AIR NOW" } else { "LAST PLAYED" }),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(21.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(station.name.clone()),
                    )
                    .child(
                        div()
                            .text_size(px(12.5))
                            .text_color(p.muted)
                            .child(station.subtitle()),
                    ),
            )
            .child(div().flex_1())
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(0.))
                    .children(
                        [
                            (format_plays(station.votes), "votes"),
                            (station.bitrate.clone(), "bitrate"),
                            (station.codec.clone(), "codec"),
                        ]
                        .into_iter()
                        .filter(|(value, _)| {
                            let value = value.trim();
                            !value.is_empty() && value != "0"
                        })
                        .map(|(value, label)| stat_block(p, value, label)),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .w(px(52.))
                    .h(px(52.))
                    .rounded_full()
                    .bg(accent)
                    .text_color(on_accent)
                    .text_size(px(18.))
                    .child(if active && playing { "❚❚" } else { "▶" }),
            )
            .into_any_element()
    }

    fn genre_chips(&mut self, cx: &mut Context<Self>) -> Div {
        let p = self.palette;
        let genres = self.genres.data.clone();
        let mut chips = div().flex().flex_wrap().gap(px(7.));
        let list: Vec<Genre> = genres.unwrap_or_else(|| {
            data::CURATED_TAGS
                .iter()
                .map(|(id, label)| Genre {
                    id: (*id).into(),
                    label: (*label).into(),
                    count: 0,
                })
                .collect()
        });
        for genre in list {
            let id = genre.id.clone();
            let label = genre.label.clone();
            chips = chips.child(
                div()
                    .h(px(29.))
                    .px(px(12.))
                    .flex()
                    .items_center()
                    .rounded(px(999.))
                    .border_1()
                    .border_color(p.border)
                    .bg(p.surface)
                    .text_size(px(12.))
                    .cursor_pointer()
                    .hover(|style| style.bg(p.raised))
                    .on_click_auto(cx.listener(move |this, _: &ClickEvent, _window, cx| {
                        this.navigate(Route::Genre {
                            id: id.clone(),
                            label: label.clone(),
                        });
                        cx.notify();
                    }))
                    .child(genre.label),
            );
        }
        chips
    }

    fn countries_card(&mut self, cx: &mut Context<Self>) -> Div {
        let p = self.palette;
        let list = self.countries.data.clone().unwrap_or_default();
        let mut card = div()
            .flex()
            .flex_col()
            .rounded(px(RADIUS_CARD))
            .bg(p.surface)
            .border_1()
            .border_color(p.border)
            .pb(px(8.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px(px(14.))
                    .pt(px(12.))
                    .pb(px(8.))
                    .child(div().text_size(px(13.5)).font_weight(FontWeight::SEMIBOLD).child("By country"))
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(self.accent_ink())
                            .cursor_pointer()
                            .on_click_auto(cx.listener(|this, _: &ClickEvent, _window, cx| {
                                this.navigate(Route::Countries);
                                cx.notify();
                            }))
                            .child("All countries"),
                    ),
            );
        if list.is_empty() {
            card = card.child(
                div()
                    .px(px(14.))
                    .py(px(10.))
                    .text_color(p.faint)
                    .text_size(px(12.))
                    .child(if self.countries.loading {
                        "Loading countries…"
                    } else {
                        "No countries yet"
                    }),
            );
        }
        for country in list.iter().take(5) {
            let code = country.code.clone();
            let name = country.name.clone();
            card = card.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .h(px(36.))
                    .px(px(14.))
                    .text_size(px(12.5))
                    .cursor_pointer()
                    .hover(|style| style.bg(p.hover))
                    .on_click_auto(cx.listener(move |this, _: &ClickEvent, _window, cx| {
                        this.navigate(Route::Country {
                            code: code.clone(),
                            name: name.clone(),
                        });
                        cx.notify();
                    }))
                    .child(div().flex_1().child(display_country(&country.name)))
                    .child(
                        div()
                            .text_size(px(11.))
                            .text_color(p.faint)
                            .child(format_count(country.count)),
                    ),
            );
        }
        card
    }

    fn recent_card(&mut self, cx: &mut Context<Self>) -> Div {
        let p = self.palette;
        let entries = self.history.iter().take(3).cloned().collect::<Vec<_>>();
        let mut card = div()
            .flex()
            .flex_col()
            .rounded(px(RADIUS_CARD))
            .bg(p.surface)
            .border_1()
            .border_color(p.border)
            .pb(px(8.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px(px(14.))
                    .pt(px(12.))
                    .pb(px(8.))
                    .child(div().text_size(px(13.5)).font_weight(FontWeight::SEMIBOLD).child("Recently played"))
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(self.accent_ink())
                            .cursor_pointer()
                            .on_click_auto(cx.listener(|this, _: &ClickEvent, _window, cx| {
                                this.navigate(Route::History);
                                cx.notify();
                            }))
                            .child("History"),
                    ),
            );
        if entries.is_empty() {
            card = card.child(
                div()
                    .px(px(14.))
                    .py(px(8.))
                    .text_size(px(12.))
                    .text_color(p.faint)
                    .child("Nothing played yet."),
            );
        }
        for entry in entries {
            card = card.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .h(px(36.))
                    .px(px(14.))
                    .text_size(px(12.))
                    .child(cover(&entry.station, 22.0, 3.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .child(entry.station.name.clone()),
                    )
                    .child(
                        div()
                            .text_size(px(10.5))
                            .text_color(p.faint)
                            .child(short_time(entry.played_at)),
                    ),
            );
        }
        card
    }

    // ----------------------------------------------------------------- browse

    fn browse(&mut self, cx: &mut Context<Self>) -> Div {
        let p = self.palette;
        let genres = self.genres.data.clone().unwrap_or_default();
        let mut genre_card = div()
            .flex()
            .flex_col()
            .flex_1()
            .rounded(px(RADIUS_CARD))
            .bg(p.surface)
            .border_1()
            .border_color(p.border)
            .overflow_hidden()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px(px(16.))
                    .py(px(14.))
                    .child(div().text_size(px(15.)).font_weight(FontWeight::SEMIBOLD).child("Genres"))
                    .child(caption("10 curated tags", p)),
            );
        for genre in &genres {
            let id = genre.id.clone();
            let label = genre.label.clone();
            genre_card = genre_card.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .h(px(44.))
                    .px(px(16.))
                    .border_t_1()
                    .border_color(p.border)
                    .text_size(px(13.5))
                    .cursor_pointer()
                    .hover(|style| style.bg(p.hover))
                    .on_click_auto(cx.listener(move |this, _: &ClickEvent, _window, cx| {
                        this.navigate(Route::Genre {
                            id: id.clone(),
                            label: label.clone(),
                        });
                        cx.notify();
                    }))
                    .child(div().flex_1().child(genre.label.clone()))
                    .child(
                        div()
                            .text_size(px(11.5))
                            .text_color(p.faint)
                            .child(format_count(genre.count)),
                    )
                    .child(chevron(p.faint)),
            );
        }
        if genres.is_empty() {
            genre_card = genre_card.child(
                div()
                    .p(px(16.))
                    .text_color(p.faint)
                    .child(if self.genres.loading { "Loading genres…" } else { "No genres yet" }),
            );
        }

        let countries = self.countries.data.clone().unwrap_or_default();
        let mut country_card = div()
            .flex()
            .flex_col()
            .flex_1()
            .rounded(px(RADIUS_CARD))
            .bg(p.surface)
            .border_1()
            .border_color(p.border)
            .overflow_hidden()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px(px(16.))
                    .py(px(14.))
                    .child(div().text_size(px(15.)).font_weight(FontWeight::SEMIBOLD).child("Countries"))
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(self.accent_ink())
                            .cursor_pointer()
                            .on_click_auto(cx.listener(|this, _: &ClickEvent, window, cx| {
                                this.navigate(Route::Countries);
                                this.editing = Some(Field::Countries);
                                this.focus.focus(window, cx);
                                cx.notify();
                            }))
                            .child(format!("All {}", countries.len().max(1))),
                    ),
            )
            .child(
                div().px(px(16.)).pb(px(10.)).child(
                    self.input_box(
                        Field::Countries,
                        &self.countries_query.clone(),
                        "Search countries",
                        0.0,
                        cx,
                    ),
                ),
            );
        if countries.is_empty() {
            country_card = country_card.child(
                div()
                    .px(px(16.))
                    .py(px(10.))
                    .text_color(p.faint)
                    .child(if self.countries.loading { "Loading countries…" } else { "No countries yet" }),
            );
        }
        let needle = self.countries_query.trim().to_lowercase();
        let shown: Vec<Country> = countries
            .iter()
            .filter(|c| needle.is_empty() || c.name.to_lowercase().contains(&needle))
            .cloned()
            .collect();
        if !needle.is_empty() && shown.is_empty() {
            country_card = country_card.child(
                div()
                    .px(px(16.))
                    .py(px(10.))
                    .text_size(px(12.))
                    .text_color(p.faint)
                    .child(format!("No country matches “{}”", self.countries_query.trim())),
            );
        }
        for country in shown.iter().take(if needle.is_empty() { 9 } else { 40 }) {
            let code = country.code.clone();
            let name = country.name.clone();
            country_card = country_card.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .h(px(36.))
                    .px(px(16.))
                    .text_size(px(12.5))
                    .cursor_pointer()
                    .hover(|style| style.bg(p.hover))
                    .on_click_auto(cx.listener(move |this, _: &ClickEvent, _window, cx| {
                        this.navigate(Route::Country {
                            code: code.clone(),
                            name: name.clone(),
                        });
                        cx.notify();
                    }))
                    .child(div().flex_1().child(display_country(&country.name)))
                    .child(
                        div()
                            .text_size(px(11.))
                            .text_color(p.faint)
                            .child(format_count(country.count)),
                    )
                    .child(chevron(p.faint)),
            );
        }

        div()
            .flex()
            .flex_col()
            .gap(px(22.))
            .px(px(26.))
            .pb(px(20.))
            .child(page_head(
                p,
                "Browse",
                Some("Find a station by mood or place"),
                false,
            ))
            .child(
                div()
                    .flex()
                    .gap(px(20.))
                    .items_start()
                    .child(genre_card)
                    .child(country_card),
            )
    }

    fn station_list(&mut self, title: String, parent: &str, cx: &mut Context<Self>) -> Div {
        let p = self.palette;
        let list = self.list.data.clone().unwrap_or_default();
        let playing_id = self.current_id().map(|s| s.to_string());
        let playing = self.playing();
        let sorted_by_name = self.list_sort == crate::data::ListSort::Name;
        let subtitle = format!(
            "{} stations · {}",
            format_count(list.len() as u32),
            if sorted_by_name { "sorted A–Z" } else { "sorted by plays" }
        );
        let sort_chip = |label: &'static str,
                         key: &'static str,
                         on: bool,
                         target: crate::data::ListSort,
                         cx: &mut Context<Self>| {
            div()
                .px(px(10.))
                .py(px(4.))
                .rounded(px(6.))
                .bg(if on { p.surface } else { p.raised })
                .text_size(px(11.))
                .font_weight(if on { FontWeight::SEMIBOLD } else { FontWeight::NORMAL })
                .text_color(if on { p.text } else { p.faint })
                .cursor_pointer()
                .debug_selector(move || key.to_string())
                .on_click_auto(cx.listener(move |this, _: &ClickEvent, _window, cx| {
                    this.set_list_sort(target, cx);
                    cx.notify();
                }))
                .child(label)
        };
        let mut head_actions = div().flex().items_center().gap(px(8.)).child(
            div()
                .flex()
                .p(px(2.))
                .gap(px(2.))
                .rounded(px(8.))
                .bg(p.raised)
                .child(sort_chip(
                    "Most played",
                    "sort-plays",
                    !sorted_by_name,
                    crate::data::ListSort::Plays,
                    cx,
                ))
                .child(sort_chip(
                    "A–Z",
                    "sort-az",
                    sorted_by_name,
                    crate::data::ListSort::Name,
                    cx,
                )),
        );
        let queue = list.clone();
        head_actions = head_actions.child(
            div()
                .flex()
                .items_center()
                .gap(px(7.))
                .h(px(32.))
                .px(px(13.))
                .rounded(px(9.))
                .bg(p.surface)
                .border_1()
                .border_color(p.border)
                .text_size(px(12.5))
                .cursor_pointer()
                .on_click_auto(cx.listener(move |this, _: &ClickEvent, _window, cx| {
                    if let Some(first) = queue.first().cloned() {
                        this.start_station(first, queue.clone());
                        cx.notify();
                    }
                }))
                .child("▶  Play all"),
        );

        let back = self.back_stack.clone();
        let parent_owned = parent.to_string();
        let mut page = div()
            .flex()
            .flex_col()
            .gap(px(18.))
            .px(px(26.))
            .pb(px(20.))
            .child(
                div()
                    .flex()
                    .items_end()
                    .justify_between()
                    .gap(px(20.))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(4.))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(5.))
                                    .text_size(px(11.5))
                                    .text_color(p.faint)
                                    .cursor_pointer()
                                    .on_click_auto(cx.listener(move |this, _: &ClickEvent, _window, cx| {
                                        this.back();
                                        cx.notify();
                                    }))
                                    .child(format!("‹  {}", parent_owned)),
                            )
                            .child(div().text_size(px(30.)).font_weight(FontWeight::SEMIBOLD).child(title))
                            .child(div().text_size(px(13.)).text_color(p.muted).child(subtitle)),
                    )
                    .child(head_actions),
            );

        if self.list.loading && list.is_empty() {
            page = page.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .children((0..8).map(|_| skeleton_row(p))),
            );
        } else if let Some(error) = self.list.error.clone() {
            if list.is_empty() {
                page = page.child(self.error_box(&error, true, cx));
            }
        } else if list.is_empty() {
            page = page.child(empty_box(p, "No playable stations", "This list has no working stream right now."));
        } else {
            page = page
                .child(self.station_table(&list, &playing_id, playing, usize::MAX, cx))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_center()
                        .py(px(14.))
                        .text_size(px(11.5))
                        .text_color(p.faint)
                        .child(if self.list_more {
                            "Loading more stations…".to_string()
                        } else if self.list_has_more {
                            "Scroll for more stations".to_string()
                        } else {
                            "All stations loaded".to_string()
                        }),
                );
        }
        let _ = back;
        page
    }

    // --------------------------------------------------------------- countries

    fn countries_page(&mut self, cx: &mut Context<Self>) -> Div {
        let p = self.palette;
        let query = self.countries_query.to_lowercase();
        let all = self.countries.data.clone().unwrap_or_default();
        let matches: Vec<Country> = all
            .iter()
            .filter(|c| c.name.to_lowercase().contains(&query))
            .cloned()
            .collect();
        let editing = self.editing == Some(Field::Countries);

        let mut page = div()
            .flex()
            .flex_col()
            .gap(px(18.))
            .px(px(26.))
            .pb(px(20.))
            .child(
                div()
                    .flex()
                    .items_end()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(4.))
                            .child(div().text_size(px(30.)).font_weight(FontWeight::SEMIBOLD).child("Countries"))
                            .child(
                                div()
                                    .text_size(px(13.))
                                    .text_color(p.muted)
                                    .child(format!("{} countries with playable stations", all.len().max(1))),
                            ),
                    )
                    .child(self.input_box(Field::Countries, &self.countries_query.clone(), "Search countries", 240.0, cx)),
            );

        if matches.is_empty() && !all.is_empty() {
            page = page.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .py(px(60.))
                    .items_center()
                    .child(
                        div()
                            .text_size(px(16.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(if query.is_empty() {
                                "No countries yet".to_string()
                            } else {
                                format!("No countries match “{}”", self.countries_query.trim())
                            }),
                    )
                    .child(
                        div()
                            .text_size(px(12.5))
                            .text_color(p.muted)
                            .child("Check the spelling, or browse the full list."),
                    ),
            );
        } else {
            let mut table = div()
                .flex()
                .flex_col()
                .rounded(px(RADIUS_CARD))
                .bg(p.surface)
                .border_1()
                .border_color(p.border)
                .overflow_hidden()
                .child(table_head(p, &["COUNTRY", "STATIONS"], &[120., 9.]));
            for country in matches.iter().take(40) {
                let code = country.code.clone();
                let name = country.name.clone();
                table = table.child(
                    div()
                        .flex()
                        .items_center()
                        .h(px(52.))
                        .px(px(14.))
                        .gap(px(12.))
                        .border_t_1()
                        .border_color(p.border)
                        .cursor_pointer()
                        .hover(|style| style.bg(p.hover))
                        .on_click_auto(cx.listener(move |this, _: &ClickEvent, _window, cx| {
                            this.navigate(Route::Country {
                                code: code.clone(),
                                name: name.clone(),
                            });
                            cx.notify();
                        }))
                        .child(
                            div()
                                .flex_1()
                                .flex()
                                .flex_col()
                                .child(div().text_size(px(13.5)).child(display_country(&country.name)))
                                .child(div().text_size(px(11.5)).text_color(p.muted).child(region_of(&country.code))),
                        )
                        .child(
                            div()
                                .w(px(120.))
                                .text_size(px(11.5))
                                .text_color(p.faint)
                                .child(format_count(country.count)),
                        )
                        .child(chevron(p.faint)),
                );
            }
            page = page.child(table);
        }
        let _ = editing;
        page
    }

    // ------------------------------------------------------------------- saved

    fn saved_page(&mut self, cx: &mut Context<Self>) -> Div {
        let p = self.palette;
        let saved = self.saved.clone();
        let playing_id = self.current_id().map(|s| s.to_string());
        let playing = self.playing();

        let mut page = div()
            .flex()
            .flex_col()
            .gap(px(18.))
            .px(px(26.))
            .pb(px(20.))
            .child(
                div()
                    .flex()
                    .items_end()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(4.))
                            .child(div().text_size(px(30.)).font_weight(FontWeight::SEMIBOLD).child("Saved"))
                            .child(
                                div()
                                    .text_size(px(13.))
                                    .text_color(p.muted)
                                    .child(format!(
                                        "{} station{}, kept for later",
                                        saved.len(),
                                        if saved.len() == 1 { "" } else { "s" }
                                    )),
                            ),
                    )
            );

        if saved.is_empty() {
            page = page.child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap(px(9.))
                    .py(px(90.))
                    .child(circle_icon(p, "♥", 64.0, 26.0))
                    .child(div().text_size(px(18.)).font_weight(FontWeight::SEMIBOLD).child("Nothing saved yet"))
                    .child(
                        div()
                            .max_w(px(320.))
                            .text_size(px(12.5))
                            .text_color(p.muted)
                            .text_center()
                            .child("Tap the heart on any station and it lands here, ready for the next listen."),
                    ),
            );
        } else {
            let mut row = div()
                .flex()
                .gap(px(20.))
                .items_start()
                .child(self.station_table(&saved, &playing_id, playing, usize::MAX, cx).flex_1())
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(14.))
                        .w(px(340.))
                        .flex_shrink_0()
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(8.))
                                .p(px(14.))
                                .rounded(px(RADIUS_CARD))
                                .bg(p.surface)
                                .border_1()
                                .border_color(p.border)
                                .child(caption("Own stream", p))
                                .child(
                                    div()
                                        .text_size(px(12.5))
                                        .text_color(p.muted)
                                        .line_height(px(18.))
                                        .child("Add a station from a direct stream URL. Radiyo opens it once before it lands in Saved."),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .justify_center()
                                        .h(px(32.))
                                        .rounded(px(9.))
                                        .bg(self.accent_fill())
                                        .text_color(self.on_accent())
                                        .text_size(px(12.5))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .cursor_pointer()
                                        .on_click_auto(cx.listener(|this, _: &ClickEvent, window, cx| {
                                            this.dialog = Some(Dialog::AddStation);
                                            this.editing = Some(Field::AddUrl);
                                            this.focus.focus(window, cx);
                                            cx.notify();
                                        }))
                                        .child("+  Add a station by URL"),
                                ),
                        )
                        .child(self.library_card(cx)),
                );
            row = row.child(div());
            page = page.child(row);
        }
        page
    }

    fn library_card(&mut self, cx: &mut Context<Self>) -> Div {
        let p = self.palette;
        let history = self.history.len();
        let saved = self.saved.len();
        div()
            .flex()
            .flex_col()
            .rounded(px(RADIUS_CARD))
            .bg(p.surface)
            .border_1()
            .border_color(p.border)
            .overflow_hidden()
            .child(
                div()
                    .px(px(14.))
                    .py(px(12.))
                    .text_size(px(13.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Library"),
            )
            .child(link_row(p, "Recently played", Some(format!("{history}")), cx, |this| {
                this.navigate(Route::History)
            }))
            .child(link_row(p, "Saved stations", Some(format!("{saved}")), cx, |this| {
                this.navigate(Route::Saved)
            }))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .h(px(40.))
                    .px(px(14.))
                    .border_t_1()
                    .border_color(p.border)
                    .text_size(px(12.5))
                    .text_color(p.live_ink)
                    .cursor_pointer()
                    .hover(|style| style.bg(p.hover))
                    .on_click_auto(cx.listener(|this, _: &ClickEvent, _window, cx| {
                        this.dialog = Some(Dialog::ClearHistory);
                        cx.notify();
                    }))
                    .child("Clear listening history"),
            )
    }

    // ---------------------------------------------------------------- settings

    fn settings_page(&mut self, cx: &mut Context<Self>) -> Div {
        let p = self.palette;
        let prefs = self.prefs.clone();
        let mut left = div().flex().flex_col().gap(px(14.));
        let mut right = div().flex().flex_col().gap(px(14.));

        let mut playback = card(p).child(
            div().px(px(14.)).pt(px(12.)).pb(px(6.)).child(caption("Playback", p)),
        );
        playback = playback.child(toggle_row(
            p,
            "Background playback",
            Some("Keep the stream running when the window is in the background"),
            prefs.background_playback,
            cx,
            |this| {
                let value = !this.prefs.background_playback;
                this.set_pref(|p| p.background_playback = value);
            },
        ));
        playback = playback.child(toggle_row(
            p,
            "Resume last station",
            Some("Load what you were listening to, paused, on launch"),
            prefs.resume_last,
            cx,
            |this| {
                let value = !this.prefs.resume_last;
                this.set_pref(|p| p.resume_last = value);
            },
        ));
        playback = playback.child(toggle_row(
            p,
            "Volume on launch",
            Some("Remember the last volume level"),
            prefs.remember_volume,
            cx,
            |this| {
                let value = !this.prefs.remember_volume;
                this.set_remember_volume(value);
            },
        ));
        let sleep = prefs.sleep_minutes;
        playback = playback.child(
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .px(px(14.))
                .pb(px(12.))
                .border_t_1()
                .border_color(p.border)
                .pt(px(10.))
                .child(div().flex_1().text_size(px(13.)).child("Sleep timer default"))
                .child(div().text_size(px(11.5)).text_color(p.faint).child(format!("{sleep} min")))
                .children([15u32, 30, 45, 60].map(|minutes| {
                    let active = minutes == sleep;
                    div()
                        .px(px(8.))
                        .py(px(3.))
                        .rounded(px(6.))
                        .bg(if active { self.accent_fill() } else { p.raised })
                        .text_color(if active { self.on_accent() } else { p.text })
                        .text_size(px(11.))
                        .cursor_pointer()
                        .on_click_auto(cx.listener(move |this, _: &ClickEvent, _window, cx| {
                            this.set_pref(|p| p.sleep_minutes = minutes);
                            cx.notify();
                        }))
                        .child(format!("{minutes}m"))
                })),
        );

        let mut appearance = card(p).child(
            div().px(px(14.)).pt(px(12.)).pb(px(6.)).child(caption("Appearance", p)),
        );
        let mut theme_row = div()
            .flex()
            .items_center()
            .gap(px(12.))
            .px(px(14.))
            .min_h(px(52.))
            .border_t_1()
            .border_color(p.border)
            .child(div().flex_1().text_size(px(13.)).child("Theme"));
        let mut segment = div().flex().p(px(2.)).gap(px(2.)).rounded(px(8.)).bg(p.raised);
        for mode in [ThemeMode::System, ThemeMode::Light, ThemeMode::Dark] {
            let active = self.theme_mode == mode;
            let mut item = div()
                .px(px(10.))
                .py(px(4.))
                .rounded(px(6.))
                .text_size(px(11.))
                .text_color(if active { p.text } else { p.faint })
                .cursor_pointer()
                .child(mode.label());
            if active {
                item = item.bg(p.surface).font_weight(FontWeight::SEMIBOLD);
            }
            segment = segment.child(item.on_click_auto(cx.listener(move |this, _: &ClickEvent, _window, cx| {
                this.set_theme(mode);
                cx.notify();
            })));
        }
        theme_row = theme_row.child(segment);
        appearance = appearance.child(theme_row);

        let mut swatches = div().flex().items_center().gap(px(7.));
        for key in crate::app::accent_keys() {
            let accent = theme::accent(key);
            let selected = self.accent_key == key;
            let mut dot = div()
                .w(px(20.))
                .h(px(20.))
                .rounded_full()
                .bg(accent.value)
                .cursor_pointer();
            if selected {
                dot = dot.border_2().border_color(if self.dark { p.text } else { accent.ink_light });
            }
            swatches = swatches.child(dot.on_click_auto(cx.listener(move |this, _: &ClickEvent, _window, cx| {
                this.set_accent(key);
                cx.notify();
            })));
        }
        appearance = appearance.child(
            div()
                .flex()
                .items_center()
                .gap(px(12.))
                .px(px(14.))
                .min_h(px(52.))
                .border_t_1()
                .border_color(p.border)
                .child(div().flex_1().flex().flex_col().child(div().text_size(px(13.)).child("Accent")).child(div().text_size(px(11.5)).text_color(p.muted).child("Buttons, links and the active row")))
                .child(swatches),
        );

        #[cfg(target_os = "macos")]
        {
            appearance = appearance.child(toggle_row(
                p,
                "Liquid Glass",
                Some("Translucent window with the desktop blurred behind it."),
                prefs.glass,
                cx,
                |this| {
                    let value = !this.prefs.glass;
                    this.set_pref(|p| p.glass = value);
                    // The window material and the surface alphas follow at once.
                    this.apply_theme();
                },
            ));
        }
        appearance = appearance.child(toggle_row(
            p,
            "Station logos",
            Some("Load station art from the directory. Off uses the generated covers."),
            prefs.show_art,
            cx,
            |this| {
                let value = !this.prefs.show_art;
                this.set_pref(|p| p.show_art = value);
                crate::art::set_enabled(value);
            },
        ));

        let recordings = storage::recordings_dir();
        let recording_card = card(p)
            .child(div().px(px(14.)).pt(px(12.)).pb(px(6.)).child(caption("Recording", p)))
            .child(toggle_row(
                p,
                "Record sessions",
                Some("Write the decoded stream to a WAV file when a station starts"),
                prefs.record_sessions,
                cx,
                |this| {
                    let value = !this.prefs.record_sessions;
                    this.set_pref(|p| p.record_sessions = value);
                },
            ))
            .child(info_row(p, "Folder", &recordings.display().to_string()))
            .child(action_row(p, "Open recordings folder", cx, move |_this| {
                open_folder(&recordings);
            }))
            .child(action_row(p, "Clear station art cache", cx, |_this| {
                crate::art::clear();
            }));

        let history_count = self.history.len();
        let saved_count = self.saved.len();
        let library = card(p)
            .child(div().px(px(14.)).pt(px(12.)).pb(px(6.)).child(caption("Library", p)))
            .child(link_row(p, "Recently played", Some(format!("{history_count}")), cx, |this| this.navigate(Route::History)))
            .child(link_row(p, "Saved stations", Some(format!("{saved_count}")), cx, |this| this.navigate(Route::Saved)))
            .child(action_row(p, "Clear listening history", cx, |this| {
                this.dialog = Some(Dialog::ClearHistory);
            }))
            .child(action_row(p, "Clear saved stations", cx, |this| {
                this.dialog = Some(Dialog::ClearSaved);
            }));

        let about = card(p)
            .child(div().px(px(14.)).pt(px(12.)).pb(px(6.)).child(caption("About", p)))
            .child(info_row(p, "Station data", "radio-browser.info"))
            .child(info_row(p, "Version", "1.0.0 · Rust + GPUI"))
            .child(link_row(p, "Privacy policy", None, cx, |this| {
                this.navigate(Route::Legal { privacy: true })
            }))
            .child(link_row(p, "Terms & conditions", None, cx, |this| {
                this.navigate(Route::Legal { privacy: false })
            }))
            .child(action_row(p, "Reset settings", cx, |this| {
                this.dialog = Some(Dialog::ResetSettings);
            }));

        left = left.child(playback).child(appearance);
        right = right.child(recording_card).child(library).child(about).child(
            div()
                .px(px(4.))
                .text_size(px(11.5))
                .text_color(p.faint)
                .line_height(px(17.))
                .child("Radiyo streams public radio endpoints. Favourites and history stay on this computer; playback history is never uploaded."),
        );

        div()
            .flex()
            .flex_col()
            .gap(px(18.))
            .px(px(26.))
            .pb(px(20.))
            .child(page_head(p, "Settings", Some("Playback, look and library"), false))
            .child(div().flex().gap(px(20.)).items_start().child(left.flex_1()).child(right.flex_1()))
    }

    // ----------------------------------------------------------------- station

    /// The now-playing page. One centred column, so the cover stays the hero
    /// even when the side panel takes part of the width.
    fn station_page(&mut self, cx: &mut Context<Self>) -> Div {
        let p = self.palette;
        let Some(station) = self.station.clone() else {
            return empty_page(p, "Nothing playing", "Pick a station and its details appear here.");
        };
        let saved = self.is_saved(&station.id);
        let phase = self.phase.clone();
        let playing = self.playing();
        let can_skip = self.queue.len() > 1;
        let queue = self.queue.clone();
        let station_play = station.clone();
        let station_save = station.clone();
        let stream = station.stream_url.clone();
        let stream_copy = stream.clone();
        let homepage = station.homepage.trim().to_string();

        let mut facts = div()
            .flex()
            .flex_col()
            .rounded(px(RADIUS_CARD))
            .bg(p.surface)
            .border_1()
            .border_color(p.border)
            .px(px(14.));
        let rows: Vec<(String, String)> = [
            ("Country".to_string(), format!("{} ({})", station.country, station.country_code)),
            ("City".to_string(), station.city.clone()),
            ("Genre".to_string(), station.genre.clone()),
            ("Codec".to_string(), station.codec.clone()),
            ("Bitrate".to_string(), station.bitrate.clone()),
        ]
        .into_iter()
        .filter(|(_, value)| {
            let value = value.trim();
            !value.is_empty() && value != "()"
        })
        .collect();
        let row_count = rows.len();
        for (index, (label, value)) in rows.into_iter().enumerate() {
            let mut row = div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(16.))
                .h(px(36.))
                .child(div().text_size(px(12.5)).text_color(p.muted).child(label))
                .child(div().text_size(px(12.5)).child(value));
            if index + 1 < row_count {
                row = row.border_b_1().border_color(p.border);
            }
            facts = facts.child(row);
        }

        let mut details = div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .w(px(720.))
            .max_w_full()
            .child(facts);
        if !station.tags.is_empty() {
            details = details.child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(6.))
                    .children(station.tags.iter().take(12).map(|tag| {
                        div()
                            .px(px(10.))
                            .py(px(5.))
                            .rounded(px(999.))
                            .bg(p.raised)
                            .text_size(px(11.))
                            .text_color(p.muted)
                            .child(tag.clone())
                    })),
            );
        }
        if can_skip {
            let mut up_next = div()
                .flex()
                .flex_col()
                .rounded(px(RADIUS_CARD))
                .bg(p.surface)
                .border_1()
                .border_color(p.border)
                .overflow_hidden()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .px(px(14.))
                        .py(px(12.))
                        .child(div().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).child("Up next"))
                        .child(caption("Queue", p)),
                );
            for item in self.queue.iter().filter(|s| s.id != station.id).take(5) {
                up_next = up_next.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.))
                        .h(px(38.))
                        .px(px(14.))
                        .border_t_1()
                        .border_color(p.border)
                        .text_size(px(12.5))
                        .child(cover(item, 24.0, 4.0))
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.))
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_ellipsis()
                                .child(item.name.clone()),
                        )
                        .child(div().text_size(px(11.)).text_color(p.faint).child(item.genre.clone())),
                );
            }
            details = details.child(up_next);
        }

        div()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(14.))
            .px(px(26.))
            .pb(px(24.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .w(px(720.))
                    .max_w_full()
                    .child(caption("Now playing", p))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(
                                pill(p, if saved { "♥  Saved" } else { "♡  Save" })
                                    .text_color(if saved { self.accent_ink() } else { p.muted })
                                    .hover(|style| style.bg(p.hover))
                                    .debug_selector(|| "station-save".to_string())
                                    .on_click_auto(cx.listener(
                                        move |this, _: &ClickEvent, _window, cx| {
                                            this.toggle_saved(&station_save);
                                            cx.notify();
                                        },
                                    )),
                            )
                            .child(
                                action_button(p, "Copy URL").on_click_auto(cx.listener(
                                    move |this, _: &ClickEvent, _window, cx| {
                                        cx.write_to_clipboard(gpui::ClipboardItem::new_string(
                                            stream_copy.clone(),
                                        ));
                                        this.toast("Stream URL copied".into());
                                        cx.notify();
                                    },
                                )),
                            )
                            .children(homepage.strip_prefix("http").map(|_| {
                                let url = homepage.clone();
                                action_button(p, "Homepage")
                                    .on_click_auto(move |_, _, _| open_url(&url))
                            })),
                    ),
            )
            .child(
                cover(&station, STATION_ART, 16.0)
                    .debug_selector(|| "station-art".to_string()),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(3.))
                    .child(
                        div()
                            .text_size(px(26.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_center()
                            .child(station.name.clone()),
                    )
                    .child(
                        div()
                            .text_size(px(13.))
                            .text_color(p.muted)
                            .text_center()
                            .child(station.subtitle()),
                    ),
            )
            // The row is as wide as the cover, so the play button sits on the
            // cover's centre line. Previous and next are round buttons of the
            // same size, one on each side of play.
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(16.))
                    .w(px(STATION_ART))
                    .max_w_full()
                    .child(
                        step_button(p, "‹", can_skip, "station-prev").on_click_auto(cx.listener(
                            |this, _: &ClickEvent, _window, cx| {
                                this.skip(-1);
                                cx.notify();
                            },
                        )),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_center()
                            .w(px(PLAY_SIZE))
                            .h(px(PLAY_SIZE))
                            .rounded_full()
                            .bg(self.accent_fill())
                            .text_color(self.on_accent())
                            .text_size(px(26.))
                            .cursor_pointer()
                            .hover(|style| style.opacity(0.9))
                            .shadow(vec![gpui::BoxShadow::new(
                                px(0.),
                                px(6.),
                                rgba(self.accent_fill(), 0.28).into(),
                            )
                            .blur_radius(px(16.))
                            .spread_radius(px(-4.))])
                            .debug_selector(|| "station-play".to_string())
                            .on_click_auto(cx.listener(move |this, _: &ClickEvent, _window, cx| {
                                this.toggle_station(station_play.clone(), queue.clone());
                                cx.notify();
                            }))
                            .child(if playing { "\u{275a}\u{275a}" } else { "\u{25b6}" }),
                    )
                    .child(
                        step_button(p, "›", can_skip, "station-next").on_click_auto(cx.listener(
                            |this, _: &ClickEvent, _window, cx| {
                                this.skip(1);
                                cx.notify();
                            },
                        )),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(7.))
                    .text_size(px(11.5))
                    .text_color(if playing { p.live_ink } else { p.muted })
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(live_meter(if playing { p.live } else { p.faint }, 12.0))
                    .child(phase_label(&phase))
                    .child(
                        div()
                            .text_size(px(11.5))
                            .font_weight(FontWeight::NORMAL)
                            .text_color(p.muted)
                            .child(station.quality()),
                    ),
            )
            .child(details)
            .child(
                div()
                    .w(px(720.))
                    .max_w_full()
                    .text_size(px(11.))
                    .text_color(p.faint)
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .child(stream),
            )
    }

    fn history_page(&mut self, cx: &mut Context<Self>) -> Div {
        let p = self.palette;
        let entries = self.history.clone();
        let playing_id = self.current_id().map(|s| s.to_string());
        let playing = self.playing();
        let mut table = div()
            .flex()
            .flex_col()
            .rounded(px(RADIUS_CARD))
            .bg(p.surface)
            .border_1()
            .border_color(p.border)
            .overflow_hidden()
            .child(table_head(p, &["STATION", "PLAYED", "PLAYS"], &[140., 80., 26.]));
        for entry in &entries {
            let station = entry.station.clone();
            let queue = entries.iter().map(|e| e.station.clone()).collect::<Vec<_>>();
            let active = playing_id.as_deref() == Some(station.id.as_str());
            table = table.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(11.))
                    .h(px(54.))
                    .px(px(14.))
                    .border_t_1()
                    .border_color(p.border)
                    .cursor_pointer()
                    .hover(|style| style.bg(p.hover))
                    .on_click_auto(cx.listener(move |this, _: &ClickEvent, _window, cx| {
                        this.toggle_station(station.clone(), queue.clone());
                        cx.notify();
                    }))
                    .child(cover(&entry.station, 40.0, 4.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .child(div().text_size(px(13.5)).whitespace_nowrap().text_ellipsis().child(entry.station.name.clone()))
                            .child(div().text_size(px(11.5)).whitespace_nowrap().text_ellipsis().text_color(p.muted).child(entry.station.subtitle())),
                    )
                    .child(
                        div()
                            .w(px(140.))
                            .text_size(px(11.5))
                            .text_color(p.faint)
                            .child(relative_when(entry.played_at)),
                    )
                    .child(
                        div()
                            .w(px(80.))
                            .text_size(px(11.5))
                            .font_family(theme::FONT_MONO)
                            .text_color(p.faint)
                            .child(div().font_family(theme::FONT_MONO).child(format_plays(entry.station.votes))),
                    )
                    .child(
                        div()
                            .w(px(26.))
                            .text_size(px(11.))
                            .text_color(if active && playing { p.live_ink } else { p.faint })
                            .child(if active && playing { "❚❚" } else { "▶" }),
                    ),
            );
        }
        if entries.is_empty() {
            table = table.child(
                div()
                    .p(px(28.))
                    .text_size(px(12.5))
                    .text_color(p.faint)
                    .child("Nothing played yet. Stations you start land here."),
            );
        }

        div()
            .flex()
            .flex_col()
            .gap(px(18.))
            .px(px(26.))
            .pb(px(20.))
            .child(
                div()
                    .flex()
                    .items_end()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(4.))
                            .child(div().text_size(px(30.)).font_weight(FontWeight::SEMIBOLD).child("Recently played"))
                            .child(
                                div()
                                    .text_size(px(13.))
                                    .text_color(p.muted)
                                    .child(format!("{} stations · newest first · kept on this computer", entries.len())),
                            ),
                    )
                    .child(
                        ghost_button(p, "Clear history").on_click_auto(cx.listener(
                            |this, _: &ClickEvent, _window, cx| {
                                this.dialog = Some(Dialog::ClearHistory);
                                cx.notify();
                            },
                        )),
                    ),
            )
            .child(table)
    }

    fn legal_page(&mut self, privacy: bool, cx: &mut Context<Self>) -> Div {
        let p = self.palette;
        let (title, body) = if privacy {
            (
                "Privacy policy",
                vec![
                    ("What Radiyo stores", "Saved stations, listening history, playback preferences and the appearance choice are written to a JSON file in your user config folder. Nothing else leaves the app."),
                    ("What Radiyo sends", "Station lists are requested from the public Radio Browser directory. When a station plays, its id is reported back to Radio Browser so play counts stay accurate. No account, no identifier and no listening log is sent."),
                    ("Streams", "Audio comes directly from the broadcaster. The broadcaster can see your IP address, as with any stream player."),
                    ("Removing your data", "Clear listening history and Clear saved stations in Settings delete the stored files immediately."),
                ],
            )
        } else {
            (
                "Terms & conditions",
                vec![
                    ("The service", "Radiyo is a player for public radio streams. The station catalogue comes from Radio Browser, a free community directory."),
                    ("Availability", "Streams are run by third parties and can stop, move or change format at any time. Radiyo retries a stream a few times, then reports that it is unavailable."),
                    ("Content", "Radiyo does not host or edit the audio. Rights and responsibility for each stream stay with its broadcaster."),
                    ("Use", "Use the app for personal listening. Do not use it to redistribute a stream or to break a broadcaster's terms."),
                ],
            )
        };
        let mut page = div()
            .flex()
            .flex_col()
            .gap(px(18.))
            .px(px(26.))
            .pb(px(20.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(5.))
                            .text_size(px(11.5))
                            .text_color(p.faint)
                            .cursor_pointer()
                            .on_click_auto(cx.listener(|this, _: &ClickEvent, _window, cx| {
                                this.back();
                                cx.notify();
                            }))
                            .child("‹  Settings"),
                    )
                    .child(div().text_size(px(30.)).font_weight(FontWeight::SEMIBOLD).child(title)),
            );
        let mut doc = div().flex().flex_col().gap(px(16.)).max_w(px(720.));
        for (heading, text) in body {
            doc = doc.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(5.))
                    .child(div().text_size(px(15.)).font_weight(FontWeight::SEMIBOLD).child(heading))
                    .child(
                        div()
                            .text_size(px(13.))
                            .text_color(p.muted)
                            .line_height(px(21.))
                            .child(text),
                    ),
            );
        }
        page = page.child(doc);
        page
    }

    // ------------------------------------------------------------- player bar

    fn player_bar(&mut self, cx: &mut Context<Self>) -> Div {
        let p = self.palette;
        let recording = self.audio.recording();
        let Some(station) = self.station.clone() else {
            return div()
                .flex()
                .items_center()
                .justify_center()
                .h(px(BAR))
                .flex_shrink_0()
                .border_t_1()
                .border_color(p.border)
                .bg(p.surface)
                .text_size(px(11.5))
                .text_color(p.faint)
                .child("Nothing playing — pick a station to start");
        };
        let playing = self.playing();
        let phase = self.phase.clone();
        let saved = self.is_saved(&station.id);
        let volume = self.volume;
        let sleep = self.sleep_left();
        let can_skip = self.queue.len() > 1;
        let station_b = station.clone();

        div()
            .flex()
            .items_center()
            .gap(px(16.))
            .h(px(BAR))
            .px(px(18.))
            .flex_shrink_0()
            .border_t_1()
            .border_color(p.border)
            .bg(p.surface)
            .child(cover(&station, 50.0, 6.0))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .w(px(230.))
                    .min_w(px(0.))
                    .child(
                        div()
                            .text_size(px(13.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .child(station.name.clone()),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .text_size(px(11.))
                            .text_color(p.muted)
                            .child(live_meter(p.live, 10.0))
                            .child(format!("{} · {}", phase_label(&phase), station.subtitle())),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(4.))
                    .flex_1()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(18.))
                            .child(
                                div()
                                    .text_size(px(14.))
                                    .text_color(if can_skip { p.muted } else { p.border })
                                    .cursor_pointer()
                                    .on_click_auto(cx.listener(|this, _: &ClickEvent, _window, cx| {
                                        this.skip(-1);
                                        cx.notify();
                                    }))
                                    .child("‹"),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .w(px(38.))
                                    .h(px(38.))
                                    .rounded_full()
                                    .bg(self.accent_fill())
                                    .text_color(self.on_accent())
                                    .text_size(px(15.))
                                    .cursor_pointer()
                                    .on_click_auto(cx.listener(|this, _: &ClickEvent, _window, cx| {
                                        this.toggle();
                                        cx.notify();
                                    }))
                                    .child(if playing { "❚❚" } else { "▶" }),
                            )
                            .child(
                                div()
                                    .text_size(px(14.))
                                    .text_color(if can_skip { p.muted } else { p.border })
                                    .cursor_pointer()
                                    .on_click_auto(cx.listener(|this, _: &ClickEvent, _window, cx| {
                                        this.skip(1);
                                        cx.notify();
                                    }))
                                    .child("›"),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .text_size(px(10.5))
                            .text_color(p.faint)
                            .child(station.quality())
                            .child("·")
                            .child(match sleep {
                                Some(minutes) => format!("Sleep · {minutes}m left"),
                                None => "Sleep timer off".to_string(),
                            }),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .w(px(300.))
                    .justify_end()
                    .child(
                        pill(p, if saved { "♥  Saved" } else { "♡  Save" }).on_click_auto(cx.listener(
                            move |this, _: &ClickEvent, _window, cx| {
                                this.toggle_saved(&station_b);
                                cx.notify();
                            },
                        )),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .h(px(26.))
                            .px(px(10.))
                            .rounded(px(7.))
                            .border_1()
                            .border_color(if recording { p.live } else { p.border })
                            .text_size(px(11.5))
                            .text_color(if recording { p.live_ink } else { p.muted })
                            .cursor_pointer()
                            .hover(|style| style.bg(p.hover))
                            .on_click_auto(cx.listener(|this, _: &ClickEvent, _window, cx| {
                                this.toggle_recording();
                                cx.notify();
                            }))
                            .child(
                                div()
                                    .w(px(7.))
                                    .h(px(7.))
                                    .rounded_full()
                                    .bg(if recording { p.live } else { p.faint }),
                            )
                            .child(if recording { "REC" } else { "Record" }),
                    )
                    .child(
                        // A click starts the timer. A click while it runs cancels
                        // it, so the listener never has to wait it out.
                        pill(
                            p,
                            &match sleep {
                                Some(minutes) => format!("Sleep · {minutes}m"),
                                None => "Sleep".to_string(),
                            },
                        )
                        .debug_selector(|| "sleep-pill".to_string())
                        .on_click_auto(cx.listener(|this, _: &ClickEvent, _window, cx| {
                            if this.sleep_left().is_some() {
                                this.cancel_sleep();
                            } else {
                                this.start_sleep(this.prefs.sleep_minutes);
                            }
                            cx.notify();
                        })),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .text_size(px(11.))
                            .text_color(p.faint)
                            .child(
                                div()
                                    .px(px(3.))
                                    .cursor_pointer()
                                    .on_click_auto(cx.listener(|this, _: &ClickEvent, _window, cx| {
                                        this.set_volume(this.volume - 0.1);
                                        cx.notify();
                                    }))
                                    .child("−"),
                            )
                            .child(
                                // Ten steps, so the bar itself sets the level;
                                // the − and + buttons stay for small changes.
                                div()
                                    .flex()
                                    .items_center()
                                    .h(px(16.))
                                    .children(
                                        (0..10)
                                            .map(|step| {
                                                let filled = volume * 10.0 >= step as f32 + 1.0;
                                                div()
                                                    .w(px(6.4))
                                                    .h(px(12.))
                                                    .flex()
                                                    .items_center()
                                                    .cursor_pointer()
                                                    .on_click_auto(cx.listener(
                                                        move |this, _: &ClickEvent, _window, cx| {
                                                            this.set_volume((step as f32 + 1.0) / 10.0);
                                                            cx.notify();
                                                        },
                                                    ))
                                                    .debug_selector(move || {
                                                        format!("vol-step-{}", step + 1)
                                                    })
                                                    .child(
                                                        div()
                                                            .w_full()
                                                            .h(px(3.))
                                                            .bg(if filled { p.muted } else { p.raised }),
                                                    )
                                            })
                                            .collect::<Vec<_>>(),
                                    ),
                            )
                            .child(
                                div()
                                    .px(px(3.))
                                    .cursor_pointer()
                                    .on_click_auto(cx.listener(|this, _: &ClickEvent, _window, cx| {
                                        this.set_volume(this.volume + 0.1);
                                        cx.notify();
                                    }))
                                    .child("+"),
                            ),
                    )
                    .child(
                        pill(p, "Details").on_click_auto(cx.listener(|this, _: &ClickEvent, _window, cx| {
                            // The page shows the whole picture; the side panel
                            // would only squeeze it.
                            this.panel_open = false;
                            this.navigate(Route::Station);
                            cx.notify();
                        })),
                    ),
            )
    }

    fn now_panel(&mut self, cx: &mut Context<Self>) -> Div {
        let p = self.palette;
        let Some(station) = self.station.clone() else {
            return div();
        };
        let phase = self.phase.clone();
        let playing = self.playing();
        let saved = self.is_saved(&station.id);
        let station_a = station.clone();
        let station_b = station.clone();
        let sleep_left = self.sleep_left();
        let sleeping = sleep_left.is_some();

        div()
            .w(px(PANEL))
            .flex_shrink_0()
            .h_full()
            .flex()
            .flex_col()
            .gap(px(12.))
            .px(px(18.))
            .py(px(16.))
            .bg(p.sidebar)
            .border_l_1()
            .border_color(p.border)
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(caption("Now playing", p))
                    .child(
                        div()
                            .text_size(px(14.))
                            .text_color(p.faint)
                            .cursor_pointer()
                            .on_click_auto(cx.listener(|this, _: &ClickEvent, _window, cx| {
                                this.panel_open = false;
                                cx.notify();
                            }))
                            .child("×"),
                    ),
            )
            .child(cover(&station, PANEL - 36.0, 8.0))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(div().text_size(px(20.)).font_weight(FontWeight::SEMIBOLD).whitespace_nowrap().text_ellipsis().child(station.name.clone()))
                    .child(div().text_size(px(12.)).text_color(p.muted).child(station.subtitle())),
            )
            .child(tuning_scale(p, self.accent_ink()))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .text_size(px(11.5))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .text_color(if playing { p.live_ink } else { p.muted })
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(live_meter(if playing { p.live } else { p.border }, 12.0))
                            .child(phase_label(&phase)),
                    )
                    .child(div().text_color(p.muted).child(station.quality())),
            )
            // One transport row: previous, play, next, then the heart.
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(18.))
                    .px(px(4.))
                    .child(
                        div()
                            .text_size(px(16.))
                            .text_color(p.muted)
                            .cursor_pointer()
                            .on_click_auto(cx.listener(|this, _: &ClickEvent, _window, cx| {
                                this.skip(-1);
                                cx.notify();
                            }))
                            .child("‹"),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_center()
                            .w(px(52.))
                            .h(px(52.))
                            .rounded_full()
                            .bg(self.accent_fill())
                            .text_color(self.on_accent())
                            .text_size(px(18.))
                            .cursor_pointer()
                            .on_click_auto(cx.listener(|this, _: &ClickEvent, _window, cx| {
                                this.toggle();
                                cx.notify();
                            }))
                            .child(if playing { "❚❚" } else { "▶" }),
                    )
                    .child(
                        div()
                            .text_size(px(16.))
                            .text_color(p.muted)
                            .cursor_pointer()
                            .on_click_auto(cx.listener(|this, _: &ClickEvent, _window, cx| {
                                this.skip(1);
                                cx.notify();
                            }))
                            .child("›"),
                    )
                    .child(
                        div()
                            .text_size(px(18.))
                            .text_color(if saved { self.accent_ink() } else { p.muted })
                            .cursor_pointer()
                            .on_click_auto(cx.listener(move |this, _: &ClickEvent, _window, cx| {
                                this.toggle_saved(&station_b);
                                cx.notify();
                            }))
                            .child(if saved { "♥" } else { "♡" }),
                    )

            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .rounded(px(12.))
                    .bg(p.surface)
                    .border_1()
                    .border_color(p.border)
                    .px(px(12.))
                    .children([
                        ("Country", format!("{} ({})", station.country, station.country_code)),
                        ("Codec", station.codec.clone()),
                        ("Bitrate", station.bitrate.clone()),
                        ("Votes", format_count(station.votes)),
                    ]
                    .map(|(label, value)| {
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .h(px(32.))
                            .border_b_1()
                            .border_color(p.border)
                            .text_size(px(11.5))
                            .child(div().text_color(p.muted).child(label))
                            .child(value)
                    })),
            )
            .child(
                div()
                    .flex_1()
                    .flex()
                    .items_end()
                    .child(
                        div()
                            .flex()
                            .justify_center()
                            .w_full()
                            .py(px(8.))
                            .rounded(px(9.))
                            .bg(p.surface)
                            .border_1()
                            .border_color(p.border)
                            .text_size(px(12.5))
                            .cursor_pointer()
                            .on_click_auto(cx.listener(move |this, _: &ClickEvent, _window, cx| {
                                this.navigate(Route::Station);
                                cx.notify();
                            }))
                            .child(if sleeping {
                                format!("Sleep · {}m left", sleep_left.unwrap_or(0))
                            } else {
                                "Open station page".to_string()
                            }),
                    ),
            )
            .child(
                div()
                    .text_size(px(10.5))
                    .text_color(p.faint)
                    .child(tuning_label(&station_a)),
            )
            .child(
                div()
                    .flex()
                    .justify_center()
                    .text_size(px(11.))
                    .text_color(p.faint)
                    .child(format!("Queue: {} stations · {}", self.queue.len(), phase_label(&phase))),
            )
    }

    // ---------------------------------------------------------------- overlays

    fn search_overlay(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;
        let results = self.search.data.clone().unwrap_or_default();
        let query = self.search_query.clone();
        let playing_id = self.current_id().map(|s| s.to_string());
        let playing = self.playing();
        let loading = self.search.loading;

        let mut list = div().flex().flex_col();
        if query.is_empty() {
            list = list.child(
                div()
                    .p(px(18.))
                    .text_size(px(12.5))
                    .text_color(p.muted)
                    .child("Type part of a name — “Kiss”, “RTNB”, “jazz”. Results are sorted by how many people listen."),
            );
        } else if results.is_empty() {
            list = list.child(
                div()
                    .p(px(18.))
                    .text_size(px(12.5))
                    .text_color(p.muted)
                    .child(if loading {
                        "Searching…".to_string()
                    } else {
                        format!("No stations match “{}”", query.trim())
                    }),
            );
        }
        let queue = results.clone();
        for station in results.iter().take(7) {
            let station_click = station.clone();
            let queue_click = queue.clone();
            let active = playing_id.as_deref() == Some(station.id.as_str());
            let mut row = div()
                .flex()
                .items_center()
                .gap(px(10.))
                .h(px(48.))
                .px(px(14.))
                .cursor_pointer()
                .hover(|style| style.bg(p.hover));
            if active {
                row = row.bg(p.hover);
            }
            list = list.child(
                row.on_click_auto(cx.listener(move |this, _: &ClickEvent, _window, cx| {
                    this.start_station(station_click.clone(), queue_click.clone());
                    this.close_search();
                    cx.notify();
                }))
                .child(cover(station, 30.0, 4.0))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .overflow_hidden()
                        .child(div().text_size(px(13.)).whitespace_nowrap().text_ellipsis().child(station.name.clone()))
                        .child(div().text_size(px(11.5)).whitespace_nowrap().text_ellipsis().text_color(p.muted).child(station.subtitle())),
                )
                .child(if active && playing {
                    div().text_size(px(12.)).text_color(p.live_ink).child("Playing")
                } else {
                    div()
                        .text_size(px(10.5))
                        .text_color(p.faint)
                        .child(div().font_family(theme::FONT_MONO).child(format_plays(station.votes)))
                }),
            );
        }

        div()
            .absolute()
            .top(px(0.))
            .left(px(0.))
            .right(px(0.))
            .bottom(px(0.))
            .bg(p.scrim)
            .on_click_auto(cx.listener(|this, _: &ClickEvent, _window, cx| {
                this.close_search();
                cx.notify();
            }))
            .child(
                div()
                    .absolute()
                    .top(px(88.))
                    .left(px(0.))
                    .right(px(0.))
                    .flex()
                    .justify_center()
                    .child(
                        div()
                    .w(px(620.))
                    .flex()
                    .flex_col()
                    .rounded(px(15.))
                    .bg(p.surface)
                    .border_1()
                    .border_color(p.border)
                    .shadow_lg()
                    .overflow_hidden()
                    .debug_selector(|| "search-card".to_string())
                    // A click in the card must not reach the backdrop, which
                    // closes the search.
                    .on_click_auto(cx.listener(|_, _: &ClickEvent, _window, cx| {
                        cx.stop_propagation();
                    }))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.))
                            .h(px(52.))
                            .px(px(16.))
                            .border_b_1()
                            .border_color(p.border)
                            .text_size(px(15.))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .flex_1()
                                    .text_color(if query.is_empty() { p.faint } else { p.text })
                                    .child(if query.is_empty() {
                                        "Search stations".to_string()
                                    } else {
                                        query.clone()
                                    })
                                    .child(div().w(px(1.)).h(px(17.)).bg(p.text).ml(px(1.))),
                            )
                            .child(
                                div()
                                    .px(px(5.))
                                    .py(px(1.))
                                    .rounded(px(4.))
                                    .border_1()
                                    .border_color(p.border)
                                    .text_size(px(10.))
                                    .text_color(p.faint)
                                    .child("esc"),
                            ),
                    )
                    .child(list)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(12.))
                            .h(px(34.))
                            .px(px(14.))
                            .border_t_1()
                            .border_color(p.border)
                            .text_size(px(10.5))
                            .text_color(p.faint)
                            .child("↑↓ to move · ↵ to play · esc to close")
                            .child(div().flex_1())
                            .child("Results from Radio Browser"),
                    )
                    ),
            )
    }

    fn dialog_overlay(&mut self, cx: &mut Context<Self>) -> gpui::AnyElement {
        let p = self.palette;
        let Some(dialog) = self.dialog.clone() else {
            return div().into_any_element();
        };
        let mut card = div()
            .flex()
            .flex_col()
            .gap(px(10.))
            .w(px(470.))
            .p(px(20.))
            .rounded(px(16.))
            .bg(p.surface)
            .border_1()
            .border_color(p.border)
            .shadow_lg()
            .debug_selector(|| "dialog-card".to_string())
            // A click in the card must not reach the backdrop, which closes
            // the dialog.
            .on_click_auto(cx.listener(|_, _: &ClickEvent, _window, cx| {
                cx.stop_propagation();
            }));

        match dialog {
            Dialog::AddStation => {
                card = card
                    .child(div().text_size(px(17.)).font_weight(FontWeight::SEMIBOLD).child("Add a station"))
                    .child(
                        div()
                            .text_size(px(12.5))
                            .text_color(p.muted)
                            .line_height(px(18.))
                            .child("Paste a direct stream URL (MP3 or OGG). Radiyo opens it once before saving, so a dead link never lands in Saved."),
                    )
                    .child(caption("Stream URL", p))
                    .child(self.input_box(Field::AddUrl, &self.add_url.clone(), "https://", 0.0, cx))
                    .child(caption("Station name", p))
                    .child(self.input_box(Field::AddName, &self.add_name.clone(), "My station", 0.0, cx));
                if let Some(error) = self.add_error.clone() {
                    card = card.child(div().text_size(px(11.5)).text_color(p.live_ink).child(error));
                }
                card = card.child(
                    div()
                        .flex()
                        .justify_end()
                        .gap(px(8.))
                        .pt(px(6.))
                        .child(ghost_button(p, "Cancel").on_click_auto(cx.listener(
                            |this, _: &ClickEvent, _window, cx| {
                                this.dialog = None;
                                this.add_error = None;
                                cx.notify();
                            },
                        )))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(7.))
                                .h(px(32.))
                                .px(px(13.))
                                .rounded(px(9.))
                                .bg(self.accent_fill())
                                .text_color(self.on_accent())
                                .text_size(px(12.5))
                                .font_weight(FontWeight::SEMIBOLD)
                                .cursor_pointer()
                                .on_click_auto(cx.listener(|this, _: &ClickEvent, _window, cx| {
                                    this.submit_add_station();
                                    cx.notify();
                                }))
                                .child(if self.add_busy { "Checking…" } else { "+  Add station" }),
                        ),
                );
            }
            Dialog::ClearHistory | Dialog::ClearSaved | Dialog::ResetSettings => {
                let (title, body, action) = match dialog {
                    Dialog::ClearHistory => (
                        "Clear listening history",
                        "This deletes every station in Recently played. Saved stations are not touched.",
                        "Clear history",
                    ),
                    Dialog::ClearSaved => (
                        "Clear saved stations",
                        "This removes every station from Saved. You can save stations again at any time.",
                        "Clear saved",
                    ),
                    _ => (
                        "Reset settings",
                        "Playback preferences, the theme and the accent go back to their defaults. Saved stations and history stay.",
                        "Reset settings",
                    ),
                };
                card = card
                    .child(div().text_size(px(17.)).font_weight(FontWeight::SEMIBOLD).child(title))
                    .child(div().text_size(px(12.5)).text_color(p.muted).line_height(px(18.)).child(body))
                    .child(
                        div()
                            .flex()
                            .justify_end()
                            .gap(px(8.))
                            .pt(px(8.))
                            .child(ghost_button(p, "Cancel").on_click_auto(cx.listener(
                                |this, _: &ClickEvent, _window, cx| {
                                    this.dialog = None;
                                    cx.notify();
                                },
                            )))
                            .child(ghost_button(p, action).on_click_auto(cx.listener(
                                move |this, _: &ClickEvent, _window, cx| {
                                    match dialog {
                                        Dialog::ClearHistory => this.clear_history(),
                                        Dialog::ClearSaved => this.clear_saved(),
                                        _ => this.reset_settings(),
                                    }
                                    this.dialog = None;
                                    cx.notify();
                                },
                            ))),
                    );
            }
        }

        div()
            .absolute()
            .top(px(0.))
            .left(px(0.))
            .right(px(0.))
            .bottom(px(0.))
            .bg(p.scrim)
            .flex()
            .items_center()
            .justify_center()
            .on_click_auto(cx.listener(|this, _: &ClickEvent, _window, cx| {
                this.dialog = None;
                cx.notify();
            }))
            .child(card)
            .into_any_element()
    }

    fn toasts(&mut self) -> Div {
        let p = self.palette;
        let mut stack = div()
            .absolute()
            .bottom(px(BAR + 14.))
            .left(px(SIDEBAR + 20.))
            .flex()
            .flex_col()
            .gap(px(6.));
        for (text, _) in &self.toasts {
            stack = stack.child(
                div()
                    .px(px(12.))
                    .py(px(7.))
                    .rounded(px(9.))
                    .bg(p.text)
                    .text_color(p.paper)
                    .text_size(px(11.5))
                    .child(text.clone()),
            );
        }
        stack
    }

    fn station_table(
        &mut self,
        stations: &[Station],
        playing_id: &Option<String>,
        playing: bool,
        limit: usize,
        cx: &mut Context<Self>,
    ) -> Div {
        let p = self.palette;
        let mut table = div()
            .flex()
            .flex_col()
            .rounded(px(RADIUS_CARD))
            .bg(p.surface)
            .border_1()
            .border_color(p.border)
            .overflow_hidden();
        if stations.is_empty() {
            return table.child(
                div()
                    .p(px(20.))
                    .text_size(px(12.5))
                    .text_color(p.faint)
                    .child("No stations here yet."),
            );
        }
        let queue = stations.to_vec();
        for station in stations.iter().take(limit) {
            let active = playing_id.as_deref() == Some(station.id.as_str());
            let saved = self.is_saved(&station.id);
            let station_click = station.clone();
            let queue_click = queue.clone();
            let station_save = station.clone();
            let mut row = div()
                .flex()
                .items_center()
                .gap(px(11.))
                .h(px(54.))
                .px(px(12.))
                .border_t_1()
                .border_color(p.border)
                .cursor_pointer()
                .hover(|style| style.bg(p.hover));
            if active {
                row = row.bg(p.hover);
            }
            table = table.child(
                row.on_click_auto(cx.listener(move |this, _: &ClickEvent, _window, cx| {
                    this.toggle_station(station_click.clone(), queue_click.clone());
                    cx.notify();
                }))
                .child(cover(station, 40.0, 4.0))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .overflow_hidden()
                        .child(div().text_size(px(13.5)).whitespace_nowrap().text_ellipsis().child(station.name.clone()))
                        .child(div().text_size(px(11.5)).whitespace_nowrap().text_ellipsis().text_color(p.muted).child(station.subtitle())),
                )
                .child(
                    div()
                        .w(px(48.))
                        .text_size(px(11.5))
                        .font_family(theme::FONT_MONO)
                        .text_color(p.faint)
                        .child(div().font_family(theme::FONT_MONO).child(format_plays(station.votes))),
                )
                .child(
                    div()
                        .text_size(px(15.))
                        .text_color(if saved { self.accent_ink() } else { p.faint })
                        .cursor_pointer()
                        .on_click_auto(cx.listener(move |this, _: &ClickEvent, _window, cx| {
                            this.toggle_saved(&station_save);
                            cx.notify();
                        }))
                        .child(if saved { "♥" } else { "♡" }),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_center()
                        .w(px(28.))
                        .h(px(28.))
                        .rounded_full()
                        .bg(if active { self.accent_fill() } else { p.paper })
                        .border_1()
                        .border_color(if active { self.accent_fill() } else { p.border })
                        .text_color(if active { self.on_accent() } else { p.faint })
                        .text_size(px(10.))
                        .child(if active && playing { "❚❚" } else { "▶" }),
                ),
            );
        }
        table
    }

    fn input_box(
        &mut self,
        field: Field,
        value: &str,
        placeholder: &str,
        width: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let p = self.palette;
        let editing = self.editing == Some(field);
        let mut input = div()
            .flex()
            .items_center()
            .gap(px(8.))
            .h(px(36.))
            .px(px(11.))
            .rounded(px(9.))
            .bg(p.paper)
            .border_1()
            .border_color(if editing { self.accent_ink() } else { p.border })
            .text_size(px(13.))
            .cursor_text()
            .on_click_auto(cx.listener(move |this, _: &ClickEvent, window, cx| {
                this.editing = Some(field);
                this.focus.focus(window, cx);
                cx.notify();
            }));
        if width > 0.0 {
            input = input.w(px(width)).bg(p.surface);
        }
        let shown = if value.is_empty() { placeholder.to_string() } else { value.to_string() };
        let color = if value.is_empty() { p.faint } else { p.text };
        input = input.child(div().flex_1().text_color(color).child(shown));
        if !value.is_empty() {
            input = input.child(
                div()
                    .text_size(px(12.))
                    .text_color(p.faint)
                    .cursor_pointer()
                    .on_click_auto(cx.listener(move |this, _: &ClickEvent, _window, cx| {
                        match field {
                            Field::Search => this.search_query.clear(),
                            Field::Countries => this.countries_query.clear(),
                            Field::AddUrl => this.add_url.clear(),
                            Field::AddName => this.add_name.clear(),
                        }
                        cx.notify();
                    }))
                    .child("×"),
            );
        }
        if editing {
            input = input.child(div().w(px(1.)).h(px(16.)).bg(self.accent_ink()));
        }
        input
    }

    fn error_box(&mut self, message: &str, retry: bool, cx: &mut Context<Self>) -> Div {
        let p = self.palette;
        let message = message.to_string();
        let mut box_ = div()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(8.))
            .py(px(50.))
            .child(div().text_size(px(14.)).font_weight(FontWeight::SEMIBOLD).child("Could not load stations"))
            .child(div().text_size(px(12.5)).text_color(p.muted).child(message));
        if retry {
            box_ = box_.child(
                ghost_button(p, "Try again").on_click_auto(cx.listener(
                    |this, _: &ClickEvent, _window, cx| {
                        this.reload_list();
                        cx.notify();
                    },
                )),
            );
        }
        box_
    }

    fn on_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = event.keystroke.key.as_str();
        let modifiers = event.keystroke.modifiers;
        let platform = secondary_held(modifiers, cfg!(target_os = "macos"));

        if key == "escape" {
            if self.search_shown {
                self.close_search();
            } else if self.dialog.is_some() {
                self.dialog = None;
            } else if self.panel_open {
                self.panel_open = false;
            } else if self.editing.is_some() {
                self.editing = None;
            }
            cx.notify();
            return;
        }

        // The keyboard scrolls the page the same way the wheel does, and the
        // move asks for the next page of a station list.
        let step = if platform {
            0.0
        } else {
            match key {
                "down" => 96.0,
                "up" => -96.0,
                "pagedown" => self.page_step(),
                "pageup" => -self.page_step(),
                _ => 0.0,
            }
        };
        if step != 0.0 {
            self.scroll_page(step, cx);
            return;
        }

        if platform && key == "[" {
            self.back();
            cx.notify();
            return;
        }
        if platform && key == "k" {
            self.open_search();
            self.focus.focus(window, cx);
            cx.notify();
            return;
        }
        if platform && key == "s" {
            if let Some(station) = self.station.clone() {
                self.toggle_saved(&station);
            }
            cx.notify();
            return;
        }
        if key == "enter" {
            if self.dialog == Some(Dialog::AddStation) {
                self.submit_add_station();
                cx.notify();
                return;
            }
            if self.search_shown {
                if let Some(first) = self.search.data.as_ref().and_then(|list| list.first()).cloned() {
                    let queue = self.search.data.clone().unwrap_or_default();
                    self.start_station(first, queue);
                    self.close_search();
                    cx.notify();
                }
                return;
            }
        }
        if key == "backspace" {
            self.backspace();
            cx.notify();
            return;
        }
        // Space plays and pauses, except in a text field, where it types a
        // space. A text field sets `editing`.
        if key == "space" && self.editing.is_none() {
            self.toggle();
            cx.notify();
            return;
        }
        if platform && key == "right" {
            self.skip(1);
            cx.notify();
            return;
        }
        if platform && key == "left" {
            self.skip(-1);
            cx.notify();
            return;
        }
        if let Some(text) = event.keystroke.key_char.clone() {
            if !text.is_empty() && !platform {
                self.type_char(&text);
                cx.notify();
            }
        }
    }
}

// ------------------------------------------------------------- window chrome

/// The fallback layout, used where the system has no button-layout setting.
/// macOS keeps its controls on the left; Windows and Linux put them on the
/// right.
fn default_window_button_layout(is_mac: bool) -> WindowButtonLayout {
    if is_mac {
        WindowButtonLayout {
            left: [
                Some(WindowButton::Close),
                Some(WindowButton::Minimize),
                Some(WindowButton::Maximize),
            ],
            right: [None; MAX_BUTTONS_PER_SIDE],
        }
    } else {
        WindowButtonLayout {
            left: [None; MAX_BUTTONS_PER_SIDE],
            right: [
                Some(WindowButton::Minimize),
                Some(WindowButton::Maximize),
                Some(WindowButton::Close),
            ],
        }
    }
}

/// Leave out a button the window cannot use, such as maximize on a Wayland
/// compositor that does not offer it.
fn supported_window_button_layout(
    layout: WindowButtonLayout,
    controls: WindowControls,
) -> WindowButtonLayout {
    let keep = |button: WindowButton| match button {
        WindowButton::Close => true,
        WindowButton::Minimize => controls.minimize,
        WindowButton::Maximize => controls.maximize,
    };
    let side = |buttons: [Option<WindowButton>; MAX_BUTTONS_PER_SIDE]| {
        let mut kept = [None; MAX_BUTTONS_PER_SIDE];
        let mut next = 0;
        for button in buttons.into_iter().flatten() {
            if keep(button) && next < MAX_BUTTONS_PER_SIDE {
                kept[next] = Some(button);
                next += 1;
            }
        }
        kept
    };
    WindowButtonLayout {
        left: side(layout.left),
        right: side(layout.right),
    }
}

fn window_button(
    p: Palette,
    button: WindowButton,
    is_mac: bool,
    active: bool,
    maximized: bool,
    cx: &mut Context<Radiyo>,
) -> gpui::Stateful<Div> {
    if is_mac {
        traffic_light_button(p, button, active, cx)
    } else {
        caption_window_button(p, button, active, maximized, cx)
    }
}

/// macOS-style round buttons on the left of the title bar.
fn traffic_light_button(
    p: Palette,
    button: WindowButton,
    active: bool,
    cx: &mut Context<Radiyo>,
) -> gpui::Stateful<Div> {
    let (selector, area, color) = match button {
        WindowButton::Close => ("window-close", WindowControlArea::Close, rgb(0xff5f57)),
        WindowButton::Minimize => ("window-minimize", WindowControlArea::Min, rgb(0xfebc2e)),
        WindowButton::Maximize => ("window-maximize", WindowControlArea::Max, rgb(0x28c840)),
    };
    let dot = if active { color } else { p.border };
    let el = div()
        .id(selector)
        .flex()
        .items_center()
        .justify_center()
        .w(px(24.))
        .h(px(28.))
        .rounded(px(6.))
        .hover(|style| style.bg(rgba(p.text, 0.07)))
        .debug_selector(move || selector.to_string())
        .child(
            div()
                .w(px(12.))
                .h(px(12.))
                .rounded_full()
                .bg(dot)
                .border_1()
                .border_color(rgba(rgb(0x000000), 0.14)),
        );
    window_button_action(el, button, area, cx)
}

/// Flat icon buttons used on Windows and Linux.
fn caption_window_button(
    p: Palette,
    button: WindowButton,
    active: bool,
    maximized: bool,
    cx: &mut Context<Radiyo>,
) -> gpui::Stateful<Div> {
    let (selector, area, group) = match button {
        WindowButton::Close => ("window-close", WindowControlArea::Close, "window-close-group"),
        WindowButton::Minimize => ("window-minimize", WindowControlArea::Min, "window-minimize-group"),
        WindowButton::Maximize => ("window-maximize", WindowControlArea::Max, "window-maximize-group"),
    };
    let fg = if active { p.text } else { p.faint };
    let close_bg = rgb(0xc42b1c);
    let hover_bg = if matches!(button, WindowButton::Close) {
        close_bg
    } else {
        p.hover
    };
    let glyph = match button {
        WindowButton::Close => div()
            .text_size(px(18.))
            .line_height(px(18.))
            .font_weight(FontWeight::NORMAL)
            .text_color(fg)
            .group_hover(group, |style| style.text_color(rgb(0xffffff)))
            .child("×")
            .into_any_element(),
        WindowButton::Minimize => div().w(px(10.)).h(px(1.)).bg(fg).into_any_element(),
        WindowButton::Maximize if maximized => div()
            .relative()
            .w(px(11.))
            .h(px(11.))
            .child(
                div()
                    .absolute()
                    .top(px(0.))
                    .right(px(0.))
                    .w(px(8.))
                    .h(px(8.))
                    .border_1()
                    .border_color(fg),
            )
            .child(
                div()
                    .absolute()
                    .bottom(px(0.))
                    .left(px(0.))
                    .w(px(8.))
                    .h(px(8.))
                    .border_1()
                    .border_color(fg)
                    .bg(p.paper)
                    .group_hover(group, move |style| style.bg(p.hover)),
            )
            .into_any_element(),
        WindowButton::Maximize => div()
            .w(px(10.))
            .h(px(10.))
            .border_1()
            .border_color(fg)
            .into_any_element(),
    };
    let el = div()
        .id(selector)
        .group(group)
        .flex()
        .items_center()
        .justify_center()
        .w(px(WINDOW_BUTTON_WIDTH))
        .h_full()
        .flex_shrink_0()
        .hover(move |style| style.bg(hover_bg))
        .debug_selector(move || selector.to_string())
        .child(glyph);
    window_button_action(el, button, area, cx)
}

/// Windows handles caption-button clicks and drags itself through the hit-test
/// areas. On macOS and Linux the app runs the action from the click handler.
fn window_button_action(
    el: gpui::Stateful<Div>,
    button: WindowButton,
    area: WindowControlArea,
    cx: &mut Context<Radiyo>,
) -> gpui::Stateful<Div> {
    #[cfg(target_os = "windows")]
    {
        let _ = (button, cx);
        el.window_control_area(area)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = area;
        el.on_click(cx.listener(
            move |_: &mut Radiyo, _: &ClickEvent, window, cx| match button {
                WindowButton::Close => window.remove_window(),
                WindowButton::Minimize => {
                    window.minimize_window();
                    cx.notify();
                }
                WindowButton::Maximize => {
                    window.zoom_window();
                    cx.notify();
                }
            },
        ))
    }
}

/// Invisible edge grips for a Linux window that draws its own frame. Without a
/// desktop title bar the window manager needs the app to ask for each resize.
#[cfg(any(target_os = "linux", target_os = "freebsd"))]
fn window_resize_handles(window: &Window) -> Div {
    use gpui::{CursorStyle, Decorations, ResizeEdge, Tiling};

    let tiling = if window.is_maximized() || window.is_fullscreen() {
        Tiling::tiled()
    } else {
        match window.window_decorations() {
            Decorations::Client { tiling } => tiling,
            Decorations::Server => Tiling::tiled(),
        }
    };
    let handle = |id: &'static str, edge: ResizeEdge, cursor: CursorStyle| {
        div()
            .id(id)
            .absolute()
            .occlude()
            .cursor(cursor)
            .on_mouse_down(MouseButton::Left, move |_event, window, _cx| {
                window.start_window_resize(edge);
            })
    };
    let mut handles = div()
        .absolute()
        .top(px(0.))
        .left(px(0.))
        .right(px(0.))
        .bottom(px(0.));
    if !tiling.left {
        handles = handles.child(
            handle("resize-left", ResizeEdge::Left, CursorStyle::ResizeLeftRight)
                .left(px(0.))
                .top(px(TITLEBAR_HEIGHT))
                .bottom(px(0.))
                .w(px(6.)),
        );
    }
    if !tiling.right {
        handles = handles.child(
            handle("resize-right", ResizeEdge::Right, CursorStyle::ResizeLeftRight)
                .right(px(0.))
                .top(px(TITLEBAR_HEIGHT))
                .bottom(px(0.))
                .w(px(6.)),
        );
    }
    if !tiling.bottom {
        handles = handles.child(
            handle("resize-bottom", ResizeEdge::Bottom, CursorStyle::ResizeUpDown)
                .bottom(px(0.))
                .left(px(0.))
                .right(px(0.))
                .h(px(6.)),
        );
    }
    if !tiling.bottom && !tiling.left {
        handles = handles.child(
            handle(
                "resize-bottom-left",
                ResizeEdge::BottomLeft,
                CursorStyle::ResizeUpRightDownLeft,
            )
            .bottom(px(0.))
            .left(px(0.))
            .w(px(12.))
            .h(px(12.)),
        );
    }
    if !tiling.bottom && !tiling.right {
        handles = handles.child(
            handle(
                "resize-bottom-right",
                ResizeEdge::BottomRight,
                CursorStyle::ResizeUpLeftDownRight,
            )
            .bottom(px(0.))
            .right(px(0.))
            .w(px(12.))
            .h(px(12.)),
        );
    }
    handles
}

// ---------------------------------------------------------------------- atoms

fn page_head(p: Palette, title: &str, subtitle: Option<&str>, _brand: bool) -> Div {
    let mut head = div().flex().flex_col().gap(px(4.)).child(
        div()
            .text_size(px(30.))
            .font_weight(FontWeight::SEMIBOLD)
            .child(title.to_string()),
    );
    if let Some(subtitle) = subtitle {
        head = head.child(div().text_size(px(13.)).text_color(p.muted).child(subtitle.to_string()));
    }
    head
}

fn section_head(
    p: Palette,
    title: &str,
    hint: Option<&str>,
    action: Option<&str>,
    accent: Rgba,
) -> Div {
    let mut head = div().flex().items_center().justify_between().gap(px(12.)).child(
        div()
            .text_size(px(15.5))
            .font_weight(FontWeight::SEMIBOLD)
            .child(title.to_string()),
    );
    if let Some(hint) = hint {
        head = head.child(div().flex_1().text_size(px(11.)).text_color(p.faint).child(hint.to_string()));
    } else {
        head = head.child(div().flex_1());
    }
    if let Some(label) = action {
        head = head.child(div().text_size(px(12.)).text_color(accent).child(label.to_string()));
    }
    head
}

fn caption(text: &str, p: Palette) -> Div {
    div()
        .text_size(px(10.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(p.faint)
        .child(text.to_string())
}

/// The Radiyo app icon, exactly as the mobile app ships it. The hairline keeps
/// the cream tile apart from the paper background in the light theme.
fn mark(p: Palette) -> Div {
    div()
        .w(px(27.))
        .h(px(27.))
        .flex_shrink_0()
        .rounded(px(7.))
        .overflow_hidden()
        .border_1()
        .border_color(p.border)
        .child(img("branding/icon.png").w(px(25.)).h(px(25.)))
}
#[cfg(test)]
mod app_click_tests {
    use gpui::{
        MAX_BUTTONS_PER_SIDE, Modifiers, TestAppContext, VisualTestContext, WindowButton,
        WindowButtonLayout, WindowControls,
    };

    use super::{
        TITLEBAR_HEIGHT, default_window_button_layout, search_hint, secondary_held,
        supported_window_button_layout,
    };
    use crate::app::{Dialog, Field, Radiyo, Route};
    use crate::model::Station;

    /// Windows reports the Windows key in `platform`, so the app must read
    /// Control there. The check is a pure function, so both systems are tested.
    #[test]
    fn the_secondary_shortcut_follows_the_system() {
        let ctrl = Modifiers {
            control: true,
            ..Modifiers::default()
        };
        let cmd = Modifiers {
            platform: true,
            ..Modifiers::default()
        };
        assert!(secondary_held(cmd, true), "Command is the mac shortcut");
        assert!(!secondary_held(ctrl, true), "Control is not the mac shortcut");
        assert!(secondary_held(ctrl, false), "Control is the Windows shortcut");
        assert!(!secondary_held(cmd, false), "The Windows key is no shortcut");
    }

    #[test]
    fn the_search_hint_names_the_local_key() {
        assert_eq!(search_hint(true), "⌘K");
        assert_eq!(search_hint(false), "Ctrl K");
    }

    /// Each system starts with its own button order, and a desktop that sets
    /// its own layout keeps it.
    #[test]
    fn the_window_button_layout_follows_the_platform() {
        let mac = default_window_button_layout(true);
        assert_eq!(
            mac.left,
            [
                Some(WindowButton::Close),
                Some(WindowButton::Minimize),
                Some(WindowButton::Maximize)
            ]
        );
        assert_eq!(mac.right, [None; MAX_BUTTONS_PER_SIDE]);

        let other = default_window_button_layout(false);
        assert_eq!(other.left, [None; MAX_BUTTONS_PER_SIDE]);
        assert_eq!(
            other.right,
            [
                Some(WindowButton::Minimize),
                Some(WindowButton::Maximize),
                Some(WindowButton::Close)
            ]
        );
    }

    /// A compositor that cannot minimize or maximize does not get a dead
    /// button; the remaining buttons keep their order.
    #[test]
    fn the_titlebar_leaves_out_buttons_the_window_cannot_use() {
        let layout = WindowButtonLayout {
            left: [None; MAX_BUTTONS_PER_SIDE],
            right: [
                Some(WindowButton::Minimize),
                Some(WindowButton::Maximize),
                Some(WindowButton::Close),
            ],
        };
        let no_minimize = supported_window_button_layout(
            layout,
            WindowControls {
                fullscreen: true,
                maximize: true,
                minimize: false,
                window_menu: true,
            },
        );
        assert_eq!(
            no_minimize.right,
            [Some(WindowButton::Maximize), Some(WindowButton::Close), None]
        );
        let no_maximize = supported_window_button_layout(
            layout,
            WindowControls {
                fullscreen: true,
                maximize: false,
                minimize: true,
                window_menu: true,
            },
        );
        assert_eq!(
            no_maximize.right,
            [Some(WindowButton::Minimize), Some(WindowButton::Close), None]
        );
        let all = supported_window_button_layout(layout, WindowControls::default());
        assert_eq!(
            all.right,
            [
                Some(WindowButton::Minimize),
                Some(WindowButton::Maximize),
                Some(WindowButton::Close)
            ]
        );
    }

    /// All three window buttons are drawn at the top of the window on every
    /// system the app draws its own title bar, and a dialog does not cover
    /// them.
    #[cfg(not(any(target_os = "linux", target_os = "freebsd")))]
    #[test]
    fn the_window_buttons_are_drawn_in_the_titlebar() {
        let _paint = paint_lock();
        let mut app = TestAppContext::single();
        let (_view, cx) = app.add_window_view(|_window, cx| {
            let mut radiyo = Radiyo::new(cx);
            radiyo.stop_ticker();
            radiyo
        });

        paint(cx);
        let bounds = |cx: &mut VisualTestContext, selector: &'static str| {
            cx.debug_bounds(selector)
                .unwrap_or_else(|| panic!("no element is tagged {selector}"))
        };
        let close = bounds(cx, "window-close");
        let minimize = bounds(cx, "window-minimize");
        let maximize = bounds(cx, "window-maximize");
        let drag = bounds(cx, "window-drag");

        for (name, button) in [
            ("close", close),
            ("minimize", minimize),
            ("maximize", maximize),
        ] {
            assert!(
                button.top() >= gpui::px(0.)
                    && button.bottom() <= gpui::px(TITLEBAR_HEIGHT + 0.5),
                "{name} is outside the title bar: {button:?}"
            );
            assert!(
                button.size.width >= gpui::px(20.) && button.size.height >= gpui::px(24.),
                "{name} is too small to click: {button:?}"
            );
        }
        assert!(
            drag.size.width > gpui::px(80.),
            "the title bar has no drag area: {drag:?}"
        );
        if cfg!(target_os = "macos") {
            assert!(
                close.center().x < minimize.center().x
                    && minimize.center().x < maximize.center().x,
                "macOS buttons are not left to right: {close:?}, {minimize:?}, {maximize:?}"
            );
            assert!(
                maximize.right() <= drag.left() + gpui::px(0.5),
                "the macOS buttons overlap the drag area: {maximize:?}, {drag:?}"
            );
        } else {
            assert!(
                minimize.center().x < maximize.center().x
                    && maximize.center().x < close.center().x,
                "Windows buttons are not minimize, maximize, close: {minimize:?}, {maximize:?}, {close:?}"
            );
            assert!(
                minimize.left() >= drag.right() - gpui::px(0.5),
                "the Windows buttons overlap the drag area: {minimize:?}, {drag:?}"
            );
        }

        // The dialog covers the page below the title bar, so the window buttons
        // stay visible and usable.
        click(cx, "add-station");
        paint(cx);
        let close_with_dialog = bounds(cx, "window-close");
        assert_eq!(
            close_with_dialog, close,
            "the dialog moved or covered the window button"
        );
    }

    /// The element id counter is one static for the whole process, so two test
    /// windows must not paint at the same time: one window's paint would move
    /// the ids under the other window's pending press. Every test here holds
    /// this lock.
    static PAINT_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn paint_lock() -> std::sync::MutexGuard<'static, ()> {
        PAINT_LOCK.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Paints the window, so `debug_bounds` finds the current page.
    fn paint(cx: &mut VisualTestContext) {
        cx.update(|window, cx| {
            window.refresh();
            let _ = window.draw(cx);
        });
    }

    fn click(cx: &mut VisualTestContext, selector: &'static str) {
        paint(cx);
        let bounds = cx
            .debug_bounds(selector)
            .unwrap_or_else(|| panic!("no element is tagged {selector}"));
        cx.simulate_click(bounds.center(), Modifiers::default());
        cx.run_until_parked();
    }

    #[test]
    fn the_main_controls_answer_a_click() {
        let _paint = paint_lock();
        let mut app = TestAppContext::single();
        let (view, cx) = app.add_window_view(|_window, cx| {
            let mut radiyo = Radiyo::new(cx);
            // The player bar only shows the volume steps with a station.
            radiyo.station = Some(Station::new("test-station", "Test station"));
            radiyo.stop_ticker();
            radiyo
        });

        click(cx, "nav-browse");
        assert!(matches!(
            cx.cx.update(|app| view.read(app).route.clone()),
            Route::Browse
        ));

        click(cx, "nav-saved");
        assert!(matches!(
            cx.cx.update(|app| view.read(app).route.clone()),
            Route::Saved
        ));

        click(cx, "nav-settings");
        assert!(matches!(
            cx.cx.update(|app| view.read(app).route.clone()),
            Route::Settings
        ));

        let before = cx
            .cx
            .update(|app| view.read(app).prefs.background_playback);
        click(cx, "toggle-Background playback");
        let after = cx
            .cx
            .update(|app| view.read(app).prefs.background_playback);
        assert_ne!(before, after, "the switch did not move");
        // The switch writes the setting to disk, so put it back.
        click(cx, "toggle-Background playback");

        let volume = cx.cx.update(|app| view.read(app).volume);
        click(cx, "vol-step-5");
        let level = cx.cx.update(|app| view.read(app).volume);
        assert!((level - 0.5).abs() < 0.001, "the volume step set {level}");
        cx.cx.update(|app| view.update(app, |this, _| this.set_volume(volume)));

        click(cx, "add-station");
        assert!(matches!(
            cx.cx.update(|app| view.read(app).dialog.clone()),
            Some(Dialog::AddStation)
        ));

        click(cx, "open-palette");
        assert!(
            cx.cx.update(|app| view.read(app).search_shown),
            "the palette did not open"
        );

        // Back steps to the page before Settings.
        click(cx, "nav-back");
        assert!(matches!(
            cx.cx.update(|app| view.read(app).route.clone()),
            Route::Saved
        ));

        // The A–Z chip switches the sort of a station list.
        cx.cx.update(|app| {
            view.update(app, |this, cx| {
                this.navigate(Route::Genre {
                    id: "jazz".to_string(),
                    label: "Jazz".to_string(),
                });
                cx.notify();
            })
        });
        click(cx, "sort-az");
        assert_eq!(
            cx.cx.update(|app| view.read(app).list_sort),
            crate::data::ListSort::Name,
            "the A–Z chip did not change the sort"
        );
    }

    /// A trackpad or wheel scroll on the station list reaches the page, moves
    /// it, and asks the directory for the next page. The scroll goes in as a
    /// real platform input event, so the hit test, the scroll container and the
    /// load-more check all run as they do for the user.
    #[test]
    fn a_scroll_on_the_list_asks_for_the_next_page() {
        let _paint = paint_lock();
        let mut app = TestAppContext::single();
        let (view, cx) = app.add_window_view(|_window, cx| {
            let mut radiyo = Radiyo::new(cx);
            radiyo.stop_ticker();
            radiyo
        });

        // A loaded first page: 80 rows is more than one window, and the
        // directory has another page.
        cx.cx.update(|app| {
            view.update(app, |this, cx| {
                this.route = Route::Country {
                    code: "zz".to_string(),
                    name: "Nowhere".to_string(),
                };
                this.list_key = "zz".to_string();
                this.list.ready(
                    (0..80)
                        .map(|i| Station::new(&format!("s{i}"), &format!("Station {i}")))
                        .collect(),
                );
                this.list_has_more = true;
                this.list_pages = 1;
                cx.notify();
            })
        });

        paint(cx);
        let area = cx
            .debug_bounds("page-scroll")
            .expect("the page has no scroll area");
        let at = area.center();
        let offset = |cx: &mut VisualTestContext| cx.cx.update(|app| view.read(app).scroll.offset().y);
        let before = offset(cx);

        cx.simulate_mouse_move(at, None, Modifiers::default());
        // A finger flick down: the content moves up, so the delta is negative.
        for _ in 0..20 {
            cx.simulate_event(gpui::ScrollEvent {
                position: at,
                delta: gpui::ScrollDelta::Pixels(gpui::point(gpui::px(0.), gpui::px(-320.))),
                modifiers: Modifiers::default(),
                touch_phase: gpui::TouchPhase::Moved,
                source: gpui::ScrollSource::Pointer,
            });
        }

        let after = offset(cx);
        let (max, at_end) = cx.cx.update(|app| {
            let this = view.read(app);
            (this.scroll.max_offset().y, this.scroll.offset().y)
        });
        assert!(
            after < before,
            "the scroll area did not move: {before} -> {after} (max {max}, now {at_end})"
        );
        assert!(
            cx.cx.update(|app| view.read(app).list_more),
            "the scroll did not ask for the next page (offset {after}, max {max})"
        );
        assert_eq!(
            cx.cx.update(|app| view.read(app).list_pages),
            1,
            "the next page must start at offset 60"
        );
    }

    /// Puts a loaded station list on screen with more rows than one window,
    /// and tells it that the directory has another page.
    fn long_list(
        cx: &mut VisualTestContext,
        view: &gpui::Entity<Radiyo>,
        route: Route,
        key: &str,
    ) {
        let key = key.to_string();
        cx.cx.update(|app| {
            view.update(app, |this, cx| {
                this.route = route;
                this.list_key = key;
                this.list.ready(
                    (0..80)
                        .map(|i| Station::new(&format!("s{i}"), &format!("Station {i}")))
                        .collect(),
                );
                this.list_has_more = true;
                this.list_pages = 1;
                cx.notify();
            })
        });
    }

    fn wheel(cx: &mut VisualTestContext, at: gpui::Point<gpui::Pixels>, steps: usize) {
        cx.simulate_mouse_move(at, None, Modifiers::default());
        // A finger flick down: the content moves up, so the delta is negative.
        for _ in 0..steps {
            cx.simulate_event(gpui::ScrollEvent {
                position: at,
                delta: gpui::ScrollDelta::Pixels(gpui::point(gpui::px(0.), gpui::px(-320.))),
                modifiers: Modifiers::default(),
                touch_phase: gpui::TouchPhase::Moved,
                source: gpui::ScrollSource::Pointer,
            });
        }
    }

    fn press(cx: &mut VisualTestContext, name: &str) {
        let keystroke = match name {
            "down" => gpui::Keystroke::parse("down"),
            "up" => gpui::Keystroke::parse("up"),
            "pagedown" => gpui::Keystroke::parse("pagedown"),
            "pageup" => gpui::Keystroke::parse("pageup"),
            other => panic!("the test does not use {other}"),
        }
        .expect("valid keystroke");
        cx.simulate_event(gpui::KeyDownEvent {
            keystroke,
            is_held: false,
            prefer_character_input: false,
        });
    }

    /// A genre list loads its next page the same way a country list does.
    #[test]
    fn a_scroll_on_a_genre_list_asks_for_the_next_page() {
        let _paint = paint_lock();
        let mut app = TestAppContext::single();
        let (view, cx) = app.add_window_view(|_window, cx| {
            let mut radiyo = Radiyo::new(cx);
            radiyo.stop_ticker();
            radiyo
        });

        long_list(
            cx,
            &view,
            Route::Genre {
                id: "zz".to_string(),
                label: "Nowhere".to_string(),
            },
            "zz",
        );

        paint(cx);
        let area = cx
            .debug_bounds("page-scroll")
            .expect("the page has no scroll area");
        let before = cx.cx.update(|app| view.read(app).scroll.offset().y);
        wheel(cx, area.center(), 20);

        let (after, max) = cx.cx.update(|app| {
            let this = view.read(app);
            (this.scroll.offset().y, this.scroll.max_offset().y)
        });
        assert!(
            after < before,
            "the genre list did not scroll: {before} -> {after} (max {max})"
        );
        assert!(
            cx.cx.update(|app| view.read(app).list_more),
            "the genre scroll did not ask for the next page (offset {after}, max {max})"
        );
        assert_eq!(
            cx.cx.update(|app| view.read(app).list_pages),
            1,
            "the next page must start at offset 60"
        );
    }

    /// The keyboard moves the page and asks for the next page of the list the
    /// same way the wheel does.
    #[test]
    fn the_keyboard_scrolls_the_list_and_asks_for_the_next_page() {
        let _paint = paint_lock();
        let mut app = TestAppContext::single();
        let (view, cx) = app.add_window_view(|_window, cx| {
            let mut radiyo = Radiyo::new(cx);
            radiyo.stop_ticker();
            radiyo
        });

        long_list(
            cx,
            &view,
            Route::Country {
                code: "zz".to_string(),
                name: "Nowhere".to_string(),
            },
            "zz",
        );

        paint(cx);
        let offset = |cx: &mut VisualTestContext| cx.cx.update(|app| view.read(app).scroll.offset().y);
        let before = offset(cx);

        press(cx, "down");
        press(cx, "down");
        let after_down = offset(cx);
        assert!(
            after_down < before,
            "Down did not scroll the page: {before} -> {after_down}"
        );
        press(cx, "up");
        let after_up = offset(cx);
        assert!(
            after_up > after_down,
            "Up did not scroll back: {after_down} -> {after_up}"
        );

        for _ in 0..10 {
            press(cx, "pagedown");
        }

        let (after, max) = cx.cx.update(|app| {
            let this = view.read(app);
            (this.scroll.offset().y, this.scroll.max_offset().y)
        });
        assert!(
            after < before,
            "Page Down did not scroll the page: {before} -> {after} (max {max})"
        );
        assert!(
            cx.cx.update(|app| view.read(app).list_more),
            "the keyboard scroll did not ask for the next page (offset {after}, max {max})"
        );
        assert_eq!(
            cx.cx.update(|app| view.read(app).list_pages),
            1,
            "the next page must start at offset 60"
        );
    }

    /// A click inside the Add station card stays in the card. The backdrop
    /// under the card closes the dialog on a click, so a click in the card
    /// that bubbles up to the backdrop would close the dialog as well.
    #[test]
    fn a_click_inside_the_add_station_card_keeps_it_open() {
        let _paint = paint_lock();
        let mut app = TestAppContext::single();
        let (view, cx) = app.add_window_view(|_window, cx| {
            let mut radiyo = Radiyo::new(cx);
            radiyo.stop_ticker();
            radiyo
        });

        click(cx, "add-station");
        assert_eq!(
            cx.cx.update(|app| view.read(app).dialog.clone()),
            Some(Dialog::AddStation),
            "the Add station dialog did not open"
        );

        paint(cx);
        let card = cx
            .debug_bounds("dialog-card")
            .expect("the dialog has no card");
        // The padding inside the card edge: no field and no button is there.
        let at = gpui::point(card.left() + gpui::px(8.), card.top() + gpui::px(8.));
        cx.simulate_click(at, Modifiers::default());
        cx.run_until_parked();

        assert_eq!(
            cx.cx.update(|app| view.read(app).dialog.clone()),
            Some(Dialog::AddStation),
            "a click in the card closed the dialog"
        );
    }

    /// The same for the search card, which the backdrop closes too.
    #[test]
    fn a_click_inside_the_search_card_keeps_it_open() {
        let _paint = paint_lock();
        let mut app = TestAppContext::single();
        let (view, cx) = app.add_window_view(|_window, cx| {
            let mut radiyo = Radiyo::new(cx);
            radiyo.stop_ticker();
            radiyo
        });

        click(cx, "open-palette");
        assert!(
            cx.cx.update(|app| view.read(app).search_shown),
            "the search did not open"
        );

        paint(cx);
        let card = cx
            .debug_bounds("search-card")
            .expect("the search has no card");
        let at = gpui::point(card.left() + gpui::px(8.), card.top() + gpui::px(8.));
        cx.simulate_click(at, Modifiers::default());
        cx.run_until_parked();

        assert!(
            cx.cx.update(|app| view.read(app).search_shown),
            "a click in the card closed the search"
        );
    }

    /// Space plays and pauses, but in a text field it types a space.
    #[test]
    fn the_space_bar_types_a_space_in_a_text_field() {
        let _paint = paint_lock();
        let mut app = TestAppContext::single();
        let (view, cx) = app.add_window_view(|_window, cx| {
            let mut radiyo = Radiyo::new(cx);
            radiyo.stop_ticker();
            radiyo
        });

        cx.cx.update(|app| {
            view.update(app, |this, _| {
                this.editing = Some(Field::AddName);
            })
        });
        cx.simulate_event(gpui::KeyDownEvent {
            keystroke: gpui::Keystroke {
                modifiers: Modifiers::default(),
                key: "space".to_string(),
                key_char: Some(" ".to_string()),
            },
            is_held: false,
            prefer_character_input: false,
        });
        cx.run_until_parked();

        assert_eq!(
            cx.cx.update(|app| view.read(app).add_name.clone()),
            " ",
            "Space did not type a space"
        );
    }

    /// Back loads the list of the page it returns to: a genre page keeps its
    /// rows in one list, so the rows of the page just left would stay.
    #[test]
    fn back_loads_the_list_of_the_page_it_returns_to() {
        let _paint = paint_lock();
        let mut app = TestAppContext::single();
        let (view, cx) = app.add_window_view(|_window, cx| {
            let mut radiyo = Radiyo::new(cx);
            radiyo.stop_ticker();
            radiyo
        });

        // Jazz on screen with a page of rows, then Rock through navigate.
        cx.cx.update(|app| {
            view.update(app, |this, cx| {
                this.route = Route::Genre {
                    id: "jazz".to_string(),
                    label: "Jazz".to_string(),
                };
                this.list_key = "jazz".to_string();
                this.list.ready(vec![Station::new("j1", "Jazz one")]);
                this.list_pages = 1;
                this.navigate(Route::Genre {
                    id: "rock".to_string(),
                    label: "Rock".to_string(),
                });
                cx.notify();
            })
        });

        cx.cx.update(|app| {
            view.update(app, |this, cx| {
                this.back();
                cx.notify();
            })
        });

        let (route, key, pages, loading) = cx.cx.update(|app| {
            let this = view.read(app);
            (
                this.route.clone(),
                this.list_key.clone(),
                this.list_pages,
                this.list.loading,
            )
        });
        assert_eq!(
            route,
            Route::Genre {
                id: "jazz".to_string(),
                label: "Jazz".to_string()
            }
        );
        assert_eq!(
            key, "jazz",
            "Back left the list key of the page it came from"
        );
        assert!(
            pages == 0 && loading,
            "Back did not load the first page again (pages {pages}, loading {loading})"
        );
    }

    /// A station page scrolls, but it holds no list: its scroll must not ask
    /// the directory for list rows or clear the list flags.
    #[test]
    fn a_scroll_on_a_station_page_does_not_ask_for_list_pages() {
        let _paint = paint_lock();
        let mut app = TestAppContext::single();
        let (view, cx) = app.add_window_view(|_window, cx| {
            let mut radiyo = Radiyo::new(cx);
            radiyo.stop_ticker();
            radiyo
        });

        cx.cx.update(|app| {
            view.update(app, |this, cx| {
                this.route = Route::Station;
                this.list_key = "Germany".to_string();
                this.list_has_more = true;
                this.list_pages = 1;
                this.load_more_list(cx);
                cx.notify();
            })
        });

        let (more, has_more, pages) = cx.cx.update(|app| {
            let this = view.read(app);
            (this.list_more, this.list_has_more, this.list_pages)
        });
        assert!(
            !more,
            "the station page asked the directory for a list page"
        );
        assert!(has_more, "the station page cleared the list flag");
        assert_eq!(pages, 1, "the station page moved the list page count");
    }

    /// The details page controls sit under the cover art: Play is on the
    /// cover's centre line and is bigger than before; Next is a round button
    /// of the same size as Previous, set evenly on the other side of Play.
    #[test]
    fn the_station_controls_are_centred_under_the_cover() {
        let _paint = paint_lock();
        let mut app = TestAppContext::single();
        let (_view, cx) = app.add_window_view(|_window, cx| {
            let mut radiyo = Radiyo::new(cx);
            radiyo.station = Some(Station::new("test-station", "Test station"));
            radiyo.queue = vec![
                Station::new("test-station", "Test station"),
                Station::new("other-station", "Other station"),
            ];
            radiyo.route = Route::Station;
            radiyo.stop_ticker();
            radiyo
        });

        paint(cx);
        let bounds = |cx: &mut VisualTestContext, selector: &'static str| {
            cx.debug_bounds(selector)
                .unwrap_or_else(|| panic!("no element is tagged {selector}"))
        };
        let art = bounds(cx, "station-art");
        let prev = bounds(cx, "station-prev");
        let play = bounds(cx, "station-play");
        let next = bounds(cx, "station-next");
        let x = |b: gpui::Bounds<gpui::Pixels>| f32::from(b.center().x);
        let width = |b: gpui::Bounds<gpui::Pixels>| f32::from(b.size.width);
        let height = |b: gpui::Bounds<gpui::Pixels>| f32::from(b.size.height);

        assert!(
            (x(play) - x(art)).abs() < 0.5,
            "Play is not on the cover's centre line: {} against {}",
            x(play),
            x(art)
        );
        assert!(
            width(prev) >= 48.0 && height(prev) >= 48.0,
            "Previous is too small: {} x {}",
            width(prev),
            height(prev)
        );
        assert!(
            width(play) >= 70.0 && height(play) >= 70.0,
            "Play is too small: {} x {}",
            width(play),
            height(play)
        );
        assert!(
            width(next) >= 48.0 && height(next) >= 48.0,
            "Next is too small: {} x {}",
            width(next),
            height(next)
        );
        assert!(
            (width(prev) - width(next)).abs() < 0.5 && (height(prev) - height(next)).abs() < 0.5,
            "Previous and Next have different sizes"
        );
        assert!(
            (x(prev) + x(next) - 2.0 * x(play)).abs() < 0.5,
            "Previous and Next are not even around Play: {} and {} around {}",
            x(prev),
            x(next),
            x(play)
        );
    }

    /// Save moved from the old heart in the transport row to a pill in the
    /// page header, so its click target is checked here. The saved list and
    /// its file go back as the test found them.
    #[test]
    fn the_station_page_save_pill_toggles_the_station() {
        let _paint = paint_lock();
        let mut app = TestAppContext::single();
        let (view, cx) = app.add_window_view(|_window, cx| {
            let mut radiyo = Radiyo::new(cx);
            radiyo.station = Some(Station::new("test-station", "Test station"));
            radiyo.route = Route::Station;
            radiyo.stop_ticker();
            radiyo
        });

        let before = cx.cx.update(|app| view.read(app).saved.clone());
        let was_saved = before.iter().any(|station| station.id == "test-station");
        click(cx, "station-save");
        assert_eq!(
            cx.cx.update(|app| view.read(app).is_saved("test-station")),
            !was_saved,
            "the Save pill did not toggle the station"
        );
        click(cx, "station-save");
        assert_eq!(
            cx.cx.update(|app| view.read(app).is_saved("test-station")),
            was_saved,
            "a second click on the Save pill did not put the station back"
        );
        cx.cx.update(|app| {
            view.update(app, |this, _| {
                this.saved = before.clone();
                crate::storage::save_saved(&this.saved);
            })
        });
    }
    /// The Sleep pill starts the timer, and a second click cancels it: the
    /// listener never has to wait the timer out.
    #[test]
    fn the_sleep_pill_turns_the_timer_off() {
        let _paint = paint_lock();
        let mut app = TestAppContext::single();
        let (view, cx) = app.add_window_view(|_window, cx| {
            let mut radiyo = Radiyo::new(cx);
            // The player bar, and so the pill, needs a station.
            radiyo.station = Some(Station::new("test-station", "Test station"));
            radiyo.stop_ticker();
            radiyo
        });

        click(cx, "sleep-pill");
        assert!(
            cx.cx.update(|app| view.read(app).sleep_until.is_some()),
            "the Sleep pill did not start the timer"
        );
        assert!(
            !cx.cx.update(|app| view.read(app).panel_open),
            "the Sleep pill opened the side panel"
        );

        click(cx, "sleep-pill");
        assert!(
            cx.cx.update(|app| view.read(app).sleep_until.is_none()),
            "the Sleep pill did not cancel the timer"
        );
    }

    /// With "Background playback" off, the stream pauses when the window
    /// leaves and starts again when it comes back.
    #[test]
    fn the_background_switch_pauses_the_stream_when_the_window_leaves() {
        let _paint = paint_lock();
        let mut app = TestAppContext::single();
        let (view, cx) = app.add_window_view(|_window, cx| {
            let mut radiyo = Radiyo::new(cx);
            radiyo.station = Some(Station::new("test-station", "Test station"));
            radiyo.stop_ticker();
            radiyo
        });

        cx.cx.update(|app| {
            view.update(app, |this, _| {
                this.phase = crate::audio::Phase::Playing;
                this.window_active = true;
                this.paused_by_background = false;

                // Background playback on: the window may leave.
                this.prefs.background_playback = true;
                this.set_window_active(false);
                assert!(
                    !this.paused_by_background,
                    "the stream paused although background playback is on"
                );

                // Background playback off: the app pauses the stream.
                this.set_window_active(true);
                this.prefs.background_playback = false;
                this.set_window_active(false);
                assert!(
                    this.paused_by_background,
                    "the stream kept playing with background playback off"
                );

                // The window is back: the pause the app made is undone.
                this.set_window_active(true);
                assert!(
                    !this.paused_by_background,
                    "the stream stayed paused after the window came back"
                );
            })
        });
    }

    /// "Volume on launch" off: a new level is not written to the settings, so
    /// the next launch starts at the default level.
    #[test]
    fn the_volume_is_kept_only_when_the_setting_is_on() {
        let _paint = paint_lock();
        let mut app = TestAppContext::single();
        let (view, cx) = app.add_window_view(|_window, cx| {
            let mut radiyo = Radiyo::new(cx);
            radiyo.stop_ticker();
            radiyo
        });

        let before = cx.cx.update(|app| view.read(app).prefs.clone());
        cx.cx.update(|app| {
            view.update(app, |this, _| {
                this.prefs.remember_volume = true;
                this.set_volume(0.3);
                assert!(
                    (this.prefs.volume - 0.3).abs() < 0.001,
                    "the level was not kept with the setting on"
                );

                this.prefs.remember_volume = false;
                this.set_volume(0.6);
                assert!(
                    (this.prefs.volume - 0.3).abs() < 0.001,
                    "the level was kept although the setting is off"
                );
            })
        });
        // The level and the switch are written to the settings file, so put
        // the file back as the test found it.
        cx.cx.update(|app| {
            view.update(app, |this, _| {
                this.prefs = before;
                crate::storage::save_prefs(&this.prefs);
                this.audio.set_volume(this.volume);
            })
        });
    }

    /// A new list opens at its top. The scroll offset belongs to the window, so
    /// without a reset the next list would open halfway down.
    #[test]
    fn a_list_opens_at_the_top() {
        let _paint = paint_lock();
        let mut app = TestAppContext::single();
        let (view, cx) = app.add_window_view(|_window, cx| {
            let mut radiyo = Radiyo::new(cx);
            radiyo.stop_ticker();
            radiyo
        });

        long_list(
            cx,
            &view,
            Route::Genre {
                id: "zz".to_string(),
                label: "Nowhere".to_string(),
            },
            "zz",
        );
        paint(cx);
        let area = cx
            .debug_bounds("page-scroll")
            .expect("the page has no scroll area");
        wheel(cx, area.center(), 10);

        let scrolled = cx.cx.update(|app| view.read(app).scroll.offset().y);
        assert!(
            scrolled < gpui::px(0.),
            "the list did not scroll: {scrolled}"
        );

        // Another genre, which keeps the rows on screen while it loads.
        cx.cx.update(|app| {
            view.update(app, |this, cx| {
                this.navigate(Route::Genre {
                    id: "yy".to_string(),
                    label: "Elsewhere".to_string(),
                });
                cx.notify();
            })
        });
        paint(cx);

        let top = cx.cx.update(|app| view.read(app).scroll.offset().y);
        assert_eq!(top, gpui::px(0.), "the new list opened halfway down");
    }
}

#[cfg(test)]
mod click_tests {
    use gpui::{Context, IntoElement, MouseButton, ParentElement, Render, TestApp, Window, div, point, px, rgb};

    use super::*;

    struct Probe {
        clicks: usize,
        reset_ids: bool,
    }

    impl Render for Probe {
        fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            if self.reset_ids {
                reset_click_ids();
            }
            div().size_full().child(
                div()
                    .w(px(120.))
                    .h(px(60.))
                    .bg(rgb(0x222222))
                    .on_click_auto(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.clicks += 1;
                        cx.notify();
                    })),
            )
        }
    }

    /// One click, with the repaint that the press itself asks for. gpui keeps
    /// the pending press on the element id, so the id must be the same in the
    /// frame before and after the release.
    fn clicks_after_one_click(reset_ids: bool) -> usize {
        let mut app = TestApp::new();
        let mut window = app.open_window(|_, _| Probe { clicks: 0, reset_ids });
        let at = point(px(20.), px(20.));
        window.simulate_mouse_down(at, MouseButton::Left);
        window.draw();
        window.simulate_mouse_up(at, MouseButton::Left);
        window.read(|probe, _| probe.clicks)
    }

    #[test]
    fn a_click_reaches_its_handler() {
        assert_eq!(
            clicks_after_one_click(true),
            1,
            "the click did not reach the handler"
        );
    }

}

fn rgba(color: Rgba, alpha: f32) -> Rgba {
    let mut out = color;
    out.a = alpha;
    out
}

fn cover(station: &Station, size: f32, radius: f32) -> Div {
    // The curated cover from the same CDN the mobile app reads, then the
    // directory favicon. Each URL is fetched once in the background and kept
    // on disk; a failed one falls through and the generated cover stands in.
    if crate::art::enabled() {
        let mut start: Option<String> = None;
        for url in crate::cdn::candidates(station) {
            match crate::art::state(&url) {
                crate::art::State::Ready(image) => {
                    return div()
                        .w(px(size))
                        .h(px(size))
                        .flex_shrink_0()
                        .rounded(px(radius))
                        .overflow_hidden()
                        .child(
                            img(image)
                                .w(px(size))
                                .h(px(size))
                                .object_fit(gpui::ObjectFit::Cover),
                        );
                }
                // Wait for the better source instead of showing the one below.
                crate::art::State::Pending => break,
                crate::art::State::Unknown => {
                    start = Some(url);
                    break;
                }
                crate::art::State::Failed => {}
            }
        }
        if let Some(url) = start {
            crate::art::request(&url);
        }
    }
    let (top, _bottom, initials) = theme::cover_for(&station.id, &station.name);
    div()
        .w(px(size))
        .h(px(size))
        .flex_shrink_0()
        .rounded(px(radius))
        .bg(top)
        .relative()
        .flex()
        .items_center()
        .justify_center()
        .overflow_hidden()
        .child(
            div()
                .text_size(px((size * 0.26).clamp(7.0, 22.0)))
                .font_weight(FontWeight::BOLD)
                .text_color(rgb(0xffffff))
                .child(initials),
        )
        .child(
            div()
                .absolute()
                .top(px(size * 0.10))
                .right(px(size * 0.10))
                .w(px((size * 0.09).clamp(3.0, 6.0)))
                .h(px((size * 0.09).clamp(3.0, 6.0)))
                .rounded_full()
                .bg(rgba(rgb(0xffffff), 0.55)),
        )
}

/// The shortcut modifier: Command on macOS, Control on Windows and Linux.
/// gpui reports the Windows key in `platform`, so that field alone is wrong.
fn secondary_held(modifiers: Modifiers, is_mac: bool) -> bool {
    if is_mac {
        modifiers.platform
    } else {
        modifiers.control
    }
}

/// The search shortcut shows the key the user presses on this system.
fn search_hint(is_mac: bool) -> &'static str {
    if is_mac { "⌘K" } else { "Ctrl K" }
}

/// Open a folder or a link in the system file manager or browser.
fn open_url(url: &str) {
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open").arg(url).spawn();
    // Explorer opens the default browser. `cmd /C start` would split a link
    // that holds `&`, which homepage links often do.
    #[cfg(target_os = "windows")]
    let _ = std::process::Command::new("explorer").arg(url).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let _ = std::process::Command::new("xdg-open").arg(url).spawn();
}

/// A round previous/next button on the station page. Both sides use it, so the
/// pair stays the same size around the play button.
fn step_button(p: Palette, glyph: &str, enabled: bool, selector: &'static str) -> Div {
    let mut button = div()
        .flex()
        .items_center()
        .justify_center()
        .w(px(STEP_SIZE))
        .h(px(STEP_SIZE))
        .rounded_full()
        .bg(p.surface)
        .border_1()
        .border_color(p.border)
        .text_size(px(26.))
        .text_color(if enabled { p.muted } else { p.border })
        .debug_selector(move || selector.to_string());
    if enabled {
        button = button.cursor_pointer().hover(|style| style.bg(p.hover));
    }
    button.child(glyph.to_string())
}

/// A small bordered button used for page actions. The caller adds the click.
fn action_button(p: Palette, label: &str) -> Div {
    div()
        .px(px(12.))
        .py(px(6.))
        .rounded(px(9.))
        .bg(p.surface)
        .border_1()
        .border_color(p.border)
        .text_size(px(12.))
        .cursor_pointer()
        .hover(|style| style.bg(p.hover))
        .child(label.to_string())
}

fn open_folder(path: &std::path::Path) {
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open").arg(path).spawn();
    #[cfg(target_os = "windows")]
    let _ = std::process::Command::new("explorer").arg(path).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let _ = std::process::Command::new("xdg-open").arg(path).spawn();
}

fn chevron(color: Rgba) -> Div {
    div().text_size(px(14.)).text_color(color).child("›")
}

fn live_meter(color: Rgba, height: f32) -> Div {
    let mut bars = div().flex().items_end().gap(px(2.)).h(px(height));
    for part in [0.55, 1.0, 0.75] {
        bars = bars.child(
            div()
                .w(px(2.5))
                .h(px(height * part))
                .rounded(px(1.))
                .bg(color),
        );
    }
    bars
}

fn stat_block(p: Palette, value: String, label: &str) -> Div {
    div()
        .flex()
        .flex_col()
        .items_end()
        .px(px(14.))
        .border_l_1()
        .border_color(p.border)
        .child(
            div()
                .text_size(px(15.))
                .font_family(theme::FONT_MONO)
                .font_weight(FontWeight::MEDIUM)
                .child(value),
        )
        .child(caption(&label.to_uppercase(), p))
}

fn pill(p: Palette, label: &str) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(6.))
        .h(px(28.))
        .px(px(9.))
        .rounded(px(8.))
        .border_1()
        .border_color(p.border)
        .text_size(px(11.))
        .text_color(p.muted)
        .cursor_pointer()
        .child(label.to_string())
}

fn ghost_button(p: Palette, label: &str) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(7.))
        .h(px(32.))
        .px(px(13.))
        .rounded(px(9.))
        .bg(p.surface)
        .border_1()
        .border_color(p.border)
        .text_size(px(12.5))
        .cursor_pointer()
        .child(label.to_string())
}

fn toggle_row(
    p: Palette,
    title: &str,
    hint: Option<&str>,
    value: bool,
    cx: &mut Context<Radiyo>,
    action: impl Fn(&mut Radiyo) + 'static,
) -> Div {
    let mut switch = div()
        .w(px(38.))
        .h(px(22.))
        .rounded_full()
        .bg(if value { p.accent } else { p.raised })
        .relative()
        .cursor_pointer();
    switch = switch.child(
        div()
            .absolute()
            .top(px(2.))
            .left(px(if value { 18. } else { 2. }))
            .w(px(18.))
            .h(px(18.))
            .rounded_full()
            .bg(rgb(0xffffff)),
    );
    let mut text = div().flex_1().flex().flex_col().child(div().text_size(px(13.)).child(title.to_string()));
    if let Some(hint) = hint {
        text = text.child(div().text_size(px(11.5)).text_color(p.muted).child(hint.to_string()));
    }
    let selector = format!("toggle-{title}");
    div()
        .flex()
        .items_center()
        .gap(px(12.))
        .min_h(px(52.))
        .px(px(14.))
        .border_t_1()
        .border_color(p.border)
        .child(text)
        .child(
            switch
                .on_click_auto(cx.listener(move |this, _: &ClickEvent, _window, cx| {
                    action(this);
                    cx.notify();
                }))
                .debug_selector(move || selector.clone()),
        )
}

fn link_row(
    p: Palette,
    label: &str,
    value: Option<String>,
    cx: &mut Context<Radiyo>,
    action: impl Fn(&mut Radiyo) + 'static,
) -> impl IntoElement {
    let mut row = div()
        .flex()
        .items_center()
        .gap(px(10.))
        .h(px(40.))
        .px(px(14.))
        .border_t_1()
        .border_color(p.border)
        .text_size(px(12.5))
        .cursor_pointer()
        .hover(|style| style.bg(p.hover))
        .child(div().flex_1().child(label.to_string()));
    if let Some(value) = value {
        row = row.child(div().text_size(px(11.)).text_color(p.faint).child(value));
    }
    row.child(chevron(p.faint))
        .on_click_auto(cx.listener(move |this, _: &ClickEvent, _window, cx| {
            action(this);
            cx.notify();
        }))
}

fn action_row(
    p: Palette,
    label: &str,
    cx: &mut Context<Radiyo>,
    action: impl Fn(&mut Radiyo) + 'static,
) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .h(px(40.))
        .px(px(14.))
        .border_t_1()
        .border_color(p.border)
        .text_size(px(12.5))
        .text_color(p.live_ink)
        .cursor_pointer()
        .hover(|style| style.bg(p.hover))
        .child(label.to_string())
        .on_click_auto(cx.listener(move |this, _: &ClickEvent, _window, cx| {
            action(this);
            cx.notify();
        }))
}

fn info_row(p: Palette, label: &str, value: &str) -> Div {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(12.))
        .h(px(40.))
        .px(px(14.))
        .border_t_1()
        .border_color(p.border)
        .text_size(px(12.5))
        .child(label.to_string())
        .child(div().text_size(px(11.)).text_color(p.faint).child(value.to_string()))
}

fn card(p: Palette) -> Div {
    div()
        .flex()
        .flex_col()
        .rounded(px(RADIUS_CARD))
        .bg(p.surface)
        .border_1()
        .border_color(p.border)
        .overflow_hidden()
}

/// A table header. `widths` holds the width of each column after the first
/// and, as the last value, the room kept for the row's trailing icon. This
/// keeps the header labels over the values they name.
fn table_head(p: Palette, columns: &[&str], widths: &[f32]) -> Div {
    let trailing = widths.last().copied().unwrap_or(0.);
    div()
        .flex()
        .items_center()
        .gap(px(12.))
        .h(px(32.))
        .px(px(14.))
        .text_size(px(10.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(p.faint)
        .child(
            div()
                .flex_1()
                .child(columns.first().copied().unwrap_or("").to_string()),
        )
        .children(columns.iter().skip(1).enumerate().map(move |(i, col)| {
            div()
                .w(px(*widths.get(i).unwrap_or(&90.)))
                .text_size(px(10.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(col.to_string())
        }))
        .child(div().w(px(trailing)))
}

fn skeleton_row(p: Palette) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(11.))
        .h(px(54.))
        .px(px(12.))
        .rounded(px(10.))
        .bg(p.surface)
        .border_1()
        .border_color(p.border)
        .child(div().w(px(40.)).h(px(40.)).rounded(px(4.)).bg(p.raised))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(6.))
                .child(div().w(px(180.)).h(px(9.)).rounded(px(3.)).bg(p.raised))
                .child(div().w(px(120.)).h(px(8.)).rounded(px(3.)).bg(p.raised)),
        )
}

fn empty_box(p: Palette, title: &str, body: &str) -> Div {
    div()
        .flex()
        .flex_col()
        .items_center()
        .gap(px(8.))
        .py(px(60.))
        .child(div().text_size(px(15.)).font_weight(FontWeight::SEMIBOLD).child(title.to_string()))
        .child(div().text_size(px(12.5)).text_color(p.muted).child(body.to_string()))
}

fn empty_page(p: Palette, title: &str, body: &str) -> Div {
    div()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .flex_1()
        .gap(px(8.))
        .px(px(26.))
        .child(div().text_size(px(18.)).font_weight(FontWeight::SEMIBOLD).child(title.to_string()))
        .child(div().text_size(px(12.5)).text_color(p.muted).child(body.to_string()))
}

fn circle_icon(p: Palette, glyph: &str, size: f32, text: f32) -> Div {
    div()
        .w(px(size))
        .h(px(size))
        .rounded_full()
        .bg(p.raised)
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(text))
        .text_color(p.faint)
        .child(glyph.to_string())
}

fn tuning_scale(p: Palette, accent: Rgba) -> Div {
    let mut ticks = div().flex().items_end().justify_between().h(px(18.)).w_full();
    for index in 0..48 {
        let tall = index % 7 == 0;
        ticks = ticks.child(
            div()
                .w(px(1.))
                .h(px(if tall { 9.0 } else { 5.0 }))
                .bg(p.border),
        );
    }
    div()
        .relative()
        .h(px(18.))
        .w_full()
        .child(ticks)
        .child(
            div()
                .absolute()
                .top(px(0.))
                .left(px(0.))
                .right(px(0.))
                .h(px(18.))
                .flex()
                .justify_center()
                .child(div().w(px(2.)).h(px(16.)).rounded(px(1.)).bg(accent)),
        )
}

fn tuning_label(station: &Station) -> String {
    let city = if station.city.is_empty() {
        station.country.clone()
    } else {
        station.city.clone()
    };
    format!("TUNED · {}", city.to_uppercase())
}

fn phase_label(phase: &crate::audio::Phase) -> String {
    use crate::audio::Phase;
    match phase {
        Phase::Idle => "Ready".into(),
        Phase::Connecting => "Connecting…".into(),
        Phase::Playing => "Live".into(),
        Phase::Paused => "Paused".into(),
        Phase::Retrying(attempt) => format!("Reconnecting · {attempt} of 5"),
        Phase::Failed(_) => "Stream unavailable".into(),
    }
}

fn short_time(then: i64) -> String {
    let minutes = (storage::now_seconds() - then).max(0) / 60;
    if minutes < 60 {
        format!("{minutes}m")
    } else if minutes < 1_440 {
        format!("{}h", minutes / 60)
    } else {
        format!("{}d", minutes / 1_440)
    }
}

fn relative_when(then: i64) -> String {
    storage::relative_time(then)
}

fn region_of(code: &str) -> String {
    match code {
        "US" | "CA" | "MX" => "North America".into(),
        "BR" | "AR" | "CL" | "CO" | "PE" => "South America".into(),
        "GB" | "FR" | "DE" | "PT" | "ES" | "IT" | "NL" | "SE" | "NO" | "DK" | "FI" | "PL" => {
            "Europe".into()
        }
        "RW" | "BI" | "TZ" | "UG" | "KE" | "CD" | "NG" | "ZA" | "ET" => "Africa".into(),
        "JP" | "IN" | "CN" | "KR" => "Asia".into(),
        _ => "World".into(),
    }
}

pub fn _unused(_: SharedString, _: Hsla, _: AccentKey) {}
