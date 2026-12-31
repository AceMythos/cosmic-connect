use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;
use std::time::{Duration, Instant};

use ashpd::desktop::file_chooser::SelectedFiles;
use cosmic::app::Core;
use cosmic::cctk::sctk::shell::wlr_layer::{Anchor, KeyboardInteractivity, Layer};
use cosmic::cosmic_config::{Config as CosmicConfig, ConfigGet, ConfigSet};
use cosmic::iced::animation::{Animation, Easing};
use cosmic::iced::core::text::{Ellipsize, EllipsizeHeightLimit, LineHeight, Wrapping};
use cosmic::iced::core::Alignment;
use cosmic::iced::platform_specific::runtime::wayland::layer_surface::{
    IcedMargin, IcedOutput, SctkLayerSurfaceSettings,
};
use cosmic::iced::platform_specific::shell::commands::popup::destroy_popup;
use cosmic::iced::runtime::platform_specific::wayland::layer_surface::Action as LayerSurfaceAction;
use cosmic::iced::runtime::platform_specific::wayland::{Action as WaylandAction, CornerRadius};
use cosmic::iced::runtime::platform_specific::Action as PlatformAction;
use cosmic::iced::time;
use cosmic::iced::widget::Stack;
use cosmic::iced::window::Id;
use cosmic::iced::{
    Background, Border, Color, Length, Limits, Rectangle, Subscription,
};
use cosmic::surface;
use cosmic::theme;
use cosmic::widget::container as iced_container;
use cosmic::widget::text_input;
use cosmic::widget::{
    button, column, container, icon, progress_bar, row, scrollable, settings, slider, text,
    toggler, tooltip,
};
use cosmic::{Action, Element, Task};
use cosmic::Application as _;
use crate::uploads::{self, Source, State as UploadState, Upload};

use crate::widgets::{
    accent_button_class, accent_color, album_cover, destructive_color, flat_button_class,
    glyph_icon, hairline, line_color, muted_color, muted_text_style,
    on_accent_color, on_color, on_overlay, outline_button_class, phone_icon, seek_slider_class,
    share_input_class, success_color, tab_button_class, themed_icon, themed_svg_icon,
    Glyph, ICON_CAMERA_SVG, ICON_CHAT_SVG, ICON_CLIP_SVG, ICON_FILE_SVG,
    ICON_FOLDER_SVG, ICON_LINK_SVG, ICON_MAIL_SVG, ICON_MUSIC_SVG, ICON_PING_SVG, ICON_RING_SVG,
    ICON_SEND_SVG, ICON_TEXT_SVG, MEDIA_NEXT_SVG, MEDIA_PAUSE_SVG, MEDIA_PLAY_SVG, MEDIA_PREV_SVG,
    RADIUS_LG, RADIUS_MD,
    SIZE_BODY, SIZE_CAPTION,
};
use cosmic::font;
use futures_util::stream::unfold;
use futures_util::StreamExt;
use zbus::{MatchRule, MessageStream};

use crate::backend::KdeConnectBackend;
use crate::island::{FeedAction, FeedActionKind, FeedActivity, FeedKind};
use crate::model::{
    ActionType, ConnectivityInfo, Device, DeviceType, Notification, PlayerInfo, ReceivedFile,
};

const ID: &str = "io.github.acemythos.Connect";
const POLL_INTERVAL: Duration = Duration::from_secs(5);
const RECONCILE: Duration = Duration::from_secs(30);
const MAX_RECEIVED_HISTORY: usize = 50;
const STATUS_TIMEOUT: Duration = Duration::from_secs(6);
const DISCOVERY_INTERVAL_OPEN: Duration = Duration::from_secs(30);
const DISCOVERY_INTERVAL_CLOSED: Duration = Duration::from_secs(120);
const CONFIG_VERSION: u64 = 1;
const COMPACT_PANEL_KEY: &str = "compact_panel";
const FLOATING_ISLAND_KEY: &str = "floating_island";
const PANEL_BOLT_SVG: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path d="M10 1 2 9.5h4.5L6 15l8-8.5H9.5L10 1Z" fill="white"/></svg>"#;

const ISLAND_CANVAS_WIDTH: u32 = 520;
const ISLAND_CANVAS_HEIGHT: u32 = 208;
const ISLAND_TOP_OFFSET: f32 = 8.0;
const ISLAND_PEEK_WIDTH: f32 = 304.0;
const ISLAND_PEEK_HEIGHT: f32 = 46.0;
const ISLAND_PEEK_RADIUS: f32 = 23.0;
const ISLAND_EXPANDED_WIDTH: f32 = 428.0;
const ISLAND_EXPANDED_HEIGHT: f32 = 158.0;
const ISLAND_EXPANDED_RADIUS: f32 = 30.0;
const ISLAND_MORPH_DURATION: Duration = Duration::from_millis(420);
const ISLAND_COLLAPSE_MORPH_DURATION: Duration = Duration::from_millis(280);
const ISLAND_HOVER_EXPAND_DELAY: Duration = Duration::from_millis(420);
const ISLAND_HOVER_COLLAPSE_DELAY: Duration = Duration::from_millis(450);
const ISLAND_EQ_INTERVAL: Duration = Duration::from_millis(90);
const ISLAND_RECONCILE_INTERVAL: Duration = Duration::from_millis(250);
const PLAYER_REFRESH_INTERVAL: Duration = Duration::from_secs(1);
const TRANSFER_DONE_HOLD: Duration = Duration::from_secs(4);
const TRANSFER_FAIL_HOLD: Duration = Duration::from_secs(6);
const MEDIA_PAUSE_HOLD: Duration = Duration::from_secs(3);
const HELPER_IDLE_GRACE: Duration = Duration::from_secs(8);
const HELPER_HIDDEN_EXIT: Duration = Duration::from_secs(5);
const ISLAND_NOTIFICATION_HOLD: Duration = Duration::from_secs(6);
const ISLAND_NOTIFICATION_QUEUE_MAX: usize = 3;
const ISLAND_NOTIFICATION_ACTION_MAX: usize = 3;


#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PopupView {
    #[default]
    Home,
    Alerts,
    Device,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ShareKind {
    #[default]
    Text,
    Url,
    File,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum IslandZone {
    #[default]
    Hidden,
    Peek,
    Expanded,
}

struct TransferFailure {
    file_name: String,
    device_id: String,
    error: String,
    at: Instant,
}

struct IslandNotification {
    activity: FeedActivity,
    expires_at: Option<Instant>,
}

struct IslandCard<'a> {
    kind: FeedKind,
    accent: Color,
    badge: String,
    title: String,
    subtitle: String,
    detail: Option<String>,
    art: Option<&'a str>,
    art_icon: &'a str,
    progress: Option<f32>,
    progress_text: Option<String>,
    device_id: String,
    device_name: String,
    position_ms: Option<i64>,
    length_ms: Option<i64>,
    can_seek: bool,
    compact: Option<String>,
    actions: Vec<Element<'a, Action<Message>>>,
    lock_expanded: bool,
}

#[derive(Default)]
struct DeviceDraft {
    uploads: VecDeque<Upload>,
    dropped: Vec<Source>,
    last_call: Option<(Instant, String)>,
    share_text: String,
    share_url: String,
    status: Option<String>,
    status_error: bool,
    status_at: Option<Instant>,
    notifications: Vec<Notification>,
    snapshot: Option<Instant>,
    synced: Option<Instant>,
    pending: HashMap<String, Instant>,
    connectivity_request: Option<Instant>,
    connectivity_at: Option<Instant>,
    player_request: Option<Instant>,
    player_dirty: bool,
    selected_notification: Option<String>,
    notify_reply_text: String,
    player: Option<PlayerInfo>,
    player_updated_at: Option<Instant>,
    player_last_active: Option<Instant>,
    connectivity: Option<ConnectivityInfo>,
    seek_preview: Option<i64>,
    composer_mode: ShareKind,
}

impl DeviceDraft {
    fn position(&self, player: &PlayerInfo, now: Instant) -> i64 {
        let elapsed = if player.is_playing {
            self.player_updated_at.map_or(0, |at| now.saturating_duration_since(at).as_millis() as i64)
        } else { 0 };
        player.position.saturating_add(elapsed).clamp(0, player.length.max(0))
    }

    fn invalidate(&mut self) {
        self.synced = None;
        self.snapshot = None;
        self.pending.clear();
        self.connectivity_request = None;
        self.connectivity_at = None;
        self.player_request = None;
        self.player_updated_at = None;
        self.player_dirty = true;
    }

    fn disconnected(&mut self) {
        self.invalidate();
        self.player = None;
        self.connectivity = None;
        for job in &mut self.uploads {
            if matches!(job.state, UploadState::Queued | UploadState::Sending(_)) {
                job.state = UploadState::Unconfirmed;
            }
        }
    }

    fn reconcile_selection(&mut self) {
        if self.selected_notification.as_ref().is_some_and(|id|
            !self.notifications.iter().any(|n| &n.internal_id == id)) {
            self.selected_notification = None;
            self.notify_reply_text.clear();
        }
    }
}

#[derive(Default)]
pub struct CosmicConnect {
    next_upload: u64,
    clipboard_preview: bool,
    core: Core,
    popup: Option<Id>,
    devices: Vec<Device>,
    drafts: HashMap<String, DeviceDraft>,
    error: Option<String>,
    backend: Option<Arc<KdeConnectBackend>>,
    is_discovering: bool,
    auto_discovering: bool,
    discovery: crate::recovery::Discovery,
    selected_device_id: Option<String>,
    popup_view: PopupView,
    device_list_open: bool,
    pending_unpair: Option<String>,
    unpair_error: Option<(String, String)>,
    advanced_device: Option<String>,
    received_files: HashMap<String, Vec<ReceivedFile>>,
    active_notifs: HashMap<String, u32>,
    last_notif_pct: HashMap<String, i32>,
    pending_notif_requests: HashSet<String>,
    deferred_notifs: HashMap<String, (String, String, String)>,
    notified_pair_ids: HashSet<String>,
    pairing_notifs: HashMap<u32, String>,
    phone_toasts: HashMap<String, u32>,
    toast_requests: HashMap<String, Instant>,
    last_sync: Option<Instant>,
    compact_panel: bool,
    panel_bolt_dimmed: bool,
    island_enabled: bool,
    desktop_live_alerts: Option<bool>,
    island_notification: Option<IslandNotification>,
    island_notification_queue: VecDeque<FeedActivity>,
    island: Option<Id>,
    island_expanded: bool,
    island_pinned: bool,
    island_hovered: bool,
    island_hover_at: Option<Instant>,
    island_unhover_at: Option<Instant>,
    island_morph: Option<Animation<f32>>,
    island_eq_phase: f32,
    island_seek_preview: Option<i64>,
    island_seek_dragging: bool,
    island_seek_preview_at: Option<Instant>,
    island_hidden_key: Option<String>,
    island_zone: IslandZone,
    island_helper: Option<std::process::Child>,
    feed_activity: Option<FeedActivity>,
    feed_key: Option<String>,
    last_feed_line: Option<String>,
    helper_idle_since: Option<Instant>,
    helper_feed_seq: u64,
    pairing_requests: HashSet<String>,
    transfer_failures: HashMap<String, TransferFailure>,
    daemon_owner: String,
    polling: bool,
    repoll: bool,
    panel_hosted: bool,
    helper_mode: bool,
}

#[derive(Clone, Debug)]
pub enum Message {
    TogglePopup,
    RefreshDevices,
    PopupClosed(Id),
    HelperWindowOpened(Id),
    BackendReady(Arc<KdeConnectBackend>),
    Poll,
    Resumed,
    NetworkReady,
    SetClipboardPreview(bool),
    Call(String, String, String),
    OpenSms(String),
    Screenshot(String),
    ReviewFiles(String, Result<Vec<String>, String>),
    ConfirmFiles(String, bool),
    RetryUpload(String, String),
    UploadStatus(String, String, u64, u64, String),
    ConnectivityChanged(String),
    PollFailed(String),
    DevicesUpdated(Vec<Device>, Vec<String>, bool, String),
    BackendError(String),
    PerformAction(String, ActionType),
    ActionFinished(String, ActionType, Result<String, String>),
    ShareTextChanged(String, String),
    ShareUrlChanged(String, String),
    ChooseFile(String),
    ChooseFolder(String),
    FileChooserFinished(String, Result<ActionType, String>),
    DiscoverDevices,
    RefreshNotifications(String),
    NotificationsLoaded(String, Instant, Option<Vec<Notification>>),
    SelectNotification(String, String),
    NotifyReplyChanged(String, String),
    SendNotifyReply(String, String),
    DismissNotification(String, String),
    DismissAllNotifications(String),
    PhoneNotificationChanged(String, String),
    PhoneNotificationRemoved(String, String),
    PhoneNotificationsCleared(String),
    PhoneNotificationFetched(String, String, Instant, Option<Notification>),
    PhoneToastShown(String, Instant, Result<u32, String>),
    RefreshPlayer(String),
    PlayerInfoUpdated(String, Option<PlayerInfo>),
    PlayerResult(String, Instant, Option<PlayerInfo>),
    MediaAction(String, String),
    SeekPreview(String, i64),
    SeekCommit(String),
    SelectPlayer(String, String),
    SelectDevice(String),
    RequestUnpair(String),
    CancelUnpair,
    ConfirmUnpair,
    ToggleAdvanced(String),
    ToggleDeviceList,
    IslandReconcile,
    IslandToggleExpand,
    IslandCollapse,
    IslandDismiss,
    IslandHoverEnter,
    IslandHoverExit,
    IslandCursorLeft(Id),
    IslandExpandIfHovered,
    IslandCollapseIfIdle,
    IslandSeekPreview(String, i64),
    IslandSeekCommit(String),
    IslandFrame,
    IslandEqTick,
    IslandFeedAction(FeedActionKind),
    HelperFeedPoll,
    HelperExitCheck,
    PlayerTick,
    SetCompactPanel(bool),
    SetIslandEnabled(bool),
    SetPopupView(PopupView),
    SelectShareKind(String, ShareKind),
    SendShareText(String),
    SendShareUrl(String),
    OpenReceivedFile(String, String),
    FileOpenFinished(String, Result<(), String>),
    ConnectivityUpdated(String, Instant, Option<ConnectivityInfo>),
    Tick,
    BoltBlink,
    FileReceived(String, String),
    ClipboardReceived(String, String),
    PingReceived(String),
    TransferStarted(String, String, String, u64),
    TransferProgress(String, String, u64, u64, i32),
    TransferFinished(String, String, String),
    TransferFailed(String, String, i32, String),
    NotifCreated(String, u32),
    NotifAction(u32, String),
    ReceivedFilesViewed(String),
    NoOp,
}

fn signal_bars(strength: i32) -> &'static str {
    match strength.clamp(0, 4) {
        0 => "○○○○",
        1 => "●○○○",
        2 => "●●○○",
        3 => "●●●○",
        _ => "●●●●",
    }
}

fn truncate_text(text: &str, max_chars: usize) -> String {
    let mut chars = text.chars();
    let mut out: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        out.push('…');
    }
    out
}

fn format_ms(ms: i64) -> String {
    let total_seconds = (ms.max(0) / 1000) as u64;
    let minutes = total_seconds / 60;
    let seconds = total_seconds % 60;
    if minutes >= 60 {
        format!("{}:{:02}:{:02}", minutes / 60, minutes % 60, seconds)
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

fn is_quiet_action(action: &ActionType) -> bool {
    matches!(
        action,
        ActionType::MediaAction(_)
            | ActionType::Seek(_)
            | ActionType::SelectPlayer(_)
            | ActionType::DismissNotification(_)
            | ActionType::ReplyToNotification(..)
            | ActionType::BrowseFiles
    )
}

fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    let value = bytes as f64;
    if value >= GB {
        format!("{:.1} GB", value / GB)
    } else if value >= MB {
        format!("{:.1} MB", value / MB)
    } else if value >= KB {
        format!("{:.1} KB", value / KB)
    } else {
        format!("{bytes} B")
    }
}

fn is_valid_url(value: &str) -> bool {
    let value = value.trim();
    let rest = value
        .strip_prefix("https://")
        .or_else(|| value.strip_prefix("http://"));
    let Some(rest) = rest else {
        return false;
    };
    let host = rest.split('/').next().unwrap_or("");
    !host.is_empty() && !host.contains(' ')
}

fn next_player(player: &PlayerInfo) -> Option<String> {
    if player.player_list.len() < 2 {
        return None;
    }
    let index = player
        .player_list
        .iter()
        .position(|name| name == &player.player)
        .unwrap_or(0);
    player
        .player_list
        .get((index + 1) % player.player_list.len())
        .cloned()
}

fn notification_initial(notif: &Notification) -> String {
    notif
        .app_name
        .chars()
        .next()
        .or_else(|| notif.title.chars().next())
        .unwrap_or('?')
        .to_uppercase()
        .to_string()
}

fn is_usb_status(notif: &Notification) -> bool {
    let app = notif.app_name.trim();
    (app.eq_ignore_ascii_case("System UI") || app.eq_ignore_ascii_case("Android System"))
        && [&notif.title, &notif.text, &notif.ticker].iter().any(|field| {
            let text = field.trim().to_ascii_lowercase();
            text.starts_with("usb debugging enabled") || text.starts_with("charging this device via usb")
        })
}

fn is_android_hotspot_status(notif: &Notification) -> bool {
    notif.ongoing
        && notif.app_name.trim().eq_ignore_ascii_case("Android System")
        && [
            notif.title.as_str(),
            notif.text.as_str(),
            notif.ticker.as_str(),
        ]
        .iter()
        .any(|field| field.to_ascii_lowercase().contains("mobile data hotspot"))
}

/// True when a phone notification is just the now-playing card for the player
/// that the MPRIS feed is already showing. Those must not take the island: the
/// notification is ongoing, so it would never expire and would outrank the real
/// media card forever. The notification still appears in the popup list.
fn is_media_notification(notif: &Notification, player: Option<&PlayerInfo>) -> bool {
    let Some(player) = player else {
        return false;
    };
    if !notif.ongoing || player.title.trim().is_empty() {
        return false;
    }
    let app = notif.app_name.trim();
    let player_name = player.player.trim();
    !app.is_empty() && !player_name.is_empty() && app.eq_ignore_ascii_case(player_name)
}

/// True when the notifications daemon will surface this phone notification
/// as an actionable Live Alert, so Connect must not also show its own banner.
/// Mirrors the daemon's KDE notification filter: not silent, a reply id or a
/// non-empty action (not ongoing), and some title or text.
fn is_live_alert_notification(notif: &Notification) -> bool {
    if notif.silent {
        return false;
    }
    let has_reply = !notif.reply_id.trim().is_empty();
    let has_action = !notif.internal_id.is_empty()
        && notif.actions.iter().any(|action| !action.trim().is_empty());
    (has_reply || (has_action && !notif.ongoing))
        && (!notif.title.trim().is_empty() || !notif.text.trim().is_empty())
}

/// Android media notifications expose the full MediaSession action list with
/// accessibility-length labels. Shorten the ones we know so the 428 px island
/// card stays readable; unknown actions pass through untouched.
fn short_island_action_label(action: &str) -> &str {
    match action {
        "Rewind to previous item" => "Prev",
        "Forward to next item" => "Next",
        "Repeat mode off" | "Repeat mode on" => "Repeat",
        "Shuffle on" | "Shuffle off" => "Shuffle",
        other => other,
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum HeroTone {
    Accent,
    Warning,
    Success,
}

fn tone_color(theme: &cosmic::Theme, tone: HeroTone) -> Color {
    match tone {
        HeroTone::Accent => crate::widgets::accent_color(theme),
        HeroTone::Warning => theme.cosmic().warning_color().into(),
        HeroTone::Success => theme.cosmic().success_color().into(),
    }
}

fn tone_chip_style(theme: &cosmic::Theme, tone: HeroTone) -> iced_container::Style {
    let color = tone_color(theme, tone);
    iced_container::Style {
        background: Some(Background::Color(Color::from_rgba(
            color.r, color.g, color.b, 0.14,
        ))),
        border: Border {
            radius: RADIUS_MD.into(),
            width: 1.0,
            color: Color::from_rgba(color.r, color.g, color.b, 0.24),
        },
        ..Default::default()
    }
}

fn tone_icon_chip<'a>(icon_name: &'a str, tone: HeroTone) -> Element<'a, Message> {
    container(icon::from_name(icon_name).size(20))
        .style(move |theme| tone_chip_style(theme, tone))
        .padding([6, 6])
        .into()
}

fn tone_badge<'a>(label: &'a str, tone: HeroTone) -> Element<'a, Message> {
    container(text::caption(label).size(10))
        .style(move |theme| {
            let color = tone_color(theme, tone);
            iced_container::Style {
                background: Some(Background::Color(Color::from_rgba(
                    color.r, color.g, color.b, 0.14,
                ))),
                border: Border {
                    radius: 999.0.into(),
                    width: 1.0,
                    color: Color::from_rgba(color.r, color.g, color.b, 0.24),
                },
                text_color: Some(color),
                ..Default::default()
            }
        })
        .padding([2, 6])
        .into()
}

fn metric_chip<'a>(icon_name: &'a str, label: String) -> Element<'a, Message> {
    row![
        icon::from_name(icon_name).size(14),
        text::caption(label).size(SIZE_CAPTION),
    ]
    .spacing(4)
    .align_y(Alignment::Center)
    .into()
}

fn empty_state<'a>(icon_name: &'a str, title: &'a str, caption: &'a str) -> Element<'a, Message> {
    container(
        column![
            container(icon::from_name(icon_name).size(28))
                .style(|theme| tone_chip_style(theme, HeroTone::Accent))
                .padding([10, 10]),
            text::text(title).size(15.0).font(font::semibold()),
            text::text(caption)
                .size(12.0)
                .class(theme::Text::Custom(muted_text_style)),
        ]
        .spacing(8)
        .align_x(Alignment::Center),
    )
    .padding(24)
    .width(Length::Fill)
    .into()
}

fn popup_section<'a>(content: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    column![
        hairline::<Message>(),
        container(content.into())
            .padding([16, 0])
            .width(Length::Fill),
    ]
    .spacing(0)
    .into()
}

fn popup_status_dot(active: bool) -> Element<'static, Message> {
    container(row![])
        .width(Length::Fixed(6.0))
        .height(Length::Fixed(6.0))
        .style(move |theme: &cosmic::Theme| iced_container::Style {
            background: Some(Background::Color(if active {
                success_color(theme)
            } else {
                on_overlay(theme, 0.45)
            })),
            border: Border {
                radius: 3.0.into(),
                ..Default::default()
            },
            ..Default::default()
        })
        .into()
}

fn send_tab<'a>(
    icon_svg: &'static [u8],
    label: &'a str,
    active: bool,
    message: Message,
) -> Element<'a, Message> {
    let icon_color: fn(&cosmic::Theme) -> Color = if active { on_color } else { muted_color };
    let label_style = if active {
        theme::Text::Default
    } else {
        theme::Text::Custom(muted_text_style)
    };
    button::custom(
        column![
            container(
                row![
                    themed_svg_icon::<Message>(icon_svg, 15, icon_color),
                    text::text(label).size(13.0).class(label_style),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .padding([8, 11]),
            container(row![])
                .width(Length::Fill)
                .height(Length::Fixed(2.0))
                .style(move |theme: &cosmic::Theme| iced_container::Style {
                    background: Some(Background::Color(if active {
                        accent_color(theme)
                    } else {
                        Color::TRANSPARENT
                    })),
                    ..Default::default()
                }),
        ]
        .spacing(0)
        .align_x(Alignment::Center),
    )
    .on_press(message)
    .class(tab_button_class(active))
    .padding(0)
    .into()
}

fn composer_input<'a>(
    placeholder: &'a str,
    value: &'a str,
    on_input: impl Fn(String) -> Message + 'a,
) -> Element<'a, Message> {
    text_input::text_input(placeholder, value)
        .on_input(on_input)
        .style(share_input_class())
        .size(14.0)
        .line_height(LineHeight::Absolute(18.0.into()))
        .padding([12, 12])
        .width(Length::Fill)
        .into()
}

fn composer_send_button<'a>(message: Message) -> Element<'a, Message> {
    let icon = iced_container(themed_svg_icon::<Message>(
        ICON_SEND_SVG,
        20,
        on_accent_color,
    ))
    .width(Length::Fill)
    .height(Length::Fill)
    .align_x(Alignment::Center)
    .align_y(Alignment::Center);
    button::custom(icon)
        .on_press(message)
        .class(accent_button_class(RADIUS_LG))
        .padding(0)
        .width(Length::Fixed(42.0))
        .height(Length::Fixed(42.0))
        .into()
}

fn composer_choice_button<'a>(
    glyph: Glyph<'a>,
    label: &'a str,
    message: Message,
) -> Element<'a, Message> {
    let content = iced_container(
        row![
            glyph_icon::<Message>(glyph, 20, on_color),
            text::text(label).size(13.0),
        ]
        .spacing(7)
        .align_y(Alignment::Center),
    )
    .padding([0, 12])
    .width(Length::Fill)
    .height(Length::Fill)
    .align_x(Alignment::Center)
    .align_y(Alignment::Center);
    button::custom(content)
        .on_press(message)
        .class(outline_button_class(12.0))
        .padding(0)
        .height(Length::Fixed(42.0))
        .width(Length::Fill)
        .into()
}

fn load_compact_panel() -> bool {
    match CosmicConfig::new(ID, CONFIG_VERSION) {
        Ok(config) => match config.get::<bool>(COMPACT_PANEL_KEY) {
            Ok(enabled) => enabled,
            Err(error) => {
                if error.is_err() {
                    log::warn!("Failed to load compact panel setting: {error}");
                }
                false
            }
        },
        Err(error) => {
            if error.is_err() {
                log::warn!("Failed to open applet config: {error}");
            }
            false
        }
    }
}

fn save_compact_panel(enabled: bool) {
    match CosmicConfig::new(ID, CONFIG_VERSION) {
        Ok(config) => match config.set(COMPACT_PANEL_KEY, enabled) {
            Ok(()) => log::info!(
                "Panel display set to {}",
                if enabled { "compact" } else { "detailed" }
            ),
            Err(error) => log::warn!("Failed to save compact panel setting: {error}"),
        },
        Err(error) => log::warn!("Failed to open applet config: {error}"),
    }
}

fn load_island_enabled() -> bool {
    match CosmicConfig::new(ID, CONFIG_VERSION) {
        Ok(config) => match config.get::<bool>(FLOATING_ISLAND_KEY) {
            Ok(enabled) => enabled,
            Err(error) => {
                if error.is_err() {
                    log::warn!("Failed to load floating island setting: {error}");
                }
                true
            }
        },
        Err(error) => {
            if error.is_err() {
                log::warn!("Failed to open applet config: {error}");
            }
            true
        }
    }
}

fn save_island_enabled(enabled: bool) {
    match CosmicConfig::new(ID, CONFIG_VERSION) {
        Ok(config) => match config.set(FLOATING_ISLAND_KEY, enabled) {
            Ok(()) => log::info!(
                "Floating island set to {}",
                if enabled { "on" } else { "off" }
            ),
            Err(error) => log::warn!("Failed to save floating island setting: {error}"),
        },
        Err(error) => log::warn!("Failed to open applet config: {error}"),
    }
}

fn parse_device_signal_path(path: &str) -> Option<(&str, &str)> {
    let rest = path.strip_prefix("/modules/kdeconnect/devices/")?;
    let (device_id, plugin) = rest.split_once('/')?;
    if device_id.is_empty() || plugin.is_empty() || plugin.contains('/') {
        return None;
    }
    Some((device_id, plugin))
}

fn phone_toast_key(device_id: &str, public_id: &str) -> String {
    format!("{device_id}\u{0}{public_id}")
}

fn island_notification_key(device_id: &str, public_id: &str) -> String {
    format!("notification:{device_id}:{public_id}")
}

/// Identity used to keep a locally dismissed feed off the island. Media keeps a
/// stable feed key so a track change does not collapse an open card, so its
/// identity also carries the track title: dismissing music hides it until the
/// next track starts.
fn island_hide_key(activity: &FeedActivity) -> String {
    if activity.kind == FeedKind::Media {
        format!("{}|{}", activity.key, activity.title)
    } else {
        activity.key.clone()
    }
}

fn battery_plug_label(plugged: i32) -> &'static str {
    match plugged {
        1 => "AC",
        2 => "USB",
        4 => "Wireless",
        8 => "Dock",
        _ => "External power",
    }
}

fn battery_health_label(health: i32) -> &'static str {
    match health {
        2 => "Good",
        3 => "Overheat",
        4 => "Dead",
        5 => "Over-voltage",
        6 => "Unspecified failure",
        7 => "Cold",
        _ => "Unknown health",
    }
}

fn battery_telemetry(battery: &crate::model::BatteryInfo) -> Option<String> {
    let mut details = Vec::new();
    if let Some(temperature) = battery.temperature {
        details.push(format!("{temperature:.1} °C"));
    }
    if let Some(plugged) = battery.plugged {
        details.push(battery_plug_label(plugged).to_string());
    }
    if let Some(health) = battery.health {
        details.push(battery_health_label(health).to_string());
    }
    if let Some(technology) = battery.technology.as_deref() {
        details.push(technology.to_string());
    }
    if let Some(cycle_count) = battery.cycle_count {
        details.push(format!("{cycle_count} cycles"));
    }
    (!details.is_empty()).then(|| details.join(" · "))
}

fn island_notification_feed(device_id: &str, notif: &Notification) -> FeedActivity {
    let app = notif.app_name.trim();
    let title = notif.title.trim();
    let body = notif.text.trim();
    let ticker = notif.ticker.trim();

    let summary = if app.is_empty() {
        "Phone".to_string()
    } else {
        app.to_string()
    };
    let subtitle = if !title.is_empty() {
        title.to_string()
    } else if !body.is_empty() {
        truncate_text(body, 80)
    } else if !ticker.is_empty() {
        truncate_text(ticker, 80)
    } else {
        "New notification".to_string()
    };
    let detail = if !title.is_empty() && !body.is_empty() {
        Some(truncate_text(body, 160))
    } else if !ticker.is_empty() && ticker != subtitle {
        Some(truncate_text(ticker, 160))
    } else {
        None
    };
    let art = if notif.has_icon && !notif.icon_path.trim().is_empty() {
        Some(notif.icon_path.clone())
    } else {
        None
    };
    let mut actions: Vec<FeedAction> = notif
        .actions
        .iter()
        .map(|action| action.trim())
        .filter(|action| !action.is_empty() && !notif.internal_id.is_empty())
        .take(ISLAND_NOTIFICATION_ACTION_MAX)
        .map(|action| FeedAction {
            label: short_island_action_label(action).to_string(),
            icon: String::new(),
            action: FeedActionKind::NotificationAction {
                internal_id: notif.internal_id.clone(),
                action: action.to_string(),
            },
            as_text: true,
        })
        .collect();
    if notif.dismissable {
        actions.push(FeedAction {
            label: "Dismiss".to_string(),
            icon: "window-close-symbolic".to_string(),
            action: FeedActionKind::DismissNotification(notif.internal_id.clone()),
            as_text: true,
        });
    }

    FeedActivity {
        key: island_notification_key(device_id, &notif.id),
        kind: FeedKind::Notification,
        device_id: device_id.to_string(),
        title: summary,
        subtitle,
        detail,
        art,
        icon: "mail-unread-symbolic".to_string(),
        badge: "PHONE".to_string(),
        accent: [0.72, 0.58, 1.0],
        progress: None,
        progress_text: None,
        position_ms: None,
        length_ms: None,
        can_seek: false,
        device_name: String::new(),
        compact: None,
        primary: None,
        actions,
        expand: false,
        expires_at_ms: (!notif.ongoing)
            .then_some(crate::island::unix_ms() + ISLAND_NOTIFICATION_HOLD.as_millis() as u64),
    }
}

impl CosmicConnect {
    fn drop_zone<'a>(&'a self, child: Element<'a, Message>) -> Element<'a, Message> {
        use cosmic::iced::clipboard::dnd::DndAction;
        let Some(device) = self.selected_device().filter(|d| d.is_paired && d.is_reachable && d.has_plugin("kdeconnect_share"))
        else { return child };
        let id = device.id.clone();
        cosmic::widget::dnd_destination(child, vec!["text/uri-list".into()])
            .action(DndAction::Copy)
            .preferred_action(DndAction::Copy)
            .on_finish(move |_, bytes, _, _, _| Message::ReviewFiles(id.clone(), uploads::dropped(&bytes)))
            .into()
    }

    fn queue_files(&mut self, id: String, sources: Vec<Source>) -> Task<Action<Message>> {
        let Some(backend) = self.backend.clone().filter(|_| self.devices.iter().any(|d|
            d.id == id && d.is_reachable && d.is_paired && d.has_plugin("kdeconnect_share"))) else {
            self.set_status(&id, "Phone unavailable", true);
            return Task::none();
        };
        if sources.is_empty() || sources.iter().any(|s| Source::local(&s.uri).as_ref().ok() != Some(s)) {
            self.set_status(&id, "File changed or missing. Choose files again.", true);
            return Task::none();
        }
        let mut tasks = Vec::new();
        for source in sources {
            self.next_upload += 1;
            let token = format!("{}-{}-{}", std::process::id(), crate::island::unix_ms(), self.next_upload);
            let uri = source.uri.clone();
            let history = &mut self.draft_mut(&id).uploads;
            history.push_front(Upload { id: token.clone(), source, state: UploadState::Queued });
            if history.len() > 50 {
                if let Some(i) = history.iter().rposition(|u| matches!(u.state, UploadState::Sent | UploadState::Failed | UploadState::Unconfirmed)) {
                    history.remove(i);
                }
            }
            let backend = backend.clone();
            let target = id.clone();
            tasks.push(Task::perform(async move {
                let state = match backend.share_tracked(&target, &uri, &token).await {
                    Ok(true) => return Message::NoOp,
                    Ok(false) => "unconfirmed",
                    Err(e) => {
                        log::warn!("Upload request failed: {e}");
                        "unconfirmed"
                    }
                };
                Message::UploadStatus(target, token, 0, 0, state.into())
            }, |m| m).map(cosmic::Action::App));
        }
        self.set_status(&id, "Queued. See Device details for transfer history.", false);
        Task::batch(tasks)
    }

    fn sync_selected(&mut self) -> Task<Action<Message>> {
        let Some(device) = self.selected_device().filter(|d| d.is_reachable && d.is_paired).cloned()
        else { return Task::none() };
        let Some(backend) = self.backend.clone() else { return Task::none() };
        let id = device.id.clone();
        let draft = self.draft_mut(&id);
        let refresh_notifications = device.has_plugin("kdeconnect_notifications")
            && draft.snapshot.is_none() && draft.pending.is_empty()
            && draft.synced.is_none_or(|at| at.elapsed() >= RECONCILE);
        let mut tasks = Vec::new();
        if device.has_plugin("kdeconnect_connectivity_report")
            && draft.connectivity_request.is_none()
            && draft.connectivity_at.is_none_or(|at| at.elapsed() >= RECONCILE) {
            let at = Instant::now();
            draft.connectivity_request = Some(at);
            let did = id.clone();
            let target = id.clone();
            tasks.push(Task::perform(
                async move { backend.connectivity_info(&did).await },
                move |c| Message::ConnectivityUpdated(target, at, c),
            ).map(cosmic::Action::App));
        }
        if refresh_notifications {
            tasks.push(self.update(Message::RefreshNotifications(id)));
        }
        tasks.push(self.update(Message::PlayerTick));
        Task::batch(tasks)
    }

    fn draft_mut(&mut self, device_id: &str) -> &mut DeviceDraft {
        self.drafts.entry(device_id.to_string()).or_default()
    }

    fn set_status(&mut self, device_id: &str, text: impl Into<String>, is_error: bool) {
        let draft = self.draft_mut(device_id);
        draft.status = Some(text.into());
        draft.status_error = is_error;
        draft.status_at = Some(Instant::now());
    }

    fn mark_files_read(&mut self, device_id: &str) {
        if let Some(files) = self.received_files.get_mut(device_id) {
            for file in files.iter_mut() {
                file.unread = false;
            }
        }
    }

    fn popup_parent_id(&self) -> Option<Id> {
        self.core.main_window_id()
    }

    fn panel_preview(&self) -> String {
        if self.backend.is_none() {
            return "Connecting…".into();
        }
        if let Some(device) = self.selected_device() {
            let net = self
                .drafts
                .get(&device.id)
                .and_then(|d| d.connectivity.as_ref());
            if device.is_reachable {
                if let Some(bat) = &device.battery {
                    let charge_label = format!("{}%", bat.charge);
                    if let Some(conn) = net {
                        format!(
                            "{} - ({}) {}",
                            device.name,
                            charge_label,
                            signal_bars(conn.signal_strength)
                        )
                    } else {
                        format!("{} - ({})", device.name, charge_label)
                    }
                } else if let Some(conn) = net {
                    format!(
                        "{} - {} - Connected",
                        device.name,
                        signal_bars(conn.signal_strength)
                    )
                } else {
                    format!("{} - Connected", device.name)
                }
            } else if device.is_paired {
                format!("{} - Offline", device.name)
            } else {
                format!("{} - Not paired", device.name)
            }
        } else if !self.devices.is_empty() {
            format!("{} - Not paired", self.devices[0].name)
        } else {
            "No devices".into()
        }
    }

    fn sync_drafts(&mut self) {
        self.drafts
            .retain(|device_id, _| self.devices.iter().any(|device| &device.id == device_id));

        for device in &self.devices {
            self.drafts.entry(device.id.clone()).or_default();
        }
    }

    fn selected_device(&self) -> Option<&Device> {
        self.selected_device_id
            .as_deref()
            .and_then(|id| self.devices.iter().find(|d| d.id == *id))
    }

    fn selected_device_charging(&self) -> bool {
        self.selected_device().is_some_and(|device| {
            device.is_reachable
                && device
                    .battery
                    .as_ref()
                    .is_some_and(|battery| battery.is_charging)
        })
    }

    fn render_panel_settings(&self) -> Element<'_, Message> {
        container(
            column![
                settings::item(
                    "Show clipboard text in alerts",
                    toggler(self.clipboard_preview).on_toggle(Message::SetClipboardPreview),
                ),
                settings::item(
                    "Compact panel",
                    toggler(self.compact_panel).on_toggle(Message::SetCompactPanel),
                ),
                text::caption("Show only the device icon in the panel. Details stay in the popup.")
                    .size(SIZE_CAPTION)
                    .class(theme::Text::Custom(muted_text_style)),
                settings::item(
                    "Fallback floating island",
                    toggler(self.island_enabled).on_toggle(Message::SetIslandEnabled),
                ),
                text::caption(
                    if self.desktop_live_alerts == Some(true) {
                        "COSMIC Live Alerts is active. Connect’s island is on standby."
                    } else {
                        "Show Connect’s island when COSMIC Live Alerts is unavailable."
                    },
                )
                .size(SIZE_CAPTION)
                .class(theme::Text::Custom(muted_text_style)),
            ]
            .spacing(6),
        )
        .width(Length::Fill)
        .into()
    }

    fn last_sync_label(&self) -> Option<String> {
        self.last_sync.map(|last| {
            let secs = last.elapsed().as_secs();
            if secs < 3 {
                "Updated just now".to_string()
            } else if secs < 60 {
                format!("Updated {secs}s ago")
            } else {
                format!("Updated {}m ago", secs / 60)
            }
        })
    }

    fn render_empty_header(&self) -> Element<'_, Message> {
        container(
            row![
                phone_icon::<Message>(),
                column![
                    text::text("COSMIC Connect").size(18.0).font(font::semibold()),
                    text::text("No device selected")
                        .size(12.0)
                        .class(theme::Text::Custom(muted_text_style)),
                ]
                .spacing(2)
                .align_x(Alignment::Start),
            ]
            .spacing(12)
            .align_y(Alignment::Center),
        )
        .padding([16, 0])
        .width(Length::Fill)
        .into()
    }

    fn render_home_header<'a>(&'a self, device: &'a Device) -> Element<'a, Message> {
        let draft = self.drafts.get(&device.id);
        let connectivity = draft.and_then(|draft| draft.connectivity.as_ref());
        let status = if device.is_reachable {
            "Connected"
        } else if device.is_paired {
            "Offline"
        } else {
            "Not paired"
        };
        let multiple = self.devices.len() > 1;

        let name = text::text(device.name.as_str())
            .size(18.0)
            .font(font::semibold())
            .wrapping(Wrapping::None)
            .ellipsize(Ellipsize::End(EllipsizeHeightLimit::Lines(1)));
        let status_row = row![
            popup_status_dot(device.is_reachable),
            text::text(status)
                .size(12.0)
                .class(theme::Text::Custom(muted_text_style)),
        ]
        .spacing(6)
        .align_y(Alignment::Center);
        let identity_column = column![name, status_row]
            .spacing(0)
            .align_x(Alignment::Start)
            .width(Length::Fill);

        let identity: Element<Message> = if multiple {
            let chevron = if self.device_list_open {
                "go-down-symbolic"
            } else {
                "go-next-symbolic"
            };
            button::custom(
                row![
                    identity_column,
                    themed_icon::<Message>(chevron, 14, muted_color),
                ]
                .spacing(6)
                .align_y(Alignment::Center)
                .width(Length::Fill),
            )
            .on_press(Message::ToggleDeviceList)
            .class(flat_button_class(10.0))
            .padding(0)
            .width(Length::Fill)
            .into()
        } else {
            identity_column.into()
        };

        let mut metrics = row![].spacing(12).align_y(Alignment::Center);
        if let Some(conn) = connectivity {
            metrics = metrics.push(
                row![
                    crate::widgets::network_bars_icon::<Message>(),
                    text::text(conn.network_type.as_str())
                        .size(12.0)
                        .class(theme::Text::Custom(muted_text_style)),
                ]
                .spacing(5)
                .align_y(Alignment::Center),
            );
        }
        if let Some(battery) = &device.battery {
            metrics = metrics.push(text::text(format!("{}%", battery.charge)).size(14.0));
        }

        container(
            row![phone_icon::<Message>(), identity, metrics]
                .spacing(12)
                .align_y(Alignment::Center),
        )
        .padding([16, 0])
        .width(Length::Fill)
        .into()
    }

    fn render_device_card<'a>(&'a self, device: &'a Device) -> Element<'a, Message> {
        let draft = self.drafts.get(&device.id);
        let connectivity = draft.and_then(|draft| draft.connectivity.as_ref());
        let status = if device.is_reachable {
            "Connected · reachable"
        } else if device.is_paired {
            "Offline"
        } else {
            "Not paired"
        };

        let mut metrics = row![].spacing(12).align_y(Alignment::Center);
        if let Some(battery) = &device.battery {
            metrics = metrics.push(metric_chip(
                crate::widgets::battery_icon(battery.charge, battery.is_charging),
                format!(
                    "{}%{}",
                    battery.charge,
                    if battery.is_charging {
                        " · charging"
                    } else {
                        ""
                    }
                ),
            ));
        }
        if let Some(conn) = connectivity {
            metrics = metrics.push(metric_chip(
                crate::widgets::network_icon(&conn.network_type),
                format!("{} · {}/4", conn.network_type, conn.signal_strength),
            ));
        }

        let mut body = column![
            row![
                container(icon::from_name(device.device_type.icon_name()).size(22))
                    .style(|theme| tone_chip_style(theme, HeroTone::Accent))
                    .padding([8, 8]),
                column![
                    text::text(truncate_text(&device.name, 20))
                        .size(17.0)
                        .font(font::semibold()),
                    row![
                        popup_status_dot(device.is_reachable),
                        text::text(status)
                            .size(12.0)
                            .class(theme::Text::Custom(muted_text_style)),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                ]
                .spacing(2),
            ]
            .spacing(10)
            .align_y(Alignment::Center),
            metrics,
        ]
        .spacing(10);
        if let Some(updated) = self.last_sync_label() {
            body = body.push(
                text::text(updated)
                    .size(12.0)
                    .class(theme::Text::Custom(muted_text_style)),
            );
        }

        popup_section(body)
    }

    fn render_device_rows(&self) -> Element<'_, Message> {
        let mut rows: Vec<Element<Message>> = vec![crate::widgets::section_header("Choose device")];
        for device in &self.devices {
            rows.push(crate::widgets::paired_device_row(
                device.device_type.icon_name(),
                device.name.as_str(),
                device.is_reachable,
                self.selected_device_id.as_deref() == Some(device.id.as_str()),
                Some(Message::SelectDevice(device.id.clone())),
                None,
            ));
        }

        column::with_children(rows).spacing(2).into()
    }

    fn render_device_list(&self) -> Option<Element<'_, Message>> {
        if !self.device_list_open || self.devices.len() < 2 {
            return None;
        }

        Some(
            column![
                hairline::<Message>(),
                container(self.render_device_rows())
                    .padding([8, 0, 12, 0])
                    .width(Length::Fill),
            ]
            .spacing(0)
            .into(),
        )
    }

    fn render_action_grid<'a>(&'a self, device: &'a Device) -> Element<'a, Message> {
        let mut actions: Vec<(Glyph<'static>, &'static str, Message, bool)> = Vec::new();

        if device.is_reachable && device.has_plugin("kdeconnect_sftp") {
            actions.push((
                Glyph::Svg(ICON_FOLDER_SVG),
                "Files",
                Message::PerformAction(device.id.clone(), ActionType::BrowseFiles),
                false,
            ));
        }
        if device.is_reachable && device.has_plugin("kdeconnect_findmyphone") {
            actions.push((
                Glyph::Svg(ICON_RING_SVG),
                "Ring",
                Message::PerformAction(device.id.clone(), ActionType::Ring),
                false,
            ));
        }
        if device.is_reachable && device.has_plugin("kdeconnect_ping") {
            actions.push((
                Glyph::Svg(ICON_PING_SVG),
                "Ping",
                Message::PerformAction(device.id.clone(), ActionType::Ping),
                false,
            ));
        }
        if device.is_reachable && device.has_plugin("kdeconnect_clipboard") {
            actions.push((
                Glyph::Svg(ICON_CLIP_SVG),
                "Clipboard",
                Message::PerformAction(device.id.clone(), ActionType::SendClipboard),
                false,
            ));
        }
        if device.is_paired
            && device.is_reachable
            && device.loaded_plugins.iter().any(|p| p == "kdeconnect_sms")
        {
            actions.push((
                Glyph::Svg(ICON_CHAT_SVG),
                "Messages",
                Message::OpenSms(device.id.clone()),
                false,
            ));
        }
        if device.pair_state == 0 && !device.is_paired {
            actions.push((
                Glyph::Svg(ICON_LINK_SVG),
                "Pair",
                Message::PerformAction(device.id.clone(), ActionType::Pair),
                false,
            ));
        }

        let body: Element<Message> = if actions.is_empty() {
            container(
                text::text("No quick actions available for this device.")
                    .size(12.0)
                    .class(theme::Text::Custom(muted_text_style)),
            )
            .padding([12, 0])
            .width(Length::Fill)
            .into()
        } else {
            let mut grid = row![].spacing(0).align_y(Alignment::Center);
            let count = actions.len();
            for (glyph, label, message, active) in actions {
                grid = grid.push(crate::widgets::quick_action_btn(
                    glyph, label, message, active,
                ));
            }
            for _ in count..5 {
                grid = grid.push(
                    container(row![])
                        .width(Length::Fill)
                        .height(Length::Shrink),
                );
            }
            container(grid)
                .padding([8, 0])
                .width(Length::Fill)
                .into()
        };

        let mut content = column![hairline::<Message>(), body].spacing(0);
        if let Some((_, label)) = self
            .drafts
            .get(&device.id)
            .and_then(|d| d.last_call.as_ref())
            .filter(|(at, _)| at.elapsed() < Duration::from_secs(60))
        {
            content = content.push(
                container(
                    text::text(label.clone())
                        .size(12.0)
                        .class(theme::Text::Custom(muted_text_style)),
                )
                .padding([0, 0, 8, 0])
                .width(Length::Fill),
            );
        }
        content.into()
    }

    fn render_other_devices_section(&self) -> Option<Element<'_, Message>> {
        let others: Vec<&Device> = self
            .devices
            .iter()
            .filter(|device| {
                (device.is_paired || device.pair_state == 3)
                    && self.selected_device_id.as_deref() != Some(device.id.as_str())
            })
            .collect();

        if others.is_empty() {
            return None;
        }

        let mut children: Vec<Element<Message>> =
            vec![crate::widgets::section_header("Other devices")];
        for device in others {
            children.push(crate::widgets::paired_device_row(
                device.device_type.icon_name(),
                device.name.as_str(),
                device.is_reachable,
                false,
                Some(Message::SelectDevice(device.id.clone())),
                None,
            ));
        }

        Some(popup_section(column::with_children(children).spacing(2)))
    }

    fn render_unpair_confirmation<'a>(&'a self, device: &'a Device) -> Element<'a, Message> {
        container(
            column![
                text::body(format!("Unpair {}?", device.name)).size(SIZE_BODY),
                text::caption("This device will need to be paired again before it can reconnect.")
                    .size(SIZE_CAPTION),
                row![
                    crate::widgets::pill_button(
                        "window-close-symbolic",
                        "Cancel",
                        Message::CancelUnpair,
                        false,
                    ),
                    crate::widgets::danger_button(
                        "user-trash-symbolic",
                        "Unpair",
                        Message::ConfirmUnpair,
                    ),
                ]
                .spacing(6),
            ]
            .spacing(8)
            .align_x(Alignment::Center),
        )
        .class(theme::Container::Primary)
        .padding(12)
        .width(Length::Fill)
        .into()
    }

    fn render_media_hero<'a>(
        &'a self,
        device: &'a Device,
        player: &'a PlayerInfo,
    ) -> Element<'a, Message> {
        let track_length = player.length.max(0);
        let display_position = self
            .drafts
            .get(&device.id)
            .map(|draft| {
                draft
                    .seek_preview
                    .unwrap_or_else(|| draft.position(player, Instant::now()))
            })
            .unwrap_or(player.position)
            .clamp(0, track_length);
        let progress = if track_length > 0 {
            (display_position as f32 / track_length as f32).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let subtitle = if !player.artist.trim().is_empty() {
            player.artist.as_str()
        } else {
            player.album.as_str()
        };

        let title = text::text(player.title.as_str())
            .size(17.0)
            .font(font::semibold())
            .wrapping(Wrapping::None)
            .ellipsize(Ellipsize::End(EllipsizeHeightLimit::Lines(1)));
        let mut meta = column![title]
            .spacing(0)
            .align_x(Alignment::Start)
            .width(Length::Fill);

        if !subtitle.is_empty() {
            let subtitle = text::text(subtitle)
                .size(13.0)
                .line_height(LineHeight::Absolute(17.0.into()))
                .wrapping(Wrapping::Word)
                .ellipsize(Ellipsize::End(EllipsizeHeightLimit::Lines(2)))
                .class(theme::Text::Custom(muted_text_style));
            meta = meta.push(
                container(subtitle)
                    .padding([2, 0, 4, 0])
                    .width(Length::Fill),
            );
        }

        if !player.player.is_empty() {
            let source_label = row![
                themed_svg_icon::<Message>(ICON_MUSIC_SVG, 13, muted_color),
                text::text(player.player.as_str())
                    .size(12.0)
                    .class(theme::Text::Custom(muted_text_style)),
            ]
            .spacing(5)
            .align_y(Alignment::Center);

            let source: Element<Message> = if device.is_reachable {
                if let Some(next) = next_player(player) {
                    tooltip(
                        button::custom(source_label)
                            .on_press(Message::SelectPlayer(device.id.clone(), next))
                            .class(flat_button_class(6.0))
                            .padding([0, 2]),
                        "Switch player",
                        tooltip::Position::Top,
                    )
                    .into()
                } else {
                    source_label.into()
                }
            } else {
                source_label.into()
            };

            meta = meta.push(source);
        }

        let cover = album_cover::<Message>(if player.album_art_path.is_empty() {
            None
        } else {
            Some(player.album_art_path.as_str())
        });
        let top_row = row![cover, meta]
            .spacing(13)
            .align_y(Alignment::Center);

        let progress_control: Element<Message> = if player.can_seek && track_length > 0 {
            let slider_length = track_length.min(i32::MAX as i64) as i32;
            let slider_position = display_position.min(i64::from(slider_length)) as i32;
            slider(0..=slider_length, slider_position, {
                let device_id = device.id.clone();
                move |position| Message::SeekPreview(device_id.clone(), i64::from(position))
            })
            .on_release(Message::SeekCommit(device.id.clone()))
            .step(1000_i32)
            .height(20)
            .handle_height(12)
            .handle_width(12)
            .width(Length::Fill)
            .class(seek_slider_class())
            .into()
        } else {
            progress_bar::determinate_linear(progress)
                .width(Length::Fill)
                .girth(4)
                .into()
        };

        let track = container(
            row![
                text::text(format_ms(display_position))
                    .size(12.0)
                    .class(theme::Text::Custom(muted_text_style)),
                progress_control,
                text::text(format_ms(track_length))
                    .size(12.0)
                    .class(theme::Text::Custom(muted_text_style)),
            ]
            .spacing(10)
            .align_y(Alignment::Center),
        )
        .padding([8, 0, 4, 0])
        .width(Length::Fill);

        let mut body = column![top_row, track].spacing(0);
        if device.is_reachable {
            let controls = row![
                crate::widgets::media_button(
                    Glyph::Svg(MEDIA_PREV_SVG),
                    "Previous",
                    Message::MediaAction(device.id.clone(), "Previous".into()),
                    false,
                ),
                crate::widgets::media_button(
                    Glyph::Svg(if player.is_playing {
                        MEDIA_PAUSE_SVG
                    } else {
                        MEDIA_PLAY_SVG
                    }),
                    if player.is_playing { "Pause" } else { "Play" },
                    Message::MediaAction(device.id.clone(), "PlayPause".into()),
                    true,
                ),
                crate::widgets::media_button(
                    Glyph::Svg(MEDIA_NEXT_SVG),
                    "Next",
                    Message::MediaAction(device.id.clone(), "Next".into()),
                    false,
                ),
            ]
            .spacing(20)
            .align_y(Alignment::Center);
            body = body.push(
                container(controls)
                    .width(Length::Fill)
                    .align_x(Alignment::Center),
            );
        } else {
            body = body.push(
                container(
                    text::text("Device offline")
                        .size(12.0)
                        .class(theme::Text::Custom(muted_text_style)),
                )
                .width(Length::Fill)
                .align_x(Alignment::Center),
            );
        }

        popup_section(body)
    }

    fn render_pairing_hero<'a>(&'a self, device: &'a Device) -> Element<'a, Message> {
        popup_section(
            column![
                row![
                    tone_icon_chip("dialog-warning-symbolic", HeroTone::Warning),
                    tone_badge("PAIRING", HeroTone::Warning),
                    container(row![]).width(Length::Fill),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
                text::text("Pairing request").size(17.0).font(font::semibold()),
                text::text(format!("{} wants to pair", device.name))
                    .size(13.0)
                    .class(theme::Text::Custom(muted_text_style)),
                row![
                    crate::widgets::pill_button(
                        "emblem-ok-symbolic",
                        "Accept",
                        Message::PerformAction(device.id.clone(), ActionType::AcceptPairing),
                        true,
                    ),
                    crate::widgets::pill_button(
                        "window-close-symbolic",
                        "Reject",
                        Message::PerformAction(device.id.clone(), ActionType::CancelPairing),
                        false,
                    ),
                ]
                .spacing(6),
            ]
            .spacing(8),
        )
    }

    fn render_transfer_hero<'a>(&'a self, file: &'a ReceivedFile) -> Element<'a, Message> {
        let name = if file.file_name.is_empty() {
            "file"
        } else {
            file.file_name.as_str()
        };
        let transferred = file.total_bytes.saturating_mul(file.progress as u64) / 100;
        let detail = if file.total_bytes > 0 {
            format!(
                "{}% · {} of {}",
                file.progress,
                format_bytes(transferred),
                format_bytes(file.total_bytes)
            )
        } else {
            format!("{}%", file.progress)
        };

        popup_section(
            column![
                row![
                    tone_icon_chip("document-save-symbolic", HeroTone::Success),
                    tone_badge("TRANSFER", HeroTone::Success),
                    container(row![]).width(Length::Fill),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
                text::text(format!("Receiving {name}"))
                    .size(17.0)
                    .font(font::semibold()),
                text::text(detail)
                    .size(13.0)
                    .class(theme::Text::Custom(muted_text_style)),
                progress_bar::determinate_linear((file.progress as f32 / 100.0).clamp(0.0, 1.0))
                    .width(Length::Fill)
                    .girth(4),
            ]
            .spacing(8),
        )
    }

    fn render_idle_hero<'a>(&'a self, device: &'a Device) -> Element<'a, Message> {
        let draft = self.drafts.get(&device.id);
        let connectivity = draft.and_then(|draft| draft.connectivity.as_ref());
        let (badge, tone) = if device.is_reachable {
            ("READY", HeroTone::Accent)
        } else if device.is_paired {
            ("OFFLINE", HeroTone::Warning)
        } else {
            ("NOT PAIRED", HeroTone::Warning)
        };
        let status = if device.is_reachable {
            "Connected · no active transfer"
        } else if device.is_paired {
            "Offline"
        } else {
            "Not paired"
        };

        let mut metrics = row![].spacing(12).align_y(Alignment::Center);
        if let Some(battery) = &device.battery {
            metrics = metrics.push(metric_chip(
                crate::widgets::battery_icon(battery.charge, battery.is_charging),
                format!("{}%", battery.charge),
            ));
        }
        if let Some(conn) = connectivity {
            metrics = metrics.push(metric_chip(
                crate::widgets::network_icon(&conn.network_type),
                format!("{} · {}/4", conn.network_type, conn.signal_strength),
            ));
        }

        popup_section(
            column![
                row![
                    tone_icon_chip(device.device_type.icon_name(), tone),
                    tone_badge(badge, tone),
                    container(row![]).width(Length::Fill),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
                text::text(truncate_text(&device.name, 20))
                    .size(17.0)
                    .font(font::semibold()),
                text::text(status)
                    .size(13.0)
                    .class(theme::Text::Custom(muted_text_style)),
                metrics,
            ]
            .spacing(8),
        )
    }

    fn render_contextual_hero<'a>(
        &'a self,
        device: &'a Device,
        draft: &'a DeviceDraft,
    ) -> Element<'a, Message> {
        if device.pair_state == 2 {
            return self.render_pairing_hero(device);
        }
        if let Some(file) = self
            .received_files
            .get(&device.id)
            .and_then(|files| files.iter().rev().find(|file| file.active))
        {
            return self.render_transfer_hero(file);
        }
        if let Some(player) = draft.player.as_ref() {
            if !player.title.is_empty() {
                return self.render_media_hero(device, player);
            }
        }
        self.render_idle_hero(device)
    }

    fn render_notification_card<'a>(
        &'a self,
        device: &'a Device,
        draft: &'a DeviceDraft,
        notif: &'a Notification,
    ) -> Element<'a, Message> {
        let is_selected =
            draft.selected_notification.as_deref() == Some(notif.internal_id.as_str());
        let app_name = if notif.app_name.is_empty() {
            "Notification"
        } else {
            notif.app_name.as_str()
        };
        let text = if !notif.text.is_empty() {
            notif.text.as_str()
        } else {
            notif.ticker.as_str()
        };

        let mut body = column![text::caption(app_name).size(SIZE_CAPTION)].spacing(2);
        if !notif.title.is_empty() {
            body = body.push(text::body(notif.title.as_str()).size(SIZE_BODY));
        }
        if !text.is_empty() {
            body = body.push(text::caption(text).size(SIZE_CAPTION));
        }

        let avatar = container(text::body(notification_initial(notif)).size(SIZE_BODY))
            .style(|theme| tone_chip_style(theme, HeroTone::Accent))
            .padding([6, 8]);

        let mut main = row![avatar, body.width(Length::Fill)]
            .spacing(9)
            .align_y(Alignment::Center);

        let mut actions = row![].spacing(2).align_y(Alignment::Center);
        if !notif.reply_id.is_empty() {
            actions = actions.push(crate::widgets::icon_button(
                "mail-reply-symbolic",
                "Reply",
                Message::SelectNotification(device.id.clone(), notif.internal_id.clone()),
            ));
        }
        if notif.dismissable {
            actions = actions.push(crate::widgets::icon_button(
                "window-close-symbolic",
                "Dismiss",
                Message::DismissNotification(device.id.clone(), notif.internal_id.clone()),
            ));
        }
        main = main.push(actions);

        let mut card = column![main].spacing(8);
        if is_selected && !notif.reply_id.is_empty() {
            card = card.push(
                row![
                    composer_input("Reply to this notification…", &draft.notify_reply_text, {
                        let did = device.id.clone();
                        move |value| Message::NotifyReplyChanged(did.clone(), value)
                    }),
                    crate::widgets::pill_button(
                        "mail-send-symbolic",
                        "Send",
                        Message::SendNotifyReply(device.id.clone(), notif.internal_id.clone(),),
                        true,
                    ),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            );
        }

        container(card)
            .class(theme::Container::Primary)
            .padding([10, 12])
            .width(Length::Fill)
            .into()
    }

    fn render_alerts_list<'a>(
        &'a self,
        device: &'a Device,
        draft: &'a DeviceDraft,
    ) -> Element<'a, Message> {
        if draft.notifications.is_empty() {
            return empty_state(
                "mail-unread-symbolic",
                "No active notifications",
                "Phone notifications show up here.",
            );
        }

        let rows: Vec<Element<Message>> = draft
            .notifications
            .iter()
            .map(|notif| self.render_notification_card(device, draft, notif))
            .collect();

        column::with_children(rows).spacing(8).into()
    }

    fn render_home_notifications_row<'a>(&'a self, draft: &'a DeviceDraft) -> Element<'a, Message> {
        let count = draft.notifications.len().to_string();
        crate::widgets::nav_row(
            Glyph::Svg(ICON_MAIL_SVG),
            "Notifications".to_string(),
            count,
            Message::SetPopupView(PopupView::Alerts),
        )
    }


    fn render_composer<'a>(
        &'a self,
        device: &'a Device,
        draft: &'a DeviceDraft,
    ) -> Option<Element<'a, Message>> {
        if !device.is_reachable || !device.has_plugin("kdeconnect_share") {
            return None;
        }

        let mode = draft.composer_mode;
        let tabs = row![
            text::text("Send").size(15.0).font(font::semibold()),
            container(row![]).width(Length::Fill),
            send_tab(
                ICON_TEXT_SVG,
                "Text",
                mode == ShareKind::Text,
                Message::SelectShareKind(device.id.clone(), ShareKind::Text),
            ),
            send_tab(
                ICON_LINK_SVG,
                "URL",
                mode == ShareKind::Url,
                Message::SelectShareKind(device.id.clone(), ShareKind::Url),
            ),
            send_tab(
                ICON_FILE_SVG,
                "File",
                mode == ShareKind::File,
                Message::SelectShareKind(device.id.clone(), ShareKind::File),
            ),
        ]
        .spacing(4)
        .align_y(Alignment::Center)
        .width(Length::Fill);

        let mut body = column![tabs].spacing(8);

        match mode {
            ShareKind::Text => {
                body = body.push(
                    row![
                        composer_input("Type a message…", &draft.share_text, {
                            let did = device.id.clone();
                            move |value| Message::ShareTextChanged(did.clone(), value)
                        }),
                        composer_send_button(Message::SendShareText(device.id.clone())),
                    ]
                    .spacing(9)
                    .align_y(Alignment::Center),
                );
            }
            ShareKind::Url => {
                body = body.push(
                    row![
                        composer_input("https://…", &draft.share_url, {
                            let did = device.id.clone();
                            move |value| Message::ShareUrlChanged(did.clone(), value)
                        }),
                        composer_send_button(Message::SendShareUrl(device.id.clone())),
                    ]
                    .spacing(9)
                    .align_y(Alignment::Center),
                );
                if !draft.share_url.trim().is_empty() && !is_valid_url(&draft.share_url) {
                    body = body.push(
                        container(text::caption("Enter a valid http(s) URL").size(SIZE_CAPTION))
                            .style(|theme| iced_container::Style {
                                text_color: Some(destructive_color(theme)),
                                ..Default::default()
                            }),
                    );
                }
            }
            ShareKind::File => {
                body = body.push(
                    row![
                        composer_choice_button(
                            Glyph::Svg(ICON_CAMERA_SVG),
                            "Screenshot",
                            Message::Screenshot(device.id.clone()),
                        ),
                        composer_choice_button(
                            Glyph::Svg(ICON_FOLDER_SVG),
                            "Choose files…",
                            Message::ChooseFile(device.id.clone()),
                        ),
                    ]
                    .spacing(9)
                    .align_y(Alignment::Center),
                );
                body = body.push(
                    column![
                        text::text(
                            "PC folders: allow this device to read, write and delete files, including subfolders."
                        )
                        .size(SIZE_CAPTION)
                        .class(theme::Text::Custom(muted_text_style)),
                        crate::widgets::list_row(
                            "folder-open-symbolic",
                            "Allow access to a folder…",
                            Message::ChooseFolder(device.id.clone()),
                        ),
                        crate::widgets::list_row(
                            "changes-prevent-symbolic",
                            "Revoke all PC folder access",
                            Message::PerformAction(device.id.clone(), ActionType::RevokeFolders),
                        ),
                    ]
                    .spacing(2),
                );
            }
        }

        Some(popup_section(body))
    }

    fn render_status_banner<'a>(&'a self, draft: &'a DeviceDraft) -> Option<Element<'a, Message>> {
        let status = draft.status.as_ref()?;
        let visible = draft
            .status_at
            .map(|at| at.elapsed() < STATUS_TIMEOUT)
            .unwrap_or(false);
        if !visible {
            return None;
        }

        let is_error = draft.status_error;
        let message = text::text(status.as_str()).size(14.0);
        let message = if is_error {
            message.class(theme::Text::Custom(|theme: &cosmic::Theme| {
                cosmic::iced::widget::text::Style {
                    color: Some(destructive_color(theme)),
                    ..Default::default()
                }
            }))
        } else {
            message
        };

        Some(
            container(
                container(message)
                    .style(|theme: &cosmic::Theme| iced_container::Style {
                        background: Some(Background::Color(theme.cosmic().primary(false).base.into())),
                        border: Border {
                            radius: 14.0.into(),
                            width: 1.0,
                            color: line_color(theme),
                        },
                        ..Default::default()
                    })
                    .padding([12, 16])
                    .width(Length::Fill)
                    .align_x(Alignment::Center),
            )
            .padding([0, 0, 12, 0])
            .width(Length::Fill)
            .into(),
        )
    }

    fn render_connection_details<'a>(
        &'a self,
        device: &'a Device,
        draft: &'a DeviceDraft,
    ) -> Element<'a, Message> {
        let mut metadata = column![row![
            icon::from_name(device.device_type.icon_name()).size(16),
            text::caption("Type").size(SIZE_CAPTION),
            container(row![]).width(Length::Fill),
            text::body(device.device_type.label()).size(SIZE_CAPTION),
        ]
        .spacing(8)
        .align_y(Alignment::Center),]
        .spacing(8);

        if let Some(battery) = &device.battery {
            metadata = metadata.push(
                row![
                    icon::from_name("battery-symbolic").size(16),
                    text::caption("Battery").size(SIZE_CAPTION),
                    container(row![]).width(Length::Fill),
                    text::body(format!(
                        "{}%{}",
                        battery.charge,
                        if battery.is_charging {
                            " · Charging"
                        } else {
                            ""
                        }
                    ))
                    .size(SIZE_CAPTION),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            );
            if let Some(telemetry) = battery_telemetry(battery) {
                metadata = metadata.push(
                    row![
                        icon::from_name("battery-symbolic").size(16),
                        text::caption("Battery detail").size(SIZE_CAPTION),
                        container(row![]).width(Length::Fill),
                        text::body(telemetry).size(SIZE_CAPTION),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                );
            }
        }

        if let Some(network) = draft.connectivity.as_ref() {
            metadata = metadata.push(
                row![
                    icon::from_name("network-cellular-symbolic").size(16),
                    text::caption("Network").size(SIZE_CAPTION),
                    container(row![]).width(Length::Fill),
                    text::body(format!(
                        "{} · {}/4",
                        network.network_type, network.signal_strength
                    ))
                    .size(SIZE_CAPTION),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            );
        }

        metadata = metadata.push(
            row![
                icon::from_name("application-x-addon-symbolic").size(16),
                text::caption("Plugins").size(SIZE_CAPTION),
                container(row![]).width(Length::Fill),
                text::body(format!(
                    "{} loaded · {} supported",
                    device.loaded_plugins.len(),
                    device.supported_plugins.len()
                ))
                .size(SIZE_CAPTION),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        );

        container(metadata)
            .class(theme::Container::Primary)
            .padding([10, 12])
            .width(Length::Fill)
            .into()
    }

    fn render_device_details_section<'a>(
        &'a self,
        device: &'a Device,
        draft: &'a DeviceDraft,
    ) -> Element<'a, Message> {
        let mut children: Vec<Element<Message>> = Vec::new();

        if !draft.uploads.is_empty() {
            children.push(crate::widgets::section_header("Outgoing files"));
            for upload in &draft.uploads {
                let mut line = row![
                    text::caption(truncate_text(&upload.source.name, 20)).size(SIZE_CAPTION),
                    container(row![]).width(Length::Fill),
                    text::caption(upload.label()).size(SIZE_CAPTION)
                ].spacing(6).align_y(Alignment::Center);
                if device.is_reachable && matches!(upload.state, UploadState::Failed | UploadState::Unconfirmed | UploadState::Sent) {
                    line = line.push(crate::widgets::text_button(
                        if upload.state == UploadState::Failed { "Retry" } else { "Resend" },
                        Message::RetryUpload(device.id.clone(), upload.id.clone()),
                    ));
                }
                children.push(line.into());
            }
        }
        children.push(crate::widgets::section_header("Received files"));
        let files = self.received_files.get(&device.id);
        let files = files.map(|files| files.as_slice()).unwrap_or(&[]);
        if files.is_empty() {
            children.push(
                container(text::caption("No files received yet.").size(SIZE_CAPTION))
                    .class(theme::Container::Primary)
                    .padding([10, 12])
                    .width(Length::Fill)
                    .into(),
            );
        } else {
            for rf in files.iter().rev().take(10) {
                if rf.active {
                    let transferred = rf.total_bytes.saturating_mul(rf.progress as u64) / 100;
                    let detail = if rf.total_bytes > 0 {
                        format!(
                            "{}% · {} of {}",
                            rf.progress,
                            format_bytes(transferred),
                            format_bytes(rf.total_bytes)
                        )
                    } else {
                        format!("{}%", rf.progress)
                    };
                    children.push(
                        container(
                            column![
                                row![
                                    icon::from_name("document-save-symbolic").size(14),
                                    text::caption(truncate_text(&rf.file_name, 22))
                                        .size(SIZE_CAPTION),
                                    container(row![]).width(Length::Fill),
                                    text::caption(detail).size(SIZE_CAPTION),
                                ]
                                .spacing(6)
                                .align_y(Alignment::Center),
                                progress_bar::determinate_linear(
                                    (rf.progress as f32 / 100.0).clamp(0.0, 1.0)
                                )
                                .width(Length::Fill)
                                .girth(4),
                            ]
                            .spacing(4),
                        )
                        .class(theme::Container::Primary)
                        .padding([8, 10])
                        .width(Length::Fill)
                        .into(),
                    );
                } else {
                    let mut file_row = row![
                        icon::from_name("document-save-symbolic").size(14),
                        column![
                            text::caption(truncate_text(&rf.file_name, 22)).size(SIZE_CAPTION),
                            text::caption(truncate_text(&rf.file_path, 30)).size(SIZE_CAPTION),
                        ]
                        .spacing(1)
                        .width(Length::Fill),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center);

                    if !rf.file_path.is_empty() {
                        file_row = file_row.push(crate::widgets::text_button(
                            "Open",
                            Message::OpenReceivedFile(device.id.clone(), rf.file_path.clone()),
                        ));
                    }

                    children.push(
                        container(file_row)
                            .class(theme::Container::Primary)
                            .padding([8, 10])
                            .width(Length::Fill)
                            .into(),
                    );
                }
            }
        }

        children.push(hairline::<Message>());
        let discover_label = if self.is_discovering {
            "Discovering…"
        } else {
            "Discover"
        };
        children.push(
            row![
                crate::widgets::pill_button(
                    "view-refresh-symbolic",
                    "Refresh",
                    Message::RefreshDevices,
                    false,
                ),
                crate::widgets::pill_button(
                    "network-wireless-symbolic",
                    discover_label,
                    Message::DiscoverDevices,
                    self.is_discovering,
                ),
            ]
            .spacing(6)
            .align_y(Alignment::Center)
            .into(),
        );

        let details_open = self.advanced_device.as_deref() == Some(device.id.as_str());
        children.push(crate::widgets::disclosure_row(
            "Connection details",
            details_open,
            Message::ToggleAdvanced(device.id.clone()),
        ));
        if details_open {
            children.push(self.render_connection_details(device, draft));
        }

        if device.is_paired || device.pair_state == 3 {
            children.push(hairline::<Message>());
            if self.pending_unpair.as_deref() == Some(device.id.as_str()) {
                children.push(self.render_unpair_confirmation(device));
            } else {
                children.push(
                    container(crate::widgets::danger_button(
                        "user-trash-symbolic",
                        "Unpair device",
                        Message::RequestUnpair(device.id.clone()),
                    ))
                    .padding([0, 0])
                    .into(),
                );
            }
        }

        if let Some((id, error)) = &self.unpair_error {
            if id == &device.id {
                children.push(
                    container(
                        row![
                            icon::from_name("dialog-error-symbolic").size(14),
                            text::caption(error.as_str()).size(SIZE_CAPTION),
                        ]
                        .spacing(6)
                        .align_y(Alignment::Center),
                    )
                    .class(theme::Container::Primary)
                    .padding([8, 10])
                    .width(Length::Fill)
                    .into(),
                );
            }
        }

        popup_section(column::with_children(children).spacing(8))
    }

    fn render_sub_header<'a>(
        &'a self,
        title: &'a str,
        action: Option<Element<'a, Message>>,
    ) -> Element<'a, Message> {
        let mut header = row![
            crate::widgets::icon_button(
                "go-previous-symbolic",
                "Back to Home",
                Message::SetPopupView(PopupView::Home),
            ),
            text::text(title).size(18.0).font(font::semibold()),
        ]
        .spacing(8)
        .align_y(Alignment::Center);

        header = header.push(container(row![]).width(Length::Fill));
        if let Some(action) = action {
            header = header.push(action);
        }

        container(header)
            .padding([16, 0])
            .width(Length::Fill)
            .into()
    }

    fn render_home_details<'a>(
        &'a self,
        device: &'a Device,
        draft: &'a DeviceDraft,
    ) -> Element<'a, Message> {
        let is_open = self.advanced_device.as_deref() == Some(device.id.as_str());
        let mut content = column![
            hairline::<Message>(),
            crate::widgets::disclosure_row(
                "Device details",
                is_open,
                Message::ToggleAdvanced(device.id.clone()),
            ),
        ]
        .spacing(0);

        if is_open {
            let mut parts = vec![device.name.clone()];
            if let Some(battery) = &device.battery {
                parts.push(format!("{}% battery", battery.charge));
            }
            if let Some(conn) = draft.connectivity.as_ref() {
                parts.push(conn.network_type.clone());
            }
            let summary = parts.join(" · ");
            // The mockup's expanded details body is a plain muted line. Keep
            // the fuller Device details page reachable by clicking that line
            // (with a tooltip), rather than adding a visible extra control.
            let summary = text::text(summary)
                .size(14.0)
                .class(theme::Text::Custom(muted_text_style))
                .wrapping(Wrapping::None)
                .ellipsize(Ellipsize::End(EllipsizeHeightLimit::Lines(1)))
                .width(Length::Fill);
            let details_link = cosmic::widget::mouse_area(summary)
                .on_press(Message::SetPopupView(PopupView::Device));
            content = content.push(
                container(tooltip(
                    details_link,
                    "More details",
                    tooltip::Position::Top,
                ))
                .padding([0, 0, 16, 33])
                .width(Length::Fill),
            );
        }

        content.into()
    }

    fn render_home_view(&self) -> Element<'_, Message> {
        let mut content: Vec<Element<Message>> = Vec::new();

        if let Some(err) = &self.error {
            content.push(self.render_empty_header());
            let is_backend_err = err.contains("D-Bus") || err.contains("backend");
            let retry: Element<Message> = if is_backend_err {
                crate::widgets::pill_button(
                    "view-refresh-symbolic",
                    "Retry",
                    Message::RefreshDevices,
                    false,
                )
            } else {
                row![].into()
            };
            content.push(popup_section(
                column![
                    container(icon::from_name(if is_backend_err {
                        "computer-symbolic"
                    } else {
                        "dialog-warning-symbolic"
                    })
                    .size(28))
                    .style(|theme| tone_chip_style(theme, HeroTone::Warning))
                    .padding([10, 10]),
                    text::text(if is_backend_err {
                        "Backend unavailable"
                    } else {
                        "Error"
                    })
                    .size(15.0)
                    .font(font::semibold()),
                    text::text(err.as_str())
                        .size(SIZE_CAPTION)
                        .class(theme::Text::Custom(muted_text_style)),
                    retry,
                ]
                .spacing(10)
                .align_x(Alignment::Center)
                .width(Length::Fill),
            ));
            return column::with_children(content).spacing(0).into();
        }

        if self.backend.is_none() {
            content.push(self.render_empty_header());
            content.push(popup_section(empty_state(
                "process-working-symbolic",
                "Connecting to KDE Connect…",
                "Waiting for the session bus and daemon.",
            )));
            return column::with_children(content).spacing(0).into();
        }

        if self.devices.is_empty() {
            content.push(self.render_empty_header());
            let is_discovering = self.is_discovering || self.auto_discovering;
            content.push(popup_section(
                column![
                    container(icon::from_name("network-wireless-symbolic").size(28))
                        .style(|theme| tone_chip_style(theme, HeroTone::Accent))
                        .padding([10, 10]),
                    text::text("No devices found")
                        .size(15.0)
                        .font(font::semibold()),
                    text::text(
                        "Make sure KDE Connect is installed and a device is on the same network."
                    )
                    .size(SIZE_CAPTION)
                    .align_x(Alignment::Center)
                    .class(theme::Text::Custom(muted_text_style)),
                    crate::widgets::pill_button(
                        "view-refresh-symbolic",
                        "Find Devices",
                        Message::DiscoverDevices,
                        is_discovering,
                    ),
                ]
                .spacing(12)
                .align_x(Alignment::Center)
                .width(Length::Fill),
            ));
            return column::with_children(content).spacing(0).into();
        }

        let Some(device) = self.selected_device() else {
            content.push(self.render_empty_header());
            content.push(popup_section(
                column![
                    empty_state(
                        "phone-symbolic",
                        "No device selected",
                        "Choose a paired device to continue.",
                    ),
                    container(self.render_device_rows())
                        .padding([0, 0, 8, 0])
                        .width(Length::Fill),
                ]
                .spacing(4),
            ));
            return column::with_children(content).spacing(0).into();
        };
        let Some(draft) = self.drafts.get(&device.id) else {
            content.push(self.render_empty_header());
            content.push(popup_section(empty_state(
                "phone-symbolic",
                "Device loading",
                "Waiting for device details.",
            )));
            return column::with_children(content).spacing(0).into();
        };

        content.push(self.render_home_header(device));
        if let Some(first) = draft.dropped.first() {
            let label = if draft.dropped.len() == 1 {
                truncate_text(&first.name, 36)
            } else {
                format!("{} files", draft.dropped.len())
            };
            content.push(
                column![
                    hairline::<Message>(),
                    container(
                        column![
                            text::text(format!("Send {label} to {}?", device.name))
                                .size(13.0),
                            row![
                                crate::widgets::text_button(
                                    "Cancel",
                                    Message::ConfirmFiles(device.id.clone(), false)
                                ),
                                crate::widgets::text_button(
                                    "Send",
                                    Message::ConfirmFiles(device.id.clone(), true)
                                ),
                            ]
                            .spacing(12)
                            .align_y(Alignment::Center),
                        ]
                        .spacing(6),
                    )
                    .padding([12, 0])
                    .width(Length::Fill),
                ]
                .spacing(0)
                .into(),
            );
        }
        if let Some(job) = draft
            .uploads
            .iter()
            .find(|u| matches!(u.state, UploadState::Sending(_)))
        {
            content.push(
                column![
                    hairline::<Message>(),
                    container(
                        text::text(format!(
                            "Sending {} · {}",
                            truncate_text(&job.source.name, 25),
                            job.label()
                        ))
                        .size(SIZE_CAPTION)
                        .class(theme::Text::Custom(muted_text_style)),
                    )
                    .padding([12, 0])
                    .width(Length::Fill),
                ]
                .spacing(0)
                .into(),
            );
        }
        if let Some(list) = self.render_device_list() {
            content.push(list);
        }
        content.push(self.render_contextual_hero(device, draft));
        content.push(self.render_action_grid(device));
        content.push(
            column![
                hairline::<Message>(),
                self.render_home_notifications_row(draft),
            ]
            .spacing(0)
            .into(),
        );
        if let Some(composer) = self.render_composer(device, draft) {
            content.push(composer);
        }
        content.push(self.render_home_details(device, draft));
        if let Some(status) = self.render_status_banner(draft) {
            content.push(status);
        }

        column::with_children(content).spacing(0).into()
    }

    fn render_alerts_view(&self) -> Element<'_, Message> {
        let Some(device) = self.selected_device() else {
            return self.render_home_view();
        };
        let Some(draft) = self.drafts.get(&device.id) else {
            return self.render_home_view();
        };

        let clear = (!draft.notifications.is_empty()).then(|| {
            crate::widgets::text_button(
                "Clear",
                Message::DismissAllNotifications(device.id.clone()),
            )
        });

        let mut content: Vec<Element<Message>> = Vec::new();
        content.push(self.render_sub_header("Notifications", clear));
        content.push(
            column![
                hairline::<Message>(),
                container(self.render_alerts_list(device, draft))
                    .padding([12, 0, 16, 0])
                    .width(Length::Fill),
            ]
            .spacing(0)
            .into(),
        );
        if let Some(status) = self.render_status_banner(draft) {
            content.push(status);
        }

        column::with_children(content).spacing(0).into()
    }

    fn render_device_view(&self) -> Element<'_, Message> {
        let Some(device) = self.selected_device() else {
            return self.render_home_view();
        };
        let Some(draft) = self.drafts.get(&device.id) else {
            return self.render_home_view();
        };

        let mut content: Vec<Element<Message>> = Vec::new();
        content.push(self.render_sub_header("Device details", None));
        content.push(self.render_device_card(device));
        content.push(self.render_device_details_section(device, draft));
        if let Some(section) = self.render_other_devices_section() {
            content.push(section);
        }
        content.push(popup_section(
            column![
                text::text("Panel").size(15.0).font(font::semibold()),
                self.render_panel_settings(),
            ]
            .spacing(8),
        ));
        if let Some(status) = self.render_status_banner(draft) {
            content.push(status);
        }

        column::with_children(content).spacing(0).into()
    }

    fn selected_device_name(&self, device_id: &str) -> String {
        self.devices
            .iter()
            .find(|device| device.id == device_id)
            .map(|device| device.name.clone())
            .unwrap_or_else(|| device_id.to_string())
    }

    fn tick_island_notifications(&mut self) {
        let now = Instant::now();
        if self
            .island_notification
            .as_ref()
            .is_some_and(|notification| {
                notification
                    .expires_at
                    .is_some_and(|expires_at| now >= expires_at)
            })
        {
            self.island_notification = None;
        }
        while self.island_notification.is_none() {
            let Some(activity) = self.island_notification_queue.pop_front() else {
                break;
            };
            let expires_at = activity
                .expires_at_ms
                .map(|_| now + ISLAND_NOTIFICATION_HOLD);
            self.island_notification = Some(IslandNotification {
                activity,
                expires_at,
            });
        }
    }

    fn push_island_notification(&mut self, activity: FeedActivity) {
        let now = Instant::now();
        if let Some(current) = self.island_notification.as_mut() {
            if current.activity.key == activity.key {
                let expires_at = activity
                    .expires_at_ms
                    .map(|_| now + ISLAND_NOTIFICATION_HOLD);
                current.activity = activity;
                current.expires_at = expires_at;
                return;
            }
            if self.island_notification_queue.len() >= ISLAND_NOTIFICATION_QUEUE_MAX {
                self.island_notification_queue.pop_front();
            }
            // An ongoing card never expires on its own, so once something newer
            // is waiting give it a bounded hold instead of starving the queue.
            if current.expires_at.is_none() {
                current.expires_at = Some(now + ISLAND_NOTIFICATION_HOLD);
            }
            self.island_notification_queue.push_back(activity);
            return;
        }
        let expires_at = activity
            .expires_at_ms
            .map(|_| now + ISLAND_NOTIFICATION_HOLD);
        self.island_notification = Some(IslandNotification {
            activity,
            expires_at,
        });
    }

    fn remove_island_notification(&mut self, device_id: &str, public_id: &str) -> bool {
        self.remove_island_notification_key(&island_notification_key(device_id, public_id))
    }

    fn remove_island_notification_key(&mut self, key: &str) -> bool {
        let changed = self
            .island_notification
            .as_ref()
            .is_some_and(|notification| notification.activity.key == key);
        if changed {
            self.island_notification = None;
        }
        let before = self.island_notification_queue.len();
        self.island_notification_queue
            .retain(|notification| notification.key != key);
        changed || self.island_notification_queue.len() != before
    }

    /// Drops island notifications that are only the now-playing card for the
    /// player we now know about. Notifications are fetched before the first
    /// MPRIS poll, so this also cleans up after the startup race: otherwise the
    /// ongoing card would keep the island forever and the media feed never wins.
    fn prune_media_island_notifications(&mut self, device_id: &str) -> bool {
        let keys: Vec<String> = {
            let Some(draft) = self.drafts.get(device_id) else {
                return false;
            };
            let Some(player) = draft.player.as_ref() else {
                return false;
            };
            draft
                .notifications
                .iter()
                .filter(|notification| is_media_notification(notification, Some(player)))
                .map(|notification| island_notification_key(device_id, &notification.id))
                .collect()
        };

        keys.iter().fold(false, |changed, key| {
            self.remove_island_notification_key(key) || changed
        })
    }

    fn clear_transient_island_notifications(&mut self, device_id: &str) -> bool {
        let prefix = format!("notification:{device_id}:");
        let changed = self
            .island_notification
            .as_ref()
            .is_some_and(|notification| {
                notification.activity.key.starts_with(&prefix) && notification.expires_at.is_some()
            });
        if changed {
            self.island_notification = None;
        }
        let before = self.island_notification_queue.len();
        self.island_notification_queue.retain(|notification| {
            !notification.key.starts_with(&prefix) || notification.expires_at_ms.is_none()
        });
        changed || self.island_notification_queue.len() != before
    }

    fn clear_all_island_notifications(&mut self) {
        self.island_notification = None;
        self.island_notification_queue.clear();
    }

    /// Highest-priority activity for the island, minus anything dismissed with
    /// the card's close button. A dismissal lasts until the activity changes.
    fn current_feed(&mut self) -> Option<FeedActivity> {
        let activity = self.select_feed();
        self.feed_visible(activity)
    }

    /// Applies a local dismissal. Both the applet (when it draws the island
    /// itself) and the helper process (which draws it in panel mode) run this,
    /// because a click lands in whichever process owns the surface.
    fn feed_visible(&mut self, activity: Option<FeedActivity>) -> Option<FeedActivity> {
        let Some(activity) = activity else {
            self.island_hidden_key = None;
            return None;
        };
        if self.island_hidden_key.as_deref() == Some(island_hide_key(&activity).as_str()) {
            return None;
        }
        self.island_hidden_key = None;
        Some(activity)
    }

    fn select_feed(&mut self) -> Option<FeedActivity> {
        self.tick_island_notifications();
        let now = Instant::now();
        self.transfer_failures
            .retain(|_, failure| now.duration_since(failure.at) < TRANSFER_FAIL_HOLD);

        let pairing_device = self
            .devices
            .iter()
            .find(|device| !device.is_paired && self.pairing_requests.contains(&device.id))
            .or_else(|| {
                self.devices
                    .iter()
                    .find(|device| !device.is_paired && device.pair_state == 2)
            });
        if let Some(device) = pairing_device {
            let device_id = device.id.clone();
            let device_name = device.name.clone();
            let icon = device.device_type.icon_name().to_string();
            return Some(FeedActivity {
                key: format!("pairing:{device_id}"),
                kind: FeedKind::Pairing,
                device_id,
                title: device_name.clone(),
                subtitle: "wants to pair".to_string(),
                detail: Some("Accept to link this device".to_string()),
                art: None,
                icon,
                badge: "PAIR".to_string(),
                accent: [1.0, 0.72, 0.35],
                progress: None,
                progress_text: None,
                position_ms: None,
                length_ms: None,
                can_seek: false,
                device_name,
                compact: None,
                primary: None,
                actions: vec![
                    FeedAction {
                        label: "Decline".to_string(),
                        icon: "window-close-symbolic".to_string(),
                        action: FeedActionKind::CancelPairing,
                        as_text: true,
                    },
                    FeedAction {
                        label: "Accept".to_string(),
                        icon: "emblem-ok-symbolic".to_string(),
                        action: FeedActionKind::AcceptPairing,
                        as_text: true,
                    },
                ],
                expand: true,
                expires_at_ms: None,
            });
        }

        if let Some(notification) = self.island_notification.as_ref() {
            return Some(notification.activity.clone());
        }

        let active_transfer = self
            .received_files
            .iter()
            .flat_map(|(device_id, files)| files.iter().map(move |file| (device_id.as_str(), file)))
            .filter(|(_, file)| file.active)
            .max_by_key(|(_, file)| file.received_at);
        if let Some((device_id, file)) = active_transfer {
            let device_id = device_id.to_string();
            let device_name = self.selected_device_name(&device_id);
            let transfer_id = if file.transfer_id.is_empty() {
                file.file_name.clone()
            } else {
                file.transfer_id.clone()
            };
            let percent = file.progress.min(100);
            let transferred = file.total_bytes.saturating_mul(percent as u64) / 100;
            let detail = if file.total_bytes > 0 {
                format!(
                    "{percent}% · {} of {}",
                    format_bytes(transferred),
                    format_bytes(file.total_bytes)
                )
            } else {
                format!("{percent}% received")
            };
            return Some(FeedActivity {
                key: format!("transfer:{device_id}:{transfer_id}"),
                kind: FeedKind::Transfer,
                device_id,
                title: file.file_name.clone(),
                subtitle: format!("Incoming from {device_name}"),
                detail: Some(detail),
                art: None,
                icon: "document-save-symbolic".to_string(),
                badge: "RECEIVING".to_string(),
                accent: [0.45, 0.90, 0.65],
                progress: Some(percent as f32 / 100.0),
                progress_text: Some(format!("{percent}%")),
                position_ms: None,
                length_ms: None,
                can_seek: false,
                device_name,
                compact: Some(format!("{percent}%")),
                primary: None,
                actions: Vec::new(),
                expand: false,
                expires_at_ms: None,
            });
        }

        let failure = self
            .transfer_failures
            .iter()
            .max_by_key(|(_, failure)| failure.at)
            .map(|(key, failure)| (key.clone(), failure));
        if let Some((key, failure)) = failure {
            let device_name = self.selected_device_name(&failure.device_id);
            return Some(FeedActivity {
                key: format!("transfer-fail:{key}"),
                kind: FeedKind::Transfer,
                device_id: failure.device_id.clone(),
                title: failure.file_name.clone(),
                subtitle: format!("Transfer failed · {device_name}"),
                detail: Some(failure.error.clone()),
                art: None,
                icon: "dialog-error-symbolic".to_string(),
                badge: "FAILED".to_string(),
                accent: [1.0, 0.45, 0.45],
                progress: None,
                progress_text: None,
                position_ms: None,
                length_ms: None,
                can_seek: false,
                device_name,
                compact: Some("Failed".to_string()),
                primary: None,
                actions: Vec::new(),
                expand: false,
                expires_at_ms: None,
            });
        }

        let done_transfer = self
            .received_files
            .iter()
            .flat_map(|(device_id, files)| files.iter().map(move |file| (device_id.as_str(), file)))
            .filter(|(_, file)| {
                !file.active
                    && file.progress >= 100
                    && std::time::SystemTime::now()
                        .duration_since(file.received_at)
                        .map(|elapsed| elapsed < TRANSFER_DONE_HOLD)
                        .unwrap_or(false)
            })
            .max_by_key(|(_, file)| file.received_at);
        if let Some((device_id, file)) = done_transfer {
            let device_id = device_id.to_string();
            let device_name = self.selected_device_name(&device_id);
            let transfer_id = if file.transfer_id.is_empty() {
                format!("file:{}", file.file_path)
            } else {
                file.transfer_id.clone()
            };
            let detail = if file.total_bytes > 0 {
                format!("{} · saved", format_bytes(file.total_bytes))
            } else {
                "Saved to Downloads".to_string()
            };
            return Some(FeedActivity {
                key: format!("transfer-done:{device_id}:{transfer_id}"),
                kind: FeedKind::Transfer,
                device_id,
                title: file.file_name.clone(),
                subtitle: format!("Received from {device_name}"),
                detail: Some(detail),
                art: None,
                icon: "emblem-ok-symbolic".to_string(),
                badge: "RECEIVED".to_string(),
                accent: [0.45, 0.90, 0.65],
                progress: Some(1.0),
                progress_text: Some("Done".to_string()),
                position_ms: None,
                length_ms: None,
                can_seek: false,
                device_name,
                compact: Some("Done".to_string()),
                primary: None,
                actions: Vec::new(),
                expand: false,
                expires_at_ms: None,
            });
        }

        let device_id = self.selected_device_id.clone()?;
        let device_name = self.selected_device_name(&device_id);
        let draft = self.drafts.get(&device_id)?;
        let mut player = draft.player.as_ref()?.clone();
        player.position = draft.position(&player, Instant::now()) / 1000 * 1000;
        if player.title.trim().is_empty() {
            return None;
        }
        let show_media = player.is_playing
            || draft
                .player_last_active
                .is_some_and(|at| at.elapsed() < MEDIA_PAUSE_HOLD);
        if !show_media {
            return None;
        }
        let player_app = player.player.trim();
        let art = draft
            .notifications
            .iter()
            .rev()
            .find(|notification| {
                !player_app.is_empty()
                    && !notification.icon_path.trim().is_empty()
                    && notification
                        .app_name
                        .trim()
                        .eq_ignore_ascii_case(player_app)
            })
            .map(|notification| notification.icon_path.clone());
        let subtitle = if !player.artist.trim().is_empty() {
            player.artist.clone()
        } else if !player.album.trim().is_empty() {
            player.album.clone()
        } else {
            device_name.clone()
        };
        let detail = if !player.album.trim().is_empty() {
            Some(player.album.clone())
        } else {
            Some(format!("Playing on {device_name}"))
        };
        let length = player.length.max(0);
        let (progress, progress_text) = if length > 0 {
            let position = player.position.clamp(0, length);
            (
                Some(position as f32 / length as f32),
                Some(format!("{} / {}", format_ms(position), format_ms(length))),
            )
        } else {
            (None, None)
        };
        let (play_label, play_icon) = if player.is_playing {
            ("Pause", "media-playback-pause-symbolic")
        } else {
            ("Play", "media-playback-start-symbolic")
        };
        Some(FeedActivity {
            key: format!("media:{device_id}"),
            kind: FeedKind::Media,
            device_id,
            title: player.title.clone(),
            subtitle,
            detail,
            art,
            icon: "audio-x-generic-symbolic".to_string(),
            badge: if player.is_playing {
                "PLAYING".to_string()
            } else {
                "PAUSED".to_string()
            },
            accent: [0.55, 0.72, 1.0],
            progress,
            progress_text,
            position_ms: if length > 0 {
                Some(player.position.clamp(0, length))
            } else {
                None
            },
            length_ms: (length > 0).then_some(length),
            can_seek: player.can_seek && length > 0,
            device_name,
            compact: None,
            primary: Some(FeedAction {
                label: play_label.to_string(),
                icon: play_icon.to_string(),
                action: FeedActionKind::Media("PlayPause".to_string()),
                as_text: false,
            }),
            actions: vec![
                FeedAction {
                    label: "Previous".to_string(),
                    icon: "media-skip-backward-symbolic".to_string(),
                    action: FeedActionKind::Media("Previous".to_string()),
                    as_text: false,
                },
                FeedAction {
                    label: play_label.to_string(),
                    icon: play_icon.to_string(),
                    action: FeedActionKind::Media("PlayPause".to_string()),
                    as_text: false,
                },
                FeedAction {
                    label: "Next".to_string(),
                    icon: "media-skip-forward-symbolic".to_string(),
                    action: FeedActionKind::Media("Next".to_string()),
                    as_text: false,
                },
            ],
            expand: false,
            expires_at_ms: None,
        })
    }

    fn island_target_zone(&self) -> IslandZone {
        if self.feed_activity.is_none() {
            IslandZone::Hidden
        } else if self.island_expanded {
            IslandZone::Expanded
        } else {
            IslandZone::Peek
        }
    }

    fn set_island_expanded(&mut self, expanded: bool, pinned: bool) -> Task<Action<Message>> {
        let pairing = self
            .feed_activity
            .as_ref()
            .is_some_and(|activity| activity.kind == FeedKind::Pairing);
        if !expanded && pairing {
            return Task::none();
        }

        if self.island_expanded == expanded {
            if !expanded {
                self.island_pinned = false;
            } else if pinned {
                self.island_pinned = true;
            }
            return Task::none();
        }

        self.island_expanded = expanded;
        self.island_pinned = pinned;
        self.island_hover_at = None;
        self.island_unhover_at = None;

        if expanded {
            self.extend_island_notification_hold();
        }

        let target = if expanded { 1.0 } else { 0.0 };
        let now = Instant::now();
        let duration = if expanded {
            ISLAND_MORPH_DURATION
        } else {
            ISLAND_COLLAPSE_MORPH_DURATION
        };

        if self.island.is_none() {
            self.island_morph = Some(island_morph_animation(target, duration));
            return Task::none();
        }

        match self.island_morph.as_mut() {
            Some(morph) => {
                let current = morph.interpolate_with(|value| value, now);
                *morph = island_morph_animation(current, duration);
                morph.go_mut(target, now);
            }
            None => self.island_morph = Some(island_morph_animation(target, duration)),
        }

        let zone = if expanded {
            IslandZone::Expanded
        } else {
            IslandZone::Peek
        };
        self.island_zone = zone;
        log::debug!(
            "Island: expanded={} input zone -> {zone:?}",
            self.island_expanded
        );
        match self.island {
            Some(id) => island_set_zone(id, zone),
            None => Task::none(),
        }
    }

    fn extend_island_notification_hold(&mut self) {
        if let Some(notification) = self
            .island_notification
            .as_mut()
            .filter(|notification| notification.activity.kind == FeedKind::Notification)
        {
            if notification.expires_at.is_some() {
                notification.expires_at = Some(Instant::now() + ISLAND_NOTIFICATION_HOLD);
            }
        }
    }

    fn tick_island_hover(&mut self) -> Task<Action<Message>> {
        if self.island.is_none() {
            return Task::none();
        }

        let pairing = self
            .feed_activity
            .as_ref()
            .is_some_and(|activity| activity.kind == FeedKind::Pairing);

        if !self.island_expanded {
            if !self.island_hovered || pairing {
                return Task::none();
            }
            let started = *self.island_hover_at.get_or_insert_with(Instant::now);
            if started.elapsed() >= ISLAND_HOVER_EXPAND_DELAY {
                return self.set_island_expanded(true, false);
            }
            return Task::none();
        }

        if self.island_pinned || self.island_hovered || pairing {
            return Task::none();
        }

        let started = *self.island_unhover_at.get_or_insert_with(Instant::now);
        if started.elapsed() >= ISLAND_HOVER_COLLAPSE_DELAY {
            return self.set_island_expanded(false, false);
        }

        Task::none()
    }

    fn island_hover_enter(&mut self) -> Task<Action<Message>> {
        if self.island.is_none() {
            return Task::none();
        }
        self.island_hovered = true;
        self.island_unhover_at = None;
        if !self.island_expanded {
            self.island_hover_at = Some(Instant::now());
            return Task::perform(
                async { tokio::time::sleep(ISLAND_HOVER_EXPAND_DELAY).await },
                |_| Message::IslandExpandIfHovered,
            )
            .map(cosmic::Action::App);
        }
        Task::none()
    }

    fn island_hover_exit(&mut self) -> Task<Action<Message>> {
        self.island_hovered = false;
        self.island_hover_at = None;
        if self.island_expanded && !self.island_pinned {
            self.island_unhover_at = Some(Instant::now());
            return Task::perform(
                async { tokio::time::sleep(ISLAND_HOVER_COLLAPSE_DELAY).await },
                |_| Message::IslandCollapseIfIdle,
            )
            .map(cosmic::Action::App);
        }
        Task::none()
    }

    fn reconcile_island_seek_preview(&mut self, key_changed: bool) {
        if key_changed {
            self.island_seek_preview = None;
            self.island_seek_dragging = false;
            self.island_seek_preview_at = None;
            return;
        }
        if self.island_seek_dragging {
            return;
        }
        let Some(preview) = self.island_seek_preview else {
            return;
        };
        let position = self
            .feed_activity
            .as_ref()
            .and_then(|activity| activity.position_ms);
        if position.is_some_and(|position| (preview - position).abs() <= 1500) {
            self.island_seek_preview = None;
            self.island_seek_preview_at = None;
        }
    }

    fn tick_island_seek_preview(&mut self) {
        if self.island_seek_dragging {
            return;
        }
        if self
            .island_seek_preview_at
            .is_some_and(|at| at.elapsed() > Duration::from_secs(3))
        {
            self.island_seek_preview = None;
            self.island_seek_preview_at = None;
        }
    }

    fn reset_island_motion(&mut self) {
        self.island_expanded = false;
        self.island_pinned = false;
        self.island_hovered = false;
        self.island_hover_at = None;
        self.island_unhover_at = None;
        self.island_morph = None;
        self.island_eq_phase = 0.0;
        self.island_seek_preview = None;
        self.island_seek_dragging = false;
        self.island_seek_preview_at = None;
    }

    fn refresh_island(&mut self) -> Task<Action<Message>> {
        if self.helper_mode {
            return Task::none();
        }
        if !self.island_enabled || self.desktop_live_alerts != Some(false) {
            self.feed_activity = None;
            self.feed_key = None;
            self.last_feed_line = None;
            self.island_hidden_key = None;
            self.island_notification = None;
            self.island_notification_queue.clear();
            self.stop_island_helper();
            return self.destroy_island();
        }
        let activity = self.current_feed();
        let key_changed = activity.as_ref().map(|a| a.key.as_str()) != self.feed_key.as_deref();
        if key_changed {
            self.feed_key = activity.as_ref().map(|activity| activity.key.clone());
            self.island_hover_at = None;
            self.island_unhover_at = None;
        }
        self.feed_activity = activity;
        self.reconcile_island_seek_preview(key_changed);
        let expand = key_changed
            && self
                .feed_activity
                .as_ref()
                .is_some_and(|activity| activity.expand);
        let motion = if key_changed {
            self.set_island_expanded(expand, false)
        } else {
            Task::none()
        };
        motion.chain(self.sync_island())
    }

    fn apply_feed(&mut self, activity: Option<FeedActivity>) -> Task<Action<Message>> {
        let activity = self.feed_visible(activity);
        let key_changed = activity.as_ref().map(|a| a.key.as_str()) != self.feed_key.as_deref();
        if key_changed {
            self.feed_key = activity.as_ref().map(|activity| activity.key.clone());
            self.island_hover_at = None;
            self.island_unhover_at = None;
        }
        self.feed_activity = activity;
        self.reconcile_island_seek_preview(key_changed);
        let expand = key_changed
            && self
                .feed_activity
                .as_ref()
                .is_some_and(|activity| activity.expand);
        let motion = if key_changed {
            self.set_island_expanded(expand, false)
        } else {
            Task::none()
        };
        motion.chain(self.sync_island())
    }

    fn handle_feed_action(&mut self, action: FeedActionKind) -> Task<Action<Message>> {
        let Some(activity) = self.feed_activity.clone() else {
            return Task::none();
        };
        let device_id = activity.device_id.clone();
        log::info!("Island: feed action {action:?} for {device_id}");
        match action {
            FeedActionKind::Media(action) => Task::perform(async {}, move |_| {
                Message::PerformAction(device_id, ActionType::MediaAction(action))
            })
            .map(cosmic::Action::App),
            FeedActionKind::AcceptPairing => {
                self.pairing_requests.remove(&device_id);
                self.notified_pair_ids.remove(&device_id);
                let island_task = if self.helper_mode {
                    self.apply_feed(None)
                } else {
                    self.refresh_island()
                };
                let Some(backend) = self.backend.clone() else {
                    return island_task;
                };
                log::info!("Island: accepting pairing for {device_id}");
                let task = Task::perform(
                    async move { backend.accept_pairing(&device_id).await },
                    |result| match result {
                        Ok(()) => Message::RefreshDevices,
                        Err(error) => Message::BackendError(format!("Pairing accept: {error}")),
                    },
                )
                .map(cosmic::Action::App);
                island_task.chain(task)
            }
            FeedActionKind::CancelPairing => {
                self.pairing_requests.remove(&device_id);
                self.notified_pair_ids.remove(&device_id);
                let island_task = if self.helper_mode {
                    self.apply_feed(None)
                } else {
                    self.refresh_island()
                };
                let Some(backend) = self.backend.clone() else {
                    return island_task;
                };
                log::info!("Island: declining pairing for {device_id}");
                let task = Task::perform(
                    async move { backend.cancel_pairing(&device_id).await },
                    |result| match result {
                        Ok(()) => Message::RefreshDevices,
                        Err(error) => Message::BackendError(format!("Pairing cancel: {error}")),
                    },
                )
                .map(cosmic::Action::App);
                island_task.chain(task)
            }
            FeedActionKind::DismissNotification(internal_id) => {
                self.island_notification = None;
                let island_task = if self.helper_mode {
                    self.apply_feed(None)
                } else {
                    self.refresh_island()
                };
                let Some(backend) = self.backend.clone() else {
                    return island_task;
                };
                log::info!("Island: dismissing notification {internal_id} for {device_id}");
                let dismiss_device = device_id.clone();
                let task = Task::perform(
                    async move {
                        backend
                            .dismiss_notification(&dismiss_device, &internal_id)
                            .await
                    },
                    |result| match result {
                        Ok(()) => Message::RefreshNotifications(device_id),
                        Err(error) => {
                            Message::BackendError(format!("Dismiss notification: {error}"))
                        }
                    },
                )
                .map(cosmic::Action::App);
                island_task.chain(task)
            }
            FeedActionKind::NotificationAction {
                internal_id,
                action,
            } => {
                let Some(backend) = self.backend.clone() else {
                    return Task::none();
                };
                log::info!("Island: sending notification action {action:?} for {internal_id}");
                let action_device = device_id.clone();
                let refresh_device = device_id.clone();
                Task::perform(
                    async move {
                        backend
                            .send_notification_action(&action_device, &internal_id, &action)
                            .await
                    },
                    move |result| match result {
                        Ok(()) => Message::RefreshNotifications(refresh_device),
                        Err(error) => {
                            Message::BackendError(format!("Notification action: {error}"))
                        }
                    },
                )
                .map(cosmic::Action::App)
            }
        }
    }

    fn sync_island(&mut self) -> Task<Action<Message>> {
        if self.helper_mode {
            return self.sync_helper_surface();
        }
        if self.panel_hosted {
            return self.sync_panel_helper();
        }
        self.sync_standalone_surface()
    }

    fn sync_panel_helper(&mut self) -> Task<Action<Message>> {
        self.reap_island_helper();
        if self.feed_activity.is_none() {
            if self.island_helper.is_some() {
                self.push_feed_to_helper(None);
                let idle_since = *self.helper_idle_since.get_or_insert_with(Instant::now);
                if idle_since.elapsed() >= HELPER_IDLE_GRACE {
                    log::info!("Island helper: idle grace elapsed, stopping");
                    self.stop_island_helper();
                    self.last_feed_line = None;
                }
            }
            return Task::none();
        }

        self.helper_idle_since = None;
        if self.island_helper.is_none() {
            self.spawn_island_helper();
        }
        let activity = self.feed_activity.clone();
        self.push_feed_to_helper(activity.as_ref());
        Task::none()
    }

    fn sync_helper_surface(&mut self) -> Task<Action<Message>> {
        if self.feed_activity.is_none() {
            return self.destroy_island();
        }
        if self.island.is_none() {
            return self.spawn_island();
        }
        let target = self.island_target_zone();
        if target != self.island_zone {
            let Some(id) = self.island else {
                return Task::none();
            };
            self.island_zone = target;
            log::debug!("Island: input zone -> {target:?}");
            return island_set_zone(id, target);
        }
        Task::none()
    }

    fn sync_standalone_surface(&mut self) -> Task<Action<Message>> {
        if self.feed_activity.is_none() {
            self.island_expanded = false;
            return self.destroy_island();
        }
        if self.island.is_none() {
            return self.spawn_island();
        }
        let target = self.island_target_zone();
        if target != self.island_zone {
            let Some(id) = self.island else {
                return Task::none();
            };
            self.island_zone = target;
            log::debug!("Island: input zone -> {target:?}");
            return island_set_zone(id, target);
        }
        Task::none()
    }

    fn push_feed_to_helper(&mut self, activity: Option<&FeedActivity>) {
        let line = crate::island::encode(activity);
        if self.last_feed_line.as_deref() == Some(line.as_str()) {
            return;
        }
        let result = match self
            .island_helper
            .as_mut()
            .and_then(|child| child.stdin.as_mut())
        {
            Some(stdin) => {
                use std::io::Write;
                stdin
                    .write_all(format!("{line}\n").as_bytes())
                    .and_then(|_| stdin.flush())
            }
            None => return,
        };
        match result {
            Ok(()) => {
                log::debug!("Island feed: {line}");
                self.last_feed_line = Some(line);
            }
            Err(error) => {
                log::warn!("Island feed write failed: {error}");
                self.island_helper = None;
                self.last_feed_line = None;
            }
        }
    }

    fn destroy_island(&mut self) -> Task<Action<Message>> {
        let Some(id) = self.island.take() else {
            self.island_zone = IslandZone::Hidden;
            self.reset_island_motion();
            return Task::none();
        };
        self.reset_island_motion();
        self.island_zone = IslandZone::Hidden;
        log::info!("Island: destroying layer surface {id:?}");
        surface::surface_task(surface::action::destroy_layer_shell(id))
    }

    fn island_open(&self) -> bool {
        self.island.is_some() || self.island_helper.is_some()
    }

    fn reap_island_helper(&mut self) {
        let Some(child) = self.island_helper.as_mut() else {
            return;
        };
        match child.try_wait() {
            Ok(Some(status)) => {
                log::info!("Island helper: exited ({status})");
                self.island_helper = None;
                self.last_feed_line = None;
                self.helper_idle_since = None;
            }
            Ok(None) => {}
            Err(error) => {
                log::warn!("Island helper: wait failed: {error}");
                self.island_helper = None;
                self.last_feed_line = None;
                self.helper_idle_since = None;
            }
        }
    }

    fn stop_island_helper(&mut self) {
        let Some(mut child) = self.island_helper.take() else {
            return;
        };
        log::info!("Island helper: stopping PID {}", child.id());
        let _ = child.kill();
        let _ = child.wait();
        self.last_feed_line = None;
        self.helper_idle_since = None;
    }

    fn spawn_island_helper(&mut self) {
        let exe = match std::env::current_exe() {
            Ok(exe) => exe,
            Err(error) => {
                log::warn!("Island helper: cannot resolve executable: {error}");
                self.error = Some(format!("Floating island: {error}"));
                return;
            }
        };

        let mut command = std::process::Command::new(exe);
        command
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .env_remove("WAYLAND_SOCKET")
            .env("COSMIC_CONNECT_HELPER", "1")
            .env("COSMIC_CONNECT_LOG_SUFFIX", "helper");
        for (key, _) in std::env::vars_os() {
            if key.to_string_lossy().starts_with("COSMIC_PANEL_") {
                command.env_remove(key);
            }
        }
        if let Some(device_id) = self.selected_device_id.as_deref() {
            command.env("COSMIC_CONNECT_DEVICE_ID", device_id);
        }

        match command.spawn() {
            Ok(child) => {
                log::info!("Island helper: spawned PID {}", child.id());
                self.island_helper = Some(child);
                self.last_feed_line = None;
                self.helper_idle_since = None;
            }
            Err(error) => {
                log::warn!("Island helper: spawn failed: {error}");
                self.error = Some(format!("Floating island: {error}"));
            }
        }
    }

    fn spawn_island(&mut self) -> Task<Action<Message>> {
        let id = Id::unique();
        let initial_zone = if self.island_expanded {
            IslandZone::Expanded
        } else {
            IslandZone::Peek
        };
        self.island = Some(id);
        self.island_zone = initial_zone;
        self.island_morph = Some(island_morph_animation(
            if self.island_expanded { 1.0 } else { 0.0 },
            ISLAND_MORPH_DURATION,
        ));
        log::info!("Island: spawning layer surface {id:?} zone={initial_zone:?}");

        surface::surface_task(surface::action::app_layer_shell(
            |_app: &CosmicConnect| surface::action::LiveSettings {
                padding: Some(IcedMargin::default()),
                ..Default::default()
            },
            move |_app: &mut CosmicConnect| island_settings(id, initial_zone),
            Some(Box::new(|app: &CosmicConnect| app.render_island())),
        ))
    }

    fn toggle_island_expand(&mut self) -> Task<Action<Message>> {
        if self.feed_activity.is_none() {
            return Task::none();
        }
        if self.island_expanded {
            self.island_pinned = true;
            self.island_unhover_at = None;
            return Task::none();
        }
        self.set_island_expanded(true, true)
    }

    fn collapse_island(&mut self) -> Task<Action<Message>> {
        self.island_hovered = false;
        self.island_hover_at = None;
        self.island_unhover_at = None;
        self.set_island_expanded(false, false)
    }

    /// Hides the current card without touching the phone. The activity stays
    /// visible in the popup (Alerts, Files, or Home) and returns to the island
    /// once its identity changes.
    fn dismiss_island_feed(&mut self) -> Task<Action<Message>> {
        let Some(activity) = self.feed_activity.clone() else {
            return Task::none();
        };
        if activity.kind == FeedKind::Pairing {
            return Task::none();
        }
        log::info!("Island: dismissed {} locally", activity.key);
        let hidden = island_hide_key(&activity);

        if self.helper_mode {
            // The helper owns the surface here, so it clears its own card and
            // keeps filtering the same feed until the parent sends a new one.
            let task = self.apply_feed(None);
            self.island_hidden_key = Some(hidden);
            return task;
        }

        if activity.kind == FeedKind::Notification {
            // Otherwise an ongoing notification would stay current forever and
            // never let the queued ones through.
            self.remove_island_notification_key(&activity.key);
        }
        self.island_hidden_key = Some(hidden);
        self.reset_island_motion();
        self.refresh_island()
    }

    fn island_morph_at(&self, now: Instant) -> f32 {
        self.island_morph
            .as_ref()
            .map(|morph| morph.interpolate_with(|value| value, now))
            .unwrap_or(if self.island_expanded { 1.0 } else { 0.0 })
    }

    fn island_morph_animating(&self, now: Instant) -> bool {
        self.island.is_some()
            && self
                .island_morph
                .as_ref()
                .is_some_and(|morph| morph.is_animating(now))
    }

    fn island_media_playing(&self) -> bool {
        self.feed_activity.as_ref().is_some_and(|activity| {
            activity.kind == FeedKind::Media && activity.badge.eq_ignore_ascii_case("PLAYING")
        })
    }

    fn island_eq_active(&self) -> bool {
        self.island.is_some() && !self.island_expanded && self.island_media_playing()
    }

    fn island_frosted(&self) -> bool {
        self.island_zone != IslandZone::Hidden
            && self.feed_activity.is_some()
            && theme::active().transparent
    }

    fn render_island(&self) -> Element<'_, Action<Message>> {
        if self.island_zone == IslandZone::Hidden {
            return container(row![])
                .width(Length::Fill)
                .height(Length::Fill)
                .into();
        }

        let Some(activity) = self.feed_activity.as_ref() else {
            return container(row![])
                .width(Length::Fill)
                .height(Length::Fill)
                .into();
        };

        let accent = accent_color(&theme::active());
        let actions = activity
            .actions
            .iter()
            .map(island_feed_action)
            .collect::<Vec<_>>();

        let card = IslandCard {
            kind: activity.kind,
            accent,
            badge: activity.badge.clone(),
            title: activity.title.clone(),
            subtitle: activity.subtitle.clone(),
            detail: activity.detail.clone(),
            art: activity.art.as_deref(),
            art_icon: if activity.icon.trim().is_empty() {
                "phone-symbolic"
            } else {
                activity.icon.as_str()
            },
            progress: activity.progress,
            progress_text: activity.progress_text.clone(),
            device_id: activity.device_id.clone(),
            device_name: activity.device_name.clone(),
            position_ms: activity.position_ms,
            length_ms: activity.length_ms,
            can_seek: activity.can_seek,
            compact: activity.compact.clone(),
            actions,
            lock_expanded: activity.kind == FeedKind::Pairing,
        };

        let now = Instant::now();
        let morph = self.island_morph_at(now);
        let show_expanded = morph >= 0.5;
        let (bounds, radius) = island_geometry(morph);

        let content: Element<'_, Action<Message>> = if show_expanded {
            self.render_island_expanded(card)
        } else {
            self.render_island_peek(card)
        };

        let capsule = container(content)
            .width(Length::Fixed(bounds.width))
            .height(Length::Fixed(bounds.height))
            .padding(if show_expanded {
                [13.0, 16.0]
            } else {
                [6.0, 11.0]
            })
            .clip(true)
            .style(island_capsule_style(radius));

        let capsule = cosmic::widget::mouse_area(capsule)
            .on_enter(Action::App(Message::IslandHoverEnter))
            .on_exit(Action::App(Message::IslandHoverExit));

        let capsule = if show_expanded {
            capsule
        } else {
            capsule.on_press(Action::App(Message::IslandToggleExpand))
        };

        container(capsule)
            .width(Length::Fill)
            .height(Length::Fill)
            .padding([ISLAND_TOP_OFFSET, 0.0])
            .align_x(Alignment::Center)
            .align_y(Alignment::Start)
            .into()
    }
    fn render_island_peek<'a>(&self, card: IslandCard<'a>) -> Element<'a, Action<Message>> {
        let IslandCard {
            kind,
            accent,
            title,
            subtitle,
            art,
            art_icon,
            progress,
            compact,
            ..
        } = card;

        let art = island_art_or_ring(kind, art, art_icon, progress, accent, 32.0, 9.0);

        let labels = column![
            text::text(truncate_text(title.trim(), 26))
                .size(13.0)
                .line_height(LineHeight::Absolute(15.0.into())),
            text::text(truncate_text(subtitle.trim(), 30))
                .size(11.0)
                .line_height(LineHeight::Absolute(13.0.into()))
                .class(theme::Text::Custom(muted_text_style)),
        ]
        .spacing(0);

        let body = container(row![art, labels].spacing(9).align_y(Alignment::Center))
            .width(Length::Fill)
            .align_x(Alignment::Start)
            .align_y(Alignment::Center);

        let trailing: Option<Element<'_, Action<Message>>> = match kind {
            FeedKind::Media => Some(island_eq(self.island_eq_phase, accent)),
            _ => compact.map(|label| {
                container(
                    text::text(label)
                        .size(10.0)
                        .line_height(LineHeight::Absolute(12.0.into()))
                        .class(theme::Text::Color(accent)),
                )
                .padding([3, 7])
                .class(theme::Container::Primary)
                .into()
            }),
        };

        let content: Element<'_, Action<Message>> = match trailing {
            Some(action) => row![body, action]
                .spacing(8)
                .align_y(Alignment::Center)
                .into(),
            None => row![body].into(),
        };

        container(content)
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::Start)
            .align_y(Alignment::Center)
            .into()
    }

    fn render_island_expanded<'a>(&self, card: IslandCard<'a>) -> Element<'a, Action<Message>> {
        let IslandCard {
            kind,
            accent,
            badge,
            title,
            subtitle,
            detail,
            art,
            art_icon,
            progress,
            progress_text,
            device_id,
            device_name,
            position_ms,
            length_ms,
            can_seek,
            actions,
            lock_expanded,
            ..
        } = card;

        let art = island_art_or_ring(kind, art, art_icon, progress, accent, 38.0, 11.0);

        let heading = column![
            text::text(truncate_text(title.trim(), 40))
                .size(14.5)
                .line_height(LineHeight::Absolute(17.0.into()))
                .wrapping(Wrapping::None)
                .ellipsize(Ellipsize::End(EllipsizeHeightLimit::Lines(1))),
            text::text(truncate_text(subtitle.trim(), 52))
                .size(11.5)
                .line_height(LineHeight::Absolute(14.0.into()))
                .wrapping(Wrapping::None)
                .ellipsize(Ellipsize::End(EllipsizeHeightLimit::Lines(1)))
                .class(theme::Text::Custom(muted_text_style)),
        ]
        .spacing(1);

        let heading = cosmic::widget::mouse_area(
            container(heading)
                .width(Length::Fill)
                .align_x(Alignment::Start),
        )
        .on_press(Action::App(Message::IslandToggleExpand));

        let badge = container(
            text::text(badge)
                .size(9.0)
                .line_height(LineHeight::Absolute(11.0.into()))
                .class(theme::Text::Color(accent)),
        )
        .padding([3, 7])
        .class(theme::Container::Primary);

        let collapse: Element<'_, Action<Message>> = if lock_expanded {
            container(row![]).width(Length::Fixed(0.0)).into()
        } else {
            island_icon_button("go-up-symbolic", Message::IslandCollapse, false)
        };

        let header = row![art, heading, badge, collapse,]
            .spacing(9)
            .align_y(Alignment::Center);

        let mut body = column![header].spacing(8);

        if let Some(detail) = detail {
            body = body.push(
                text::text(truncate_text(detail.trim(), 64))
                    .size(11.0)
                    .line_height(LineHeight::Absolute(14.0.into()))
                    .wrapping(Wrapping::None)
                    .ellipsize(Ellipsize::End(EllipsizeHeightLimit::Lines(1)))
                    .class(theme::Text::Custom(muted_text_style)),
            );
        }

        if let Some(progress) = progress {
            if kind == FeedKind::Media && can_seek && length_ms.is_some_and(|length| length > 0) {
                let length = length_ms.unwrap_or_default().clamp(1, i32::MAX as i64);
                let current = self
                    .island_seek_preview
                    .or(position_ms)
                    .unwrap_or_default()
                    .clamp(0, length);
                let seek_device = device_id.clone();
                let commit_device = device_id.clone();
                let seek: Element<'_, Message> =
                    slider(0..=length as i32, current as i32, move |value| {
                        Message::IslandSeekPreview(seek_device.clone(), i64::from(value))
                    })
                    .on_release(Message::IslandSeekCommit(commit_device))
                    .step(1000_i32)
                    .height(20)
                    .handle_height(16)
                    .width(Length::Fill)
                    .into();
                let seek: Element<'_, Action<Message>> = seek.map(Action::App);
                body = body.push(
                    row![
                        text::text(format_ms(current))
                            .size(9.5)
                            .line_height(LineHeight::Absolute(12.0.into()))
                            .class(theme::Text::Custom(muted_text_style)),
                        seek,
                        text::text(format_ms(length))
                            .size(9.5)
                            .line_height(LineHeight::Absolute(12.0.into()))
                            .class(theme::Text::Custom(muted_text_style)),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                );
            } else {
                let bar = progress_bar::determinate_linear(progress)
                    .width(Length::Fill)
                    .girth(4);

                let mut progress_row = row![bar].spacing(8).align_y(Alignment::Center);
                if let Some(progress_text) = progress_text {
                    progress_row = progress_row.push(
                        text::text(progress_text)
                            .size(9.5)
                            .line_height(LineHeight::Absolute(12.0.into()))
                            .class(theme::Text::Custom(muted_text_style)),
                    );
                }
                body = body.push(progress_row);
            }
        }

        // Pairing is the only card with no close button: Decline and Accept are
        // its exits, and lock_expanded keeps it open until one is pressed.
        if kind != FeedKind::Pairing {
            let mut action_row = row![].spacing(6).align_y(Alignment::Center);
            for action in actions {
                action_row = action_row.push(action);
            }
            action_row = action_row.push(container(row![]).width(Length::Fill));
            if kind == FeedKind::Media && !device_name.is_empty() {
                action_row = action_row.push(island_device_chip(device_name, accent));
            }
            action_row = action_row.push(island_icon_button(
                "window-close-symbolic",
                Message::IslandDismiss,
                false,
            ));
            body = body.push(container(row![]).height(Length::Fill));
            body = body.push(action_row);
        }

        container(body)
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::Start)
            .align_y(Alignment::Start)
            .into()
    }
}

impl cosmic::Application for CosmicConnect {
    type Executor = cosmic::SingleThreadExecutor;
    type Flags = ();
    type Message = Message;
    const APP_ID: &'static str = ID;

    fn core(&self) -> &Core {
        &self.core
    }

    fn core_mut(&mut self) -> &mut Core {
        &mut self.core
    }

    fn init(mut core: Core, _flags: Self::Flags) -> (Self, Task<Action<Self::Message>>) {
        // The island occupies only part of its layer surface. Keep native popup
        // blur, but supply the island's rounded region instead of the full canvas.
        core.set_auto_blur(core.auto_blur() & !cosmic::core::Auto::System);
        let helper_mode = std::env::var_os("COSMIC_CONNECT_HELPER").is_some();
        let panel_hosted = !helper_mode && std::env::var_os("COSMIC_PANEL_NAME").is_some();
        let initial_device = std::env::var("COSMIC_CONNECT_DEVICE_ID").ok();

        let app = Self {
            core,
            compact_panel: load_compact_panel(),
            clipboard_preview: CosmicConfig::new(ID, CONFIG_VERSION).ok()
                .and_then(|c| c.get::<bool>("clipboard_preview").ok()).unwrap_or(false),
            island_enabled: load_island_enabled(),
            desktop_live_alerts: None,
            helper_mode,
            panel_hosted,
            selected_device_id: initial_device,
            ..Default::default()
        };

        let backend_task = Task::perform(
            async {
                KdeConnectBackend::new()
                    .await
                    .map(Arc::new)
                    .map_err(|e| format!("D-Bus: {e}"))
            },
            |result| match result {
                Ok(backend) => Message::BackendReady(backend),
                Err(error) => Message::BackendError(error),
            },
        )
        .map(cosmic::Action::App);

        (app, backend_task)
    }

    fn on_close_requested(&self, id: cosmic::iced::window::Id) -> Option<Message> {
        Some(Message::PopupClosed(id))
    }

    fn update(&mut self, message: Self::Message) -> Task<Action<Self::Message>> {
        match message {
            Message::TogglePopup => {
                return if let Some(popup_id) = self.popup.take() {
                    destroy_popup(popup_id)
                } else {
                    if self.popup_parent_id().is_none() {
                        self.error = Some("Applet window not ready yet. Please try again.".into());
                        return Task::none();
                    }
                    self.popup_view = PopupView::Home;
                    self.advanced_device = None;
                    self.device_list_open = false;
                    self.pending_unpair = None;
                    self.unpair_error = None;

                    surface::surface_task(surface::action::app_popup(
                        |_| surface::action::LiveSettings::default(),
                        |app: &mut Self| {
                            let parent_id = app
                                .popup_parent_id()
                                .expect("checked before creating popup");
                            let new_id = Id::unique();
                            app.popup.replace(new_id);
                            let mut popup_settings = app.core.applet.get_popup_settings(
                                parent_id,
                                new_id,
                                Some((384, 700)),
                                None,
                                None,
                            );
                            popup_settings.positioner.size_limits = Limits::NONE
                                .min_width(360.0)
                                .max_width(384.0)
                                .min_height(200.0)
                                .max_height(750.0);
                            popup_settings
                        },
                        None,
                    ))
                };
            }
            Message::Resumed | Message::NetworkReady => {
                let resume = matches!(message, Message::Resumed);
                if self.discovery.trigger(Instant::now(), resume) {
                    log::info!("Refreshing devices after {}", if resume { "resume" } else { "network connection" });
                    return self.update(Message::RefreshDevices);
                }
            }
            Message::Poll | Message::RefreshDevices => {
                let force = matches!(message, Message::RefreshDevices);
                if self.polling {
                    self.repoll |= force;
                    return Task::none();
                }
                let Some(backend) = self.backend.clone() else {
                    self.polling = true;
                    return Task::perform(KdeConnectBackend::new(), |result| match result {
                        Ok(b) => Message::BackendReady(Arc::new(b)),
                        Err(e) => Message::PollFailed(e.to_string()),
                    }).map(cosmic::Action::App);
                };
                self.polling = true;
                let owner = self.daemon_owner.clone();
                if force { self.is_discovering = false; }

                return Task::perform(
                    async move {
                        let current = match backend.daemon_owner().await {
                            Ok(owner) => owner,
                            Err(_) => {
                                // GetNameOwner does not activate a stopped service.
                                backend.device_ids().await.map_err(|e| e.to_string())?;
                                backend.daemon_owner().await.map_err(|e| e.to_string())?
                            }
                        };
                        if force || current != owner { backend.invalidate_devices(); }
                        let devices = backend
                            .devices()
                            .await
                            .map_err(|error| format!("devices: {error}"))?;
                        let pairing = backend.pairing_request_ids().await;
                        Ok::<_, String>((devices, pairing, backend.desktop_live_alerts().await, current))
                    },
                    |result| match result {
                        Ok((devices, pairing, live, owner)) => Message::DevicesUpdated(devices, pairing, live, owner),
                        Err(error) => Message::PollFailed(error),
                    },
                )
                .map(cosmic::Action::App);
            }
            Message::PopupClosed(popup_id) => {
                if self.popup.as_ref() == Some(&popup_id) {
                    self.popup = None;
                }
            }
            Message::HelperWindowOpened(window_id) => {
                if self.core.main_window_id() != Some(window_id) {
                    return Task::none();
                }
                log::info!("Island helper: closing auxiliary window {window_id:?}");
                let _ = self.core.set_main_window_id(None);
                return cosmic::iced::window::close(window_id).map(cosmic::Action::App);
            }
            Message::BackendReady(backend) => {
                self.polling = false;
                log::info!("Backend ready");
                self.backend = Some(backend);
                self.error = None;
                return Task::perform(async {}, |_| Message::RefreshDevices)
                    .map(cosmic::Action::App);
            }
            Message::PollFailed(error) => {
                self.polling = false;
                self.backend = None;
                self.daemon_owner.clear();
                self.repoll = false;
                for draft in self.drafts.values_mut() { draft.disconnected(); }
                for device in &mut self.devices { device.is_reachable = false; }
                self.error = Some(error);
                return self.refresh_island();
            }
            Message::DevicesUpdated(devices, pairing_ids, live, owner) => {
                self.polling = false;
                if std::mem::take(&mut self.repoll) {
                    return self.update(Message::RefreshDevices);
                }
                for device in &devices {
                    if self.daemon_owner != owner || !self.devices.iter().any(|old|
                        old.id == device.id && old.is_reachable == device.is_reachable
                            && old.loaded_plugins == device.loaded_plugins) {
                        let interrupted = self.daemon_owner != owner || !device.is_reachable;
                        let draft = self.draft_mut(&device.id);
                        if interrupted {
                            draft.disconnected();
                        } else {
                            draft.invalidate();
                        }
                    }
                }
                self.daemon_owner = owner;
                self.desktop_live_alerts = Some(live);
                log::debug!(
                    "DevicesUpdated: {} devices, {} pairing requests",
                    devices.len(),
                    pairing_ids.len()
                );
                let mut merged = devices;
                for pid in &pairing_ids {
                    if !merged.iter().any(|d| &d.id == pid) {
                        merged.push(crate::model::Device {
                            id: pid.clone(),
                            name: "Unknown device".into(),
                            device_type: DeviceType::Unknown("".into()),
                            is_reachable: true,
                            is_paired: false,
                            pair_state: 2,
                            battery: None,
                            supported_plugins: vec![],
                            loaded_plugins: vec![],
                        });
                    }
                }
                for old in &self.devices {
                    if let Some(new) = merged.iter().find(|d| d.id == old.id) {
                        if old.is_reachable != new.is_reachable {
                            log::info!(
                                "Device '{}' {} (paired={})",
                                new.name,
                                if new.is_reachable {
                                    "became reachable"
                                } else {
                                    "became unreachable"
                                },
                                new.is_paired
                            );
                        }
                    } else {
                        log::debug!("Device '{}' removed", old.name);
                    }
                }
                for new in &merged {
                    if !self.devices.iter().any(|d| d.id == new.id) {
                        log::debug!(
                            "Device '{}' added (reachable={})",
                            new.name,
                            new.is_reachable
                        );
                    }
                }
                self.devices = merged;
                self.pairing_requests = pairing_ids.iter().cloned().collect();
                self.last_sync = Some(std::time::Instant::now());
                if let Some(pending) = &self.pending_unpair {
                    if !self
                        .devices
                        .iter()
                        .any(|d| &d.id == pending && (d.is_paired || d.pair_state == 3))
                    {
                        self.pending_unpair = None;
                    }
                }
                let selection_ok = self
                    .selected_device_id
                    .as_deref()
                    .map(|id| self.devices.iter().any(|d| d.id == *id))
                    .unwrap_or(false);
                if !selection_ok && !self.devices.is_empty() {
                    self.selected_device_id = self
                        .devices
                        .iter()
                        .find(|d| d.is_reachable)
                        .or_else(|| self.devices.first())
                        .map(|d| d.id.clone());
                }
                self.sync_drafts();
                self.error = None;

                let mut tasks = Task::none();

                for pid in &pairing_ids {
                    if self.notified_pair_ids.insert(pid.clone()) {
                        let dev_name = self
                            .devices
                            .iter()
                            .find(|d| d.id == *pid)
                            .map(|d| d.name.clone())
                            .unwrap_or_else(|| "Unknown device".into());
                        log::info!("Pairing request from '{dev_name}' ({pid})");
                        if !self.island_enabled && !live {
                            if let Some(backend) = self.backend.clone() {
                                let name = dev_name;
                                let did = pid.clone();
                                tasks = tasks.chain(
                                    Task::perform(
                                        async move {
                                            backend
                                                .notify(
                                                    "Pairing request",
                                                    &format!("{name} wants to pair"),
                                                    0,
                                                    &["accept", "Accept", "reject", "Reject"],
                                                )
                                                .await
                                                .ok()
                                        },
                                        move |notif_id| {
                                            if let Some(id) = notif_id {
                                                Message::NotifCreated(did, id)
                                            } else {
                                                Message::NoOp
                                            }
                                        },
                                    )
                                    .map(cosmic::Action::App),
                                );
                            }
                        }
                    }
                }
                let popup_open = self.popup.is_some();
                tasks = tasks.chain(self.sync_selected());

                let online = self.selected_device().filter(|d| d.is_paired)
                    .map_or_else(|| self.devices.iter().any(|d| d.is_reachable), |d| d.is_reachable);
                self.auto_discovering = !online;
                let interval = if popup_open { DISCOVERY_INTERVAL_OPEN } else { DISCOVERY_INTERVAL_CLOSED };
                if self.discovery.due(Instant::now(), online, interval) {
                    log::info!("Requesting device discovery while offline");
                    if let Some(backend) = self.backend.clone() {
                        tasks = tasks.chain(
                            Task::perform(
                                async move {
                                    if let Err(error) = backend.force_discovery().await {
                                        log::warn!("Auto-discovery failed: {error}");
                                    }
                                },
                                |_| Message::NoOp,
                            )
                            .map(cosmic::Action::App),
                        );
                    }
                }

                self.notified_pair_ids.retain(|id| pairing_ids.contains(id));

                let island_task = self.refresh_island();
                return tasks.chain(island_task);
            }
            Message::DiscoverDevices => {
                log::info!("DiscoverDevices: starting discovery");
                let Some(backend) = self.backend.clone() else {
                    self.error = Some("KDE Connect backend unavailable".into());
                    return Task::none();
                };
                self.is_discovering = true;
                self.error = None;
                return Task::perform(
                    async move {
                        if let Err(error) = backend.force_discovery().await {
                            log::warn!("Discovery request failed: {error}");
                        }
                        tokio::time::sleep(Duration::from_secs(4)).await;
                    },
                    |_| Message::RefreshDevices,
                )
                .map(cosmic::Action::App);
            }
            Message::BackendError(error) => {
                log::error!("Backend error: {error}");
                self.error = Some(error);
            }
            Message::ShareTextChanged(device_id, value) => {
                self.draft_mut(&device_id).share_text = value;
            }
            Message::ShareUrlChanged(device_id, value) => {
                self.draft_mut(&device_id).share_url = value;
            }
            Message::Screenshot(id) => {
                return Task::perform(uploads::screenshot(), move |r| Message::ReviewFiles(id, r))
                    .map(cosmic::Action::App);
            }
            Message::ReviewFiles(id, files) => {
                if self.selected_device_id.as_ref() != Some(&id) { return Task::none(); }
                self.draft_mut(&id).dropped.clear();
                match files.and_then(|uris| uris.iter().map(|uri| Source::local(uri)).collect()) {
                    Ok(files) => self.draft_mut(&id).dropped = files,
                    Err(error) => self.set_status(&id, error, true),
                }
                self.popup_view = PopupView::Home;
                if self.popup.is_none() { return self.update(Message::TogglePopup); }
            }
            Message::ConfirmFiles(id, send) => {
                let files = std::mem::take(&mut self.draft_mut(&id).dropped);
                if send && self.selected_device_id.as_ref() == Some(&id) {
                    return self.queue_files(id, files);
                }
            }
            Message::RetryUpload(id, token) => {
                if let Some(job) = self.draft_mut(&id).uploads.iter().find(|u| u.id == token) {
                    let file = job.source.clone();
                    return self.queue_files(id, vec![file]);
                }
            }
            Message::UploadStatus(id, token, sent, total, state) => {
                if let Some(job) = self.drafts.get_mut(&id)
                    .and_then(|d| d.uploads.iter_mut().find(|u| u.id == token)) {
                    job.update(sent, total, &state);
                }
            }
            Message::ChooseFolder(device_id) => {
                return Task::perform(pick_files(true), move |result| {
                    Message::FileChooserFinished(device_id, result)
                }).map(cosmic::Action::App);
            }
            Message::ChooseFile(device_id) => {
                let device_id_for_task = device_id.clone();
                return Task::perform(pick_files(false), move |result| {
                    Message::FileChooserFinished(device_id_for_task, result)
                })
                .map(cosmic::Action::App);
            }
            Message::FileChooserFinished(device_id, result) => match result {
                Ok(ActionType::SendFiles(uris, _)) => {
                    match uris.iter().map(|uri| Source::local(uri)).collect::<Result<Vec<_>, _>>() {
                        Ok(files) => return self.queue_files(device_id, files),
                        Err(error) => self.set_status(&device_id, error, true),
                    }
                }
                Ok(action) => return self.update(Message::PerformAction(device_id, action)),
                Err(error) => {
                    if error.to_lowercase().contains("cancel") {
                        let draft = self.draft_mut(&device_id);
                        draft.status = None;
                        draft.status_error = false;
                        draft.status_at = None;
                    } else {
                        self.set_status(&device_id, error, true);
                    }
                }
            },
            Message::PerformAction(device_id, action) => {
                let Some(backend) = self.backend.clone() else {
                    if matches!(&action, ActionType::Seek(_)) {
                        self.draft_mut(&device_id).seek_preview = None;
                    }
                    self.set_status(&device_id, "KDE Connect backend unavailable", true);
                    return Task::none();
                };

                if !is_quiet_action(&action) {
                    let draft = self.draft_mut(&device_id);
                    draft.status = Some("Working…".into());
                    draft.status_error = false;
                    draft.status_at = Some(Instant::now());
                }

                let device_id_for_task = device_id.clone();
                let action_for_task = action.clone();
                let action_for_callback = action.clone();

                return Task::perform(
                    async move {
                        backend
                            .perform_action(&device_id_for_task, &action_for_task)
                            .await
                            .map_err(|e| e.to_string())
                    },
                    move |result| {
                        Message::ActionFinished(
                            device_id.clone(),
                            action_for_callback.clone(),
                            result,
                        )
                    },
                )
                .map(cosmic::Action::App);
            }
            Message::ActionFinished(device_id, action, result) => {
                let device_name = self
                    .devices
                    .iter()
                    .find(|d| d.id == device_id)
                    .map(|d| d.name.clone())
                    .unwrap_or_default();
                let backend = self.backend.clone();

                let was_unpair = matches!(&action, ActionType::Unpair);
                let quiet = is_quiet_action(&action);
                let action_label = action.label().to_string();
                match &result {
                    Ok(message) => log::info!(
                        "Action '{action_label}' on '{device_name}' succeeded: {message}"
                    ),
                    Err(error) => {
                        log::error!("Action '{action_label}' on '{device_name}' failed: {error}")
                    }
                }
                if result.is_ok() {
                    let draft = self.draft_mut(&device_id);
                    match &action {
                        ActionType::ShareText(text) if draft.share_text.trim() == text => draft.share_text.clear(),
                        ActionType::ShareUrl(url) if draft.share_url.trim() == url => draft.share_url.clear(),
                        ActionType::ReplyToNotification(id, text) if draft.selected_notification.as_ref() == Some(id)
                            && &draft.notify_reply_text == text => {
                            draft.notify_reply_text.clear();
                            draft.selected_notification = None;
                        }
                        ActionType::Seek(position) => {
                            draft.player_updated_at = Some(Instant::now());
                            draft.player_request = None;
                            if let Some(player) = draft.player.as_mut() {
                                player.position = *position;
                            }
                            draft.seek_preview = None;
                        }
                        _ => {}
                    }
                } else if matches!(&action, ActionType::Seek(_)) {
                    self.draft_mut(&device_id).seek_preview = None;
                }
                let status_text = match &result {
                    Ok(message) => message.clone(),
                    Err(error) => error.clone(),
                };
                if !quiet || result.is_err() {
                    self.set_status(&device_id, status_text, result.is_err());
                }

                if was_unpair {
                    if self.pending_unpair.as_deref() == Some(device_id.as_str()) {
                        self.pending_unpair = None;
                    }
                    match &result {
                        Ok(_) => self.unpair_error = None,
                        Err(error) => {
                            self.unpair_error =
                                Some((device_id.clone(), format!("Failed to unpair: {error}")));
                        }
                    }
                }

                let notif_msg = match &result {
                    Ok(message) if matches!(action, ActionType::SendFiles(..) | ActionType::ApproveFolder(_) | ActionType::RevokeFolders) => message.clone(),
                    Ok(_) => format!("{action_label} sent successfully"),
                    Err(e) => format!("{action_label} failed: {e}"),
                };
                return Task::perform(
                    async move {
                        if !quiet {
                            if let Some(backend) = backend {
                                let _ = backend
                                    .notify(&format!("{device_name}"), &notif_msg, 0, &[])
                                    .await;
                            }
                        }
                    },
                    |_| Message::RefreshDevices,
                )
                .map(cosmic::Action::App);
            }
            Message::RefreshNotifications(device_id) => {
                let Some(backend) = self.backend.clone() else {
                    return Task::none();
                };
                let did = device_id.clone();
                let at = Instant::now();
                self.draft_mut(&did).snapshot = Some(at);
                return Task::perform(
                    async move { backend.fetch_notifications(&did).await },
                    move |notifs| Message::NotificationsLoaded(device_id, at, notifs),
                )
                .map(cosmic::Action::App);
            }
            Message::PhoneNotificationChanged(device_id, public_id) => {
                let Some(backend) = self.backend.clone() else {
                    return Task::none();
                };
                let did = device_id.clone();
                let pid = public_id.clone();
                let at = Instant::now();
                let draft = self.draft_mut(&did);
                draft.snapshot = None;
                draft.pending.insert(pid.clone(), at);
                return Task::perform(
                    async move { backend.fetch_notification(&did, &pid).await },
                    move |notif| Message::PhoneNotificationFetched(device_id, public_id, at, notif),
                )
                .map(cosmic::Action::App);
            }
            Message::PhoneNotificationFetched(device_id, public_id, at, notif) => {
                let Some(draft) = self.drafts.get_mut(&device_id) else { return Task::none() };
                if draft.pending.get(&public_id) != Some(&at) { return Task::none(); }
                draft.pending.remove(&public_id);
                draft.snapshot = None;
                let key = phone_toast_key(&device_id, &public_id);
                let Some(notif) = notif else {
                    draft.synced = None;
                    log::debug!(
                        "Phone notification {public_id} vanished before it could be fetched"
                    );
                    return Task::none();
                };

                if let Some(old) = draft.notifications.iter_mut().find(|n| n.id == public_id) {
                    if *old == notif { return Task::none(); }
                    *old = notif.clone();
                } else {
                    draft.notifications.push(notif.clone());
                }
                let media_notification = self
                    .drafts
                    .get(&device_id)
                    .and_then(|draft| draft.player.as_ref())
                    .is_some_and(|player| is_media_notification(&notif, Some(player)));

                let call_mirror = notif.reply_id.is_empty()
                    && matches!(notif.app_name.trim(), "Phone" | "Contacts")
                    && self.drafts.get(&device_id).and_then(|d| d.last_call.as_ref())
                        .is_some_and(|(call, _)| at.max(*call).duration_since(at.min(*call)) <= Duration::from_secs(3));
                if notif.silent || is_usb_status(&notif) || call_mirror || is_android_hotspot_status(&notif) || media_notification {
                    self.toast_requests.remove(&key);
                    let island_changed = self.remove_island_notification(&device_id, &public_id);
                    let mut tasks = if island_changed {
                        self.refresh_island()
                    } else {
                        Task::none()
                    };
                    if let Some(id) = self.phone_toasts.remove(&key) {
                        if let Some(backend) = self.backend.clone() {
                            tasks = tasks.chain(
                                Task::perform(
                                    async move {
                                        let _ = backend.close_notification(id).await;
                                    },
                                    |_| Message::NoOp,
                                )
                                .map(cosmic::Action::App),
                            );
                        }
                    }
                    return tasks;
                }

                if self.desktop_live_alerts == Some(true)
                    && is_live_alert_notification(&notif)
                {
                    self.toast_requests.remove(&key);
                    let stale = self.phone_toasts.remove(&key);
                    if let (Some(id), Some(backend)) = (stale, self.backend.clone()) {
                        return Task::perform(
                            async move {
                                let _ = backend.close_notification(id).await;
                            },
                            |_| Message::NoOp,
                        )
                        .map(cosmic::Action::App);
                    }
                    return Task::none();
                }

                if self.island_enabled && self.desktop_live_alerts == Some(false) {
                    self.toast_requests.remove(&key);
                    let stale = self.phone_toasts.remove(&key);
                    self.push_island_notification(island_notification_feed(&device_id, &notif));
                    let mut tasks = self.refresh_island();
                    if let (Some(id), Some(backend)) = (stale, self.backend.clone()) {
                        tasks = tasks.chain(
                            Task::perform(
                                async move {
                                    let _ = backend.close_notification(id).await;
                                },
                                |_| Message::NoOp,
                            )
                            .map(cosmic::Action::App),
                        );
                    }
                    return tasks;
                }

                let Some(backend) = self.backend.clone() else {
                    return Task::none();
                };
                let replaces = self.phone_toasts.get(&key).copied().unwrap_or(0);
                let summary = if notif.app_name.trim().is_empty() {
                    "Phone".to_string()
                } else {
                    truncate_text(notif.app_name.trim(), 64)
                };
                let body = match (notif.title.trim(), notif.text.trim()) {
                    ("", "") => truncate_text(notif.ticker.trim(), 220),
                    ("", text) => truncate_text(text, 220),
                    (title, "") => truncate_text(title, 220),
                    (title, text) => truncate_text(&format!("{title}: {text}"), 220),
                };
                let body = if body.is_empty() {
                    "New notification".to_string()
                } else {
                    body
                };
                let icon = if notif.has_icon && !notif.icon_path.is_empty() {
                    notif.icon_path.clone()
                } else {
                    "io.github.acemythos.Connect-symbolic".to_string()
                };

                log::info!(
                    "Phone notification from '{summary}' on {device_id} (replaces {replaces})"
                );
                let toast_key = key.clone();
                self.toast_requests.insert(key, at);
                return Task::perform(
                    async move {
                        backend
                            .notify_with_icon(&summary, &body, replaces, &[], &icon)
                            .await
                            .map_err(|e| e.to_string())
                    },
                    move |result| Message::PhoneToastShown(toast_key, at, result),
                )
                .map(cosmic::Action::App);
            }
            Message::PhoneToastShown(key, at, result) => {
                let current = self.toast_requests.get(&key) == Some(&at);
                if current { self.toast_requests.remove(&key); }
                match result {
                    Ok(id) if current => { self.phone_toasts.insert(key, id); }
                    Ok(id) if self.phone_toasts.get(&key) != Some(&id) => {
                        if let Some(backend) = self.backend.clone() {
                            return Task::perform(async move { let _ = backend.close_notification(id).await; },
                                |_| Message::NoOp).map(cosmic::Action::App);
                        }
                    }
                    Ok(_) => {}
                    Err(error) => log::warn!("Failed to show phone notification toast: {error}"),
                }
            }
            Message::PhoneNotificationRemoved(device_id, public_id) => {
                let draft = self.draft_mut(&device_id);
                draft.pending.remove(&public_id);
                draft.snapshot = None;
                draft.notifications.retain(|n| n.id != public_id);
                draft.reconcile_selection();
                let key = phone_toast_key(&device_id, &public_id);
                self.toast_requests.remove(&key);
                let island_changed = self.remove_island_notification(&device_id, &public_id);
                let mut tasks = if island_changed {
                    self.refresh_island()
                } else {
                    Task::none()
                };
                if let Some(id) = self.phone_toasts.remove(&key) {
                    if let Some(backend) = self.backend.clone() {
                        tasks = tasks.chain(
                            Task::perform(
                                async move {
                                    let _ = backend.close_notification(id).await;
                                },
                                |_| Message::NoOp,
                            )
                            .map(cosmic::Action::App),
                        );
                    }
                }
                return tasks;
            }
            Message::PhoneNotificationsCleared(device_id) => {
                let draft = self.draft_mut(&device_id);
                draft.snapshot = None;
                draft.pending.clear();
                draft.notifications.clear();
                draft.reconcile_selection();
                let prefix = format!("{device_id}\u{0}");
                self.toast_requests.retain(|key, _| !key.starts_with(&prefix));
                let island_changed = self.clear_transient_island_notifications(&device_id);
                let mut tasks = if island_changed {
                    self.refresh_island()
                } else {
                    Task::none()
                };
                let mut ids = Vec::new();
                self.phone_toasts.retain(|key, id| {
                    if key.starts_with(&prefix) {
                        ids.push(*id);
                        false
                    } else {
                        true
                    }
                });
                if !ids.is_empty() {
                    if let Some(backend) = self.backend.clone() {
                        tasks = tasks.chain(
                            Task::perform(
                                async move {
                                    for id in ids {
                                        let _ = backend.close_notification(id).await;
                                    }
                                },
                                |_| Message::NoOp,
                            )
                            .map(cosmic::Action::App),
                        );
                    }
                }
                return tasks;
            }
            Message::NotificationsLoaded(device_id, at, notifications) => {
                let Some(draft) = self.drafts.get_mut(&device_id) else { return Task::none() };
                if draft.snapshot != Some(at) { return Task::none(); }
                draft.snapshot = None;
                let Some(notifications) = notifications else {
                    draft.synced = None;
                    return Task::none();
                };
                draft.synced = Some(Instant::now());
                draft.notifications = notifications;
                draft.reconcile_selection();
                return self.refresh_island();
            }
            Message::SelectNotification(device_id, internal_id) => {
                let draft = self.draft_mut(&device_id);
                if draft.selected_notification.as_deref() == Some(internal_id.as_str()) {
                    draft.selected_notification = None;
                } else {
                    draft.selected_notification = Some(internal_id);
                    draft.notify_reply_text.clear();
                }
            }
            Message::NotifyReplyChanged(device_id, text) => {
                self.draft_mut(&device_id).notify_reply_text = text;
            }
            Message::SendNotifyReply(device_id, internal_id) => {
                let text = self.draft_mut(&device_id).notify_reply_text.clone();
                if text.trim().is_empty() {
                    return Task::none();
                }
                log::debug!("SendNotifyReply: notif {internal_id}, {} chars", text.len());
                let action = ActionType::ReplyToNotification(internal_id, text);
                return Task::perform(async {}, move |_| Message::PerformAction(device_id, action))
                    .map(cosmic::Action::App);
            }
            Message::DismissNotification(device_id, internal_id) => {
                log::debug!("DismissNotification: notif {internal_id} on {device_id}");
                return Task::perform(async {}, move |_| {
                    Message::PerformAction(device_id, ActionType::DismissNotification(internal_id))
                })
                .map(cosmic::Action::App);
            }
            Message::DismissAllNotifications(device_id) => {
                let backend = self.backend.clone();
                let draft = self.draft_mut(&device_id);
                let notifs = draft.notifications.clone();
                log::debug!(
                    "DismissAllNotifications: {} notifications on {device_id}",
                    notifs.len()
                );
                let Some(backend) = backend else {
                    return Task::none();
                };
                let refresh = device_id.clone();
                return Task::perform(
                    async move {
                        for n in notifs {
                            if let Err(error) = backend
                                .dismiss_notification(&device_id, &n.internal_id)
                                .await
                            {
                                log::warn!(
                                    "Failed to dismiss notification '{}' on {device_id}: {error}",
                                    n.internal_id
                                );
                            }
                        }
                    },
                    move |_| Message::RefreshNotifications(refresh),
                )
                .map(cosmic::Action::App);
            }
            Message::RefreshPlayer(device_id) => {
                if let Some(draft) = self.drafts.get_mut(&device_id) {
                    draft.player_dirty = true;
                    if self.selected_device_id.as_ref() == Some(&device_id) {
                        return self.update(Message::PlayerTick);
                    }
                }
            }
            Message::PlayerResult(device_id, at, player) => {
                let Some(draft) = self.drafts.get_mut(&device_id) else { return Task::none() };
                if draft.player_request != Some(at) { return Task::none(); }
                draft.player_request = None;
                if player.is_none() { return Task::none(); }
                return self.update(Message::PlayerInfoUpdated(device_id, player));
            }
            Message::PlayerInfoUpdated(device_id, player) => {
                let now = Instant::now();
                let is_playing = player.as_ref().is_some_and(|player| player.is_playing);
                let draft = self.draft_mut(&device_id);
                let reset_preview = match (&draft.player, &player) {
                    (_, None) => true,
                    (Some(old), Some(new)) => {
                        old.player != new.player
                            || old.title != new.title
                            || old.length != new.length
                    }
                    (None, Some(_)) => false,
                };
                if reset_preview {
                    draft.seek_preview = None;
                }
                let was_playing = draft.player.as_ref().is_some_and(|p| p.is_playing);
                draft.player = player;
                draft.player_updated_at = Some(now);
                if is_playing || (was_playing && !reset_preview) {
                    draft.player_last_active = Some(now);
                }
                self.prune_media_island_notifications(&device_id);
                return self.refresh_island();
            }
            Message::ConnectivityChanged(device_id) => {
                if let Some(draft) = self.drafts.get_mut(&device_id) {
                    draft.connectivity_at = None;
                    draft.connectivity_request = None;
                    return self.sync_selected();
                }
            }
            Message::ConnectivityUpdated(device_id, at, connectivity) => {
                if let Some(draft) = self.drafts.get_mut(&device_id) {
                    if draft.connectivity_request == Some(at) {
                        draft.connectivity_request = None;
                        draft.connectivity_at = Some(Instant::now());
                        draft.connectivity = connectivity;
                    }
                }
            }
            Message::MediaAction(device_id, action) => {
                return Task::perform(async {}, move |_| {
                    Message::PerformAction(device_id, ActionType::MediaAction(action))
                })
                .map(cosmic::Action::App);
            }
            Message::SeekPreview(device_id, position) => {
                let draft = self.draft_mut(&device_id);
                let length = draft
                    .player
                    .as_ref()
                    .filter(|player| player.can_seek && player.length > 0)
                    .map(|player| player.length);
                let Some(length) = length else {
                    return Task::none();
                };
                draft.seek_preview = Some(position.clamp(0, length));
            }
            Message::SeekCommit(device_id) => {
                let (position, current, can_seek) = {
                    let draft = self.draft_mut(&device_id);
                    (
                        draft.seek_preview,
                        draft.player.as_ref().map(|player| draft.position(player, Instant::now())),
                        draft
                            .player
                            .as_ref()
                            .is_some_and(|player| player.can_seek && player.length > 0),
                    )
                };
                let Some(position) = position else {
                    return Task::none();
                };
                if !can_seek {
                    self.draft_mut(&device_id).seek_preview = None;
                    return Task::none();
                }
                if current.is_some_and(|current| (position - current).abs() < 500) {
                    self.draft_mut(&device_id).seek_preview = None;
                    return Task::none();
                }
                return Task::perform(async {}, move |_| {
                    Message::PerformAction(device_id, ActionType::Seek(position))
                })
                .map(cosmic::Action::App);
            }
            Message::SelectPlayer(device_id, player) => {
                return Task::perform(async {}, move |_| {
                    Message::PerformAction(device_id, ActionType::SelectPlayer(player))
                })
                .map(cosmic::Action::App);
            }
            Message::TransferStarted(device_id, transfer_id, file_name, total_bytes) => {
                log::info!("TransferStarted: '{file_name}' ({total_bytes} bytes) from {device_id} (transfer {transfer_id})");
                let rf = ReceivedFile {
                    device_id: device_id.clone(),
                    file_path: String::new(),
                    file_name,
                    received_at: std::time::SystemTime::now(),
                    unread: false,
                    transfer_id: transfer_id.clone(),
                    progress: 0,
                    active: true,
                    total_bytes,
                };
                self.received_files.entry(device_id).or_default().push(rf);
                self.transfer_failures.remove(&transfer_id);
                return self.refresh_island();
            }
            Message::TransferProgress(device_id, transfer_id, _transferred, _total, percent) => {
                let nkey = format!("transfer:{transfer_id}");
                if let Some(files) = self.received_files.get_mut(&device_id) {
                    if let Some(rf) = files.iter_mut().find(|f| f.transfer_id == transfer_id) {
                        rf.progress = percent.clamp(0, 100) as u32;
                    }
                }
                let island_task = self.refresh_island();
                if self.island_enabled || self.desktop_live_alerts == Some(true) {
                    return island_task;
                }
                let prev = self.last_notif_pct.get(&nkey).copied().unwrap_or(-5);
                let pct_block = (percent / 5) * 5;
                if pct_block <= prev {
                    return island_task;
                }
                self.last_notif_pct.insert(nkey.clone(), pct_block);
                log::debug!("TransferProgress: {transfer_id} at {percent}%");
                if let Some(&notif_id) = self.active_notifs.get(&nkey) {
                    let Some(backend) = self.backend.clone() else {
                        return island_task;
                    };
                    let nk = nkey.clone();
                    return Task::perform(
                        async move {
                            backend
                                .notify(
                                    "Transfer in progress",
                                    &format!("{percent}%"),
                                    notif_id,
                                    &[],
                                )
                                .await
                                .ok()
                        },
                        move |new_id| {
                            if let Some(id) = new_id {
                                Message::NotifCreated(nk, id)
                            } else {
                                Message::NoOp
                            }
                        },
                    )
                    .map(cosmic::Action::App)
                    .chain(island_task);
                } else if self.pending_notif_requests.contains(&nkey) {
                    return island_task;
                } else {
                    self.pending_notif_requests.insert(nkey.clone());
                    let Some(backend) = self.backend.clone() else {
                        return island_task;
                    };
                    let nk = nkey.clone();
                    return Task::perform(
                        async move {
                            backend
                                .notify("Receiving file", &format!("{percent}%"), 0, &[])
                                .await
                                .ok()
                        },
                        move |notif_id| {
                            if let Some(id) = notif_id {
                                Message::NotifCreated(nk, id)
                            } else {
                                Message::NoOp
                            }
                        },
                    )
                    .map(cosmic::Action::App)
                    .chain(island_task);
                }
            }
            Message::TransferFinished(device_id, transfer_id, file_path) => {
                log::info!(
                    "TransferFinished: {file_path} from {device_id} (transfer {transfer_id})"
                );
                let nkey = format!("transfer:{transfer_id}");
                let file_name = file_path
                    .rsplit('/')
                    .next()
                    .unwrap_or(&file_path)
                    .to_string();
                let notif_name = file_name.clone();

                let device_name = self
                    .devices
                    .iter()
                    .find(|d| d.id == device_id)
                    .map(|d| d.name.clone())
                    .unwrap_or_default();

                let files = self.received_files.entry(device_id.clone()).or_default();

                if let Some(rf) = files.iter_mut().find(|f| f.transfer_id == transfer_id) {
                    rf.file_path = file_path.clone();
                    rf.progress = 100;
                    rf.active = false;
                    rf.file_name = file_name;
                    rf.received_at = std::time::SystemTime::now();
                    rf.unread = true;
                } else {
                    files.push(ReceivedFile {
                        device_id: device_id.clone(),
                        file_path: file_path.clone(),
                        file_name,
                        received_at: std::time::SystemTime::now(),
                        unread: true,
                        transfer_id: transfer_id.clone(),
                        progress: 100,
                        active: false,
                        total_bytes: 0,
                    });
                }

                if files.len() > MAX_RECEIVED_HISTORY {
                    files.remove(0);
                }

                self.transfer_failures.remove(&transfer_id);
                let island_task = self.refresh_island();
                if self.island_enabled || self.desktop_live_alerts == Some(true) {
                    self.active_notifs.remove(&nkey);
                    self.pending_notif_requests.remove(&nkey);
                    self.last_notif_pct.remove(&nkey);
                    self.deferred_notifs.remove(&nkey);
                    return island_task;
                }
                let notif_id = self.active_notifs.remove(&nkey).unwrap_or(0);
                self.pending_notif_requests.remove(&nkey);
                self.last_notif_pct.remove(&nkey);
                let dest_path = file_path.trim_start_matches("file://").to_string();
                if notif_id == 0 {
                    self.deferred_notifs
                        .insert(nkey, (device_name, notif_name, dest_path));
                    return island_task;
                }
                let backend = self.backend.clone();
                return Task::perform(
                    async move {
                        let Some(backend) = backend else { return };
                        let _ = backend
                            .notify(
                                &format!("File received from {device_name}"),
                                &format!("{notif_name} → {dest_path}"),
                                notif_id,
                                &[],
                            )
                            .await;
                    },
                    |_| Message::NoOp,
                )
                .map(cosmic::Action::App)
                .chain(island_task);
            }
            Message::TransferFailed(device_id, transfer_id, _error_code, error_string) => {
                let nkey = format!("transfer:{transfer_id}");
                log::warn!("Transfer {transfer_id} failed: {error_string}");
                let file_name = self
                    .received_files
                    .get(&device_id)
                    .and_then(|files| {
                        files
                            .iter()
                            .find(|file| file.transfer_id == transfer_id)
                            .map(|file| file.file_name.clone())
                    })
                    .unwrap_or_else(|| "File".to_string());
                if let Some(files) = self.received_files.get_mut(&device_id) {
                    if let Some(rf) = files.iter_mut().find(|f| f.transfer_id == transfer_id) {
                        rf.active = false;
                    }
                }
                self.transfer_failures.insert(
                    transfer_id.clone(),
                    TransferFailure {
                        file_name,
                        device_id: device_id.clone(),
                        error: error_string.clone(),
                        at: Instant::now(),
                    },
                );
                let island_task = self.refresh_island();
                if self.island_enabled || self.desktop_live_alerts == Some(true) {
                    self.active_notifs.remove(&nkey);
                    self.pending_notif_requests.remove(&nkey);
                    self.last_notif_pct.remove(&nkey);
                    return island_task;
                }
                let notif_id = self.active_notifs.remove(&nkey).unwrap_or(0);
                self.pending_notif_requests.remove(&nkey);
                self.last_notif_pct.remove(&nkey);
                let Some(backend) = self.backend.clone() else {
                    return island_task;
                };
                return Task::perform(
                    async move {
                        let _ = backend
                            .notify("Transfer failed", &error_string, notif_id, &[])
                            .await;
                    },
                    |_| Message::NoOp,
                )
                .map(cosmic::Action::App)
                .chain(island_task);
            }
            Message::FileReceived(device_id, file_path) => {
                log::info!("FileReceived: {file_path} from {device_id}");
                let file_name = file_path
                    .rsplit('/')
                    .next()
                    .unwrap_or(&file_path)
                    .to_string();

                let rf = ReceivedFile {
                    device_id: device_id.clone(),
                    file_path: file_path.clone(),
                    file_name,
                    received_at: std::time::SystemTime::now(),
                    unread: true,
                    transfer_id: String::new(),
                    progress: 100,
                    active: false,
                    total_bytes: 0,
                };

                let files = self.received_files.entry(device_id).or_default();

                if files
                    .iter()
                    .any(|f| f.file_path == file_path && !f.file_path.is_empty())
                {
                    return Task::none();
                }

                files.push(rf);
                if files.len() > MAX_RECEIVED_HISTORY {
                    files.remove(0);
                }
                return self.refresh_island();
            }
            Message::PingReceived(device_id) => {
                log::info!("PingReceived from {device_id}");
                let device_name = self
                    .devices
                    .iter()
                    .find(|d| d.id == device_id)
                    .map(|d| d.name.clone())
                    .unwrap_or_else(|| device_id.clone());
                if let Some(backend) = self.backend.clone() {
                    return Task::perform(
                        async move {
                            let _ = backend
                                .notify(
                                    &format!("Ping from {device_name}"),
                                    "Your device sent a ping!",
                                    0,
                                    &[],
                                )
                                .await;
                        },
                        |_| Message::NoOp,
                    )
                    .map(cosmic::Action::App);
                }
            }
            Message::SetClipboardPreview(enabled) => {
                self.clipboard_preview = enabled;
                if let Ok(c) = CosmicConfig::new(ID, CONFIG_VERSION) {
                    if let Err(e) = c.set("clipboard_preview", enabled) {
                        log::warn!("Could not save clipboard preview preference: {e}");
                    }
                }
            }
            Message::Call(id, event, caller) => {
                // The daemon already posts a desktop alert with the mute action.
                if self.devices.iter().any(|d| d.id == id && d.is_paired && d.is_reachable) {
                    let label = match event.as_str() {
                        "callReceived" => "Incoming call from",
                        "missedCall" => "Missed call from",
                        _ => return Task::none(),
                    };
                    self.draft_mut(&id).last_call = Some((Instant::now(),
                        format!("{label} {}", truncate_text(&caller, 30))));
                }
            }
            Message::OpenSms(id) => {
                if !self.devices.iter().any(|d| d.id == id && d.is_paired && d.is_reachable
                    && d.loaded_plugins.iter().any(|p| p == "kdeconnect_sms")) {
                    self.set_status(&id, "Phone messaging is unavailable", true);
                    return Task::none();
                }
                if let Some(backend) = self.backend.clone() {
                    return Task::perform(async move {
                        match backend.open_sms(&id).await {
                            Ok(()) => Message::NoOp,
                            Err(e) => Message::BackendError(format!("Open Messages: {e}")),
                        }
                    }, |m| m).map(cosmic::Action::App);
                }
            }
            Message::ClipboardReceived(device_id, content) => {
                log::debug!(
                    "ClipboardReceived from {device_id} ({} chars)",
                    content.len()
                );
                let device_name = self
                    .devices
                    .iter()
                    .find(|d| d.id == device_id)
                    .map(|d| d.name.clone())
                    .unwrap_or_else(|| device_id.clone());
                let preview = clipboard_alert(self.clipboard_preview, &content);
                if let Some(backend) = self.backend.clone() {
                    return Task::perform(
                        async move {
                            let _ = backend
                                .notify(&format!("Clipboard from {device_name}"), &preview, 0, &[])
                                .await;
                        },
                        |_| Message::NoOp,
                    )
                    .map(cosmic::Action::App);
                }
            }
            Message::ReceivedFilesViewed(device_id) => {
                if let Some(files) = self.received_files.get_mut(&device_id) {
                    for file in files.iter_mut() {
                        file.unread = false;
                    }
                }
            }
            Message::NotifCreated(key, notif_id) => {
                self.pending_notif_requests.remove(&key);
                if key.contains(':') {
                    if let Some((device_name, notif_name, dest_path)) =
                        self.deferred_notifs.remove(&key)
                    {
                        if let Some(backend) = self.backend.clone() {
                            return Task::perform(
                                async move {
                                    let _ = backend
                                        .notify(
                                            &format!("File received from {device_name}"),
                                            &format!("{notif_name} → {dest_path}"),
                                            notif_id,
                                            &[],
                                        )
                                        .await;
                                },
                                |_| Message::NoOp,
                            )
                            .map(cosmic::Action::App);
                        }
                    } else {
                        self.active_notifs.insert(key, notif_id);
                    }
                } else {
                    log::info!(
                        "Pairing request notification created for '{key}' (notif {notif_id})"
                    );
                    self.pairing_notifs.insert(notif_id, key);
                }
            }
            Message::NotifAction(notif_id, action_key) => {
                if let Some(device_id) = self.pairing_notifs.remove(&notif_id) {
                    log::info!("Pairing action '{action_key}' for {device_id}");
                    self.notified_pair_ids.remove(&device_id);
                    self.pairing_requests.remove(&device_id);
                    let island_task = self.refresh_island();
                    if let Some(backend) = self.backend.clone() {
                        return Task::perform(
                            async move {
                                let result = match action_key.as_str() {
                                    "accept" => backend.accept_pairing(&device_id).await,
                                    "reject" => backend.cancel_pairing(&device_id).await,
                                    _ => Ok(()),
                                };
                                if let Err(error) = result {
                                    log::warn!("Pairing action '{action_key}' failed: {error}");
                                }
                            },
                            |_| Message::RefreshDevices,
                        )
                        .map(cosmic::Action::App)
                        .chain(island_task);
                    }
                    return island_task;
                }
            }
            Message::NoOp => {}
            Message::SelectDevice(id) => {
                if self.devices.iter().any(|d| d.id == id) {
                    self.draft_mut(&id).invalidate();
                    self.selected_device_id = Some(id);
                    self.advanced_device = None;
                    self.device_list_open = false;
                    return self.sync_selected();
                }
            }
            Message::ToggleDeviceList => {
                self.device_list_open = !self.device_list_open;
            }
            Message::IslandReconcile => {
                self.tick_island_seek_preview();
                return self.refresh_island().chain(self.tick_island_hover());
            }
            Message::IslandToggleExpand => {
                return self.toggle_island_expand();
            }
            Message::IslandCollapse => {
                return self.collapse_island();
            }
            Message::IslandDismiss => {
                return self.dismiss_island_feed();
            }
            Message::IslandHoverEnter => {
                return self.island_hover_enter();
            }
            Message::IslandHoverExit => {
                return self.island_hover_exit();
            }
            Message::IslandCursorLeft(id) => {
                if Some(id) == self.island {
                    return self.island_hover_exit();
                }
            }
            Message::IslandExpandIfHovered => {
                if self.island.is_none() || self.island_expanded || !self.island_hovered {
                    return Task::none();
                }
                if self
                    .island_hover_at
                    .is_some_and(|at| at.elapsed() >= ISLAND_HOVER_EXPAND_DELAY)
                {
                    return self.set_island_expanded(true, false);
                }
            }
            Message::IslandCollapseIfIdle => {
                if self.island.is_none()
                    || !self.island_expanded
                    || self.island_hovered
                    || self.island_pinned
                {
                    return Task::none();
                }
                let pairing = self
                    .feed_activity
                    .as_ref()
                    .is_some_and(|activity| activity.kind == FeedKind::Pairing);
                if pairing {
                    return Task::none();
                }
                if self
                    .island_unhover_at
                    .is_some_and(|at| at.elapsed() >= ISLAND_HOVER_COLLAPSE_DELAY)
                {
                    return self.set_island_expanded(false, false);
                }
            }
            Message::IslandSeekPreview(device_id, position) => {
                let length = self
                    .feed_activity
                    .as_ref()
                    .filter(|activity| activity.device_id == device_id && activity.can_seek)
                    .and_then(|activity| activity.length_ms)
                    .filter(|length| *length > 0);
                let Some(length) = length else {
                    return Task::none();
                };
                self.island_seek_preview = Some(position.clamp(0, length));
                self.island_seek_dragging = true;
                self.island_seek_preview_at = Some(Instant::now());
            }
            Message::IslandSeekCommit(device_id) => {
                self.island_seek_dragging = false;
                let (matches, can_seek, current) = self
                    .feed_activity
                    .as_ref()
                    .map(|activity| {
                        (
                            activity.device_id == device_id,
                            activity.can_seek,
                            activity.position_ms,
                        )
                    })
                    .unwrap_or((false, false, None));
                if !matches || !can_seek {
                    self.island_seek_preview = None;
                    return Task::none();
                }
                let Some(position) = self.island_seek_preview else {
                    return Task::none();
                };
                if current.is_some_and(|current| (position - current).abs() < 500) {
                    self.island_seek_preview = None;
                    self.island_seek_preview_at = None;
                    return Task::none();
                }
                self.island_seek_preview_at = Some(Instant::now());
                return Task::perform(async {}, move |_| {
                    Message::PerformAction(device_id, ActionType::Seek(position))
                })
                .map(cosmic::Action::App);
            }
            Message::IslandFrame => {
                if let Some(id) = self.island {
                    let region = self
                        .island_frosted()
                        .then(|| island_blur_region(self.island_morph_at(Instant::now())));
                    return cosmic::iced::runtime::task::effect(
                        cosmic::iced::runtime::Action::PlatformSpecific(PlatformAction::Wayland(
                            WaylandAction::BlurSurface(id, region),
                        )),
                    );
                }
            }
            Message::IslandEqTick => {
                self.island_eq_phase = (self.island_eq_phase + 0.16) % 1.0;
            }
            Message::IslandFeedAction(action) => {
                return self.handle_feed_action(action);
            }
            Message::HelperFeedPoll => {
                if !self.helper_mode {
                    return Task::none();
                }
                let Some((seq, activity)) = crate::island::latest_if_newer(self.helper_feed_seq)
                else {
                    return Task::none();
                };
                self.helper_feed_seq = seq;
                return self.apply_feed(activity);
            }
            Message::HelperExitCheck => {
                if !self.helper_mode {
                    return Task::none();
                }
                if self.feed_activity.is_none() && self.island_hidden_key.is_none()
                    && crate::island::latest_if_newer(self.helper_feed_seq).is_none() {
                    log::info!("Island helper: idle for too long, exiting");
                    std::process::exit(0);
                }
                return Task::none();
            }
            Message::PlayerTick => {
                if self.helper_mode {
                    return Task::none();
                }
                let Some(device_id) = self.selected_device()
                    .filter(|d| d.is_paired && d.is_reachable && d.has_plugin("kdeconnect_mprisremote"))
                    .map(|d| d.id.clone()) else {
                    return self.refresh_island();
                };
                let Some(backend) = self.backend.clone() else {
                    return self.refresh_island();
                };
                let draft = self.draft_mut(&device_id);
                if draft.player_request.is_some() || (!draft.player_dirty &&
                    draft.player_updated_at.is_some_and(|at| at.elapsed() < Duration::from_secs(15))) {
                    return self.refresh_island();
                }
                let at = Instant::now();
                draft.player_request = Some(at);
                draft.player_dirty = false;
                let did = device_id.clone();
                return Task::perform(
                    async move {
                        tokio::time::timeout(Duration::from_millis(1500), backend.player_info(&did))
                            .await
                            .ok()
                            .flatten()
                    },
                    move |player| Message::PlayerResult(device_id, at, player),
                )
                .map(cosmic::Action::App);
            }
            Message::SetCompactPanel(enabled) => {
                self.compact_panel = enabled;
                save_compact_panel(enabled);
            }
            Message::SetIslandEnabled(enabled) => {
                if self.island_enabled == enabled {
                    return Task::none();
                }
                self.island_enabled = enabled;
                save_island_enabled(enabled);
                if self.desktop_live_alerts != Some(false) {
                    return Task::none();
                }
                self.clear_all_island_notifications();
                let mut tasks = self.refresh_island();
                if enabled {
                    if let Some(backend) = self.backend.clone() {
                        let mut toast_ids: Vec<u32> = self.phone_toasts.values().copied().collect();
                        toast_ids.extend(self.active_notifs.values().copied());
                        toast_ids.extend(self.pairing_notifs.keys().copied());
                        toast_ids.sort_unstable();
                        toast_ids.dedup();
                        self.phone_toasts.clear();
                        self.active_notifs.clear();
                        self.pairing_notifs.clear();
                        for id in toast_ids {
                            let backend = backend.clone();
                            tasks = tasks.chain(
                                Task::perform(
                                    async move {
                                        let _ = backend.close_notification(id).await;
                                    },
                                    |_| Message::NoOp,
                                )
                                .map(cosmic::Action::App),
                            );
                        }
                    }
                }
                return tasks;
            }
            Message::SetPopupView(view) => {
                self.popup_view = view;
                self.device_list_open = false;
                if view == PopupView::Device {
                    if let Some(device_id) = self.selected_device_id.clone() {
                        self.mark_files_read(&device_id);
                    }
                }
            }
            Message::SelectShareKind(device_id, kind) => {
                self.draft_mut(&device_id).composer_mode = kind;
            }
            Message::SendShareText(device_id) => {
                let text = self.draft_mut(&device_id).share_text.trim().to_string();
                if text.is_empty() {
                    return Task::none();
                }
                return Task::perform(async {}, move |_| {
                    Message::PerformAction(device_id, ActionType::ShareText(text))
                })
                .map(cosmic::Action::App);
            }
            Message::SendShareUrl(device_id) => {
                let url = self.draft_mut(&device_id).share_url.trim().to_string();
                if url.is_empty() {
                    return Task::none();
                }
                if !is_valid_url(&url) {
                    self.set_status(&device_id, "Enter a valid http(s) URL", true);
                    return Task::none();
                }
                return Task::perform(async {}, move |_| {
                    Message::PerformAction(device_id, ActionType::ShareUrl(url))
                })
                .map(cosmic::Action::App);
            }
            Message::OpenReceivedFile(device_id, path) => {
                let path_for_task = path.clone();
                return Task::perform(
                    async move {
                        tokio::process::Command::new("xdg-open")
                            .arg(path_for_task)
                            .spawn()
                            .map(|_| ())
                            .map_err(|e| e.to_string())
                    },
                    move |result| match result {
                        Ok(()) => Message::NoOp,
                        Err(error) => Message::FileOpenFinished(
                            device_id.clone(),
                            Err(format!("Open failed: {error}")),
                        ),
                    },
                )
                .map(cosmic::Action::App);
            }
            Message::FileOpenFinished(device_id, result) => match result {
                Ok(()) => {}
                Err(error) => self.set_status(&device_id, error, true),
            },
            Message::RequestUnpair(device_id) => {
                self.unpair_error = None;
                self.pending_unpair = Some(device_id);
            }
            Message::CancelUnpair => {
                self.pending_unpair = None;
            }
            Message::ConfirmUnpair => {
                let Some(device_id) = self.pending_unpair.take() else {
                    return Task::none();
                };
                self.unpair_error = None;
                let still_paired = self
                    .devices
                    .iter()
                    .any(|d| d.id == device_id && (d.is_paired || d.pair_state == 3));
                if !still_paired {
                    return Task::none();
                }
                return self.update(Message::PerformAction(device_id, ActionType::Unpair));
            }
            Message::ToggleAdvanced(id) => {
                if self.advanced_device.as_deref() == Some(&id) {
                    self.advanced_device = None;
                } else {
                    self.advanced_device = Some(id);
                }
            }
            Message::Tick => {}
            Message::BoltBlink => {
                self.panel_bolt_dimmed = !self.panel_bolt_dimmed;
            }
        }

        Task::none()
    }

    fn view(&self) -> Element<'_, Self::Message> {
        if self.helper_mode {
            return container(row![])
                .width(Length::Fixed(1.0))
                .height(Length::Fixed(1.0))
                .into();
        }

        let suggested = self.core.applet.suggested_size(false);
        let reachable = self
            .selected_device()
            .map(|device| device.is_reachable)
            .unwrap_or(false);
        let unread: usize = self
            .received_files
            .values()
            .flat_map(|files| files.iter())
            .filter(|file| file.unread)
            .count();

        if self.compact_panel {
            let icon_name = self
                .selected_device()
                .map(|device| device.device_type.icon_name())
                .unwrap_or("phone-symbolic");
            let icon = icon::from_name(icon_name).size(suggested.1.saturating_sub(4));
            let button = self
                .core
                .applet
                .button_from_element(icon, true)
                .on_press_down(Message::TogglePopup);

            let mut tooltip_label = self.panel_preview();
            if self.selected_device_charging() {
                tooltip_label.push_str(" - charging");
            }
            if unread > 0 {
                tooltip_label.push_str(&format!(" - {unread} unread"));
            }
            let tooltip_text = text::caption(tooltip_label).size(SIZE_CAPTION);

            return self.drop_zone(self
                .core
                .applet
                .autosize_window(tooltip(button, tooltip_text, tooltip::Position::Top))
                .into());
        }

        let icon_name = if reachable {
            "io.github.acemythos.Connect-symbolic"
        } else {
            "io.github.acemythos.Connect-off-symbolic"
        };
        let icon = icon::from_name(icon_name).size(suggested.1.saturating_sub(4));

        let preview = text::caption(self.panel_preview()).size(SIZE_CAPTION);
        let mut content = row![icon, preview].spacing(6).align_y(Alignment::Center);

        if self.selected_device_charging() {
            let slot: Element<'_, Message> = if self.panel_bolt_dimmed {
                row![].into()
            } else {
                icon::from_svg_bytes(PANEL_BOLT_SVG)
                    .symbolic(true)
                    .icon()
                    .size(SIZE_CAPTION)
                    .into()
            };
            content = content.push(
                container(slot)
                    .width(Length::Fixed(14.0))
                    .align_x(Alignment::Center),
            );
        }

        if unread > 0 {
            content = content.push(text::caption(format!("({unread})")).size(SIZE_CAPTION));
        }

        let content = container(content).padding([5, 8, 0, 8]);

        let btn = self
            .core
            .applet
            .button_from_element(content, true)
            .width(Length::Shrink)
            .on_press_down(Message::TogglePopup);

        self.drop_zone(self.core.applet.autosize_window(btn).into())
    }

    fn view_window(&self, _id: Id) -> Element<'_, Self::Message> {
        let body = match self.popup_view {
            PopupView::Home => self.render_home_view(),
            PopupView::Alerts => self.render_alerts_view(),
            PopupView::Device => self.render_device_view(),
        };

        let scroll_id = match self.popup_view {
            PopupView::Home => "cosmic-connect-scroll-home",
            PopupView::Alerts => "cosmic-connect-scroll-alerts",
            PopupView::Device => "cosmic-connect-scroll-device",
        };
        let panel = scrollable(
            container(body)
                .padding([0, 20])
                .width(Length::Fill),
        )
        .id(scroll_id)
        .height(Length::Shrink)
        .width(Length::Fill);

        self.core
            .applet
            .popup_container(panel)
            .limits(
                Limits::NONE
                    .min_height(1.)
                    .min_width(360.0)
                    .max_width(384.0)
                    .max_height(750.0),
            )
            .into()
    }

    fn style(&self) -> Option<cosmic::iced::theme::Style> {
        Some(cosmic::applet::style())
    }

    fn subscription(&self) -> Subscription<Message> {
        let mut subscriptions = Vec::new();

        if !self.helper_mode {
            let inner = Subscription::run_with(std::any::TypeId::of::<()>(), |_state| {
                let signals = unfold(ShareSignalState::new(), |mut state| async {
                    let msg = state.next().await;
                    Some((msg, state))
                });

                let notif_actions = unfold(NotificationActionState::new(), |mut state| async {
                    let msg = state.next().await;
                    Some((msg, state))
                });

                use crate::recovery::Event;
                use futures_util::stream::select;
                let recovery = select(
                    Event::Resume.listen().map(|_| Message::Resumed),
                    Event::Connected.listen().map(|_| Message::NetworkReady),
                );
                select(select(signals, notif_actions), recovery)
            });

            subscriptions.push(inner);
            subscriptions.push(time::every(POLL_INTERVAL).map(|_| Message::Poll));
            // The five-second device poll already checks the media fallback deadline.
            // Only animate a visible island or drain a change received during a read.
            if self.feed_activity.is_some() || self.selected_device().is_some_and(|d|
                d.is_paired && d.is_reachable && d.has_plugin("kdeconnect_mprisremote")
                && self.drafts.get(&d.id).is_some_and(|draft| draft.player_dirty)) {
                subscriptions.push(time::every(PLAYER_REFRESH_INTERVAL).map(|_| Message::PlayerTick));
            }
        }

        if self.popup.is_some() {
            subscriptions.push(time::every(Duration::from_millis(500)).map(|_| Message::Tick));
        }

        if self.selected_device_charging() {
            subscriptions.push(time::every(Duration::from_millis(600)).map(|_| Message::BoltBlink));
        }

        if self.helper_mode {
            subscriptions.push(Subscription::run_with("feed", |_| unfold((), |_| async {
                crate::island::FEED_CHANGED.notified().await;
                Some((Message::HelperFeedPoll, ()))
            })));
            if self.feed_activity.is_none() && self.island_hidden_key.is_none() {
                subscriptions.push(time::every(HELPER_HIDDEN_EXIT).map(|_| Message::HelperExitCheck));
            }
            subscriptions
                .push(cosmic::iced::window::open_events().map(Message::HelperWindowOpened));
        }

        if self.island_open() {
            subscriptions
                .push(time::every(ISLAND_RECONCILE_INTERVAL).map(|_| Message::IslandReconcile));
        }

        if let Some(id) = self.island {
            subscriptions.push(cosmic::iced::event::listen_with(
                |event, _status, window| {
                    matches!(
                        event,
                        cosmic::iced::Event::Mouse(cosmic::iced::mouse::Event::CursorLeft)
                    )
                    .then_some(Message::IslandCursorLeft(window))
                },
            ));
            let animating = self.island_morph_animating(Instant::now());
            // Sync on creation, live theme changes and the final animation frame.
            subscriptions.push(Subscription::run_with(
                (id, self.island_frosted(), self.island_expanded, animating),
                |_| {
                    futures_util::stream::once(async { Message::IslandFrame })
                        .chain(futures_util::stream::pending())
                },
            ));
            if animating {
                subscriptions.push(cosmic::iced::window::frames().map(|_| Message::IslandFrame));
            }
        }

        if self.island_eq_active() {
            subscriptions.push(time::every(ISLAND_EQ_INTERVAL).map(|_| Message::IslandEqTick));
        }

        Subscription::batch(subscriptions)
    }
}

fn island_geometry(morph: f32) -> (Rectangle, f32) {
    let width = lerp(ISLAND_PEEK_WIDTH, ISLAND_EXPANDED_WIDTH, morph);
    let bounds = Rectangle {
        x: (ISLAND_CANVAS_WIDTH as f32 - width) / 2.0,
        y: ISLAND_TOP_OFFSET,
        width,
        height: lerp(ISLAND_PEEK_HEIGHT, ISLAND_EXPANDED_HEIGHT, morph),
    };
    (bounds, lerp(ISLAND_PEEK_RADIUS, ISLAND_EXPANDED_RADIUS, morph))
}

fn island_blur_region(morph: f32) -> Vec<Rectangle> {
    let (bounds, radius) = island_geometry(morph);
    let radius = radius.round() as u32;
    surface::corner_radius::rounded_rect_strips(bounds, CornerRadius {
        top_left: radius,
        top_right: radius,
        bottom_left: radius,
        bottom_right: radius,
    })
}

fn island_input_region(zone: IslandZone) -> Option<Vec<Rectangle>> {
    let region = match zone {
        IslandZone::Hidden => Vec::new(),
        IslandZone::Peek => vec![island_geometry(0.0).0],
        IslandZone::Expanded => vec![island_geometry(1.0).0],
    };

    Some(region)
}

fn island_settings(id: Id, zone: IslandZone) -> SctkLayerSurfaceSettings {
    SctkLayerSurfaceSettings {
        id,
        layer: Layer::Top,
        keyboard_interactivity: KeyboardInteractivity::None,
        input_zone: island_input_region(zone),
        anchor: Anchor::TOP,
        output: IcedOutput::Active,
        namespace: "cosmic-connect-island".to_string(),
        margin: IcedMargin {
            top: 0,
            right: 0,
            bottom: 0,
            left: 0,
        },
        size: Some((Some(ISLAND_CANVAS_WIDTH), Some(ISLAND_CANVAS_HEIGHT))),
        exclusive_zone: 0,
        size_limits: Limits::NONE
            .min_width(ISLAND_CANVAS_WIDTH as f32)
            .max_width(ISLAND_CANVAS_WIDTH as f32)
            .min_height(ISLAND_CANVAS_HEIGHT as f32)
            .max_height(ISLAND_CANVAS_HEIGHT as f32),
    }
}

fn island_set_zone(id: Id, zone: IslandZone) -> Task<Action<Message>> {
    cosmic::iced::runtime::task::effect(cosmic::iced::runtime::Action::PlatformSpecific(
        PlatformAction::Wayland(WaylandAction::LayerSurface(LayerSurfaceAction::InputZone {
            id,
            zone: island_input_region(zone),
        })),
    ))
}

fn island_feed_action<'a>(action: &'a FeedAction) -> Element<'a, Action<Message>> {
    let message = Message::IslandFeedAction(action.action.clone());
    let primary = matches!(
        &action.action,
        FeedActionKind::Media(kind) if kind == "PlayPause"
    );
    if action.as_text {
        island_text_button(&action.label, message)
    } else {
        let icon_name = if action.icon.trim().is_empty() {
            "media-playback-start-symbolic"
        } else {
            action.icon.as_str()
        };
        island_icon_button(icon_name, message, primary)
    }
}

fn island_art<'a>(
    path: Option<&str>,
    size: f32,
    radius: f32,
) -> Option<Element<'a, Action<Message>>> {
    let path = path?;
    let path = std::path::Path::new(path);
    if path.as_os_str().is_empty() || !path.is_file() {
        return None;
    }

    Some(
        cosmic::widget::image(cosmic::widget::image::Handle::from_path(path.to_path_buf()))
            .width(Length::Fixed(size))
            .height(Length::Fixed(size))
            .border_radius(radius)
            .into(),
    )
}

fn island_art_or_ring<'a>(
    kind: FeedKind,
    art: Option<&'a str>,
    art_icon: &'a str,
    progress: Option<f32>,
    accent: Color,
    size: f32,
    radius: f32,
) -> Element<'a, Action<Message>> {
    let base =
        island_art(art, size, radius).unwrap_or_else(|| island_icon_chip(art_icon, accent, size));

    if kind != FeedKind::Transfer {
        return base;
    }
    let Some(progress) = progress else {
        return base;
    };

    let ring = container(
        progress_bar::determinate_circular(progress.clamp(0.0, 1.0))
            .size(size)
            .bar_height(3.0),
    )
    .width(Length::Fixed(size))
    .height(Length::Fixed(size))
    .align_x(Alignment::Center)
    .align_y(Alignment::Center);

    Stack::with_children([base, ring.into()]).into()
}

fn island_eq<'a>(phase: f32, accent: Color) -> Element<'a, Action<Message>> {
    let mut bars = row![].spacing(2).align_y(Alignment::Center);

    for (index, scale) in [0.52_f32, 1.0, 0.68, 0.38].into_iter().enumerate() {
        let wave = ((phase + index as f32 * 0.18) * std::f32::consts::TAU).sin() * 0.5 + 0.5;
        let height = (5.0 + wave * 10.0) * scale + 2.0;
        bars = bars.push(
            container(row![])
                .width(Length::Fixed(3.0))
                .height(Length::Fixed(height))
                .style(move |_theme: &cosmic::Theme| iced_container::Style {
                    background: Some(Background::Color(accent)),
                    border: Border {
                        radius: 2.0.into(),
                        ..Default::default()
                    },
                    ..Default::default()
                }),
        );
    }

    container(bars)
        .height(Length::Fixed(16.0))
        .align_y(Alignment::Center)
        .into()
}

fn lerp(start: f32, end: f32, t: f32) -> f32 {
    start + (end - start) * t
}

fn island_morph_animation(target: f32, duration: Duration) -> Animation<f32> {
    Animation::new(target)
        .duration(duration)
        .easing(Easing::EaseOutBack)
}

fn island_icon_chip<'a>(
    icon_name: &'a str,
    accent: Color,
    size: f32,
) -> Element<'a, Action<Message>> {
    container(icon::from_name(icon_name).size((size * 0.5) as u16))
        .width(Length::Fixed(size))
        .height(Length::Fixed(size))
        .align_x(Alignment::Center)
        .align_y(Alignment::Center)
        .style(move |theme: &cosmic::Theme| iced_container::Style {
            icon_color: Some(accent),
            ..theme::Container::primary(theme.cosmic(), theme.transparent)
        })
        .into()
}

fn island_capsule_style(radius: f32) -> impl Fn(&cosmic::Theme) -> iced_container::Style {
    move |theme| {
        let mut style = theme::Container::background(theme.cosmic(), theme.transparent);
        style.border = Border {
            radius: radius.into(),
            width: 1.0,
            color: line_color(theme),
        };
        style
    }
}

fn island_device_chip<'a>(name: String, accent: Color) -> Element<'a, Action<Message>> {
    let dot = container(row![])
        .width(Length::Fixed(5.0))
        .height(Length::Fixed(5.0))
        .style(move |_theme: &cosmic::Theme| iced_container::Style {
            background: Some(Background::Color(accent)),
            border: Border {
                radius: 3.0.into(),
                ..Default::default()
            },
            ..Default::default()
        });

    row![
        dot,
        text::text(name)
            .size(10.5)
            .line_height(LineHeight::Absolute(12.0.into()))
            .class(theme::Text::Custom(muted_text_style)),
    ]
    .spacing(6)
    .align_y(Alignment::Center)
    .into()
}

fn island_icon_button<'a>(
    icon_name: &'a str,
    message: Message,
    primary: bool,
) -> Element<'a, Action<Message>> {
    button::custom(icon::from_name(icon_name).size(15))
        .on_press(Action::App(message))
        .padding(6)
        .class(if primary { theme::Button::Suggested } else { theme::Button::Icon })
        .into()
}

fn island_text_button<'a>(label: &'a str, message: Message) -> Element<'a, Action<Message>> {
    button::custom(text::text(label).size(11.0).line_height(LineHeight::Absolute(13.0.into())))
        .on_press(Action::App(message))
        .padding([5, 10])
        .class(theme::Button::Standard)
        .into()
}

struct ShareSignalState {
    stream: Option<MessageStream>,
}

impl ShareSignalState {
    fn new() -> Self {
        Self { stream: None }
    }

    async fn next(&mut self) -> Message {
        loop {
            if self.stream.is_none() {
                match zbus::Connection::session().await {
                    Ok(conn) => {
                        let rule = match MatchRule::builder()
                            .msg_type(zbus::message::Type::Signal)
                            .path_namespace("/modules/kdeconnect/devices")
                        {
                            Ok(r) => r.build(),
                            Err(e) => {
                                log::warn!("MatchRule build failed: {e}, retrying in 5s");
                                tokio::time::sleep(Duration::from_secs(5)).await;
                                continue;
                            }
                        };
                        match MessageStream::for_match_rule(rule, &conn, None).await {
                            Ok(stream) => {
                                self.stream = Some(stream);
                            }
                            Err(e) => {
                                log::warn!("Signal stream setup failed: {e}, retrying in 5s");
                                tokio::time::sleep(Duration::from_secs(5)).await;
                                continue;
                            }
                        }
                    }
                    Err(e) => {
                        log::warn!("D-Bus connection failed: {e}, retrying in 5s");
                        tokio::time::sleep(Duration::from_secs(5)).await;
                        continue;
                    }
                }
            }

            match self.stream.as_mut().unwrap().next().await {
                Some(Ok(msg)) => {
                    let header = msg.header();
                    let path = match header.path() {
                        Some(p) => p,
                        None => continue,
                    };
                    let path_str = path.as_str();
                    if header.interface().is_some_and(|i| i.as_str() == "org.kde.kdeconnect.device")
                        && header.member().is_some_and(|m| matches!(m.as_str(),
                            "reachableChanged" | "pluginsChanged" | "pairStateChanged" | "nameChanged")) {
                        return Message::RefreshDevices;
                    }
                    let Some((device_id, plugin)) = parse_device_signal_path(path_str) else {
                        continue;
                    };
                    let device_id = device_id.to_string();
                    let plugin = plugin.to_string();
                    let member = match header.member() {
                        Some(m) => m.to_string(),
                        None => continue,
                    };

                    match (plugin.as_str(), member.as_str()) {
                        ("telephony", "callReceived") => {
                            if let Ok((event, number, name)) = msg.body().deserialize::<(String, String, String)>() {
                                return Message::Call(device_id, event, if name.is_empty() { number } else { name });
                            }
                        }
                        ("battery", "refreshed") => return Message::RefreshDevices,
                        ("connectivity_report", "refreshed") => return Message::ConnectivityChanged(device_id),
                        ("mprisremote", "propertiesChanged") => return Message::RefreshPlayer(device_id),
                        ("share", "uploadStatus") => {
                            if let Ok((token, sent, total, state, _name)) =
                                msg.body().deserialize::<(String, u64, u64, String, String)>()
                            {
                                return Message::UploadStatus(device_id, token, sent, total, state);
                            }
                            if let Ok((token, sent, total, state)) =
                                msg.body().deserialize::<(String, u64, u64, String)>()
                            {
                                return Message::UploadStatus(device_id, token, sent, total, state);
                            }
                        }
                        ("share", "shareReceived") => {
                            if let Ok(file_path) = msg.body().deserialize::<String>() {
                                return Message::FileReceived(device_id, file_path);
                            }
                        }
                        ("share", "transferStarted") => {
                            if let Ok((transfer_id, file_name, total_bytes)) =
                                msg.body().deserialize::<(String, String, u64)>()
                            {
                                return Message::TransferStarted(
                                    device_id,
                                    transfer_id,
                                    file_name,
                                    total_bytes,
                                );
                            }
                        }
                        ("share", "transferProgress") => {
                            if let Ok((transfer_id, transferred, total, percent)) =
                                msg.body().deserialize::<(String, u64, u64, i32)>()
                            {
                                return Message::TransferProgress(
                                    device_id,
                                    transfer_id,
                                    transferred,
                                    total,
                                    percent,
                                );
                            }
                        }
                        ("share", "transferFinished") => {
                            if let Ok((transfer_id, url)) =
                                msg.body().deserialize::<(String, String)>()
                            {
                                return Message::TransferFinished(device_id, transfer_id, url);
                            }
                        }
                        ("share", "transferFailed") => {
                            if let Ok((transfer_id, code, error_str)) =
                                msg.body().deserialize::<(String, i32, String)>()
                            {
                                return Message::TransferFailed(
                                    device_id,
                                    transfer_id,
                                    code,
                                    error_str,
                                );
                            }
                        }
                        ("ping", "pingReceived") => {
                            return Message::PingReceived(device_id);
                        }
                        ("clipboard", "clipboardReceived") => {
                            if let Ok(content) = msg.body().deserialize::<String>() {
                                return Message::ClipboardReceived(device_id, content);
                            }
                        }
                        ("notifications", "notificationPosted" | "notificationUpdated") => {
                            if let Ok(public_id) = msg.body().deserialize::<String>() {
                                return Message::PhoneNotificationChanged(device_id, public_id);
                            }
                        }
                        ("notifications", "notificationRemoved") => {
                            if let Ok(public_id) = msg.body().deserialize::<String>() {
                                return Message::PhoneNotificationRemoved(device_id, public_id);
                            }
                        }
                        ("notifications", "allNotificationsRemoved") => {
                            return Message::PhoneNotificationsCleared(device_id);
                        }
                        _ => {}
                    }
                }
                Some(Err(e)) => {
                    log::warn!("Signal stream error: {e}");
                    continue;
                }
                None => {
                    log::info!("Signal stream ended, reconnecting");
                    self.stream = None;
                }
            }
        }
    }
}

struct NotificationActionState {
    stream: Option<MessageStream>,
}

impl NotificationActionState {
    fn new() -> Self {
        Self { stream: None }
    }

    async fn next(&mut self) -> Message {
        loop {
            if self.stream.is_none() {
                match zbus::Connection::session().await {
                    Ok(conn) => {
                        let rule = MatchRule::builder()
                            .msg_type(zbus::message::Type::Signal)
                            .interface("org.freedesktop.Notifications")
                            .unwrap()
                            .member("ActionInvoked")
                            .unwrap()
                            .build();
                        match MessageStream::for_match_rule(rule, &conn, None).await {
                            Ok(stream) => {
                                self.stream = Some(stream);
                            }
                            Err(e) => {
                                log::warn!(
                                    "Notification action stream setup failed: {e}, retrying in 5s"
                                );
                                tokio::time::sleep(Duration::from_secs(5)).await;
                                continue;
                            }
                        }
                    }
                    Err(e) => {
                        log::warn!("D-Bus connection failed: {e}, retrying in 5s");
                        tokio::time::sleep(Duration::from_secs(5)).await;
                        continue;
                    }
                }
            }

            match self.stream.as_mut().unwrap().next().await {
                Some(Ok(msg)) => {
                    let body: Result<(u32, String), _> = msg.body().deserialize();
                    if let Ok((notif_id, action_key)) = body {
                        return Message::NotifAction(notif_id, action_key);
                    }
                }
                Some(Err(e)) => {
                    log::warn!("Notification action stream error: {e}");
                    continue;
                }
                None => {
                    log::info!("Notification action stream ended, reconnecting");
                    self.stream = None;
                }
            }
        }
    }
}

fn clipboard_alert(preview: bool, content: &str) -> String {
    if preview { truncate_text(content, 80) } else { "Clipboard updated".into() }
}

async fn pick_files(folder: bool) -> Result<ActionType, String> {
    let response = SelectedFiles::open_file()
        .title(if folder { "Allow phone to read, write and delete in this folder" } else { "Choose files to send" })
        .accept_label(if folder { "Allow access" } else { "Send" })
        .multiple(!folder)
        .directory(folder)
        .modal(true)
        .send()
        .await
        .map_err(|e| e.to_string())?
        .response()
        .map_err(|e| e.to_string())?;

    let uris = response.uris();
    if uris.is_empty() {
        return Err("Selection cancelled".into());
    }
    let mut size = 0;
    for uri in uris {
        let path = uri.to_file_path().map_err(|_| "Choose local files only")?;
        if folder {
            let path = path.to_str().filter(|s| !s.is_empty()).ok_or("Invalid folder")?;
            return Ok(ActionType::ApproveFolder(path.into()));
        }
        let meta = path.metadata().map_err(|e| e.to_string())?;
        if !meta.is_file() {
            return Err("Select regular files only".into());
        }
        size += meta.len();
    }
    let label = format!("{} file{} · {}", uris.len(), if uris.len() == 1 { "" } else { "s" }, format_bytes(size));
    Ok(ActionType::SendFiles(uris.iter().map(ToString::to_string).collect(), label))
}

#[cfg(test)]
mod tests {
    use super::{
        format_bytes, format_ms, is_live_alert_notification, is_media_notification,
        is_quiet_action, is_valid_url, island_hide_key, island_notification_feed,
        parse_device_signal_path, phone_toast_key, truncate_text, CosmicConnect, DeviceDraft,
        Message, PlayerInfo, PopupView, ShareKind,
    };
    use crate::island::{FeedActionKind, FeedActivity, FeedKind};
    use crate::model::{ActionType, Notification};
    use cosmic::Application;
    use std::time::{Duration, Instant};

    #[test]
    fn island_blur_stays_inside_the_animated_capsule_bounds() {
        for step in 0..=20 {
            let morph = step as f32 / 20.0;
            let (bounds, _) = super::island_geometry(morph);
            let strips = super::island_blur_region(morph);
            assert!(!strips.is_empty());
            for strip in strips {
                assert!(strip.x >= bounds.x && strip.y >= bounds.y);
                assert!(strip.x + strip.width <= bounds.x + bounds.width + 0.001);
                assert!(strip.y + strip.height <= bounds.y + bounds.height + 0.001);
                assert!(strip.y > bounds.y || strip.x > bounds.x);
            }
        }
    }

    #[test]
    fn surfaces_use_the_active_cosmic_palette_in_both_modes() {
        use cosmic::iced::{Background, Color};
        let mut custom = cosmic::Theme::light().cosmic().clone();
        custom.corner_radii.radius_s = [3.0; 4];
        for mut theme in [
            cosmic::Theme::light(),
            cosmic::Theme::dark(),
            cosmic::Theme::custom(std::sync::Arc::new(custom)),
        ] {
            for transparent in [false, true] {
                theme.transparent = transparent;
                let palette = theme.cosmic();
                let island = super::island_capsule_style(23.0)(&theme);
                let card = crate::widgets::card_default(&theme);
                for (style, layer) in [
                    (island, palette.background(transparent)),
                    (card, palette.primary(transparent)),
                ] {
                    assert_eq!(style.background, Some(Background::Color(Color::from(layer.base))));
                    assert_eq!(style.text_color, Some(Color::from(layer.on)));
                }
                assert_eq!(card.border.radius, palette.corner_radii.radius_s.into());
            }
        }
    }

    #[test]
    fn clipboard_is_private_by_default_and_sms_requires_a_connected_device() {
        let mut app = CosmicConnect::default();
        assert_eq!(super::clipboard_alert(app.clipboard_preview, "secret"), "Clipboard updated");
        assert_eq!(super::clipboard_alert(true, "hello"), "hello");
        let _ = app.update(Message::OpenSms("offline".into()));
        assert!(app.drafts["offline"].status_error);
        let _ = app.update(Message::Call("offline".into(), "callReceived".into(), "test".into()));
        assert!(app.drafts["offline"].last_call.is_none());
    }

    #[test]
    fn late_toast_and_reply_results_do_not_replace_newer_state() {
        let mut app = CosmicConnect::default();
        let key = super::phone_toast_key("a", "1");
        let at = Instant::now();
        app.toast_requests.insert(key.clone(), at);
        let _ = app.update(Message::PhoneNotificationRemoved("a".into(), "1".into()));
        let _ = app.update(Message::PhoneToastShown(key, at, Ok(123)));
        assert!(app.phone_toasts.is_empty());
        let draft = app.draft_mut("a");
        draft.selected_notification = Some("one".into());
        draft.notify_reply_text = "new draft".into();
        let _ = app.update(Message::ActionFinished("a".into(),
            ActionType::ReplyToNotification("one".into(), "old".into()), Ok("sent".into())));
        assert_eq!(app.drafts["a"].notify_reply_text, "new draft");
    }

    #[test]
    fn failed_snapshot_preserves_reply_and_successful_removal_clears_it() {
        let mut app = CosmicConnect::default();
        let at = Instant::now();
        let draft = app.draft_mut("a");
        draft.notifications.push(phone_notification("1", "internal"));
        draft.selected_notification = Some("internal".into());
        draft.notify_reply_text = "draft".into();
        draft.snapshot = Some(at);
        let _ = app.update(Message::NotificationsLoaded("a".into(), at, None));
        assert_eq!(app.drafts["a"].notify_reply_text, "draft");
        assert_eq!(app.drafts["a"].notifications.len(), 1);
        app.draft_mut("a").snapshot = Some(at);
        let _ = app.update(Message::NotificationsLoaded("a".into(), at, Some(vec![])));
        assert!(app.drafts["a"].notify_reply_text.is_empty());
    }

    #[test]
    fn changes_merge_by_public_id_and_late_reads_cannot_resurrect_removed_items() {
        let mut app = CosmicConnect::default();
        let at = Instant::now();
        let mut n = phone_notification("1", "internal");
        n.silent = true;
        for title in ["first", "updated", "updated"] {
            n.title = title.into();
            app.draft_mut("a").pending.insert(n.id.clone(), at);
            let _ = app.update(Message::PhoneNotificationFetched("a".into(), n.id.clone(), at, Some(n.clone())));
            assert_eq!(app.drafts["a"].notifications.len(), 1);
            assert_eq!(app.drafts["a"].notifications[0].title, title);
        }
        app.draft_mut("a").snapshot = Some(at);
        app.draft_mut("a").pending.insert(n.id.clone(), at);
        let _ = app.update(Message::PhoneNotificationRemoved("a".into(), n.id.clone()));
        let _ = app.update(Message::NotificationsLoaded("a".into(), at, Some(vec![n.clone()])));
        let _ = app.update(Message::PhoneNotificationFetched("a".into(), n.id.clone(), at, Some(n)));
        assert!(app.drafts["a"].notifications.is_empty());
    }

    #[test]
    fn playback_uses_monotonic_time_and_stops_at_end_or_pause() {
        let at = Instant::now();
        let draft = DeviceDraft { player_updated_at: Some(at), ..Default::default() };
        let mut player = PlayerInfo { length: 5000, position: 1000, is_playing: true, ..Default::default() };
        assert_eq!(draft.position(&player, at + Duration::from_millis(1250)), 2250);
        assert_eq!(draft.position(&player, at + Duration::from_secs(20)), 5000);
        player.is_playing = false;
        assert_eq!(draft.position(&player, at + Duration::from_secs(20)), 1000);
    }

    #[test]
    fn disconnect_invalidates_pending_reads_without_erasing_text() {
        let mut app = CosmicConnect::default();
        let at = Instant::now();
        let draft = app.draft_mut("a");
        draft.player_request = Some(at);
        draft.notify_reply_text = "draft".into();
        let uri = ashpd::url::Url::from_file_path(std::env::current_exe().unwrap()).unwrap();
        draft.uploads.push_back(super::Upload {
            id: "1".into(),
            source: super::Source::local(uri.as_str()).unwrap(),
            state: super::UploadState::Sending(12),
        });
        draft.connectivity_request = Some(at);
        let _ = app.update(Message::PollFailed("offline".into()));
        let _ = app.update(Message::PlayerResult("a".into(), at, Some(PlayerInfo::default())));
        let _ = app.update(Message::ConnectivityUpdated("a".into(), at, Some(Default::default())));
        assert!(app.drafts["a"].player.is_none());
        assert!(app.drafts["a"].connectivity.is_none());
        assert_eq!(app.drafts["a"].uploads[0].state, super::UploadState::Unconfirmed);
        assert_eq!(app.drafts["a"].notify_reply_text, "draft");
    }

    #[test]
    fn popup_parent_id_is_none_before_window_is_ready() {
        let app = CosmicConnect::default();
        assert!(app.popup_parent_id().is_none());
    }

    #[test]
    fn parses_share_ping_and_clipboard_signal_paths() {
        assert_eq!(
            parse_device_signal_path("/modules/kdeconnect/devices/abc/share"),
            Some(("abc", "share"))
        );
        assert_eq!(
            parse_device_signal_path("/modules/kdeconnect/devices/abc/ping"),
            Some(("abc", "ping"))
        );
        assert_eq!(
            parse_device_signal_path("/modules/kdeconnect/devices/abc/clipboard"),
            Some(("abc", "clipboard"))
        );
    }

    #[test]
    fn rejects_nested_notification_signal_paths() {
        assert_eq!(
            parse_device_signal_path("/modules/kdeconnect/devices/abc/notifications/7"),
            None
        );
        assert_eq!(
            parse_device_signal_path("/modules/kdeconnect/notifications/abc/share"),
            None
        );
    }

    #[test]
    fn truncates_on_character_boundaries() {
        assert_eq!(truncate_text("héllo wörld", 5), "héllo…");
        assert_eq!(truncate_text("short", 10), "short");
        assert_eq!(truncate_text("", 5), "");
    }

    #[test]
    fn accepts_only_http_urls_with_a_host() {
        assert!(is_valid_url("https://example.com/path"));
        assert!(is_valid_url("http://localhost:8080"));
        assert!(!is_valid_url("example.com"));
        assert!(!is_valid_url("ftp://example.com"));
        assert!(!is_valid_url("https://"));
        assert!(!is_valid_url("https://bad host"));
    }

    #[test]
    fn formats_media_times_and_sizes() {
        assert_eq!(format_ms(21_465), "0:21");
        assert_eq!(format_ms(223_981), "3:43");
        assert_eq!(format_ms(3_661_000), "1:01:01");
        assert_eq!(format_ms(-1), "0:00");
        assert_eq!(format_bytes(512), "512 B");
        assert_eq!(format_bytes(4_200_000), "4.0 MB");
    }

    #[test]
    fn navigates_views_and_switches_composer_mode() {
        let mut app = CosmicConnect::default();
        app.drafts.insert("dev".to_string(), DeviceDraft::default());

        let _ = app.update(Message::SetPopupView(PopupView::Alerts));
        assert_eq!(app.popup_view, PopupView::Alerts);

        let _ = app.update(Message::SelectShareKind("dev".to_string(), ShareKind::Url));
        assert_eq!(app.drafts["dev"].composer_mode, ShareKind::Url);

        let _ = app.update(Message::SelectNotification(
            "dev".to_string(),
            "n1".to_string(),
        ));
        assert_eq!(
            app.drafts["dev"].selected_notification.as_deref(),
            Some("n1")
        );

        let _ = app.update(Message::SelectNotification(
            "dev".to_string(),
            "n1".to_string(),
        ));
        assert_eq!(app.drafts["dev"].selected_notification, None);
    }

    #[test]
    fn seek_action_is_quiet_and_labelled() {
        let action = ActionType::Seek(12_000);
        assert_eq!(action.label(), "Seek");
        assert!(is_quiet_action(&action));
        assert!(!is_quiet_action(&ActionType::Ring));
    }

    #[test]
    fn seek_preview_clamps_to_track_length() {
        let mut app = CosmicConnect::default();
        app.drafts.insert(
            "dev".to_string(),
            DeviceDraft {
                player: Some(PlayerInfo {
                    can_seek: true,
                    length: 10_000,
                    position: 1_000,
                    ..PlayerInfo::default()
                }),
                ..DeviceDraft::default()
            },
        );

        let _ = app.update(Message::SeekPreview("dev".to_string(), 20_000));
        assert_eq!(app.drafts["dev"].seek_preview, Some(10_000));

        let _ = app.update(Message::SeekPreview("dev".to_string(), -500));
        assert_eq!(app.drafts["dev"].seek_preview, Some(0));
    }

    #[test]
    fn successful_seek_updates_position_without_status_banner() {
        let mut app = CosmicConnect::default();
        app.drafts.insert(
            "dev".to_string(),
            DeviceDraft {
                player: Some(PlayerInfo {
                    can_seek: true,
                    length: 10_000,
                    position: 1_000,
                    ..PlayerInfo::default()
                }),
                seek_preview: Some(5_000),
                ..DeviceDraft::default()
            },
        );

        let _ = app.update(Message::ActionFinished(
            "dev".to_string(),
            ActionType::Seek(5_000),
            Ok("Playback position updated".into()),
        ));

        let draft = &app.drafts["dev"];
        assert_eq!(draft.player.as_ref().unwrap().position, 5_000);
        assert_eq!(draft.seek_preview, None);
        assert!(draft.status.is_none());
    }

    #[test]
    fn failed_seek_clears_preview_and_shows_error() {
        let mut app = CosmicConnect::default();
        app.drafts.insert(
            "dev".to_string(),
            DeviceDraft {
                player: Some(PlayerInfo {
                    can_seek: true,
                    length: 10_000,
                    position: 1_000,
                    ..PlayerInfo::default()
                }),
                seek_preview: Some(5_000),
                ..DeviceDraft::default()
            },
        );

        let _ = app.update(Message::ActionFinished(
            "dev".to_string(),
            ActionType::Seek(5_000),
            Err("seek failed".into()),
        ));

        let draft = &app.drafts["dev"];
        assert_eq!(draft.seek_preview, None);
        assert_eq!(draft.status.as_deref(), Some("seek failed"));
        assert!(draft.status_error);
    }

    #[test]
    fn player_update_keeps_preview_for_same_track_and_clears_on_change() {
        let mut app = CosmicConnect::default();
        app.drafts.insert(
            "dev".to_string(),
            DeviceDraft {
                player: Some(PlayerInfo {
                    player: "Metrolist".into(),
                    title: "Song".into(),
                    length: 10_000,
                    position: 1_000,
                    ..PlayerInfo::default()
                }),
                seek_preview: Some(5_000),
                ..DeviceDraft::default()
            },
        );

        let _ = app.update(Message::PlayerInfoUpdated(
            "dev".to_string(),
            Some(PlayerInfo {
                player: "Metrolist".into(),
                title: "Song".into(),
                length: 10_000,
                position: 2_000,
                ..PlayerInfo::default()
            }),
        ));
        assert_eq!(app.drafts["dev"].seek_preview, Some(5_000));

        let _ = app.update(Message::PlayerInfoUpdated(
            "dev".to_string(),
            Some(PlayerInfo {
                player: "Metrolist".into(),
                title: "Other song".into(),
                length: 10_000,
                position: 0,
                ..PlayerInfo::default()
            }),
        ));
        assert_eq!(app.drafts["dev"].seek_preview, None);
    }

    fn phone_notification(id: &str, internal_id: &str) -> Notification {
        Notification {
            id: id.to_string(),
            internal_id: internal_id.to_string(),
            app_name: "Signal".to_string(),
            title: "Alice".to_string(),
            text: "hey there".to_string(),
            ticker: String::new(),
            icon_path: "/tmp/icon.png".to_string(),
            has_icon: true,
            dismissable: true,
            silent: false,
            reply_id: String::new(),
            actions: Vec::new(),
            ongoing: false,
        }
    }

    fn feed(kind: FeedKind, key: &str, title: &str) -> FeedActivity {
        FeedActivity {
            key: key.to_string(),
            kind,
            device_id: "dev".to_string(),
            title: title.to_string(),
            subtitle: String::new(),
            detail: None,
            art: None,
            icon: String::new(),
            badge: String::new(),
            accent: [0.5, 0.7, 1.0],
            progress: None,
            progress_text: None,
            position_ms: None,
            length_ms: None,
            can_seek: false,
            device_name: String::new(),
            compact: None,
            primary: None,
            actions: Vec::new(),
            expand: false,
            expires_at_ms: None,
        }
    }

    #[test]
    fn ongoing_notification_does_not_starve_the_queue() {
        let mut app = CosmicConnect::default();
        app.island_enabled = true;

        let mut ongoing = phone_notification("2", "22");
        ongoing.ongoing = true;
        let first = island_notification_feed("dev", &ongoing);
        let second = island_notification_feed("dev", &phone_notification("3", "33"));
        app.push_island_notification(first.clone());
        app.push_island_notification(second.clone());

        assert_eq!(
            app.island_notification
                .as_ref()
                .map(|notification| notification.activity.key.clone()),
            Some(first.key.clone())
        );
        assert!(app
            .island_notification
            .as_ref()
            .is_some_and(|notification| notification.expires_at.is_some()));

        app.island_notification.as_mut().unwrap().expires_at =
            Some(Instant::now() - Duration::from_secs(1));
        app.tick_island_notifications();
        assert_eq!(
            app.island_notification
                .as_ref()
                .map(|notification| notification.activity.key.clone()),
            Some(second.key.clone())
        );
    }

    #[test]
    fn dismissing_media_hides_it_until_the_track_changes() {
        let mut app = CosmicConnect::default();
        let track = feed(FeedKind::Media, "media:dev", "Let It Happen");

        app.island_hidden_key = Some(island_hide_key(&track));

        assert!(app.feed_visible(Some(track.clone())).is_none());
        assert!(app
            .feed_visible(Some(feed(FeedKind::Media, "media:dev", "Let It Happen")))
            .is_none());

        let next = app.feed_visible(Some(feed(FeedKind::Media, "media:dev", "Borderline")));
        assert_eq!(next.map(|feed| feed.title), Some("Borderline".to_string()));
        assert!(app.island_hidden_key.is_none());
    }

    #[test]
    fn dismissing_a_notification_lets_the_queue_advance() {
        let mut app = CosmicConnect::default();
        app.island_enabled = true;
        app.desktop_live_alerts = Some(false);

        let first = island_notification_feed("dev", &phone_notification("1", "11"));
        let second = island_notification_feed("dev", &phone_notification("2", "22"));
        app.push_island_notification(first.clone());
        app.push_island_notification(second.clone());
        app.feed_activity = app.current_feed();

        let _ = app.dismiss_island_feed();

        assert_eq!(
            app.current_feed().map(|feed| feed.key),
            Some(second.key.clone())
        );
    }

    #[test]
    fn desktop_live_alerts_retire_the_fallback_without_changing_preference() {
        let mut app = CosmicConnect::default();
        app.island_enabled = true;
        app.desktop_live_alerts = Some(true);
        app.push_island_notification(island_notification_feed("dev", &phone_notification("1", "11")));
        app.feed_activity = app.current_feed();
        assert!(app.feed_activity.is_some());
        let _ = app.refresh_island();
        assert!(app.feed_activity.is_none());
        assert!(app.island_notification.is_none());
        assert!(!app.island_open());
        assert!(app.island_enabled);
    }

    #[test]
    fn pairing_cannot_be_dismissed_from_the_island() {
        let mut app = CosmicConnect::default();
        app.feed_activity = Some(feed(FeedKind::Pairing, "pairing:dev", "Pixel"));

        let _ = app.dismiss_island_feed();

        assert!(app.island_hidden_key.is_none());
    }

    #[test]
    fn media_notification_is_matched_to_the_active_player() {
        let mut notif = phone_notification("2", "7");
        notif.app_name = "Metrolist".to_string();
        notif.ongoing = true;
        let player = PlayerInfo {
            player: "Metrolist".to_string(),
            title: "Let It Happen".to_string(),
            ..PlayerInfo::default()
        };

        assert!(is_media_notification(&notif, Some(&player)));
        assert!(!is_media_notification(&notif, None));

        notif.ongoing = false;
        assert!(!is_media_notification(&notif, Some(&player)));

        notif.ongoing = true;
        notif.app_name = "Signal".to_string();
        assert!(!is_media_notification(&notif, Some(&player)));

        notif.app_name = "Metrolist".to_string();
        let idle_player = PlayerInfo::default();
        assert!(!is_media_notification(&notif, Some(&idle_player)));
    }

    #[test]
    fn island_notification_feed_caps_and_shortens_actions() {
        let mut notif = phone_notification("2", "7");
        notif.dismissable = false;
        notif.actions = vec![
            "Rewind to previous item".to_string(),
            "Play".to_string(),
            "Forward to next item".to_string(),
            "Like".to_string(),
            "Repeat mode off".to_string(),
        ];

        let feed = island_notification_feed("dev", &notif);
        assert_eq!(feed.actions.len(), 3);
        assert_eq!(feed.actions[0].label, "Prev");
        assert_eq!(feed.actions[1].label, "Play");
        assert_eq!(feed.actions[2].label, "Next");
        assert_eq!(
            feed.actions[0].action,
            FeedActionKind::NotificationAction {
                internal_id: "7".to_string(),
                action: "Rewind to previous item".to_string(),
            }
        );
    }

    #[test]
    fn island_notification_feed_carries_phone_notification() {
        let feed = island_notification_feed("dev", &phone_notification("42", "7"));
        assert_eq!(feed.key, "notification:dev:42");
        assert_eq!(feed.kind, FeedKind::Notification);
        assert_eq!(feed.title, "Signal");
        assert_eq!(feed.subtitle, "Alice");
        assert_eq!(feed.detail.as_deref(), Some("hey there"));
        assert_eq!(feed.art.as_deref(), Some("/tmp/icon.png"));
        assert_eq!(feed.badge, "PHONE");
        assert_eq!(feed.actions.len(), 1);
        assert!(matches!(
            &feed.actions[0].action,
            FeedActionKind::DismissNotification(id) if id == "7"
        ));
    }

    #[test]
    fn usb_and_call_mirrors_stay_in_list_without_extra_alerts() {
        for (name, title, seconds, alert) in [
            ("System UI", "USB debugging enabled", 10, false),
            ("System UI", "Charging this device via USB", 10, false),
            ("System UI", "USB port overheating", 0, true),
            ("Phone", "Test", 0, false),
            ("Contacts", "Test", 1, false),
            ("Phone", "Voicemail", 10, true),
            ("Signal", "Test", 0, true),
        ] {
            let mut app = CosmicConnect::default();
            app.island_enabled = true;
            app.desktop_live_alerts = Some(false);
            let mut n = phone_notification("42", "7");
            n.app_name = name.into();
            n.title = title.into();
            let now = Instant::now();
            let at = now + Duration::from_secs(seconds);
            let draft = app.draft_mut("dev");
            draft.last_call = Some((now, "Test".into()));
            draft.pending.insert(n.id.clone(), at);
            let _ = app.update(Message::PhoneNotificationFetched(
                "dev".into(), n.id.clone(), at, Some(n),
            ));
            assert_eq!(app.drafts["dev"].notifications.len(), 1);
            assert_eq!(app.island_notification.is_some(), alert, "{name}: {title}");
        }
    }

    #[test]
    fn hotspot_status_notification_is_suppressed_from_the_island() {
        let mut app = CosmicConnect::default();
        app.island_enabled = true;
        let mut hotspot = phone_notification("42", "7");
        hotspot.app_name = "Android System".to_string();
        hotspot.title = "1 device is connected to your mobile data hotspot.".to_string();
        hotspot.text = "Mobile data used: 119 MB".to_string();
        hotspot.ongoing = true;

        let at = Instant::now();
        app.draft_mut("dev").pending.insert(hotspot.id.clone(), at);
        let _ = app.update(Message::PhoneNotificationFetched(
            "dev".to_string(),
            hotspot.id.clone(),
            at,
            Some(hotspot),
        ));

        assert!(app.island_notification.is_none());
        assert!(app.island_notification_queue.is_empty());
    }

    #[test]
    fn live_alert_notifications_are_classified_like_the_daemon() {
        let plain = phone_notification("1", "11");
        assert!(!is_live_alert_notification(&plain));

        let mut reply = plain.clone();
        reply.reply_id = "reply-1".into();
        assert!(is_live_alert_notification(&reply));

        let mut action = plain.clone();
        action.actions = vec!["Archive".into()];
        assert!(is_live_alert_notification(&action));

        let mut no_internal = action.clone();
        no_internal.internal_id.clear();
        assert!(!is_live_alert_notification(&no_internal));

        let mut ongoing = action.clone();
        ongoing.ongoing = true;
        assert!(!is_live_alert_notification(&ongoing));

        let mut silent = reply.clone();
        silent.silent = true;
        assert!(!is_live_alert_notification(&silent));

        let mut blank = reply.clone();
        blank.title.clear();
        blank.text.clear();
        assert!(!is_live_alert_notification(&blank));
    }

    #[test]
    fn actionable_phone_notification_skips_banner_when_daemon_owns_live_alerts() {
        let mut app = CosmicConnect::default();
        app.island_enabled = true;
        app.desktop_live_alerts = Some(true);
        let mut notif = phone_notification("42", "7");
        notif.reply_id = "reply-1".into();
        let at = Instant::now();
        app.draft_mut("dev").pending.insert(notif.id.clone(), at);

        let _ = app.update(Message::PhoneNotificationFetched(
            "dev".into(),
            notif.id.clone(),
            at,
            Some(notif.clone()),
        ));

        assert_eq!(app.drafts["dev"].notifications, vec![notif]);
        assert!(app.island_notification.is_none());
        assert!(!app
            .toast_requests
            .contains_key(&phone_toast_key("dev", "42")));
    }

    #[test]
    fn island_notification_feed_pins_ongoing_actions() {
        let mut notification = phone_notification("42", "7");
        notification.ongoing = true;
        notification.actions = vec!["Pause".into(), "Cancel".into()];
        let feed = island_notification_feed("dev", &notification);

        assert_eq!(feed.expires_at_ms, None);
        assert_eq!(feed.actions.len(), 3);
        assert!(matches!(
            &feed.actions[0].action,
            FeedActionKind::NotificationAction { internal_id, action }
                if internal_id == "7" && action == "Pause"
        ));
        assert!(matches!(
            &feed.actions[2].action,
            FeedActionKind::DismissNotification(id) if id == "7"
        ));
    }

    #[test]
    fn island_notification_queue_expires_and_advances() {
        let mut app = CosmicConnect::default();
        app.island_enabled = true;

        let first = island_notification_feed("dev", &phone_notification("1", "11"));
        let second = island_notification_feed("dev", &phone_notification("2", "22"));
        app.push_island_notification(first.clone());
        app.push_island_notification(second.clone());

        assert_eq!(
            app.island_notification
                .as_ref()
                .map(|notification| notification.activity.key.as_str()),
            Some(first.key.as_str())
        );
        assert_eq!(app.island_notification_queue.len(), 1);

        app.island_notification.as_mut().unwrap().expires_at =
            Some(Instant::now() - Duration::from_secs(1));
        app.tick_island_notifications();
        assert_eq!(
            app.island_notification
                .as_ref()
                .map(|notification| notification.activity.key.as_str()),
            Some(second.key.as_str())
        );

        assert!(app.remove_island_notification("dev", "2"));
        app.tick_island_notifications();
        assert!(app.island_notification.is_none());
    }

    #[test]
    fn bulk_clear_keeps_ongoing_phone_notification_until_removed() {
        let mut app = CosmicConnect::default();
        app.island_enabled = true;

        let transient = island_notification_feed("dev", &phone_notification("1", "11"));
        let mut hotspot = phone_notification("2", "22");
        hotspot.ongoing = true;
        let ongoing = island_notification_feed("dev", &hotspot);

        app.push_island_notification(transient);
        app.push_island_notification(ongoing.clone());

        assert!(app.clear_transient_island_notifications("dev"));
        app.tick_island_notifications();
        assert_eq!(
            app.island_notification
                .as_ref()
                .map(|notification| notification.activity.key.as_str()),
            Some(ongoing.key.as_str())
        );

        assert!(app.remove_island_notification("dev", "2"));
        app.tick_island_notifications();
        assert!(app.island_notification.is_none());
    }
}
