use crate::gdiplus::Argb;
use crate::win32;

const PERSONALIZE_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";

#[derive(Clone, Copy)]
pub struct ThemePalette {
    pub is_dark: bool,
    pub window_bg: Argb,
    pub sidebar_bg: Argb,
    pub divider: Argb,
    pub card_bg: Argb,
    pub card_hover_bg: Argb,
    pub card_border: Argb,
    pub input_bg: Argb,
    pub text_primary: Argb,
    pub text_secondary: Argb,
    pub text_muted: Argb,
    pub accent: Argb,
    pub accent_hover: Argb,
    pub accent_text: Argb,
    pub button_bg: Argb,
    pub button_hover_bg: Argb,
    pub button_border: Argb,
    pub disabled_bg: Argb,
    pub disabled_text: Argb,
    pub success: Argb,
    pub success_soft: Argb,
    pub warning: Argb,
    pub danger: Argb,
    pub danger_hover: Argb,
    pub danger_soft: Argb,
    pub track_bg: Argb,
}

impl ThemePalette {
    pub fn is_light_apps() -> bool {
        win32::read_hkcu_dword(PERSONALIZE_KEY, "AppsUseLightTheme")
            .map(|v| v != 0)
            .unwrap_or(false)
    }

    pub fn current() -> Self {
        if Self::is_light_apps() {
            Self::LIGHT
        } else {
            Self::DARK
        }
    }

    pub const DARK: Self = Self {
        is_dark: true,
        window_bg: Argb::rgb(26, 27, 32),
        sidebar_bg: Argb::rgb(33, 35, 42),
        divider: Argb::rgb(52, 55, 65),
        card_bg: Argb::rgb(37, 39, 47),
        card_hover_bg: Argb::rgb(46, 49, 59),
        card_border: Argb::rgb(58, 62, 74),
        input_bg: Argb::rgb(22, 24, 29),
        text_primary: Argb::rgb(244, 246, 251),
        text_secondary: Argb::rgb(172, 178, 192),
        text_muted: Argb::rgb(118, 124, 138),
        accent: Argb::rgb(59, 130, 246),
        accent_hover: Argb::rgb(96, 165, 250),
        accent_text: Argb::rgb(255, 255, 255),
        button_bg: Argb::rgb(45, 48, 58),
        button_hover_bg: Argb::rgb(58, 62, 75),
        button_border: Argb::rgb(68, 73, 88),
        disabled_bg: Argb::rgb(39, 41, 49),
        disabled_text: Argb::rgb(104, 109, 122),
        success: Argb::rgb(34, 197, 94),
        success_soft: Argb::argb(38, 34, 197, 94),
        warning: Argb::rgb(245, 158, 11),
        danger: Argb::rgb(220, 38, 38),
        danger_hover: Argb::rgb(239, 68, 68),
        danger_soft: Argb::argb(38, 239, 68, 68),
        track_bg: Argb::rgb(54, 58, 70),
    };

    pub const LIGHT: Self = Self {
        is_dark: false,
        window_bg: Argb::rgb(248, 249, 252),
        sidebar_bg: Argb::rgb(238, 241, 247),
        divider: Argb::rgb(218, 223, 233),
        card_bg: Argb::rgb(255, 255, 255),
        card_hover_bg: Argb::rgb(245, 247, 252),
        card_border: Argb::rgb(222, 226, 236),
        input_bg: Argb::rgb(255, 255, 255),
        text_primary: Argb::rgb(20, 23, 30),
        text_secondary: Argb::rgb(92, 99, 115),
        text_muted: Argb::rgb(138, 145, 160),
        accent: Argb::rgb(37, 99, 235),
        accent_hover: Argb::rgb(29, 78, 216),
        accent_text: Argb::rgb(255, 255, 255),
        button_bg: Argb::rgb(236, 239, 246),
        button_hover_bg: Argb::rgb(224, 229, 240),
        button_border: Argb::rgb(208, 214, 226),
        disabled_bg: Argb::rgb(234, 237, 243),
        disabled_text: Argb::rgb(154, 161, 175),
        success: Argb::rgb(22, 163, 74),
        success_soft: Argb::argb(30, 22, 163, 74),
        warning: Argb::rgb(217, 119, 6),
        danger: Argb::rgb(200, 35, 51),
        danger_hover: Argb::rgb(220, 53, 69),
        danger_soft: Argb::argb(28, 220, 38, 38),
        track_bg: Argb::rgb(222, 227, 238),
    };
}
