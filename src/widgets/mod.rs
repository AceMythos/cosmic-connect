use std::rc::Rc;

use cosmic::iced::core::Alignment;
use cosmic::iced::widget::slider;
use cosmic::iced::{Background, Border, Color, ContentFit, Length};
use cosmic::theme;
use cosmic::widget::button;
use cosmic::widget::container as iced_container;
use cosmic::widget::text_input;
use cosmic::widget::tooltip;
use cosmic::widget::{icon, text};
use cosmic::{iced, Element};

// --- Design Tokens ---

// Radius tiers
pub const RADIUS_SM: f32 = 4.0;
pub const RADIUS_MD: f32 = 8.0;
pub const RADIUS_LG: f32 = 12.0;
pub const RADIUS_PILL: f32 = 18.0;
pub const MUTED_ALPHA: f32 = 0.72;
pub const TINT_ALPHA: f32 = 0.06;

// Colors — semantic (static)
pub const COLOR_ACCENT: Color = Color::from_rgb8(0x4D, 0x8D, 0xFF);
pub const COLOR_TEXT_PRIMARY: Color = Color::from_rgb8(0xF3, 0xF1, 0xEC);
pub const COLOR_TEXT_HOVER: Color = Color::from_rgb8(0xFF, 0xFF, 0xFF);
pub const COLOR_TEXT_DISABLED: Color = Color::from_rgba8(0xF3, 0xF1, 0xEC, 0.4);
pub const COLOR_TEXT_DIM: Color = Color::from_rgba8(0xFF, 0xFF, 0xFF, 0.6);
pub const COLOR_SUCCESS: Color = Color::from_rgb8(0x4F, 0xD2, 0x6A);
pub const COLOR_ERROR: Color = Color::from_rgb8(0xFF, 0x5C, 0x5C);

pub const DIVIDER_ALPHA: f32 = 0.06;
pub const HOVER_OVERLAY_ALPHA: f32 = 0.06;
pub const PRESSED_SUBTLE_ALPHA: f32 = 0.08;
pub const PRESSED_ALPHA: f32 = 0.10;

pub fn on_color(theme: &cosmic::Theme) -> Color {
    theme.cosmic().background(theme.transparent).on.into()
}

pub fn on_overlay(theme: &cosmic::Theme, alpha: f32) -> Color {
    let on: Color = theme.cosmic().background(theme.transparent).on.into();
    Color::from_rgba(on.r, on.g, on.b, alpha)
}

pub fn accent_color(theme: &cosmic::Theme) -> Color {
    Color::from(theme.cosmic().accent_color())
}

pub fn destructive_color(theme: &cosmic::Theme) -> Color {
    Color::from(theme.cosmic().destructive_color())
}

pub fn success_color(theme: &cosmic::Theme) -> Color {
    Color::from(theme.cosmic().success_color())
}

pub fn warning_color(theme: &cosmic::Theme) -> Color {
    Color::from(theme.cosmic().warning_color())
}

pub fn on_accent_color(theme: &cosmic::Theme) -> Color {
    Color::from(theme.cosmic().on_accent_color())
}

pub fn muted_color(theme: &cosmic::Theme) -> Color {
    on_overlay(theme, MUTED_ALPHA)
}

pub fn line_color(theme: &cosmic::Theme) -> Color {
    theme.cosmic().background(theme.transparent).divider.into()
}

pub fn tint_color(theme: &cosmic::Theme) -> Color {
    on_overlay(theme, TINT_ALPHA)
}

pub fn muted_text_style(theme: &cosmic::Theme) -> cosmic::iced::widget::text::Style {
    cosmic::iced::widget::text::Style {
        color: Some(muted_color(theme)),
        ..Default::default()
    }
}

pub fn accent_text_style(theme: &cosmic::Theme) -> cosmic::iced::widget::text::Style {
    cosmic::iced::widget::text::Style {
        color: Some(accent_color(theme)),
        ..Default::default()
    }
}

pub fn themed_icon<'a, Message: 'a>(
    name: &'a str,
    size: u16,
    color: fn(&cosmic::Theme) -> Color,
) -> Element<'a, Message> {
    icon::from_name(name)
        .icon()
        .size(size)
        .class(theme::Svg::custom(move |theme| {
            cosmic::widget::svg::Style {
                color: Some(color(theme)),
            }
        }))
        .into()
}

pub fn themed_svg_icon<'a, Message: 'a>(
    svg: &'static [u8],
    size: u16,
    color: fn(&cosmic::Theme) -> Color,
) -> Element<'a, Message> {
    let handle = icon::from_svg_bytes(svg).symbolic(true);
    icon::icon(handle)
        .size(size)
        .class(theme::Svg::custom(move |theme| {
            cosmic::widget::svg::Style {
                color: Some(color(theme)),
            }
        }))
        .into()
}

pub fn hairline<'a, Message: 'a>() -> Element<'a, Message> {
    iced_container(iced::widget::row![])
        .height(Length::Fixed(1.0))
        .width(Length::Fill)
        .style(|theme| iced_container::Style {
            background: Some(Background::Color(line_color(theme))),
            ..Default::default()
        })
        .into()
}

pub fn flat_button_class(radius: f32) -> theme::Button {
    theme::Button::Custom {
        active: Box::new(move |focused, theme| button::Style {
            background: None,
            border_radius: radius.into(),
            border_width: if focused { 1.0 } else { 0.0 },
            border_color: if focused {
                accent_color(theme)
            } else {
                Color::TRANSPARENT
            },
            ..button::Style::new()
        }),
        hovered: Box::new(move |focused, theme| button::Style {
            background: Some(Background::Color(tint_color(theme))),
            border_radius: radius.into(),
            border_width: if focused { 1.0 } else { 0.0 },
            border_color: if focused {
                accent_color(theme)
            } else {
                Color::TRANSPARENT
            },
            ..button::Style::new()
        }),
        pressed: Box::new(move |focused, theme| button::Style {
            background: Some(Background::Color(on_overlay(theme, PRESSED_ALPHA))),
            border_radius: radius.into(),
            border_width: if focused { 1.0 } else { 0.0 },
            border_color: if focused {
                accent_color(theme)
            } else {
                Color::TRANSPARENT
            },
            ..button::Style::new()
        }),
        disabled: Box::new(move |theme| button::Style {
            background: None,
            border_radius: radius.into(),
            border_width: 0.0,
            border_color: Color::TRANSPARENT,
            text_color: Some(on_overlay(theme, 0.4)),
            icon_color: Some(on_overlay(theme, 0.4)),
            ..button::Style::new()
        }),
    }
}

pub fn accent_button_class(radius: f32) -> theme::Button {
    theme::Button::Custom {
        active: Box::new(move |_focused, theme| button::Style {
            background: Some(Background::Color(accent_color(theme))),
            border_radius: radius.into(),
            border_width: 0.0,
            border_color: Color::TRANSPARENT,
            text_color: Some(on_accent_color(theme)),
            icon_color: Some(on_accent_color(theme)),
            ..button::Style::new()
        }),
        hovered: Box::new(move |_focused, theme| {
            let hover: Color = theme.cosmic().accent.hover.into();
            button::Style {
                background: Some(Background::Color(hover)),
                border_radius: radius.into(),
                border_width: 0.0,
                border_color: Color::TRANSPARENT,
                text_color: Some(on_accent_color(theme)),
                icon_color: Some(on_accent_color(theme)),
                ..button::Style::new()
            }
        }),
        pressed: Box::new(move |_focused, theme| {
            let pressed: Color = theme.cosmic().accent.pressed.into();
            button::Style {
                background: Some(Background::Color(pressed)),
                border_radius: radius.into(),
                border_width: 0.0,
                border_color: Color::TRANSPARENT,
                text_color: Some(on_accent_color(theme)),
                icon_color: Some(on_accent_color(theme)),
                ..button::Style::new()
            }
        }),
        disabled: Box::new(move |theme| button::Style {
            background: Some(Background::Color(on_overlay(theme, 0.12))),
            border_radius: radius.into(),
            border_width: 0.0,
            border_color: Color::TRANSPARENT,
            text_color: Some(on_overlay(theme, 0.4)),
            icon_color: Some(on_overlay(theme, 0.4)),
            ..button::Style::new()
        }),
    }
}

pub fn tab_button_class(active: bool) -> theme::Button {
    let radius = if active {
        cosmic::iced::border::Radius::new(8.0)
            .bottom_left(2.0)
            .bottom_right(2.0)
    } else {
        cosmic::iced::border::Radius::new(10.0)
    };
    let colors = move |theme: &cosmic::Theme, hovered: bool| {
        let (background, text_color) = if active {
            (Some(Background::Color(tint_color(theme))), on_color(theme))
        } else if hovered {
            (
                Some(Background::Color(tint_color(theme))),
                muted_color(theme),
            )
        } else {
            (None, muted_color(theme))
        };
        (background, text_color, text_color)
    };
    theme::Button::Custom {
        active: Box::new(move |focused, theme| {
            let (background, text_color, icon_color) = colors(theme, false);
            button::Style {
                background,
                border_radius: radius,
                border_width: if focused { 1.0 } else { 0.0 },
                border_color: if focused {
                    accent_color(theme)
                } else {
                    Color::TRANSPARENT
                },
                text_color: Some(text_color),
                icon_color: Some(icon_color),
                ..button::Style::new()
            }
        }),
        hovered: Box::new(move |focused, theme| {
            let (background, text_color, icon_color) = colors(theme, true);
            button::Style {
                background,
                border_radius: radius,
                border_width: if focused { 1.0 } else { 0.0 },
                border_color: if focused {
                    accent_color(theme)
                } else {
                    Color::TRANSPARENT
                },
                text_color: Some(text_color),
                icon_color: Some(icon_color),
                ..button::Style::new()
            }
        }),
        pressed: Box::new(move |focused, theme| {
            let (_, text_color, icon_color) = colors(theme, true);
            button::Style {
                background: Some(Background::Color(tint_color(theme))),
                border_radius: radius,
                border_width: if focused { 1.0 } else { 0.0 },
                border_color: if focused {
                    accent_color(theme)
                } else {
                    Color::TRANSPARENT
                },
                text_color: Some(text_color),
                icon_color: Some(icon_color),
                ..button::Style::new()
            }
        }),
        disabled: Box::new(move |theme| {
            let (_, text_color, icon_color) = colors(theme, false);
            button::Style {
                background: None,
                border_radius: radius,
                border_width: 0.0,
                border_color: Color::TRANSPARENT,
                text_color: Some(text_color),
                icon_color: Some(icon_color),
                ..button::Style::new()
            }
        }),
    }
}

pub fn outline_button_class(radius: f32) -> theme::Button {
    theme::Button::Custom {
        active: Box::new(move |focused, theme| button::Style {
            background: Some(Background::Color(tint_color(theme))),
            border_radius: radius.into(),
            border_width: 1.0,
            border_color: if focused {
                accent_color(theme)
            } else {
                line_color(theme)
            },
            text_color: Some(on_color(theme)),
            icon_color: Some(on_color(theme)),
            ..button::Style::new()
        }),
        hovered: Box::new(move |focused, theme| button::Style {
            background: Some(Background::Color(tint_color(theme))),
            border_radius: radius.into(),
            border_width: 1.0,
            border_color: if focused {
                accent_color(theme)
            } else {
                accent_color(theme)
            },
            text_color: Some(on_color(theme)),
            icon_color: Some(on_color(theme)),
            ..button::Style::new()
        }),
        pressed: Box::new(move |focused, theme| button::Style {
            background: Some(Background::Color(on_overlay(theme, PRESSED_ALPHA))),
            border_radius: radius.into(),
            border_width: 1.0,
            border_color: if focused {
                accent_color(theme)
            } else {
                accent_color(theme)
            },
            text_color: Some(on_color(theme)),
            icon_color: Some(on_color(theme)),
            ..button::Style::new()
        }),
        disabled: Box::new(move |theme| button::Style {
            background: Some(Background::Color(tint_color(theme))),
            border_radius: radius.into(),
            border_width: 1.0,
            border_color: line_color(theme),
            text_color: Some(muted_color(theme)),
            icon_color: Some(muted_color(theme)),
            ..button::Style::new()
        }),
    }
}

fn share_input_appearance(theme: &cosmic::Theme, focused: bool) -> text_input::Appearance {
    text_input::Appearance {
        background: Background::Color(tint_color(theme)),
        border_radius: RADIUS_LG.into(),
        border_offset: None,
        border_width: 1.0,
        border_color: if focused {
            accent_color(theme)
        } else {
            line_color(theme)
        },
        label_color: on_color(theme),
        placeholder_color: muted_color(theme),
        selected_text_color: on_accent_color(theme),
        icon_color: Some(muted_color(theme)),
        text_color: Some(on_color(theme)),
        selected_fill: accent_color(theme),
    }
}

pub fn share_input_class() -> theme::TextInput {
    theme::TextInput::Custom {
        active: Box::new(|theme| share_input_appearance(theme, false)),
        error: Box::new(|theme| text_input::Appearance {
            border_color: destructive_color(theme),
            ..share_input_appearance(theme, false)
        }),
        hovered: Box::new(|theme| share_input_appearance(theme, false)),
        focused: Box::new(|theme| share_input_appearance(theme, true)),
        disabled: Box::new(|theme| share_input_appearance(theme, false)),
    }
}

fn seek_slider_style(theme: &cosmic::Theme) -> slider::Style {
    slider::Style {
        rail: slider::Rail {
            backgrounds: (
                Background::Color(accent_color(theme)),
                Background::Color(line_color(theme)),
            ),
            width: 4.0,
            border: Border {
                radius: 2.0.into(),
                ..Default::default()
            },
        },
        handle: slider::Handle {
            shape: slider::HandleShape::Circle { radius: 6.0 },
            background: Background::Color(accent_color(theme)),
            border_width: 0.0,
            border_color: Color::TRANSPARENT,
        },
        breakpoint: slider::Breakpoint {
            color: on_color(theme),
        },
    }
}

pub fn seek_slider_class() -> theme::style::iced::Slider {
    theme::style::iced::Slider::Custom {
        active: Rc::new(seek_slider_style),
        hovered: Rc::new(seek_slider_style),
        dragging: Rc::new(seek_slider_style),
    }
}

// Single-colour phone glyph from the approved mockup; tinted by the COSMIC accent.
pub const PHONE_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 40"><rect x="1" y="1" width="22" height="38" rx="5" fill="none" stroke="currentColor" stroke-width="1.6"/><rect x="3.5" y="15" width="17" height="21.5" rx="2.5" fill="currentColor"/><circle cx="12" cy="5" r="1" fill="currentColor"/></svg>"##;
pub const PHONE_SCREEN_LINE_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 40"><path d="M9 34h6" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round"/></svg>"##;

// Rounded tiger fallback artwork from the approved mockup. The mockup's external
// grain filter is omitted because the cover renders as a standalone SVG.
pub const TIGER_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 60 60"><defs><clipPath id="cover"><rect width="60" height="60" rx="8.82"/></clipPath></defs><g clip-path="url(#cover)"><path fill="#c93418" d="M0 0h60v60H0z"/><circle cx="30" cy="29" r="27" fill="#ffb542"/><g fill="#221619"><g id="half"><path d="M13 23Q-2 0 18 9l6 7-6 5-4-8-3 1zM30 10l-3 9-8-7 4 8-9-4 9 8 7-2zM7 20l13 7 5 9-10-6zm-2 8 13 7-6 1 6 3-5 2 8 2 4 10-12-7 3-1-9-5 4-2-7-5 7 1z"/><path fill="#fff2c4" d="M14 22l14 6-3 4-3-5zm0 15 7 1 5-7 1 8 3 3v6l-8 2-4-7 4-1z"/><path d="M15 26l13 3-2 7-2-4-5-1zm1 15 10 1-9 1zm0 6 11-3-9 5z"/><path fill="#ffdf76" d="M19 28l6 2q-4 2-6-2"/></g><use href="#half" transform="translate(60 0) scale(-1 1)"/><path d="M26 14h8l-4 13zm-1 24h10l-5 5zm5 4 2 4 6 2-8 7-8-7 6-2z"/></g></g></svg>"##;

// Exact symbol geometry from the approved mockup (`design/connect.html`).
// Rendering every mockup glyph as an inline symbolic SVG keeps the stroke
// weight and shapes independent of the active desktop icon theme.
pub const ICON_MUSIC_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round"><path d="M9 18V5l12-2v13M9 9l12-2"/><ellipse cx="6" cy="18" rx="3" ry="2.5"/><ellipse cx="18" cy="16" rx="3" ry="2.5"/></svg>"##;
pub const MEDIA_PREV_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round"><path d="M5 5v14M19 5 8 12l11 7Z"/></svg>"##;
pub const MEDIA_PLAY_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round"><path fill="currentColor" d="M6 4v16l13-8Z"/></svg>"##;
pub const MEDIA_PAUSE_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round"><path stroke-width="4" d="M8 5v14M16 5v14"/></svg>"##;
pub const MEDIA_NEXT_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round"><path d="M19 5v14M5 5l11 7-11 7Z"/></svg>"##;
pub const ICON_FOLDER_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round"><path d="M2 18V6q0-2 2-2h5l3 3h8q2 0 2 2v9q0 2-2 2H4q-2 0-2-2ZM2 10h20"/></svg>"##;
pub const ICON_RING_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round"><path d="M5 10a7 7 0 0 1 14 0v4l2 3H3l2-3ZM10 20q2 3 4 0M2 8l1-3m18 0 1 3"/></svg>"##;
pub const ICON_PING_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="2"/><path d="M7.8 7.8a6 6 0 0 0 0 8.4m8.4 0a6 6 0 0 0 0-8.4M5 5a10 10 0 0 0 0 14m14 0a10 10 0 0 0 0-14"/></svg>"##;
pub const ICON_CLIP_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round"><rect x="8" y="2" width="8" height="5" rx="2"/><path d="M8 4H6q-2 0-2 2v14q0 2 2 2h12q2 0 2-2V6q0-2-2-2h-2M8 12h8m-8 4h5"/></svg>"##;
pub const ICON_CHAT_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round"><path d="M3 6q0-3 3-3h12q3 0 3 3v9q0 3-3 3H9l-6 4ZM8 9h8m-8 4h5"/></svg>"##;
pub const ICON_MAIL_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round"><rect x="2" y="5" width="20" height="14" rx="3"/><path d="m3 7 9 7 9-7"/></svg>"##;
pub const ICON_ARROW_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round"><path d="m9 5 7 7-7 7"/></svg>"##;
pub const ICON_ARROW_DOWN_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round"><path d="m5 9 7 7 7-7"/></svg>"##;
pub const ICON_TEXT_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round"><path d="M4 7V4h16v3m-8-3v16m-4 0h8"/></svg>"##;
pub const ICON_LINK_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round"><path d="m9 15 6-6m-5 0 5-5a4 4 0 0 1 6 6l-5 5m-2 0-5 5a4 4 0 0 1-6-6l5-5"/></svg>"##;
pub const ICON_FILE_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round"><path d="M14 2H5v20h14V7Zm0 0v6h5"/></svg>"##;
pub const ICON_SEND_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round"><path d="m3 3 19 9-19 9 3-9Zm3 9h15"/></svg>"##;
pub const ICON_CAMERA_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round"><path d="M2 7h5l2-3h6l2 3h5v13H2Z"/><circle cx="12" cy="13" r="4"/></svg>"##;
pub const ICON_INFO_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="9"/><path d="M12 11v5m0-9v.5"/></svg>"##;

pub fn phone_icon<'a, Message: 'a>() -> Element<'a, Message> {
    let layer = |svg: &'static [u8], color: fn(&cosmic::Theme) -> Color| -> Element<'a, Message> {
        let handle = icon::from_svg_bytes(svg).symbolic(true);
        icon::icon(handle)
            .size(40)
            .width(Length::Fixed(24.0))
            .height(Length::Fixed(40.0))
            .content_fit(ContentFit::Contain)
            .class(theme::Svg::custom(move |theme| cosmic::widget::svg::Style {
                color: Some(color(theme)),
            }))
            .into()
    };
    let body = layer(PHONE_SVG, accent_color);
    let screen_line = layer(PHONE_SCREEN_LINE_SVG, on_accent_color);
    cosmic::iced::widget::Stack::with_children([body, screen_line]).into()
}

pub fn tiger_cover<'a, Message: 'a>() -> Element<'a, Message> {
    let cover = icon::icon(icon::from_svg_bytes(TIGER_SVG))
        .size(68)
        .width(Length::Fixed(68.0))
        .height(Length::Fixed(68.0))
        .content_fit(ContentFit::Contain);
    iced_container(cover)
        .padding(0)
        .width(Length::Fixed(68.0))
        .height(Length::Fixed(68.0))
        .clip(true)
        .into()
}

/// 68x68 album cover from the current player's cached album art, falling back
/// to the approved mockup tiger artwork when no art is available.
pub fn album_cover<'a, Message: 'a>(path: Option<&str>) -> Element<'a, Message> {
    if let Some(path) = path {
        let path = std::path::Path::new(path);
        if !path.as_os_str().is_empty() && path.is_file() {
            return cosmic::widget::image(cosmic::widget::image::Handle::from_path(
                path.to_path_buf(),
            ))
            .width(Length::Fixed(68.0))
            .height(Length::Fixed(68.0))
            .border_radius(10.0)
            .content_fit(ContentFit::Cover)
            .into();
        }
    }
    tiger_cover()
}

// Typography sizes
pub const SIZE_HEADING: u16 = 15;
pub const SIZE_BODY: u16 = 13;
pub const SIZE_CAPTION: u16 = 12;
pub const SIZE_ICON: u16 = 18;

pub fn device_selector_card<'a, Message: Clone + 'static>(
    local_icon: &'a str,
    local_label: &'a str,
    local_sub: &'a str,
    remote_icon: &'a str,
    remote_label: &'a str,
    remote_sub: String,
    _is_selected: bool,
    on_select: Option<Message>,
) -> Element<'a, Message> {
    fn make_card<'a, Message: Clone + 'static>(
        icon_name: &'a str,
        label: &'a str,
        sub: String,
        selected: bool,
        interactive: bool,
        on_select: Option<Message>,
    ) -> Element<'a, Message> {
        let label_elem: Element<'a, Message> = if selected {
            iced::widget::row![
                icon::from_name("object-select-symbolic").size(SIZE_CAPTION),
                text::body(label).size(SIZE_CAPTION),
            ]
            .spacing(4)
            .align_y(Alignment::Center)
            .into()
        } else {
            text::body(label).size(SIZE_CAPTION).into()
        };

        let mut row = iced::widget::row![
            icon::from_name(icon_name).size(16),
            iced::widget::column![label_elem, text::caption(sub).size(SIZE_CAPTION),].spacing(1),
        ]
        .spacing(6)
        .align_y(Alignment::Center);

        row = row.push(iced::widget::container(iced::widget::row![]).width(Length::Fill));
        if interactive {
            row = row.push(icon::from_name("pan-down-symbolic").size(12));
        }

        let inner = iced_container(row)
            .class(theme::Container::custom(move |theme| {
                let mut style = card_default(theme);
                if selected {
                    style.border.width = 1.0;
                    style.border.color = accent_color(theme);
                }
                style
            }))
            .clip(true)
            .padding([6, 12])
            .width(Length::Fill);

        if !interactive {
            return inner.into();
        }

        let Some(msg) = on_select else {
            return inner.into();
        };

        button::custom(inner)
            .on_press(msg)
            .class(theme::Button::Custom {
                active: Box::new(|focused, theme| button::Style {
                    background: None,
                    border_radius: 0.0.into(),
                    border_width: if focused { 1.0 } else { 0.0 },
                    border_color: if focused {
                        accent_color(theme)
                    } else {
                        Color::TRANSPARENT
                    },
                    ..button::Style::new()
                }),
                hovered: Box::new(|focused, theme| button::Style {
                    background: Some(Background::Color(on_overlay(theme, HOVER_OVERLAY_ALPHA))),
                    border_radius: 0.0.into(),
                    border_width: if focused { 1.0 } else { 0.0 },
                    border_color: if focused {
                        accent_color(theme)
                    } else {
                        Color::TRANSPARENT
                    },
                    ..button::Style::new()
                }),
                pressed: Box::new(|focused, theme| button::Style {
                    background: Some(Background::Color(on_overlay(theme, PRESSED_ALPHA))),
                    border_radius: 0.0.into(),
                    border_width: if focused { 1.0 } else { 0.0 },
                    border_color: if focused {
                        accent_color(theme)
                    } else {
                        Color::TRANSPARENT
                    },
                    ..button::Style::new()
                }),
                disabled: Box::new(|_theme| button::Style {
                    background: None,
                    border_radius: 0.0.into(),
                    border_width: 0.0,
                    border_color: Color::TRANSPARENT,
                    ..button::Style::new()
                }),
            })
            .width(Length::Fill)
            .into()
    }

    iced::widget::row![
        make_card(
            local_icon,
            local_label,
            local_sub.to_string(),
            false,
            false,
            None
        ),
        make_card(
            remote_icon,
            remote_label,
            remote_sub,
            true,
            on_select.is_some(),
            on_select
        ),
    ]
    .spacing(6)
    .align_y(Alignment::Center)
    .into()
}

pub fn pill_button<'a, Message: Clone + 'static>(
    icon_name: &'a str,
    label: &'a str,
    message: Message,
    active: bool,
) -> Element<'a, Message> {
    button::custom(
        iced::widget::row![
            icon::from_name(icon_name).size(16),
            text::text(label).size(13.0),
        ]
        .spacing(6)
        .align_y(Alignment::Center),
    )
    .on_press(message)
    .class(theme::Button::Custom {
        active: Box::new(move |focused, theme| {
            let (background, border_color, border_width, text_color) = if active {
                (
                    accent_color(theme),
                    if focused {
                        on_accent_color(theme)
                    } else {
                        Color::TRANSPARENT
                    },
                    if focused { 1.0 } else { 0.0 },
                    on_accent_color(theme),
                )
            } else {
                (
                    tint_color(theme),
                    if focused {
                        accent_color(theme)
                    } else {
                        line_color(theme)
                    },
                    1.0,
                    on_color(theme),
                )
            };
            button::Style {
                background: Some(Background::Color(background)),
                border_radius: 10.0.into(),
                border_width,
                border_color,
                text_color: Some(text_color),
                icon_color: Some(text_color),
                ..button::Style::new()
            }
        }),
        hovered: Box::new(move |_focused, theme| {
            let (background, border_color, text_color) = if active {
                (
                    theme.cosmic().accent.hover.into(),
                    Color::TRANSPARENT,
                    on_accent_color(theme),
                )
            } else {
                (tint_color(theme), accent_color(theme), on_color(theme))
            };
            button::Style {
                background: Some(Background::Color(background)),
                border_radius: 10.0.into(),
                border_width: 1.0,
                border_color,
                text_color: Some(text_color),
                icon_color: Some(text_color),
                ..button::Style::new()
            }
        }),
        pressed: Box::new(move |_focused, theme| {
            let (background, text_color) = if active {
                (theme.cosmic().accent.pressed.into(), on_accent_color(theme))
            } else {
                (on_overlay(theme, PRESSED_SUBTLE_ALPHA), on_color(theme))
            };
            button::Style {
                background: Some(Background::Color(background)),
                border_radius: 10.0.into(),
                border_width: 1.0,
                border_color: if active {
                    Color::TRANSPARENT
                } else {
                    accent_color(theme)
                },
                text_color: Some(text_color),
                icon_color: Some(text_color),
                ..button::Style::new()
            }
        }),
        disabled: Box::new(move |theme| button::Style {
            background: Some(Background::Color(tint_color(theme))),
            border_radius: 10.0.into(),
            border_width: 1.0,
            border_color: line_color(theme),
            text_color: Some(on_overlay(theme, 0.4)),
            icon_color: Some(on_overlay(theme, 0.4)),
            ..button::Style::new()
        }),
    })
    .padding([8, 12])
    .width(Length::Shrink)
    .into()
}

pub fn text_button<'a, Message: Clone + 'static>(
    label: &'a str,
    message: Message,
) -> Element<'a, Message> {
    button::custom(text::text(label).size(12.0))
        .on_press(message)
        .class(theme::Button::Custom {
            active: Box::new(|focused, theme| button::Style {
                background: None,
                border_radius: 8.0.into(),
                border_width: if focused { 1.0 } else { 0.0 },
                border_color: if focused {
                    accent_color(theme)
                } else {
                    Color::TRANSPARENT
                },
                text_color: Some(accent_color(theme)),
                ..button::Style::new()
            }),
            hovered: Box::new(|focused, theme| button::Style {
                background: Some(Background::Color(tint_color(theme))),
                border_radius: 8.0.into(),
                border_width: if focused { 1.0 } else { 0.0 },
                border_color: if focused {
                    accent_color(theme)
                } else {
                    Color::TRANSPARENT
                },
                text_color: Some(accent_color(theme)),
                ..button::Style::new()
            }),
            pressed: Box::new(|focused, theme| button::Style {
                background: Some(Background::Color(on_overlay(theme, PRESSED_ALPHA))),
                border_radius: 8.0.into(),
                border_width: if focused { 1.0 } else { 0.0 },
                border_color: if focused {
                    accent_color(theme)
                } else {
                    Color::TRANSPARENT
                },
                text_color: Some(accent_color(theme)),
                ..button::Style::new()
            }),
            disabled: Box::new(|theme| button::Style {
                background: None,
                border_radius: 8.0.into(),
                border_width: 0.0,
                border_color: Color::TRANSPARENT,
                text_color: Some(on_overlay(theme, 0.4)),
                ..button::Style::new()
            }),
        })
        .padding([4, 6])
        .into()
}

pub fn danger_button<'a, Message: Clone + 'static>(
    icon_name: &'a str,
    label: &'a str,
    message: Message,
) -> Element<'a, Message> {
    button::custom(
        iced::widget::row![
            icon::from_name(icon_name).size(16),
            text::text(label).size(13.0),
        ]
        .spacing(6)
        .align_y(Alignment::Center),
    )
    .on_press(message)
    .class(theme::Button::Custom {
        active: Box::new(|focused, theme| {
            let danger = destructive_color(theme);
            button::Style {
                background: Some(Background::Color(tint_color(theme))),
                border_radius: 10.0.into(),
                border_width: 1.0,
                border_color: if focused {
                    accent_color(theme)
                } else {
                    Color::from_rgba(danger.r, danger.g, danger.b, 0.35)
                },
                text_color: Some(danger),
                icon_color: Some(danger),
                ..button::Style::new()
            }
        }),
        hovered: Box::new(|focused, theme| {
            let danger = destructive_color(theme);
            button::Style {
                background: Some(Background::Color(Color::from_rgba(
                    danger.r, danger.g, danger.b, 0.12,
                ))),
                border_radius: 10.0.into(),
                border_width: 1.0,
                border_color: if focused { accent_color(theme) } else { danger },
                text_color: Some(danger),
                icon_color: Some(danger),
                ..button::Style::new()
            }
        }),
        pressed: Box::new(|focused, theme| {
            let danger = destructive_color(theme);
            button::Style {
                background: Some(Background::Color(Color::from_rgba(
                    danger.r, danger.g, danger.b, 0.2,
                ))),
                border_radius: 10.0.into(),
                border_width: 1.0,
                border_color: if focused { accent_color(theme) } else { danger },
                text_color: Some(danger),
                icon_color: Some(danger),
                ..button::Style::new()
            }
        }),
        disabled: Box::new(|theme| button::Style {
            background: None,
            border_radius: 10.0.into(),
            border_width: 0.0,
            border_color: Color::TRANSPARENT,
            text_color: Some(on_overlay(theme, 0.4)),
            icon_color: Some(on_overlay(theme, 0.4)),
            ..button::Style::new()
        }),
    })
    .padding([8, 12])
    .width(Length::Shrink)
    .into()
}

pub fn icon_button<'a, Message: Clone + 'static>(
    icon_name: &'a str,
    tooltip_label: &'a str,
    message: Message,
) -> Element<'a, Message> {
    let btn = button::custom(icon::from_name(icon_name).size(16))
        .on_press(message)
        .class(theme::Button::Custom {
            active: Box::new(|focused, theme| button::Style {
                background: None,
                border_radius: 10.0.into(),
                border_width: if focused { 1.0 } else { 0.0 },
                border_color: if focused {
                    accent_color(theme)
                } else {
                    Color::TRANSPARENT
                },
                text_color: Some(on_color(theme)),
                icon_color: Some(on_color(theme)),
                ..button::Style::new()
            }),
            hovered: Box::new(|focused, theme| button::Style {
                background: Some(Background::Color(tint_color(theme))),
                border_radius: 10.0.into(),
                border_width: if focused { 1.0 } else { 0.0 },
                border_color: if focused {
                    accent_color(theme)
                } else {
                    Color::TRANSPARENT
                },
                icon_color: Some(on_color(theme)),
                ..button::Style::new()
            }),
            pressed: Box::new(|focused, theme| button::Style {
                background: Some(Background::Color(on_overlay(theme, PRESSED_ALPHA))),
                border_radius: 10.0.into(),
                border_width: if focused { 1.0 } else { 0.0 },
                border_color: if focused {
                    accent_color(theme)
                } else {
                    Color::TRANSPARENT
                },
                icon_color: Some(on_color(theme)),
                ..button::Style::new()
            }),
            disabled: Box::new(|theme| button::Style {
                background: None,
                border_radius: 10.0.into(),
                border_width: 0.0,
                border_color: Color::TRANSPARENT,
                icon_color: Some(on_overlay(theme, 0.4)),
                ..button::Style::new()
            }),
        })
        .padding([7, 7]);

    tooltip(btn, tooltip_label, tooltip::Position::Top).into()
}

pub fn battery_icon(charge: i32, charging: bool) -> &'static str {
    let base = if charge <= 5 {
        "battery-empty"
    } else if charge <= 20 {
        "battery-caution"
    } else if charge <= 50 {
        "battery-low"
    } else if charge <= 80 {
        "battery-good"
    } else {
        "battery-full"
    };
    match (base, charging) {
        ("battery-empty", true) => "battery-empty-charging-symbolic",
        ("battery-caution", true) => "battery-caution-charging-symbolic",
        ("battery-low", true) => "battery-low-charging-symbolic",
        ("battery-good", true) => "battery-good-charging-symbolic",
        ("battery-full", true) => "battery-full-charging-symbolic",
        ("battery-empty", false) => "battery-empty-symbolic",
        ("battery-caution", false) => "battery-caution-symbolic",
        ("battery-low", false) => "battery-low-symbolic",
        ("battery-good", false) => "battery-good-symbolic",
        _ => "battery-full-symbolic",
    }
}

// Ascending signal bars from the approved mockup header. Avoids the active
// icon theme's "4G"/"5G" badge glyphs duplicating the network type text.
pub const NETWORK_BARS_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="2.4"><path d="M2 15v-4m4 4V8m4 7V5m4 10V2"/></svg>"##;

pub fn network_bars_icon<'a, Message: 'a>() -> Element<'a, Message> {
    themed_svg_icon(NETWORK_BARS_SVG, 16, muted_color)
}

pub fn network_icon(network_type: &str) -> &'static str {
    match network_type.to_ascii_uppercase().as_str() {
        "5G" => "network-cellular-5g-symbolic",
        "4G" | "LTE" => "network-cellular-4g-symbolic",
        "3G" | "HSPA" | "UMTS" => "network-cellular-3g-symbolic",
        "2G" | "EDGE" | "GPRS" => "network-cellular-2g-symbolic",
        _ => "network-cellular-symbolic",
    }
}

pub fn signal_icon(strength: i32) -> &'static str {
    match strength.clamp(0, 4) {
        4 => "network-cellular-signal-excellent-symbolic",
        3 => "network-cellular-signal-good-symbolic",
        2 => "network-cellular-signal-ok-symbolic",
        1 => "network-cellular-signal-weak-symbolic",
        _ => "network-cellular-signal-none-symbolic",
    }
}

pub fn status_card<'a, Message: Clone + 'static>(
    icon_name: &'a str,
    name: &'a str,
    connected: bool,
    battery: Option<(i32, bool)>,
    network: Option<(&'a str, i32)>,
    updated: Option<String>,
    on_toggle: Option<Message>,
    on_refresh: Option<Message>,
) -> Element<'a, Message> {
    let dot = if connected { "●" } else { "○" };
    let status_text = if connected { "Connected" } else { "Offline" };

    let mut status_row = iced::widget::row![
        text::body(dot).size(SIZE_CAPTION),
        text::caption(status_text).size(SIZE_CAPTION),
    ]
    .spacing(6)
    .align_y(Alignment::Center);

    if let Some(updated) = updated {
        status_row = status_row
            .push(text::caption("·").size(SIZE_CAPTION))
            .push(text::caption(updated).size(SIZE_CAPTION));
    }
    let mut metrics = iced::widget::row![].spacing(12).align_y(Alignment::Center);
    let has_metrics = battery.is_some() || network.is_some();
    if let Some((charge, charging)) = battery {
        let mut battery_row = iced::widget::row![
            icon::from_name(battery_icon(charge, charging)).size(16),
            text::caption(format!("{charge}%")).size(SIZE_CAPTION),
        ]
        .spacing(4)
        .align_y(Alignment::Center);
        if charging {
            battery_row = battery_row.push(text::caption("Charging").size(SIZE_CAPTION));
        }
        metrics = metrics.push(battery_row);
    }
    if let Some((network_type, strength)) = network {
        metrics = metrics.push(
            iced::widget::row![
                icon::from_name(network_icon(network_type)).size(16),
                text::caption(network_type).size(SIZE_CAPTION),
                icon::from_name(signal_icon(strength)).size(16),
            ]
            .spacing(4)
            .align_y(Alignment::Center),
        );
    }

    let mut info = iced::widget::column![text::body(name).size(SIZE_HEADING), status_row,]
        .spacing(3)
        .width(Length::Fill);

    if has_metrics {
        info = info.push(metrics);
    }

    let mut header = iced::widget::row![icon::from_name(icon_name).size(20), info,]
        .spacing(10)
        .align_y(Alignment::Center)
        .width(Length::Fill);

    if on_toggle.is_some() {
        header = header.push(icon::from_name("pan-down-symbolic").size(14));
    }

    let main: Element<'a, Message> = if let Some(msg) = on_toggle {
        button::custom(header)
            .on_press(msg)
            .class(theme::Button::Custom {
                active: Box::new(|focused, theme| button::Style {
                    background: None,
                    border_radius: RADIUS_MD.into(),
                    border_width: if focused { 1.0 } else { 0.0 },
                    border_color: if focused {
                        accent_color(theme)
                    } else {
                        Color::TRANSPARENT
                    },
                    ..button::Style::new()
                }),
                hovered: Box::new(|focused, theme| button::Style {
                    background: Some(Background::Color(on_overlay(theme, HOVER_OVERLAY_ALPHA))),
                    border_radius: RADIUS_MD.into(),
                    border_width: if focused { 1.0 } else { 0.0 },
                    border_color: if focused {
                        accent_color(theme)
                    } else {
                        Color::TRANSPARENT
                    },
                    ..button::Style::new()
                }),
                pressed: Box::new(|focused, theme| button::Style {
                    background: Some(Background::Color(on_overlay(theme, PRESSED_ALPHA))),
                    border_radius: RADIUS_MD.into(),
                    border_width: if focused { 1.0 } else { 0.0 },
                    border_color: if focused {
                        accent_color(theme)
                    } else {
                        Color::TRANSPARENT
                    },
                    ..button::Style::new()
                }),
                disabled: Box::new(|_theme| button::Style {
                    background: None,
                    border_radius: RADIUS_MD.into(),
                    border_width: 0.0,
                    border_color: Color::TRANSPARENT,
                    ..button::Style::new()
                }),
            })
            .padding([4, 4])
            .width(Length::Fill)
            .into()
    } else {
        iced_container(header)
            .padding([4, 4])
            .width(Length::Fill)
            .into()
    };

    let mut card_row = iced::widget::row![main]
        .spacing(4)
        .align_y(Alignment::Center);
    if let Some(msg) = on_refresh {
        card_row = card_row.push(icon_button("view-refresh-symbolic", "Refresh status", msg));
    }

    iced_container(card_row)
        .class(theme::Container::Primary)
        .padding([10, 12])
        .width(Length::Fill)
        .into()
}

pub fn info_banner<'a, Message: 'static>(
    title: &'a str,
    description: &'a str,
) -> Element<'a, Message> {
    iced_container(
        iced::widget::row![
            icon::from_name("dialog-information-symbolic").size(16),
            iced::widget::column![
                text::body(title).size(SIZE_BODY),
                text::caption(description).size(SIZE_CAPTION),
            ]
            .spacing(1),
        ]
        .spacing(10)
        .align_y(Alignment::Center),
    )
    .class(theme::Container::Primary)
    .padding([10, 14])
    .width(Length::Fill)
    .into()
}

pub fn list_row<'a, Message: Clone + 'static>(
    icon_name: &'a str,
    label: &'a str,
    message: Message,
) -> Element<'a, Message> {
    button::custom(
        iced::widget::row![
            icon::from_name(icon_name).size(SIZE_ICON),
            text::body(label).size(SIZE_BODY),
            iced::widget::container(iced::widget::row![]).width(Length::Fill),
            icon::from_name("go-next-symbolic").size(14),
        ]
        .spacing(10)
        .align_y(Alignment::Center),
    )
    .on_press(message)
    .class(flat_button_class(10.0))
    .padding([10, 10])
    .width(Length::Fill)
    .into()
}

pub enum Glyph<'a> {
    Named(&'a str),
    Svg(&'static [u8]),
}

pub type MediaGlyph<'a> = Glyph<'a>;

pub fn glyph_icon<'a, Message: 'a>(
    glyph: Glyph<'a>,
    size: u16,
    color: fn(&cosmic::Theme) -> Color,
) -> Element<'a, Message> {
    match glyph {
        Glyph::Named(name) => themed_icon(name, size, color),
        Glyph::Svg(svg) => themed_svg_icon(svg, size, color),
    }
}

pub fn quick_action_btn<'a, Message: Clone + 'static>(
    glyph: Glyph<'a>,
    label: &'a str,
    message: Message,
    is_active: bool,
) -> Element<'a, Message> {
    let icon_color: fn(&cosmic::Theme) -> Color = if is_active { accent_color } else { on_color };
    button::custom(
        iced::widget::column![
            glyph_icon::<Message>(glyph, 22, icon_color),
            text::caption(label)
                .size(SIZE_CAPTION)
                .class(theme::Text::Custom(muted_text_style)),
        ]
        .spacing(6)
        .align_x(Alignment::Center),
    )
    .on_press(message)
    .class(flat_button_class(10.0))
    .padding([8, 0])
    .width(Length::Fill)
    .into()
}

pub fn media_button<'a, Message: Clone + 'static>(
    glyph: MediaGlyph<'a>,
    tooltip_label: &'a str,
    message: Message,
    primary: bool,
) -> Element<'a, Message> {
    let dimension = if primary { 44.0 } else { 40.0 };
    let glyph_size = 20;
    let glyph_color: fn(&cosmic::Theme) -> Color = if primary { on_accent_color } else { on_color };
    let icon = iced_container(glyph_icon::<Message>(glyph, glyph_size, glyph_color))
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(Alignment::Center)
        .align_y(Alignment::Center);
    let btn = button::custom(icon)
        .on_press(message)
        .class(theme::Button::Custom {
            active: Box::new(move |focused, theme| {
                let (background, icon_color, border) = if primary {
                    (
                        Some(Background::Color(accent_color(theme))),
                        on_accent_color(theme),
                        if focused {
                            on_color(theme)
                        } else {
                            Color::TRANSPARENT
                        },
                    )
                } else {
                    (
                        None,
                        on_color(theme),
                        if focused {
                            accent_color(theme)
                        } else {
                            Color::TRANSPARENT
                        },
                    )
                };
                button::Style {
                    background,
                    border_radius: 999.0.into(),
                    border_width: if focused { 1.0 } else { 0.0 },
                    border_color: border,
                    icon_color: Some(icon_color),
                    ..button::Style::new()
                }
            }),
            hovered: Box::new(move |_focused, theme| {
                let (background, icon_color) = if primary {
                    (
                        Some(Background::Color(theme.cosmic().accent.hover.into())),
                        on_accent_color(theme),
                    )
                } else {
                    (Some(Background::Color(tint_color(theme))), on_color(theme))
                };
                button::Style {
                    background,
                    border_radius: 999.0.into(),
                    border_width: 0.0,
                    border_color: Color::TRANSPARENT,
                    icon_color: Some(icon_color),
                    ..button::Style::new()
                }
            }),
            pressed: Box::new(move |_focused, theme| {
                let background: Color = if primary {
                    theme.cosmic().accent.pressed.into()
                } else {
                    on_overlay(theme, PRESSED_ALPHA)
                };
                button::Style {
                    background: Some(Background::Color(background)),
                    border_radius: 999.0.into(),
                    border_width: 0.0,
                    border_color: Color::TRANSPARENT,
                    icon_color: Some(if primary {
                        on_accent_color(theme)
                    } else {
                        on_color(theme)
                    }),
                    ..button::Style::new()
                }
            }),
            disabled: Box::new(move |theme| button::Style {
                background: if primary {
                    Some(Background::Color(on_overlay(theme, 0.12)))
                } else {
                    None
                },
                border_radius: 999.0.into(),
                border_width: 0.0,
                border_color: Color::TRANSPARENT,
                icon_color: Some(on_overlay(theme, 0.4)),
                ..button::Style::new()
            }),
        })
        .padding(0)
        .width(Length::Fixed(dimension))
        .height(Length::Fixed(dimension));

    tooltip(btn, tooltip_label, tooltip::Position::Top).into()
}

pub fn nav_row<'a, Message: Clone + 'static>(
    glyph: Glyph<'a>,
    label: String,
    trailing: String,
    message: Message,
) -> Element<'a, Message> {
    let mut tail = iced::widget::row![].spacing(12).align_y(Alignment::Center);
    if !trailing.is_empty() {
        tail = tail.push(
            text::text(trailing)
                .size(12.0)
                .class(theme::Text::Custom(muted_text_style)),
        );
    }
    tail = tail.push(themed_svg_icon::<Message>(ICON_ARROW_SVG, 16, muted_color));

    button::custom(
        iced::widget::row![
            glyph_icon::<Message>(glyph, 20, on_color),
            text::text(label).size(14.0),
            iced::widget::container(iced::widget::row![]).width(Length::Fill),
            tail,
        ]
        .spacing(12)
        .align_y(Alignment::Center),
    )
    .on_press(message)
    .class(flat_button_class(0.0))
    .padding([12, 0])
    .width(Length::Fill)
    .into()
}

pub fn disclosure_row<'a, Message: Clone + 'static>(
    label: &'a str,
    is_open: bool,
    message: Message,
) -> Element<'a, Message> {
    let chevron: &'static [u8] = if is_open {
        ICON_ARROW_DOWN_SVG
    } else {
        ICON_ARROW_SVG
    };

    button::custom(
        iced::widget::row![
            themed_svg_icon::<Message>(ICON_INFO_SVG, 20, on_color),
            text::text(label).size(14.0),
            iced::widget::container(iced::widget::row![]).width(Length::Fill),
            themed_svg_icon::<Message>(chevron, 16, muted_color),
        ]
        .spacing(12)
        .align_y(Alignment::Center),
    )
    .on_press(message)
    .class(flat_button_class(0.0))
    .padding([12, 0])
    .width(Length::Fill)
    .into()
}

pub fn card_default(theme: &cosmic::Theme) -> iced_container::Style {
    theme::Container::primary(theme.cosmic(), theme.transparent)
}

pub fn card_elevated(theme: &cosmic::Theme) -> iced_container::Style {
    theme::Container::secondary(theme.cosmic(), theme.transparent)
}

pub fn card_sunken(theme: &cosmic::Theme) -> iced_container::Style {
    theme::Container::background(theme.cosmic(), theme.transparent)
}

pub fn section_header<'a, Message: 'static>(title: &'a str) -> Element<'a, Message> {
    iced_container(
        text::caption(title)
            .size(SIZE_CAPTION)
            .class(theme::Text::Custom(muted_text_style)),
    )
    .padding([8, 0, 4, 0])
    .width(Length::Fill)
    .into()
}

pub fn paired_device_row<'a, Message: Clone + 'static>(
    icon_name: &'a str,
    name: &'a str,
    is_reachable: bool,
    is_selected: bool,
    on_select: Option<Message>,
    on_unpair: Option<Message>,
) -> Element<'a, Message> {
    let status_text = if is_reachable { "Connected" } else { "Offline" };
    let dot = iced_container(iced::widget::row![])
        .width(Length::Fixed(6.0))
        .height(Length::Fixed(6.0))
        .style(move |theme: &cosmic::Theme| iced_container::Style {
            background: Some(Background::Color(if is_reachable {
                success_color(theme)
            } else {
                on_overlay(theme, 0.45)
            })),
            border: Border {
                radius: 3.0.into(),
                ..Default::default()
            },
            ..Default::default()
        });

    let mut content = iced::widget::row![
        themed_icon::<Message>(icon_name, 20, on_color),
        iced::widget::column![
            text::text(name).size(14.0),
            iced::widget::row![
                dot,
                text::text(status_text)
                    .size(12.0)
                    .class(theme::Text::Custom(muted_text_style)),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        ]
        .spacing(2)
        .width(Length::Fill),
    ]
    .spacing(12)
    .align_y(Alignment::Center);

    if is_selected {
        content = content.push(themed_icon::<Message>(
            "object-select-symbolic",
            16,
            accent_color,
        ));
    }

    let row: Element<Message> = if let Some(msg) = on_select {
        button::custom(content)
            .on_press(msg)
            .class(flat_button_class(10.0))
            .padding([8, 8])
            .width(Length::Fill)
            .into()
    } else {
        iced_container(content)
            .padding([8, 8])
            .width(Length::Fill)
            .into()
    };

    if let Some(unpair) = on_unpair {
        let mut line = iced::widget::row![row]
            .spacing(0)
            .align_y(Alignment::Center);
        line = line.push(
            button::custom(themed_icon::<Message>(
                "user-trash-symbolic",
                16,
                destructive_color,
            ))
            .on_press(unpair)
            .class(flat_button_class(10.0))
            .padding([8, 8]),
        );
        line.into()
    } else {
        row
    }
}
