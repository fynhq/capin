use std::path::PathBuf;

use platform_window::{AutostartState, set_autostart};

use crate::i18n::{Language, t};
use crate::logging::{log_info, log_warn};
use crate::settings_state::{
    self, AppSettings, DoubleClickAction, PinDoubleClickAction, RepeatPinBehavior, WINDOW_PADDINGS,
    WindowBackground,
};
use crate::storage;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsSection {
    General,
    Capture,
    Recording,
    Shortcuts,
}

impl SettingsSection {
    pub const ALL: [Self; 4] = [
        Self::General,
        Self::Capture,
        Self::Recording,
        Self::Shortcuts,
    ];

    pub const fn code(self) -> &'static str {
        match self {
            Self::General => "general",
            Self::Capture => "capture",
            Self::Recording => "recording",
            Self::Shortcuts => "shortcuts",
        }
    }

    pub fn from_code(value: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|section| section.code() == value)
    }

    pub fn title(self, language: Language) -> &'static str {
        t(
            language,
            match self {
                Self::General => "nav.general",
                Self::Capture => "nav.capture",
                Self::Recording => "nav.recording",
                Self::Shortcuts => "nav.shortcuts",
            },
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShortcutSlot {
    Capture,
    Pin,
}

impl ShortcutSlot {
    pub const fn title_key(self) -> &'static str {
        match self {
            Self::Capture => "settings.capture_hotkey",
            Self::Pin => "settings.pin_hotkey",
        }
    }

    pub const fn description_key(self) -> Option<&'static str> {
        match self {
            Self::Capture => None,
            Self::Pin => Some("settings.pin_hotkey_desc"),
        }
    }

    pub fn value(self, settings: &AppSettings) -> &str {
        match self {
            Self::Capture => &settings.capture_hotkey,
            Self::Pin => &settings.pin_hotkey,
        }
    }

    pub fn display(self, settings: &AppSettings) -> String {
        shortcut_display(self.value(settings))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SaveTarget {
    Screenshots,
    Recordings,
}

impl SaveTarget {
    pub const fn title_key(self) -> &'static str {
        match self {
            Self::Screenshots => "settings.save_location",
            Self::Recordings => "settings.recording_location",
        }
    }

    pub fn selected_directory(self, settings: &AppSettings) -> Option<&PathBuf> {
        match self {
            Self::Screenshots => settings.screenshot_dir.as_ref(),
            Self::Recordings => settings.recording_dir.as_ref(),
        }
    }

    pub fn set_directory(self, settings: &mut AppSettings, directory: Option<PathBuf>) {
        match self {
            Self::Screenshots => settings.screenshot_dir = directory,
            Self::Recordings => settings.recording_dir = directory,
        }
    }

    pub fn directory(self, settings: &AppSettings) -> PathBuf {
        match self {
            Self::Screenshots => settings
                .screenshot_dir
                .clone()
                .unwrap_or_else(storage::default_screenshot_dir),
            Self::Recordings => settings
                .recording_dir
                .clone()
                .unwrap_or_else(storage::default_recording_dir),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToggleKind {
    AutoStart,
    HideTray,
    CaptureCursor,
    AnnotationUniformColor,
    PinTextOcr,
    PinQr,
    RecordCursorHighlight,
}

impl ToggleKind {
    pub const fn title_key(self) -> &'static str {
        match self {
            Self::AutoStart => "settings.auto_start",
            Self::HideTray => "settings.hide_tray",
            Self::CaptureCursor => "settings.capture_cursor",
            Self::AnnotationUniformColor => "settings.annotation_uniform_color",
            Self::PinTextOcr => "settings.pin_text_ocr",
            Self::PinQr => "settings.pin_qr",
            Self::RecordCursorHighlight => "settings.record_cursor_highlight",
        }
    }

    pub const fn description_key(self) -> Option<&'static str> {
        match self {
            Self::AutoStart => None,
            Self::HideTray => Some("settings.hide_tray_desc"),
            Self::CaptureCursor => None,
            Self::AnnotationUniformColor => Some("settings.annotation_uniform_color_desc"),
            Self::PinTextOcr => Some("settings.pin_text_ocr_desc"),
            Self::PinQr => None,
            Self::RecordCursorHighlight => Some("settings.record_cursor_highlight_desc"),
        }
    }

    pub const fn refresh_pin(self) -> bool {
        matches!(self, Self::PinTextOcr | Self::PinQr)
    }

    pub fn value(self, settings: &AppSettings) -> bool {
        match self {
            Self::AutoStart => settings.auto_start,
            Self::HideTray => settings.hide_tray,
            Self::CaptureCursor => settings.capture_cursor,
            Self::AnnotationUniformColor => settings.annotation_uniform_color,
            Self::PinTextOcr => settings.pin_text_ocr,
            Self::PinQr => settings.pin_qr,
            Self::RecordCursorHighlight => settings.record_cursor_highlight,
        }
    }

    pub fn apply(self, settings: &mut AppSettings, value: bool) {
        match self {
            Self::AutoStart => settings.auto_start = value,
            Self::HideTray => settings.hide_tray = value,
            Self::CaptureCursor => settings.capture_cursor = value,
            Self::AnnotationUniformColor => settings.annotation_uniform_color = value,
            Self::PinTextOcr => settings.pin_text_ocr = value,
            Self::PinQr => settings.pin_qr = value,
            Self::RecordCursorHighlight => settings.record_cursor_highlight = value,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SelectKind {
    Language,
    WindowBackground,
    WindowPadding,
    RepeatPin,
    DoubleClick,
    PinDoubleClick,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SelectOption {
    pub label: String,
    pub value: u32,
    pub selected: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SettingsNotice {
    AutostartEnabled,
    AutostartDisabled,
    AutostartApproval,
    AutostartFailed,
    AutostartError(String),
    FilenameTemplateInvalid,
    FilenameTemplateSaved,
    ShortcutsNeedModifier,
    ShortcutsInvalid,
    ShortcutsDuplicate,
    ShortcutsUpdated,
    ShortcutsFailed(String),
    FolderPickerFailed(String),
    FolderFailed(String),
    FolderUpdated,
    FolderDefault,
    DiagnosticsCopied,
    #[cfg(target_os = "macos")]
    CapturePermissionDenied,
}

impl SettingsNotice {
    pub fn message(&self, language: Language) -> String {
        match self {
            Self::AutostartEnabled => t(language, "settings.status_autostart_enabled").to_owned(),
            Self::AutostartDisabled => t(language, "settings.status_autostart_disabled").to_owned(),
            Self::AutostartApproval => t(language, "settings.status_autostart_approval").to_owned(),
            Self::AutostartFailed => t(language, "settings.status_autostart_failed").to_owned(),
            Self::AutostartError(error) => format!(
                "{}{}",
                t(language, "settings.status_autostart_failed"),
                error
            ),
            Self::FilenameTemplateInvalid => {
                t(language, "settings.filename_template_invalid").to_owned()
            }
            Self::FilenameTemplateSaved => {
                t(language, "settings.filename_template_saved").to_owned()
            }
            Self::ShortcutsNeedModifier => t(language, "shortcuts.need_modifier").to_owned(),
            Self::ShortcutsInvalid => t(language, "shortcuts.invalid").to_owned(),
            Self::ShortcutsDuplicate => t(language, "shortcuts.duplicate").to_owned(),
            Self::ShortcutsUpdated => t(language, "shortcuts.updated").to_owned(),
            Self::ShortcutsFailed(error) => {
                format!("{}{}", t(language, "shortcuts.failed"), error)
            }
            Self::FolderPickerFailed(error) => {
                format!("{} {}", t(language, "settings.status_picker_failed"), error)
            }
            Self::FolderFailed(error) => {
                format!("{} {}", t(language, "settings.status_folder_failed"), error)
            }
            Self::FolderUpdated => t(language, "settings.status_folder_updated").to_owned(),
            Self::FolderDefault => t(language, "settings.status_folder_default").to_owned(),
            Self::DiagnosticsCopied => t(language, "settings.diagnostics_copied").to_owned(),
            #[cfg(target_os = "macos")]
            Self::CapturePermissionDenied => {
                t(language, "settings.status_capture_permission").to_owned()
            }
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SettingsOutcome {
    pub notice: Option<SettingsNotice>,
    pub clear_status: bool,
    pub refresh_pin: bool,
}

pub fn select_section(section: SettingsSection) {
    settings_state::update(|settings| {
        settings.settings_section = section.code().to_owned();
    });
}

pub fn apply_select(kind: SelectKind, value: u32) -> SettingsOutcome {
    match kind {
        SelectKind::Language => {
            if let Some(language) = Language::ALL.get(value as usize).copied() {
                settings_state::update(|settings| settings.language = language);
                crate::tray::refresh_menu();
            }
        }
        SelectKind::WindowBackground => {
            if let Some(background) = WindowBackground::ALL.get(value as usize).copied() {
                settings_state::update(|settings| settings.window_background = background);
            }
        }
        SelectKind::WindowPadding => {
            if WINDOW_PADDINGS.contains(&value) {
                settings_state::update(|settings| settings.window_padding = value);
            }
        }
        SelectKind::RepeatPin => {
            if let Some(behavior) = RepeatPinBehavior::ALL.get(value as usize).copied() {
                settings_state::update(|settings| settings.repeat_pin = behavior);
            }
        }
        SelectKind::DoubleClick => {
            if let Some(action) = DoubleClickAction::ALL.get(value as usize).copied() {
                settings_state::update(|settings| settings.capture_double_click = action);
            }
        }
        SelectKind::PinDoubleClick => {
            if let Some(action) = PinDoubleClickAction::ALL.get(value as usize).copied() {
                settings_state::update(|settings| settings.pin_double_click = action);
            }
        }
    }
    SettingsOutcome {
        clear_status: true,
        ..Default::default()
    }
}

fn background_label_key(background: WindowBackground) -> &'static str {
    match background {
        WindowBackground::Transparent => "window_background.transparent",
        WindowBackground::White => "window_background.white",
    }
}

fn padding_key(padding: u32) -> &'static str {
    match padding {
        24 => "padding.24",
        48 => "padding.48",
        _ => "padding.96",
    }
}

fn repeat_pin_key(behavior: RepeatPinBehavior) -> &'static str {
    match behavior {
        RepeatPinBehavior::RestoreHistory => "settings.repeat_pin_history",
        RepeatPinBehavior::FlashCurrent => "settings.repeat_pin_flash",
    }
}

fn double_click_key(action: DoubleClickAction) -> &'static str {
    match action {
        DoubleClickAction::NoAction => "double_click.none",
        DoubleClickAction::Copy => "double_click.copy",
        DoubleClickAction::Pin => "double_click.pin",
    }
}

fn pin_double_click_key(action: PinDoubleClickAction) -> &'static str {
    match action {
        PinDoubleClickAction::NoAction => "pin_double_click.none",
        PinDoubleClickAction::Close => "pin_double_click.close",
    }
}

pub fn select_trigger_label(kind: SelectKind, settings: &AppSettings) -> String {
    let language = settings.language;
    match kind {
        SelectKind::Language => settings.language.label().to_owned(),
        SelectKind::WindowBackground => {
            t(language, background_label_key(settings.window_background)).to_owned()
        }
        SelectKind::WindowPadding => settings.window_padding.to_string(),
        SelectKind::RepeatPin => t(language, repeat_pin_key(settings.repeat_pin)).to_owned(),
        SelectKind::DoubleClick => {
            t(language, double_click_key(settings.capture_double_click)).to_owned()
        }
        SelectKind::PinDoubleClick => {
            t(language, pin_double_click_key(settings.pin_double_click)).to_owned()
        }
    }
}

pub fn select_options(kind: SelectKind, settings: &AppSettings) -> Vec<SelectOption> {
    let language = settings.language;
    match kind {
        SelectKind::Language => Language::ALL
            .into_iter()
            .enumerate()
            .map(|(index, option)| SelectOption {
                label: option.label().to_owned(),
                value: index as u32,
                selected: settings.language == option,
            })
            .collect(),
        SelectKind::WindowBackground => WindowBackground::ALL
            .into_iter()
            .enumerate()
            .map(|(index, background)| SelectOption {
                label: t(language, background_label_key(background)).to_owned(),
                value: index as u32,
                selected: settings.window_background == background,
            })
            .collect(),
        SelectKind::WindowPadding => WINDOW_PADDINGS
            .into_iter()
            .map(|padding| SelectOption {
                label: t(language, padding_key(padding)).to_owned(),
                value: padding,
                selected: settings.window_padding == padding,
            })
            .collect(),
        SelectKind::RepeatPin => RepeatPinBehavior::ALL
            .into_iter()
            .enumerate()
            .map(|(index, behavior)| SelectOption {
                label: t(language, repeat_pin_key(behavior)).to_owned(),
                value: index as u32,
                selected: settings.repeat_pin == behavior,
            })
            .collect(),
        SelectKind::DoubleClick => DoubleClickAction::ALL
            .into_iter()
            .enumerate()
            .map(|(index, action)| SelectOption {
                label: t(language, double_click_key(action)).to_owned(),
                value: index as u32,
                selected: settings.capture_double_click == action,
            })
            .collect(),
        SelectKind::PinDoubleClick => PinDoubleClickAction::ALL
            .into_iter()
            .enumerate()
            .map(|(index, action)| SelectOption {
                label: t(language, pin_double_click_key(action)).to_owned(),
                value: index as u32,
                selected: settings.pin_double_click == action,
            })
            .collect(),
    }
}

pub fn apply_toggle(kind: ToggleKind) -> SettingsOutcome {
    let settings = settings_state::get();
    if kind == ToggleKind::AutoStart {
        return autostart_toggle(&settings);
    }
    let value = !kind.value(&settings);
    settings_state::update(|settings| kind.apply(settings, value));
    if kind == ToggleKind::HideTray {
        crate::tray::set_visible(!value);
    }
    SettingsOutcome {
        notice: None,
        clear_status: true,
        refresh_pin: kind.refresh_pin(),
    }
}

fn autostart_toggle(settings: &AppSettings) -> SettingsOutcome {
    let desired = !settings.auto_start;
    let notice = match set_autostart(desired) {
        Ok(AutostartState::Unsupported) => SettingsNotice::AutostartFailed,
        Ok(state) => {
            settings_state::update(|settings| {
                settings.auto_start = desired;
                settings.auto_start_explicit = true;
            });
            autostart_notice(state)
        }
        Err(error) => SettingsNotice::AutostartError(error.to_string()),
    };
    SettingsOutcome {
        notice: Some(notice),
        ..Default::default()
    }
}

fn autostart_notice(state: AutostartState) -> SettingsNotice {
    match state {
        AutostartState::Enabled => SettingsNotice::AutostartEnabled,
        AutostartState::Disabled => SettingsNotice::AutostartDisabled,
        AutostartState::RequiresApproval => SettingsNotice::AutostartApproval,
        AutostartState::Unsupported => SettingsNotice::AutostartFailed,
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ShortcutModifiers {
    pub control: bool,
    pub alt: bool,
    pub shift: bool,
    pub platform: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShortcutRecordResult {
    pub consumed: bool,
    pub finished: bool,
    pub clear_status: bool,
    pub notice: Option<SettingsNotice>,
}

pub fn begin_shortcut_recording() {
    crate::hotkey::set_settings_recording(true);
}

pub fn stop_shortcut_recording() {
    crate::hotkey::set_settings_recording(false);
}

pub fn shortcut_display(stored: &str) -> String {
    crate::hotkey::display_hotkey(stored)
}

pub fn shortcut_registration_error() -> Option<String> {
    crate::hotkey::registration_error()
}

pub fn check_shortcut_modifiers(modifiers: ShortcutModifiers) -> Option<SettingsNotice> {
    if modifiers.control || modifiers.alt || modifiers.platform {
        None
    } else {
        Some(SettingsNotice::ShortcutsNeedModifier)
    }
}

pub fn shortcut_conflict(
    slot: ShortcutSlot,
    settings: &AppSettings,
    stored: &str,
) -> Option<SettingsNotice> {
    let other = match slot {
        ShortcutSlot::Capture => &settings.pin_hotkey,
        ShortcutSlot::Pin => &settings.capture_hotkey,
    };
    (other == stored).then_some(SettingsNotice::ShortcutsDuplicate)
}

pub fn record_shortcut(
    slot: ShortcutSlot,
    key: &str,
    modifiers: ShortcutModifiers,
) -> ShortcutRecordResult {
    if key == "escape" {
        stop_shortcut_recording();
        return ShortcutRecordResult {
            consumed: true,
            finished: true,
            clear_status: true,
            notice: None,
        };
    }
    if let Some(notice) = check_shortcut_modifiers(modifiers) {
        return ShortcutRecordResult {
            consumed: true,
            finished: false,
            clear_status: false,
            notice: Some(notice),
        };
    }
    let Some(stored) = crate::hotkey::shortcut_from_key(
        key,
        modifiers.control,
        modifiers.alt,
        modifiers.shift,
        modifiers.platform,
    ) else {
        return ShortcutRecordResult {
            consumed: true,
            finished: false,
            clear_status: false,
            notice: Some(SettingsNotice::ShortcutsInvalid),
        };
    };
    let settings = settings_state::get();
    if let Some(notice) = shortcut_conflict(slot, &settings, &stored) {
        return ShortcutRecordResult {
            consumed: true,
            finished: false,
            clear_status: false,
            notice: Some(notice),
        };
    }
    let previous_capture = settings.capture_hotkey.clone();
    let previous_pin = settings.pin_hotkey.clone();
    match slot {
        ShortcutSlot::Capture => {
            settings_state::update(|settings| settings.capture_hotkey = stored.clone());
        }
        ShortcutSlot::Pin => {
            settings_state::update(|settings| settings.pin_hotkey = stored.clone());
        }
    }
    stop_shortcut_recording();
    let notice = match crate::hotkey::refresh() {
        Ok(()) => SettingsNotice::ShortcutsUpdated,
        Err(error) => {
            settings_state::update(|settings| {
                settings.capture_hotkey = previous_capture;
                settings.pin_hotkey = previous_pin;
            });
            let _ = crate::hotkey::refresh();
            SettingsNotice::ShortcutsFailed(error)
        }
    };
    ShortcutRecordResult {
        consumed: true,
        finished: true,
        clear_status: false,
        notice: Some(notice),
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FilenameTemplateCommit {
    Empty,
    Unchanged { template: String },
    Saved { template: String },
}

pub fn normalize_filename_template(raw: &str) -> String {
    raw.trim().chars().take(120).collect()
}

pub fn save_filename_template(raw: &str) -> bool {
    let template = normalize_filename_template(raw);
    if template.is_empty() || template == settings_state::get().filename_template {
        return false;
    }
    settings_state::update(|settings| settings.filename_template = template);
    true
}

pub fn commit_filename_template(raw: &str) -> FilenameTemplateCommit {
    let template = normalize_filename_template(raw);
    if template.is_empty() {
        return FilenameTemplateCommit::Empty;
    }
    if template == settings_state::get().filename_template {
        return FilenameTemplateCommit::Unchanged { template };
    }
    settings_state::update(|settings| settings.filename_template = template.clone());
    FilenameTemplateCommit::Saved { template }
}

pub fn apply_directory_choice(
    target: SaveTarget,
    selected: Option<PathBuf>,
    error: Option<String>,
) -> Option<SettingsNotice> {
    if let Some(error) = error {
        return Some(SettingsNotice::FolderPickerFailed(error));
    }
    let directory = selected?;
    if let Err(error) = storage::ensure_directory(&directory) {
        return Some(SettingsNotice::FolderFailed(error.to_string()));
    }
    let directory = Some(directory);
    settings_state::update(|settings| target.set_directory(settings, directory));
    Some(SettingsNotice::FolderUpdated)
}

pub fn reset_directory(target: SaveTarget) -> SettingsNotice {
    settings_state::update(|settings| target.set_directory(settings, None));
    SettingsNotice::FolderDefault
}

pub fn open_directory(target: SaveTarget) -> Result<PathBuf, SettingsNotice> {
    let directory = target.directory(&settings_state::get());
    if let Err(error) = storage::ensure_directory(&directory) {
        return Err(SettingsNotice::FolderFailed(error.to_string()));
    }
    Ok(directory)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecordColorKey {
    Ignored,
    Handled,
    Commit,
    Cancel,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecordColorBuffer {
    buffer: String,
    fresh: bool,
}

impl RecordColorBuffer {
    pub fn new(color: u32) -> Self {
        Self {
            buffer: format!("{color:06x}"),
            fresh: true,
        }
    }

    pub fn set_color(&mut self, color: u32) {
        self.buffer = format!("{color:06x}");
        self.fresh = false;
    }

    pub fn buffer(&self) -> &str {
        &self.buffer
    }

    pub fn fresh(&self) -> bool {
        self.fresh
    }

    pub fn handle_key(&mut self, key: &str, command: bool) -> RecordColorKey {
        match key {
            "escape" => return RecordColorKey::Cancel,
            "enter" => return RecordColorKey::Commit,
            "backspace" | "delete" => {
                if self.fresh {
                    self.buffer.clear();
                    self.fresh = false;
                } else {
                    self.buffer.pop();
                }
                return RecordColorKey::Handled;
            }
            _ => {}
        }
        if !command
            && let Some(ch) = key.chars().next()
            && ch.is_ascii_hexdigit()
        {
            if self.fresh {
                self.buffer.clear();
                self.fresh = false;
            }
            if self.buffer.len() < 6 {
                self.buffer.push(ch.to_ascii_lowercase());
            }
            return RecordColorKey::Handled;
        }
        if command {
            RecordColorKey::Ignored
        } else {
            RecordColorKey::Handled
        }
    }
}

fn parse_hex_color(value: &str) -> Option<u32> {
    let hex = value.trim().trim_start_matches('#');
    if hex.len() != 6 || !hex.chars().all(|ch| ch.is_ascii_hexdigit()) {
        return None;
    }
    let color = u32::from_str_radix(hex, 16).ok()?;
    Some(color & 0x00FF_FFFF)
}

pub fn commit_record_color(buffer: &str) -> Option<u32> {
    let color = parse_hex_color(buffer)?;
    settings_state::update(|settings| settings.record_cursor_highlight_color = color);
    Some(color)
}

pub fn set_record_highlight_color(color: u32) {
    settings_state::update(|settings| settings.record_cursor_highlight_color = color);
}

pub fn preview_record_color(buffer: &str, current: u32) -> u32 {
    let color = parse_hex_color(buffer).unwrap_or(current);
    (color << 8) | 0xFF
}

pub fn diagnostics_report(settings: &AppSettings) -> String {
    let mut report = String::new();
    report.push_str(&crate::build_info::version_label());
    report.push('\n');
    report.push_str(&format!(
        "OS: {} {}\n",
        std::env::consts::OS,
        std::env::consts::ARCH
    ));
    report.push_str(&format!("Language: {:?}\n", settings.language));
    report.push_str(&format!("Capture hotkey: {}\n", settings.capture_hotkey));
    report.push_str(&format!("Pin hotkey: {}\n", settings.pin_hotkey));
    report.push_str(&format!("Autostart: {}\n", settings.auto_start));
    report.push_str(&format!(
        "Filename template: {}\n",
        settings.filename_template
    ));
    report.push_str("Recent log:\n");
    for line in crate::logging::recent_lines(40) {
        report.push_str(&line);
        report.push('\n');
    }
    report
}

pub fn open_log_directory() -> PathBuf {
    let directory = crate::logging::log_directory();
    if let Err(error) = std::fs::create_dir_all(&directory) {
        log_warn!("settings", "failed to create the log directory: {error}");
    }
    log_info!("settings", "opening log directory");
    directory
}

#[cfg(target_os = "macos")]
pub fn open_privacy_pane(pane: platform_window::PrivacyPane) -> (bool, bool) {
    platform_window::open_privacy_settings(pane);
    (
        platform_window::screen_capture_trusted(),
        platform_window::accessibility_trusted(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn section_codes_round_trip() {
        for section in SettingsSection::ALL {
            assert_eq!(SettingsSection::from_code(section.code()), Some(section));
        }
        assert_eq!(SettingsSection::from_code("missing"), None);
    }

    #[test]
    fn toggle_kinds_toggle_their_settings_field() {
        let mut settings = AppSettings::default();
        for kind in [
            ToggleKind::HideTray,
            ToggleKind::CaptureCursor,
            ToggleKind::AnnotationUniformColor,
            ToggleKind::PinTextOcr,
            ToggleKind::PinQr,
            ToggleKind::RecordCursorHighlight,
        ] {
            let before = kind.value(&settings);
            kind.apply(&mut settings, !before);
            assert_eq!(kind.value(&settings), !before);
        }
    }

    #[test]
    fn pin_toggles_request_recognition_refresh() {
        assert!(ToggleKind::PinTextOcr.refresh_pin());
        assert!(ToggleKind::PinQr.refresh_pin());
        assert!(!ToggleKind::CaptureCursor.refresh_pin());
        assert!(!ToggleKind::AutoStart.refresh_pin());
    }

    #[test]
    fn select_options_mark_the_current_value() {
        let settings = AppSettings {
            language: Language::En,
            window_background: WindowBackground::White,
            window_padding: 48,
            ..Default::default()
        };
        let languages = select_options(SelectKind::Language, &settings);
        assert_eq!(languages.len(), Language::ALL.len());
        assert_eq!(languages.iter().filter(|option| option.selected).count(), 1);
        assert_eq!(
            languages
                .iter()
                .find(|option| option.selected)
                .map(|option| option.value),
            Some(1)
        );
        let paddings = select_options(SelectKind::WindowPadding, &settings);
        assert!(
            paddings
                .iter()
                .any(|option| option.value == 48 && option.selected)
        );
        assert_eq!(
            select_trigger_label(SelectKind::WindowPadding, &settings),
            "48"
        );
        let backgrounds = select_options(SelectKind::WindowBackground, &settings);
        assert!(
            backgrounds
                .iter()
                .any(|option| option.value == 1 && option.selected)
        );
        assert_eq!(
            select_trigger_label(SelectKind::WindowBackground, &settings),
            t(Language::En, "window_background.white")
        );
    }

    #[test]
    fn filename_templates_are_trimmed_and_capped() {
        assert_eq!(
            normalize_filename_template("  Shot_{date}  "),
            "Shot_{date}"
        );
        assert_eq!(normalize_filename_template("   "), "");
        let long = "x".repeat(200);
        assert_eq!(normalize_filename_template(&long).chars().count(), 120);
    }

    #[test]
    fn record_color_buffer_replaces_the_fresh_value_on_first_digit() {
        let mut buffer = RecordColorBuffer::new(0xffe082);
        assert_eq!(buffer.buffer(), "ffe082");
        assert!(buffer.fresh());
        assert_eq!(buffer.handle_key("a", false), RecordColorKey::Handled);
        assert_eq!(buffer.buffer(), "a");
        assert!(!buffer.fresh());
        assert_eq!(buffer.handle_key("b", false), RecordColorKey::Handled);
        assert_eq!(buffer.buffer(), "ab");
        assert_eq!(
            buffer.handle_key("backspace", false),
            RecordColorKey::Handled
        );
        assert_eq!(buffer.buffer(), "a");
        assert_eq!(
            buffer.handle_key("backspace", true),
            RecordColorKey::Handled
        );
        assert_eq!(buffer.buffer(), "");
        buffer.set_color(0x00ff00);
        assert_eq!(buffer.handle_key("q", true), RecordColorKey::Ignored);
        assert_eq!(buffer.handle_key("z", false), RecordColorKey::Handled);
        assert_eq!(buffer.handle_key("enter", false), RecordColorKey::Commit);
        assert_eq!(buffer.handle_key("escape", true), RecordColorKey::Cancel);
    }

    #[test]
    fn record_color_preview_falls_back_to_current_color() {
        assert_eq!(preview_record_color("a1b2c3", 0x112233), 0xA1B2C3FF);
        assert_eq!(preview_record_color(" #A1B2C3 ", 0x112233), 0xA1B2C3FF);
        assert_eq!(preview_record_color("xyz", 0x112233), 0x112233FF);
        assert_eq!(preview_record_color("12345", 0x112233), 0x112233FF);
    }

    #[test]
    fn shortcut_validation_requires_modifier_and_unique_slots() {
        let settings = AppSettings::default();
        assert_eq!(
            check_shortcut_modifiers(ShortcutModifiers::default()),
            Some(SettingsNotice::ShortcutsNeedModifier)
        );
        let with_control = ShortcutModifiers {
            control: true,
            ..Default::default()
        };
        assert_eq!(check_shortcut_modifiers(with_control), None);
        assert_eq!(
            shortcut_conflict(ShortcutSlot::Capture, &settings, &settings.pin_hotkey),
            Some(SettingsNotice::ShortcutsDuplicate)
        );
        assert_eq!(
            shortcut_conflict(ShortcutSlot::Capture, &settings, &settings.capture_hotkey),
            None
        );
        assert_eq!(
            shortcut_conflict(ShortcutSlot::Pin, &settings, &settings.capture_hotkey),
            Some(SettingsNotice::ShortcutsDuplicate)
        );
    }

    #[test]
    fn autostart_states_map_to_notices() {
        assert_eq!(
            autostart_notice(AutostartState::Enabled),
            SettingsNotice::AutostartEnabled
        );
        assert_eq!(
            autostart_notice(AutostartState::Disabled),
            SettingsNotice::AutostartDisabled
        );
        assert_eq!(
            autostart_notice(AutostartState::RequiresApproval),
            SettingsNotice::AutostartApproval
        );
        assert_eq!(
            autostart_notice(AutostartState::Unsupported),
            SettingsNotice::AutostartFailed
        );
    }

    #[test]
    fn notices_resolve_localized_text() {
        assert_eq!(
            SettingsNotice::ShortcutsUpdated.message(Language::En),
            t(Language::En, "shortcuts.updated")
        );
        assert!(
            SettingsNotice::ShortcutsFailed("taken".to_owned())
                .message(Language::En)
                .ends_with("taken")
        );
        assert!(
            SettingsNotice::FolderFailed("denied".to_owned())
                .message(Language::En)
                .contains("denied")
        );
        assert!(
            SettingsNotice::AutostartError("boom".to_owned())
                .message(Language::En)
                .ends_with("boom")
        );
    }

    #[test]
    fn diagnostics_report_lists_core_settings() {
        let settings = AppSettings {
            language: Language::En,
            filename_template: "Shot_{date}".to_owned(),
            ..Default::default()
        };
        let report = diagnostics_report(&settings);
        assert!(report.contains("Shot_{date}"));
        assert!(report.contains("Language: En"));
        assert!(report.contains("Recent log:"));
    }
}
