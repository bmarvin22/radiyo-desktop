use gpui::{Hsla, Rgba, hsla, rgb};

/// One quiet system on both platforms: snow paper, white cards, a charcoal and
/// slate text pair, and one sage accent. Dark mirrors the roles on a green-black
/// ground. Ported from the mobile app's `theme/colors.ts`.
#[derive(Clone, Copy)]
pub struct Palette {
    pub paper: Rgba,
    pub surface: Rgba,
    pub raised: Rgba,
    pub border: Rgba,
    pub text: Rgba,
    pub muted: Rgba,
    pub faint: Rgba,
    pub accent: Rgba,
    pub on_accent: Rgba,
    pub accent_ink: Rgba,
    pub live: Rgba,
    pub live_ink: Rgba,
    pub sidebar: Rgba,
    pub hover: Rgba,
    pub scrim: Rgba,
}

pub fn light() -> Palette {
    Palette {
    paper: rgb(0xf9faf9),
    surface: rgb(0xffffff),
    raised: rgb(0xeaecEA),
    border: rgb(0xe3e5e3),
    text: rgb(0x181a19),
    muted: rgb(0x515452),
    faint: rgb(0x8a8d8a),
    accent: rgb(0x4e7832),
    on_accent: rgb(0xffffff),
    accent_ink: rgb(0x3d6126),
    live: rgb(0xe2503f),
    live_ink: rgb(0xb03a2a),
    sidebar: rgb(0xf3f5f2),
    hover: rgb(0xecf0e9),
    scrim: rgba(0x101310, 0.30),
    }
}

pub fn dark() -> Palette {
    Palette {
    paper: rgb(0x101310),
    surface: rgb(0x1a1e19),
    raised: rgb(0x232822),
    border: rgb(0x333a30),
    text: rgb(0xf2f5ef),
    muted: rgb(0xa9b1a3),
    faint: rgb(0x7c8578),
    accent: rgb(0xa5ce84),
    on_accent: rgb(0x10140d),
    accent_ink: rgb(0xa5ce84),
    live: rgb(0xff7a69),
    live_ink: rgb(0xff9a8c),
    sidebar: rgb(0x0c0f0c),
    hover: rgb(0x20261e),
    scrim: rgba(0x000000, 0.55),
    }
}

pub fn rgba(hex: u32, alpha: f32) -> Rgba {
    let mut color = rgb(hex);
    color.a = alpha;
    color
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Serialize, serde::Deserialize)]
pub enum ThemeMode {
    System,
    Light,
    Dark,
}

impl ThemeMode {
    pub fn label(self) -> &'static str {
        match self {
            ThemeMode::System => "System",
            ThemeMode::Light => "Light",
            ThemeMode::Dark => "Dark",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Serialize, serde::Deserialize)]
pub enum AccentKey {
    Sage,
    Lime,
    Mint,
    Sky,
    Violet,
    Amber,
    Rose,
}

pub const ACCENTS: [AccentKey; 7] = [
    AccentKey::Sage,
    AccentKey::Lime,
    AccentKey::Mint,
    AccentKey::Sky,
    AccentKey::Violet,
    AccentKey::Amber,
    AccentKey::Rose,
];

pub struct Accent {
    pub key: AccentKey,
    pub label: &'static str,
    /// Fill colour, used on play buttons and chips.
    pub value: Rgba,
    /// Text colour that sits on top of `value`.
    pub on: Rgba,
    /// Readable shade for links and icons on paper.
    pub ink_light: Rgba,
    pub ink_dark: Rgba,
}

pub fn accent(key: AccentKey) -> Accent {
    match key {
        AccentKey::Sage => Accent {
            key,
            label: "Sage",
            value: rgb(0x4e7832),
            on: rgb(0xffffff),
            ink_light: rgb(0x3d6126),
            ink_dark: rgb(0xa5ce84),
        },
        AccentKey::Lime => Accent {
            key,
            label: "Lime",
            value: rgb(0xc9f45a),
            on: rgb(0x000000),
            ink_light: rgb(0x557a00),
            ink_dark: rgb(0xc9f45a),
        },
        AccentKey::Mint => Accent {
            key,
            label: "Mint",
            value: rgb(0x5eead4),
            on: rgb(0x000000),
            ink_light: rgb(0x0f766e),
            ink_dark: rgb(0x5eead4),
        },
        AccentKey::Sky => Accent {
            key,
            label: "Sky",
            value: rgb(0x7dd3fc),
            on: rgb(0x000000),
            ink_light: rgb(0x0369a1),
            ink_dark: rgb(0x7dd3fc),
        },
        AccentKey::Violet => Accent {
            key,
            label: "Violet",
            value: rgb(0xc4b5fd),
            on: rgb(0x000000),
            ink_light: rgb(0x6d28d9),
            ink_dark: rgb(0xc4b5fd),
        },
        AccentKey::Amber => Accent {
            key,
            label: "Amber",
            value: rgb(0xfcd34d),
            on: rgb(0x000000),
            ink_light: rgb(0x92400e),
            ink_dark: rgb(0xfcd34d),
        },
        AccentKey::Rose => Accent {
            key,
            label: "Rose",
            value: rgb(0xfda4af),
            on: rgb(0x000000),
            ink_light: rgb(0xbe123c),
            ink_dark: rgb(0xfda4af),
        },
    }
}

/// UI type on the desktop: one family everywhere, the numbers in a mono face.
pub const FONT_UI: &str = "Inter";
pub const FONT_MONO: &str = "JetBrains Mono";

/// Radius by element size, from the mobile tokens.
pub const RADIUS_CARD: f32 = 16.0;
pub const RADIUS_CONTROL: f32 = 12.0;
pub const RADIUS_ART: f32 = 6.0;

/// A deterministic cover for a station: hue from the id, two stops, initials.
pub fn cover_for(id: &str, name: &str) -> (Hsla, Hsla, String) {
    let mut hash: u32 = 2166136261;
    for byte in id.bytes() {
        hash ^= byte as u32;
        hash = hash.wrapping_mul(16777619);
    }
    let hue = (hash % 360) as f32 / 360.0;
    let top = hsla(hue, 0.32, 0.24, 1.0);
    let bottom = hsla((hue + 0.04) % 1.0, 0.38, 0.10, 1.0);
    (top, bottom, initials(name))
}

pub fn initials(name: &str) -> String {
    let mut out = String::new();
    for word in name.split(|c: char| c.is_whitespace() || c == '-') {
        if let Some(ch) = word.chars().next() {
            if ch.is_alphanumeric() {
                out.extend(ch.to_uppercase());
            }
        }
        if out.chars().count() >= 3 {
            break;
        }
    }
    if out.is_empty() { "R".into() } else { out }
}
