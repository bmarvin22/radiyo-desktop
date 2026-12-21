// A Windows desktop app opens its window, not a console. Without this the
// shell starts the program with a black console window behind it.
#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

mod app;
mod art;
mod audio;
mod cdn;
mod data;
mod model;
mod storage;
mod theme;
mod ui;

use std::borrow::Cow;

use gpui::{
    App, AppContext, AssetSource, Bounds, Result, SharedString, TitlebarOptions, WindowBackgroundAppearance,
    WindowBounds, WindowDecorations, WindowOptions, px, size,
};
use gpui::prelude::*;
use gpui_platform::application;

use crate::app::Radiyo;

/// The app ships its own art, so nothing is read from disk at run time.
struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        match path {
            "branding/icon.png" => Ok(Some(Cow::Borrowed(include_bytes!(
                "../assets/branding/icon.png"
            )))),
            _ => Ok(None),
        }
    }

    fn list(&self, _path: &str) -> Result<Vec<SharedString>> {
        Ok(Vec::new())
    }
}

/// The Dock gets the real Radiyo icon. A window opened from a bare binary has
/// no bundle icon, so the app sets it once at startup.
#[cfg(target_os = "macos")]
fn set_dock_icon() {
    use objc2::{AnyThread, MainThreadMarker};
    use objc2_app_kit::{NSApplication, NSImage};
    use objc2_foundation::NSData;

    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let data = NSData::with_bytes(include_bytes!("../assets/branding/app-icon.png"));
    let Some(image) = NSImage::initWithData(NSImage::alloc(), &data) else {
        return;
    };
    let app = NSApplication::sharedApplication(mtm);
    unsafe { app.setApplicationIconImage(Some(&image)) };
}

#[cfg(not(target_os = "macos"))]
fn set_dock_icon() {}

/// UI and mono faces are shipped with the app, so the text looks the same on
/// every OS and no machine needs the fonts installed.
fn load_fonts(cx: &App) {
    let fonts: Vec<std::borrow::Cow<'static, [u8]>> = vec![
        include_bytes!("../assets/fonts/Inter-Regular.ttf").as_slice().into(),
        include_bytes!("../assets/fonts/Inter-Medium.ttf").as_slice().into(),
        include_bytes!("../assets/fonts/Inter-SemiBold.ttf").as_slice().into(),
        include_bytes!("../assets/fonts/Inter-Bold.ttf").as_slice().into(),
        include_bytes!("../assets/fonts/JetBrainsMono-Regular.ttf").as_slice().into(),
        include_bytes!("../assets/fonts/JetBrainsMono-Medium.ttf").as_slice().into(),
    ];
    if let Err(err) = cx.text_system().add_fonts(fonts) {
        eprintln!("Fonts could not be loaded, the system font is used: {err}");
    }
}

fn main() {
    let boot = std::time::Instant::now();
    application().with_assets(Assets).run(move |cx: &mut App| {
        load_fonts(cx);
        set_dock_icon();
        art::init();
        let bounds = Bounds::centered(None, size(px(1440.), px(900.)), cx);
        // Liquid Glass: the window is translucent and the desktop behind it is
        // blurred. macOS only; other systems keep an opaque window.
        let glass = cfg!(target_os = "macos") && storage::load_prefs().glass;
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(980.), px(620.))),
                window_background: if glass {
                    WindowBackgroundAppearance::Blurred
                } else {
                    WindowBackgroundAppearance::Opaque
                },
                // Wayland and X11 match this name with the installed desktop entry
                // to find the window icon.
                app_id: Some("radiyo".into()),
                // The app owns the title bar on every system, so it always draws
                // the window buttons. On Linux the desktop may keep its own frame
                // when client-side decorations are not available.
                app_owns_titlebar_drag: true,
                titlebar: Some(TitlebarOptions {
                    title: Some("Radiyo".into()),
                    appears_transparent: true,
                    ..Default::default()
                }),
                window_decorations: Some(WindowDecorations::Client),
                ..Default::default()
            },
            |window, cx| {
                // The app draws its own window buttons, so the native macOS
                // title bar and traffic lights must not show behind them.
                #[cfg(target_os = "macos")]
                window.set_native_titlebar_visibility(false);
                window
                    .observe_window_appearance(|window, _cx| window.refresh())
                    .detach();
                window
                    .observe_button_layout_changed(|window, _cx| window.refresh())
                    .detach();
                cx.new(Radiyo::new)
            },
        )
        .detach_and_log_err(cx);
        if std::env::var("RADIYO_TIMING").is_ok() {
            eprintln!("window ready in {:?}", boot.elapsed());
        }
        cx.activate(true);
    });
}
