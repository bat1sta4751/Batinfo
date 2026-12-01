use crate::native::gdiplus::Argb;
use crate::native::win32;

const PERSONALIZE_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";

#[derive(Clone, Copy)]
pub struct ThemePalette {
    pub is_dark: bool,
    pub window_bg: Argb,
    pub window_border: Argb,
    pub card_bg: Argb,
    pub card_hover_bg: Argb,
    pub card_border: Argb,
    pub text_primary: Argb,
    pub text_secondary: Argb,
    pub accent: Argb,
    pub track_bg: Argb,
    pub button_bg: Argb,
    pub button_hover_bg: Argb,
    pub danger_text: Argb,
}

impl ThemePalette {
    pub fn is_light_apps() -> bool {
        win32::read_hkcu_dword(PERSONALIZE_KEY, "AppsUseLightTheme")
            .map(|v| v != 0)
            .unwrap_or(false)
    }

    pub fn is_light_taskbar() -> bool {
        win32::read_hkcu_dword(PERSONALIZE_KEY, "SystemUsesLightTheme")
            .map(|v| v != 0)
            .unwrap_or(false)
    }

    pub fn current() -> Self {
        if Self::is_light_apps() { Self::LIGHT } else { Self::DARK }
    }

    pub const DARK: Self = Self {
        is_dark: true,
        window_bg: Argb::rgb(30, 31, 36),
        window_border: Argb::rgb(58, 60, 68),
        card_bg: Argb::rgb(40, 42, 49),
        card_hover_bg: Argb::rgb(49, 52, 61),
        card_border: Argb::rgb(56, 59, 69),
        text_primary: Argb::rgb(245, 246, 250),
        text_secondary: Argb::rgb(160, 165, 178),
        accent: Argb::rgb(96, 165, 250),
        track_bg: Argb::rgb(62, 65, 76),
        button_bg: Argb::rgb(46, 49, 58),
        button_hover_bg: Argb::rgb(60, 64, 76),
        danger_text: Argb::rgb(248, 113, 113),
    };

    pub const LIGHT: Self = Self {
        is_dark: false,
        window_bg: Argb::rgb(245, 246, 249),
        window_border: Argb::rgb(212, 216, 224),
        card_bg: Argb::rgb(255, 255, 255),
        card_hover_bg: Argb::rgb(247, 249, 252),
        card_border: Argb::rgb(228, 231, 238),
        text_primary: Argb::rgb(24, 26, 32),
        text_secondary: Argb::rgb(100, 106, 120),
        accent: Argb::rgb(37, 99, 235),
        track_bg: Argb::rgb(226, 230, 238),
        button_bg: Argb::rgb(236, 239, 245),
        button_hover_bg: Argb::rgb(223, 228, 238),
        danger_text: Argb::rgb(200, 35, 51),
    };
}
