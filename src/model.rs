use chrono::{DateTime, Local, TimeZone};
use quick_xml::events::Event;
use quick_xml::Reader;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

const MAX_ITEMS: usize = 100;
const MAX_DISMISSED: usize = 500;
const MAX_CRASH_LOG_BYTES: u64 = 512 * 1024;
const FILETIME_UNIX_EPOCH: i64 = 116_444_736_000_000_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum NotifKind {
    Approval,
    Question,
    Finished,
    ManualUnread,
    Other,
}

impl NotifKind {
    pub fn is_action_required(self) -> bool {
        matches!(self, NotifKind::Approval | NotifKind::Question)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NotifItem {
    pub key: String,
    pub app_id: String,
    pub kind: NotifKind,
    pub badge: String,
    pub title: String,
    pub body: String,
    pub conversation_hint: Option<String>,
    pub arrival_unix_secs: i64,
    pub arrival_filetime: i64,
    #[serde(default)]
    pub read: bool,
    #[serde(default)]
    pub conversation_id: Option<String>,
    #[serde(default)]
    pub manual_unread_floor: i64,
}

impl NotifItem {
    pub fn is_antigravity(&self) -> bool {
        self.app_id.to_ascii_lowercase().contains("antigravity")
    }

    pub fn apply_conversation_hint(&mut self, hint: String) -> bool {
        let trimmed = hint.trim();
        if trimmed.is_empty() {
            return false;
        }
        let changed = self.conversation_hint.as_deref() != Some(trimmed);
        self.conversation_hint = Some(trimmed.to_string());
        if self.kind == NotifKind::Approval
            && (self.title == "请求授权" || self.title.starts_with("请求授权 · "))
        {
            let next_title = format!("请求授权 · {trimmed}");
            if self.title != next_title {
                self.title = next_title;
                return true;
            }
        } else if self.kind == NotifKind::Question
            && (self.title == "智能体提问"
                || self.title == "待回答"
                || self.title.starts_with("待回答 · ")
                || is_question_title(&self.title))
        {
            let next_title = format!("待回答 · {trimmed}");
            if self.title != next_title {
                self.title = next_title;
                return true;
            }
        }
        changed
    }

    pub fn apply_conversation_info(
        &mut self,
        conv_id: Option<String>,
        hint: Option<String>,
    ) -> bool {
        let mut changed = false;
        if let Some(id) = conv_id {
            let trimmed = id.trim();
            if !trimmed.is_empty() && self.conversation_id.as_deref() != Some(trimmed) {
                self.conversation_id = Some(trimmed.to_string());
                changed = true;
            }
        }
        if let Some(h) = hint {
            if self.apply_conversation_hint(h) {
                changed = true;
            }
        }
        changed
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum DockEdge {
    #[default]
    Right,
    Left,
    Top,
    Bottom,
}

impl DockEdge {
    pub fn code(&self) -> &'static str {
        match self {
            DockEdge::Right => "R",
            DockEdge::Left => "L",
            DockEdge::Top => "T",
            DockEdge::Bottom => "B",
        }
    }

    pub fn is_horizontal(&self) -> bool {
        matches!(self, DockEdge::Top | DockEdge::Bottom)
    }

    pub fn open_chevron(&self) -> &'static str {
        match self {
            DockEdge::Right => "‹",
            DockEdge::Left => "›",
            DockEdge::Top => "▾",
            DockEdge::Bottom => "▴",
        }
    }

    pub fn close_chevron(&self) -> &'static str {
        match self {
            DockEdge::Right => "›",
            DockEdge::Left => "‹",
            DockEdge::Top => "▴",
            DockEdge::Bottom => "▾",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum DockMonitorPref {
    #[default]
    Secondary,
    Primary,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum DragStyle {
    #[default]
    Morph,
    Platen,
    Beacon,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    pub x: Option<i32>,
    pub y: Option<i32>,
    pub width: Option<i32>,
    pub height: Option<i32>,
    #[serde(default = "default_true")]
    pub topmost: bool,
    #[serde(default = "default_true")]
    pub auto_jump_conversation: bool,
    #[serde(
        default = "default_jump_search_timeout_ms",
        alias = "jump_enter_delay_ms"
    )]
    pub jump_search_timeout_ms: u64,
    #[serde(default)]
    pub dock_edge: DockEdge,
    #[serde(default = "default_true")]
    pub peek_auto_hide: bool,
    #[serde(default = "default_top_dwell_ms")]
    pub top_dwell_ms: u32,
    #[serde(default)]
    pub dock_offset_dip: Option<f32>,
    #[serde(default)]
    pub dock_monitor: DockMonitorPref,
    #[serde(default)]
    pub dock_monitor_device: Option<String>,
    #[serde(default)]
    pub drag_style: DragStyle,
}

fn default_true() -> bool {
    true
}

fn default_jump_search_timeout_ms() -> u64 {
    1200
}

fn default_top_dwell_ms() -> u32 {
    320
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            x: None,
            y: None,
            width: None,
            height: None,
            topmost: true,
            auto_jump_conversation: true,
            jump_search_timeout_ms: default_jump_search_timeout_ms(),
            dock_edge: DockEdge::default(),
            peek_auto_hide: true,
            top_dwell_ms: default_top_dwell_ms(),
            dock_offset_dip: None,
            dock_monitor: DockMonitorPref::default(),
            dock_monitor_device: None,
            drag_style: DragStyle::default(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManualUnreadInput {
    pub conv_id: String,
    pub title: String,
    pub mtime_secs: i64,
    pub mtime_filetime: i64,
    pub last_user_view_secs: Option<i64>,
    pub is_fresh_transition: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ManualUnreadSyncResult {
    pub changed: bool,
    pub silent_keys: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct HistoryStore {
    #[serde(default)]
    pub items: Vec<NotifItem>,
    #[serde(default)]
    pub dismissed_keys: Vec<String>,
    #[serde(default)]
    pub handled_manual_unread: HashMap<String, i64>,
}

impl HistoryStore {
    /// Merges newly fetched notifications into history.
    /// Returns `true` if at least one new item was inserted.
    pub fn merge_fetched(&mut self, fetched: Vec<NotifItem>) -> bool {
        let dismissed: HashSet<&str> = self.dismissed_keys.iter().map(String::as_str).collect();
        let mut existing: HashSet<String> = self.items.iter().map(|i| i.key.clone()).collect();
        let mut changed = false;

        for item in fetched {
            if !item.is_antigravity() || dismissed.contains(item.key.as_str()) {
                continue;
            }
            if existing.insert(item.key.clone()) {
                self.items.push(item);
                changed = true;
            }
        }

        if changed {
            self.items
                .sort_by(|a, b| b.arrival_filetime.cmp(&a.arrival_filetime));
            if self.items.len() > MAX_ITEMS {
                self.items.truncate(MAX_ITEMS);
            }
        }

        changed
    }

    pub fn dismiss(&mut self, key: &str) -> bool {
        let before = self.items.len();
        self.items.retain(|i| i.key != key);
        if self.items.len() != before {
            self.push_dismissed(key.to_string());
            true
        } else {
            false
        }
    }

    pub fn clear_read(&mut self) -> usize {
        let removed: Vec<String> = self
            .items
            .iter()
            .filter(|i| i.read)
            .map(|i| i.key.clone())
            .collect();
        if removed.is_empty() {
            return 0;
        }
        self.items.retain(|i| !i.read);
        let count = removed.len();
        for key in removed {
            self.push_dismissed(key);
        }
        count
    }

    pub fn mark_read_single(&mut self, key: &str) -> bool {
        for item in &mut self.items {
            if item.key == key {
                if !item.read || item.manual_unread_floor != 0 {
                    item.read = true;
                    item.manual_unread_floor = 0;
                    return true;
                }
                return false;
            }
        }
        false
    }

    pub fn mark_all_read(&mut self) -> bool {
        let mut changed = false;
        for item in &mut self.items {
            if !item.read || item.manual_unread_floor != 0 {
                item.read = true;
                item.manual_unread_floor = 0;
                changed = true;
            }
        }
        changed
    }

    pub fn toggle_read_with_view_floor(
        &mut self,
        key: &str,
        current_view_secs: Option<i64>,
    ) -> Option<bool> {
        for item in &mut self.items {
            if item.key == key {
                if item.read {
                    item.read = false;
                    item.manual_unread_floor =
                        current_view_secs.unwrap_or(0).max(item.arrival_unix_secs);
                } else {
                    item.read = true;
                    item.manual_unread_floor = 0;
                }
                return Some(item.read);
            }
        }
        None
    }

    pub fn set_conversation_info(
        &mut self,
        key: &str,
        conv_id: Option<String>,
        hint: Option<String>,
    ) -> bool {
        for item in &mut self.items {
            if item.key == key {
                return item.apply_conversation_info(conv_id, hint);
            }
        }
        false
    }

    pub fn upgrade_legacy_items(&mut self) -> bool {
        let mut changed = false;
        for item in &mut self.items {
            if item.is_antigravity()
                && item.kind == NotifKind::Other
                && is_question_title(&item.title)
            {
                item.kind = NotifKind::Question;
                item.badge = "待回答".to_string();
                item.title = match item
                    .conversation_hint
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    Some(h) => format!("待回答 · {h}"),
                    None => "智能体提问".to_string(),
                };
                changed = true;
            }
        }
        changed
    }

    pub fn sync_manual_unread(
        &mut self,
        active: &[ManualUnreadInput],
        active_ids: &HashSet<String>,
        is_initial: bool,
        now_secs: i64,
    ) -> ManualUnreadSyncResult {
        let mut changed = false;
        let mut silent_keys = Vec::new();
        let mut needs_sort = false;

        // 1. Cleared (marked_as_unread: true -> false or pbtxt removed)
        let cleared: Vec<String> = self
            .handled_manual_unread
            .keys()
            .filter(|cid| !active_ids.contains(cid.as_str()))
            .cloned()
            .collect();
        for cid in cleared {
            self.handled_manual_unread.remove(&cid);
            changed = true;
            for item in &mut self.items {
                if !item.read
                    && item.is_antigravity()
                    && item.conversation_id.as_deref() == Some(cid.as_str())
                {
                    item.read = true;
                    item.manual_unread_floor = 0;
                }
            }
        }

        // 2. Active marked_as_unread: true items
        for sig in active {
            let eff_secs = if sig.mtime_secs > 0 {
                sig.mtime_secs
            } else {
                now_secs
            };
            let eff_ft = if sig.mtime_filetime > FILETIME_UNIX_EPOCH {
                sig.mtime_filetime
            } else {
                unix_secs_to_filetime(eff_secs)
            };
            let prev_stamp = self.handled_manual_unread.get(&sig.conv_id).copied();
            let should_trigger = if is_initial {
                prev_stamp != Some(eff_ft)
            } else {
                sig.is_fresh_transition || prev_stamp.is_none()
            };

            if !should_trigger {
                if prev_stamp != Some(eff_ft) {
                    self.handled_manual_unread
                        .insert(sig.conv_id.clone(), eff_ft);
                    changed = true;
                }
                if !sig.title.is_empty() {
                    for item in &mut self.items {
                        if !item.read
                            && item.is_antigravity()
                            && item.kind == NotifKind::ManualUnread
                            && item.conversation_id.as_deref() == Some(sig.conv_id.as_str())
                            && (item.title != sig.title
                                || item.conversation_hint.as_deref() != Some(sig.title.as_str()))
                        {
                            item.title = sig.title.clone();
                            item.conversation_hint = Some(sig.title.clone());
                            changed = true;
                        }
                    }
                }
                continue;
            }

            self.handled_manual_unread
                .insert(sig.conv_id.clone(), eff_ft);
            changed = true;
            let floor = sig.last_user_view_secs.unwrap_or(0).max(eff_secs);

            // (a) Already has an unread Antigravity item for this conversation
            if let Some(unread_idx) = self.items.iter().position(|i| {
                !i.read
                    && i.is_antigravity()
                    && i.conversation_id.as_deref() == Some(sig.conv_id.as_str())
            }) {
                let item = &mut self.items[unread_idx];
                item.manual_unread_floor = item.manual_unread_floor.max(floor);
                if item.conversation_hint.is_none() && !sig.title.is_empty() {
                    item.apply_conversation_hint(sig.title.clone());
                }
                continue;
            }

            // (b) Reuse existing read Antigravity item (prefer non-caution)
            let reuse_idx = self
                .items
                .iter()
                .position(|i| {
                    i.is_antigravity()
                        && !i.kind.is_action_required()
                        && i.conversation_id.as_deref() == Some(sig.conv_id.as_str())
                })
                .or_else(|| {
                    self.items.iter().position(|i| {
                        i.is_antigravity()
                            && i.conversation_id.as_deref() == Some(sig.conv_id.as_str())
                    })
                });

            if let Some(idx) = reuse_idx {
                let item = &mut self.items[idx];
                item.read = false;
                item.manual_unread_floor = floor;
                item.arrival_unix_secs = eff_secs;
                item.arrival_filetime = eff_ft;
                if !sig.title.is_empty() {
                    if item.kind == NotifKind::ManualUnread {
                        item.title = sig.title.clone();
                        item.conversation_hint = Some(sig.title.clone());
                    } else if item.conversation_hint.is_none() {
                        item.apply_conversation_hint(sig.title.clone());
                    }
                }
                silent_keys.push(item.key.clone());
                needs_sort = true;
            } else {
                // (c) Create a new ManualUnread item for old/dismissed conversations
                let key = format!("antigravity.manual_unread:{}", sig.conv_id);
                self.dismissed_keys.retain(|k| k != &key);
                self.items.push(NotifItem {
                    key: key.clone(),
                    app_id: "electron.app.Antigravity".to_string(),
                    kind: NotifKind::ManualUnread,
                    badge: "标为未读".to_string(),
                    title: sig.title.clone(),
                    body: "在 Antigravity 中标为未读，点击跳转对话".to_string(),
                    conversation_hint: Some(sig.title.clone()),
                    arrival_unix_secs: eff_secs,
                    arrival_filetime: eff_ft,
                    read: false,
                    conversation_id: Some(sig.conv_id.clone()),
                    manual_unread_floor: floor,
                });
                silent_keys.push(key);
                needs_sort = true;
            }
        }

        if needs_sort {
            self.items
                .sort_by(|a, b| b.arrival_filetime.cmp(&a.arrival_filetime));
            if self.items.len() > MAX_ITEMS {
                self.items.truncate(MAX_ITEMS);
            }
        }

        if self.handled_manual_unread.len() > MAX_DISMISSED {
            let mut entries: Vec<(i64, String)> = self
                .handled_manual_unread
                .iter()
                .map(|(k, v)| (*v, k.clone()))
                .collect();
            entries.sort_by_key(|(v, _)| *v);
            let remove_count = entries.len() - MAX_DISMISSED;
            for (_, k) in entries.into_iter().take(remove_count) {
                self.handled_manual_unread.remove(&k);
            }
        }

        ManualUnreadSyncResult {
            changed,
            silent_keys,
        }
    }

    pub fn sync_read_from_annotations<F>(&mut self, lookup: F) -> bool
    where
        F: Fn(&str) -> Option<(Option<i64>, bool)>,
    {
        let mut changed = false;
        for item in &mut self.items {
            if item.read || !item.is_antigravity() {
                continue;
            }
            let Some(conv_id) = item.conversation_id.as_deref() else {
                continue;
            };
            let Some((view_secs_opt, marked_as_unread)) = lookup(conv_id) else {
                continue;
            };
            if marked_as_unread {
                continue;
            }
            let Some(view_secs) = view_secs_opt else {
                continue;
            };
            let should_mark_read = if item.manual_unread_floor > 0 {
                view_secs > item.manual_unread_floor
            } else {
                view_secs >= item.arrival_unix_secs
            };
            if should_mark_read {
                item.read = true;
                item.manual_unread_floor = 0;
                changed = true;
            }
        }
        changed
    }

    #[allow(dead_code)]
    pub fn sync_read_from_view_times<F>(&mut self, lookup_view_secs: F) -> bool
    where
        F: Fn(&str) -> Option<i64>,
    {
        self.sync_read_from_annotations(|id| lookup_view_secs(id).map(|v| (Some(v), false)))
    }

    fn push_dismissed(&mut self, key: String) {
        if !self.dismissed_keys.iter().any(|k| k == &key) {
            self.dismissed_keys.push(key);
            if self.dismissed_keys.len() > MAX_DISMISSED {
                let drain_count = self.dismissed_keys.len() - MAX_DISMISSED;
                self.dismissed_keys.drain(0..drain_count);
            }
        }
    }
}

fn legacy_app_data_dir() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|base| PathBuf::from(base).join("agy-notif-bar"))
}

pub fn resolve_portable_data_dir(exe_path: &Path) -> PathBuf {
    if let Some(profile_dir) = exe_path.parent() {
        let profile_name = profile_dir.file_name().and_then(|n| n.to_str());
        if matches!(profile_name, Some("release") | Some("debug")) {
            if let Some(target_dir) = profile_dir.parent() {
                if target_dir.file_name().and_then(|n| n.to_str()) == Some("target") {
                    if let Some(project_root) = target_dir.parent() {
                        if project_root.join("Cargo.toml").is_file() {
                            return project_root.to_path_buf();
                        }
                    }
                }
            }
        }
        return profile_dir.to_path_buf();
    }
    PathBuf::from(".")
}

pub fn app_data_dir() -> PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        return resolve_portable_data_dir(&exe);
    }
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

pub fn config_path() -> PathBuf {
    app_data_dir().join("config.json")
}

pub fn history_path() -> PathBuf {
    app_data_dir().join("history.json")
}

pub fn crash_log_path() -> PathBuf {
    app_data_dir().join("crash.log")
}

fn append_crash_log_to(path: &Path, entry: &str) {
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(meta) = fs::metadata(path) {
        if meta.len() >= MAX_CRASH_LOG_BYTES {
            let backup = path.with_extension("log.old");
            let _ = fs::remove_file(&backup);
            let _ = fs::rename(path, &backup);
        }
    }
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(file, "{entry}");
    }
}

pub fn append_crash_log(entry: &str) {
    append_crash_log_to(&crash_log_path(), entry);
}

fn migrate_legacy_file_if_needed(target: &Path, filename: &str) {
    if target.exists() {
        return;
    }
    let Some(legacy_dir) = legacy_app_data_dir() else {
        return;
    };
    let legacy_path = legacy_dir.join(filename);
    if legacy_path == target || !legacy_path.is_file() {
        return;
    }
    if let Ok(bytes) = fs::read(&legacy_path) {
        let _ = atomic_write(target, &bytes);
    }
}

fn atomic_write(path: &Path, content: &[u8]) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, content)?;
    if path.exists() {
        let _ = fs::remove_file(path);
    }
    fs::rename(&tmp, path)
}

pub fn load_config() -> AppConfig {
    let path = config_path();
    migrate_legacy_file_if_needed(&path, "config.json");
    fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save_config(cfg: &AppConfig) {
    if let Ok(json) = serde_json::to_vec_pretty(cfg) {
        let _ = atomic_write(&config_path(), &json);
    }
}

pub fn load_history() -> HistoryStore {
    let path = history_path();
    migrate_legacy_file_if_needed(&path, "history.json");
    fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

static HISTORY_SAVE_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

pub fn save_history(store: &HistoryStore) {
    if let Ok(json) = serde_json::to_vec_pretty(store) {
        let _guard = HISTORY_SAVE_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let _ = atomic_write(&history_path(), &json);
    }
}

pub fn parse_toast_xml(xml: &str) -> Vec<String> {
    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(false);
    let mut in_text = false;
    let mut current = String::new();
    let mut results = Vec::new();

    loop {
        match reader.read_event() {
            Ok(Event::Start(ref e)) => {
                if e.local_name().as_ref().eq_ignore_ascii_case(b"text") {
                    in_text = true;
                    current.clear();
                }
            }
            Ok(Event::End(ref e)) => {
                if e.local_name().as_ref().eq_ignore_ascii_case(b"text") && in_text {
                    in_text = false;
                    let trimmed = current.trim();
                    if !trimmed.is_empty() {
                        results.push(trimmed.to_string());
                    }
                    current.clear();
                }
            }
            Ok(Event::Text(e)) if in_text => {
                if let Ok(decoded) = e.unescape() {
                    current.push_str(&decoded);
                }
            }
            Ok(Event::CData(e)) if in_text => {
                if let Ok(s) = std::str::from_utf8(e.as_ref()) {
                    current.push_str(s);
                }
            }
            Ok(Event::Eof) => break,
            Err(_) => break,
            _ => {}
        }
    }

    results
}

fn collapse_whitespace(input: &str) -> String {
    input.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn short_app_name(app_id: &str) -> String {
    if app_id.is_empty() {
        return "系统".to_string();
    }
    let last_dot = app_id.rsplit('.').next().unwrap_or(app_id);
    let last_bang = last_dot.rsplit('!').next().unwrap_or(last_dot);
    let trimmed = last_bang.trim();
    if trimmed.is_empty() {
        "系统".to_string()
    } else if trimmed.chars().count() > 14 {
        trimmed.chars().take(12).collect::<String>() + "…"
    } else {
        trimmed.to_string()
    }
}

pub fn is_question_title(first: &str) -> bool {
    let lower = first.to_ascii_lowercase();
    first.contains("问题需要您回答")
        || first.contains("需要您回答")
        || first.contains("智能体提问")
        || first.contains("向您提问")
        || lower.contains("has a question")
        || lower.contains("has questions")
        || lower.contains("multiple questions")
        || lower.contains("question for you")
        || lower.contains("questions for you")
        || lower.contains("needs your input")
        || lower.contains("needs your answer")
        || lower.contains("waiting for your answer")
}

pub fn filetime_to_unix_secs(ft: i64) -> i64 {
    if ft <= FILETIME_UNIX_EPOCH {
        0
    } else {
        (ft - FILETIME_UNIX_EPOCH) / 10_000_000
    }
}

pub fn unix_secs_to_filetime(secs: i64) -> i64 {
    FILETIME_UNIX_EPOCH.saturating_add(secs.max(0).saturating_mul(10_000_000))
}

pub fn classify_notification(
    app_id: &str,
    texts: Vec<String>,
    id: i64,
    tag: &str,
    arrival_filetime: i64,
) -> NotifItem {
    let key = if !tag.is_empty() {
        format!("{app_id}:{tag}")
    } else {
        format!("{app_id}:{id}:{arrival_filetime}")
    };
    let arrival_unix_secs = filetime_to_unix_secs(arrival_filetime);

    let first = texts.first().map(String::as_str).unwrap_or("");
    let first_lower = first.to_ascii_lowercase();
    let is_agy = app_id.to_ascii_lowercase().contains("antigravity");

    if is_agy {
        let is_approval = first.contains("授权")
            || first_lower.contains("approval")
            || first_lower.contains("permission")
            || first_lower.contains("confirm")
            || first_lower.contains("allow");

        if is_approval {
            let raw_body = if texts.len() > 1 {
                texts[1..].join("\n")
            } else {
                first.to_string()
            };
            let body = collapse_whitespace(&raw_body);
            return NotifItem {
                key,
                app_id: app_id.to_string(),
                kind: NotifKind::Approval,
                badge: "待审批".to_string(),
                title: "请求授权".to_string(),
                body,
                conversation_hint: None,
                arrival_unix_secs,
                arrival_filetime,
                read: false,
                conversation_id: None,
                manual_unread_floor: 0,
            };
        }

        if is_question_title(first) {
            let raw_body = if texts.len() > 1 {
                texts[1..].join("\n")
            } else {
                first.to_string()
            };
            let body = collapse_whitespace(&raw_body);
            return NotifItem {
                key,
                app_id: app_id.to_string(),
                kind: NotifKind::Question,
                badge: "待回答".to_string(),
                title: "智能体提问".to_string(),
                body,
                conversation_hint: None,
                arrival_unix_secs,
                arrival_filetime,
                read: false,
                conversation_id: None,
                manual_unread_floor: 0,
            };
        }

        if let Some(finished_line) = texts
            .iter()
            .find(|t| t.starts_with("Agent finished:") || t.contains("已完成"))
        {
            let hint = finished_line
                .strip_prefix("Agent finished:")
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());
            let title = hint
                .clone()
                .unwrap_or_else(|| finished_line.trim().to_string());
            return NotifItem {
                key,
                app_id: app_id.to_string(),
                kind: NotifKind::Finished,
                badge: "已完成".to_string(),
                title,
                body: "会话已完成，点击跳转对话".to_string(),
                conversation_hint: hint,
                arrival_unix_secs,
                arrival_filetime,
                read: false,
                conversation_id: None,
                manual_unread_floor: 0,
            };
        }

        let title = if !first.is_empty() {
            first.to_string()
        } else {
            "Antigravity 通知".to_string()
        };
        let body = if texts.len() > 1 {
            collapse_whitespace(&texts[1..].join("\n"))
        } else {
            String::new()
        };
        return NotifItem {
            key,
            app_id: app_id.to_string(),
            kind: NotifKind::Other,
            badge: "反重力".to_string(),
            title,
            body,
            conversation_hint: None,
            arrival_unix_secs,
            arrival_filetime,
            read: false,
            conversation_id: None,
            manual_unread_floor: 0,
        };
    }

    let badge = short_app_name(app_id);
    let title = if !first.is_empty() {
        first.to_string()
    } else {
        badge.clone()
    };
    let body = if texts.len() > 1 {
        collapse_whitespace(&texts[1..].join("\n"))
    } else {
        String::new()
    };

    NotifItem {
        key,
        app_id: app_id.to_string(),
        kind: NotifKind::Other,
        badge,
        title,
        body,
        conversation_hint: None,
        arrival_unix_secs,
        arrival_filetime,
        read: false,
        conversation_id: None,
        manual_unread_floor: 0,
    }
}

pub fn format_relative_time(unix_secs: i64, now_secs: i64) -> String {
    if unix_secs <= 0 {
        return "未知".to_string();
    }
    let diff = now_secs.saturating_sub(unix_secs);
    if diff < 60 {
        return "刚刚".to_string();
    }
    if diff < 3600 {
        return format!("{}分钟前", diff / 60);
    }
    if diff < 86400 {
        return format!("{}小时前", diff / 3600);
    }

    let dt: Option<DateTime<Local>> = Local.timestamp_opt(unix_secs, 0).single();
    let now_dt: Option<DateTime<Local>> = Local.timestamp_opt(now_secs, 0).single();
    if let (Some(dt), Some(now_dt)) = (dt, now_dt) {
        let days = (now_dt.date_naive() - dt.date_naive()).num_days();
        if days == 1 {
            return format!("昨天 {}", dt.format("%H:%M"));
        }
        return dt.format("%m-%d %H:%M").to_string();
    }
    format!("{}天前", diff / 86400)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_finished_toast() {
        let xml = "<toast>\r\n <visual>\r\n  <binding template=\"ToastGeneric\">\r\n   <text>Antigravity</text>\r\n   <text>Agent finished: 制作反重力监控悬浮窗</text>\r\n  </binding>\r\n </visual>\r\n <audio silent=\"true\"/>\r\n</toast>";
        let texts = parse_toast_xml(xml);
        assert_eq!(texts, vec!["Antigravity", "Agent finished: 制作反重力监控悬浮窗"]);
        let item = classify_notification(
            "electron.app.Antigravity",
            texts,
            1099,
            "cecc8859",
            134_429_265_309_689_373,
        );
        assert_eq!(item.kind, NotifKind::Finished);
        assert_eq!(item.badge, "已完成");
        assert_eq!(item.title, "制作反重力监控悬浮窗");
        assert_eq!(item.conversation_hint.as_deref(), Some("制作反重力监控悬浮窗"));
        assert_eq!(item.key, "electron.app.Antigravity:cecc8859");
    }

    #[test]
    fn parse_approval_toast_with_entities() {
        let xml = "<toast><visual><binding template=\"ToastGeneric\"><text>请求您授权：</text><text>echo a &gt; &quot;b.txt&quot; &amp; c</text></binding></visual></toast>";
        let texts = parse_toast_xml(xml);
        assert_eq!(texts, vec!["请求您授权：", "echo a > \"b.txt\" & c"]);
        let item = classify_notification(
            "electron.app.Antigravity",
            texts,
            1068,
            "6682733c",
            134_428_668_961_150_000,
        );
        assert_eq!(item.kind, NotifKind::Approval);
        assert_eq!(item.badge, "待审批");
        assert_eq!(item.title, "请求授权");
        assert_eq!(item.body, "echo a > \"b.txt\" & c");
    }

    #[test]
    fn merge_dedupes_and_respects_dismissed() {
        let mut store = HistoryStore::default();
        let a = classify_notification(
            "electron.app.Antigravity",
            vec!["Antigravity".into(), "Agent finished: A".into()],
            1,
            "t1",
            FILETIME_UNIX_EPOCH + 100 * 10_000_000,
        );
        let b = classify_notification(
            "electron.app.Antigravity",
            vec!["请求您授权：".into(), "cargo test".into()],
            2,
            "t2",
            FILETIME_UNIX_EPOCH + 200 * 10_000_000,
        );
        assert!(store.merge_fetched(vec![a.clone(), b.clone()]));
        assert_eq!(store.items.len(), 2);
        assert_eq!(store.items[0].key, b.key);

        // Re-merging same items reports no change
        assert!(!store.merge_fetched(vec![a.clone(), b.clone()]));

        // Dismiss b and ensure re-fetch does not bring it back
        assert!(store.dismiss(&b.key));
        assert!(!store.merge_fetched(vec![a, b]));
        assert_eq!(store.items.len(), 1);
    }

    #[test]
    fn relative_time_formatting() {
        assert_eq!(format_relative_time(1000, 1020), "刚刚");
        assert_eq!(format_relative_time(1000, 1000 + 5 * 60), "5分钟前");
        assert_eq!(format_relative_time(1000, 1000 + 3 * 3600), "3小时前");
    }

    #[test]
    fn mark_read_single_marks_clicked_item_only() {
        let mut store = HistoryStore::default();
        let oldest = classify_notification(
            "electron.app.Antigravity",
            vec!["Antigravity".into(), "Agent finished: Old".into()],
            1,
            "k1",
            FILETIME_UNIX_EPOCH + 100 * 10_000_000,
        );
        let mid = classify_notification(
            "electron.app.Antigravity",
            vec!["Antigravity".into(), "Agent finished: Mid".into()],
            2,
            "k2",
            FILETIME_UNIX_EPOCH + 200 * 10_000_000,
        );
        let newest = classify_notification(
            "electron.app.Antigravity",
            vec!["Antigravity".into(), "Agent finished: New".into()],
            3,
            "k3",
            FILETIME_UNIX_EPOCH + 300 * 10_000_000,
        );
        assert!(store.merge_fetched(vec![oldest, mid.clone(), newest]));
        assert!(store.items.iter().all(|i| !i.read));

        assert!(store.mark_read_single(&mid.key));
        assert!(!store.items[0].read, "newest should stay unread");
        assert!(store.items[1].read, "clicked mid should be read");
        assert!(!store.items[2].read, "older item should stay unread");

        assert!(!store.mark_read_single(&mid.key));
    }

    #[test]
    fn sync_read_from_view_times_respects_arrival_and_manual_floor() {
        let mut store = HistoryStore::default();
        let mut item = classify_notification(
            "electron.app.Antigravity",
            vec!["Antigravity".into(), "Agent finished: SyncTest".into()],
            1,
            "k-sync",
            FILETIME_UNIX_EPOCH + 1000 * 10_000_000,
        );
        item.conversation_id = Some("cid-1".into());
        assert!(store.merge_fetched(vec![item]));

        // Viewed before arrival -> remains unread
        assert!(!store.sync_read_from_view_times(|id| (id == "cid-1").then_some(999)));
        assert!(!store.items[0].read);

        // Viewed at/after arrival -> auto-marked read
        assert!(store.sync_read_from_view_times(|id| (id == "cid-1").then_some(1050)));
        assert!(store.items[0].read);

        // Manually mark unread at view time 1050 -> floor=1050, auto-sync won't immediately re-mark read
        assert_eq!(
            store.toggle_read_with_view_floor("electron.app.Antigravity:k-sync", Some(1050)),
            Some(false)
        );
        assert!(!store.sync_read_from_view_times(|id| (id == "cid-1").then_some(1050)));
        assert!(!store.items[0].read);

        // Viewed strictly later -> auto-marked read again
        assert!(store.sync_read_from_view_times(|id| (id == "cid-1").then_some(1051)));
        assert!(store.items[0].read);
        assert_eq!(store.items[0].manual_unread_floor, 0);
    }

    #[test]
    fn set_conversation_info_updates_approval_item() {
        let mut store = HistoryStore::default();
        let approval = classify_notification(
            "electron.app.Antigravity",
            vec!["请求您授权：".into(), "cargo test".into()],
            1,
            "k-appr",
            FILETIME_UNIX_EPOCH + 100 * 10_000_000,
        );
        assert_eq!(approval.title, "请求授权");
        assert!(approval.conversation_hint.is_none());
        assert!(store.merge_fetched(vec![approval]));

        assert!(store.set_conversation_info(
            "electron.app.Antigravity:k-appr",
            Some("cid-appr".into()),
            Some("实现跳转功能".into()),
        ));
        assert_eq!(store.items[0].conversation_id.as_deref(), Some("cid-appr"));
        assert_eq!(
            store.items[0].conversation_hint.as_deref(),
            Some("实现跳转功能")
        );
        assert_eq!(store.items[0].title, "请求授权 · 实现跳转功能");
        assert!(!store.set_conversation_info(
            "electron.app.Antigravity:k-appr",
            Some("cid-appr".into()),
            Some("实现跳转功能".into()),
        ));
    }

    #[test]
    fn portable_data_dir_resolves_project_root_or_exe_dir() {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!("pats-portable-test-{stamp}"));
        let release_dir = root.join("target").join("release");
        let debug_dir = root.join("target").join("debug");
        fs::create_dir_all(&release_dir).unwrap();
        fs::create_dir_all(&debug_dir).unwrap();
        fs::write(root.join("Cargo.toml"), b"[package]\nname = \"demo\"\n").unwrap();

        assert_eq!(
            resolve_portable_data_dir(&release_dir.join("agy-notif-bar.exe")),
            root
        );
        assert_eq!(
            resolve_portable_data_dir(&debug_dir.join("agy-notif-bar.exe")),
            root
        );

        let standalone = Path::new(r"C:\Tools\pats\agy-notif-bar.exe");
        assert_eq!(
            resolve_portable_data_dir(standalone),
            PathBuf::from(r"C:\Tools\pats")
        );

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn append_crash_log_creates_appends_and_rotates() {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!("pats-crash-log-test-{stamp}"));
        let log_path = root.join("crash.log");
        let old_path = root.join("crash.log.old");

        append_crash_log_to(&log_path, "first entry");
        append_crash_log_to(&log_path, "second entry");
        let content = fs::read_to_string(&log_path).unwrap();
        assert!(content.contains("first entry"));
        assert!(content.contains("second entry"));
        assert!(!old_path.exists());

        // Fill past rotation threshold and verify rotation.
        let filler = vec![b'x'; MAX_CRASH_LOG_BYTES as usize];
        fs::write(&log_path, &filler).unwrap();
        append_crash_log_to(&log_path, "after rotation");

        assert!(old_path.is_file());
        assert_eq!(fs::metadata(&old_path).unwrap().len(), MAX_CRASH_LOG_BYTES);
        let rotated = fs::read_to_string(&log_path).unwrap();
        assert_eq!(rotated.trim(), "after rotation");

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn legacy_config_deserializes_with_dock_defaults() {
        let legacy = r#"{
            "x": 891,
            "y": 1458,
            "width": 343,
            "height": 281,
            "topmost": true,
            "auto_jump_conversation": true,
            "jump_enter_delay_ms": 1800
        }"#;
        let cfg: AppConfig = serde_json::from_str(legacy).expect("parse legacy config");
        assert_eq!(cfg.jump_search_timeout_ms, 1800);
        let serialized = serde_json::to_string(&AppConfig::default()).unwrap();
        assert!(serialized.contains("\"jump_search_timeout_ms\""));
        assert!(!serialized.contains("jump_enter_delay_ms"));
        assert_eq!(cfg.dock_edge, DockEdge::Right);
        assert!(cfg.peek_auto_hide);
        assert_eq!(cfg.top_dwell_ms, 320);
        assert_eq!(cfg.dock_offset_dip, None);
        assert_eq!(cfg.dock_monitor, DockMonitorPref::Secondary);
        assert_eq!(cfg.dock_monitor_device, None);
        assert_eq!(cfg.drag_style, DragStyle::Morph);
    }

    #[test]
    fn drag_style_serde_roundtrip() {
        for (style, json) in [
            (DragStyle::Morph, "\"morph\""),
            (DragStyle::Platen, "\"platen\""),
            (DragStyle::Beacon, "\"beacon\""),
        ] {
            assert_eq!(serde_json::to_string(&style).unwrap(), json);
            assert_eq!(serde_json::from_str::<DragStyle>(json).unwrap(), style);
        }
        for style in [DragStyle::Platen, DragStyle::Beacon] {
            let mut cfg = AppConfig::default();
            cfg.drag_style = style;
            let json = serde_json::to_string(&cfg).unwrap();
            let decoded: AppConfig = serde_json::from_str(&json).unwrap();
            assert_eq!(decoded.drag_style, style);
        }
    }

    #[test]
    fn dock_monitor_pref_serde_roundtrip() {
        let mut cfg = AppConfig::default();
        cfg.dock_monitor = DockMonitorPref::Primary;
        cfg.dock_monitor_device = Some(r"\\.\DISPLAY1".to_string());
        let json = serde_json::to_string(&cfg).unwrap();
        assert!(json.contains("\"dock_monitor\":\"primary\""));
        assert!(json.contains("\"dock_monitor_device\":\"\\\\\\\\.\\\\DISPLAY1\""));
        let decoded: AppConfig = serde_json::from_str(&json).unwrap();
        assert_eq!(decoded.dock_monitor, DockMonitorPref::Primary);
        assert_eq!(
            decoded.dock_monitor_device.as_deref(),
            Some(r"\\.\DISPLAY1")
        );
    }

    #[test]
    fn dock_edge_serde_roundtrip_and_helpers() {
        for (edge, json, code, horiz, open_c, close_c) in [
            (DockEdge::Right, "\"right\"", "R", false, "‹", "›"),
            (DockEdge::Left, "\"left\"", "L", false, "›", "‹"),
            (DockEdge::Top, "\"top\"", "T", true, "▾", "▴"),
            (DockEdge::Bottom, "\"bottom\"", "B", true, "▴", "▾"),
        ] {
            assert_eq!(serde_json::to_string(&edge).unwrap(), json);
            assert_eq!(serde_json::from_str::<DockEdge>(json).unwrap(), edge);
            assert_eq!(edge.code(), code);
            assert_eq!(edge.is_horizontal(), horiz);
            assert_eq!(edge.open_chevron(), open_c);
            assert_eq!(edge.close_chevron(), close_c);
        }
    }

    #[test]
    fn parse_question_toast_zh_and_en() {
        let cases = [
            (
                vec![
                    "智能体有多个问题需要您回答：".into(),
                    "工作区还有未提交改动，希望如何提交？".into(),
                ],
                "工作区还有未提交改动，希望如何提交？",
            ),
            (
                vec![
                    "智能体有一个问题需要您回答：".into(),
                    "是否保留旧配置文件？".into(),
                ],
                "是否保留旧配置文件？",
            ),
            (
                vec![
                    "Agent has a question for you:".into(),
                    "Which branch should we target?".into(),
                ],
                "Which branch should we target?",
            ),
        ];
        for (idx, (texts, expected_body)) in cases.into_iter().enumerate() {
            let item = classify_notification(
                "electron.app.Antigravity",
                texts,
                100 + idx as i64,
                &format!("q-{idx}"),
                134_428_668_961_150_000,
            );
            assert_eq!(item.kind, NotifKind::Question);
            assert!(item.kind.is_action_required());
            assert_eq!(item.badge, "待回答");
            assert_eq!(item.title, "智能体提问");
            assert_eq!(item.body, expected_body);
            assert!(item.conversation_id.is_none());
            assert!(item.conversation_hint.is_none());
        }
    }

    #[test]
    fn set_conversation_info_updates_question_item() {
        let mut store = HistoryStore::default();
        let q = classify_notification(
            "electron.app.Antigravity",
            vec![
                "智能体有多个问题需要您回答：".into(),
                "希望如何提交？".into(),
            ],
            1,
            "k-q",
            FILETIME_UNIX_EPOCH + 100 * 10_000_000,
        );
        assert_eq!(q.title, "智能体提问");
        assert!(store.merge_fetched(vec![q]));

        assert!(store.set_conversation_info(
            "electron.app.Antigravity:k-q",
            Some("cid-q".into()),
            Some("Peak弹窗关闭与已读状态".into()),
        ));
        assert_eq!(store.items[0].conversation_id.as_deref(), Some("cid-q"));
        assert_eq!(
            store.items[0].conversation_hint.as_deref(),
            Some("Peak弹窗关闭与已读状态")
        );
        assert_eq!(store.items[0].title, "待回答 · Peak弹窗关闭与已读状态");
        assert!(!store.set_conversation_info(
            "electron.app.Antigravity:k-q",
            Some("cid-q".into()),
            Some("Peak弹窗关闭与已读状态".into()),
        ));
    }

    #[test]
    fn upgrade_legacy_question_item() {
        let mut store = HistoryStore {
            items: vec![NotifItem {
                key: "electron.app.Antigravity:legacy-q".into(),
                app_id: "electron.app.Antigravity".into(),
                kind: NotifKind::Other,
                badge: "反重力".into(),
                title: "智能体有多个问题需要您回答：".into(),
                body: "工作区除本次改动外还有未提交文件，希望如何提交？".into(),
                conversation_hint: None,
                arrival_unix_secs: 100,
                arrival_filetime: FILETIME_UNIX_EPOCH + 100 * 10_000_000,
                read: true,
                conversation_id: None,
                manual_unread_floor: 0,
            }],
            dismissed_keys: Vec::new(),
            handled_manual_unread: HashMap::new(),
        };

        assert!(store.upgrade_legacy_items());
        assert_eq!(store.items[0].kind, NotifKind::Question);
        assert_eq!(store.items[0].badge, "待回答");
        assert_eq!(store.items[0].title, "智能体提问");
        assert!(!store.upgrade_legacy_items());

        assert!(store.set_conversation_info(
            "electron.app.Antigravity:legacy-q",
            Some("c90f1504".into()),
            Some("Peak弹窗关闭与已读状态".into()),
        ));
        assert_eq!(store.items[0].title, "待回答 · Peak弹窗关闭与已读状态");
    }

    #[test]
    fn clear_read_removes_only_read_items_and_preserves_unread() {
        let mut store = HistoryStore::default();
        let unread_item = classify_notification(
            "electron.app.Antigravity",
            vec!["请求您授权：".into(), "cargo test".into()],
            1,
            "cr-unread",
            FILETIME_UNIX_EPOCH + 100 * 10_000_000,
        );
        let read_item = classify_notification(
            "electron.app.Antigravity",
            vec!["Antigravity".into(), "Agent finished: Done".into()],
            2,
            "cr-read",
            FILETIME_UNIX_EPOCH + 200 * 10_000_000,
        );
        let toggled_unread = classify_notification(
            "electron.app.Antigravity",
            vec!["Antigravity".into(), "Agent finished: Reopened".into()],
            3,
            "cr-reopened",
            FILETIME_UNIX_EPOCH + 300 * 10_000_000,
        );

        assert!(store.merge_fetched(vec![
            unread_item.clone(),
            read_item.clone(),
            toggled_unread.clone(),
        ]));
        assert!(store.mark_read_single(&read_item.key));
        assert!(store.mark_read_single(&toggled_unread.key));
        assert_eq!(
            store.toggle_read_with_view_floor(&toggled_unread.key, Some(350)),
            Some(false)
        );

        assert_eq!(store.clear_read(), 1);
        assert_eq!(store.items.len(), 2);
        assert!(store.items.iter().all(|i| !i.read));
        assert!(store.items.iter().any(|i| i.key == unread_item.key));
        assert!(store.items.iter().any(|i| i.key == toggled_unread.key));
        assert_eq!(store.dismissed_keys, vec![read_item.key.clone()]);

        // Re-merging all three must not bring back the cleared read item.
        assert!(!store.merge_fetched(vec![unread_item, read_item, toggled_unread]));
        assert_eq!(store.items.len(), 2);

        // Second clear_read returns 0 and leaves both unread items intact.
        assert_eq!(store.clear_read(), 0);
        assert_eq!(store.items.len(), 2);
    }

    #[test]
    fn manual_unread_plan_b_reuses_non_caution_and_creates_old_item() {
        let mut store = HistoryStore::default();
        let mut appr = classify_notification(
            "electron.app.Antigravity",
            vec!["请求您授权：".into(), "cargo test".into()],
            1,
            "appr-1",
            unix_secs_to_filetime(200),
        );
        appr.conversation_id = Some("cid-reuse".into());
        appr.read = true;
        let mut fin = classify_notification(
            "electron.app.Antigravity",
            vec!["Antigravity".into(), "Agent finished: Reused Title".into()],
            2,
            "fin-1",
            unix_secs_to_filetime(150),
        );
        fin.conversation_id = Some("cid-reuse".into());
        fin.read = true;
        assert!(store.merge_fetched(vec![appr.clone(), fin.clone()]));

        // Previously dismissed manual_unread key for an old conversation must still re-add when marked unread again.
        store
            .dismissed_keys
            .push("antigravity.manual_unread:cid-old".into());

        let active = vec![
            ManualUnreadInput {
                conv_id: "cid-reuse".into(),
                title: "Reused Title".into(),
                mtime_secs: 500,
                mtime_filetime: unix_secs_to_filetime(500),
                last_user_view_secs: Some(500),
                is_fresh_transition: true,
            },
            ManualUnreadInput {
                conv_id: "cid-old".into(),
                title: "Ancient Conversation".into(),
                mtime_secs: 501,
                mtime_filetime: unix_secs_to_filetime(501),
                last_user_view_secs: Some(400),
                is_fresh_transition: true,
            },
        ];
        let active_ids: HashSet<String> = ["cid-reuse".into(), "cid-old".into()].into();
        let res = store.sync_manual_unread(&active, &active_ids, true, 501);
        assert!(res.changed);
        assert_eq!(res.silent_keys.len(), 2);
        assert!(res.silent_keys.contains(&fin.key));
        assert!(res
            .silent_keys
            .contains(&"antigravity.manual_unread:cid-old".to_string()));

        // Ancient conversation is now at index 0, reused Finished card at index 1, Approval remains read.
        assert_eq!(store.items[0].key, "antigravity.manual_unread:cid-old");
        assert_eq!(store.items[0].kind, NotifKind::ManualUnread);
        assert!(!store.items[0].read);
        assert_eq!(store.items[0].badge, "标为未读");

        assert_eq!(store.items[1].key, fin.key);
        assert!(!store.items[1].read);
        assert_eq!(store.items[1].manual_unread_floor, 500);
        assert!(store.items.iter().find(|i| i.key == appr.key).unwrap().read);

        // User marks read in PATS while Antigravity stays marked_as_unread:true (same mtime_filetime).
        assert!(store.mark_read_single(&fin.key));
        assert!(store.dismiss("antigravity.manual_unread:cid-old"));

        // Neither runtime (unchanged file -> is_fresh_transition=false) nor startup sync should resurrect them with same mtime_filetime.
        let active_unchanged: Vec<ManualUnreadInput> = active
            .iter()
            .cloned()
            .map(|mut s| {
                s.is_fresh_transition = false;
                s
            })
            .collect();
        let r_runtime = store.sync_manual_unread(&active_unchanged, &active_ids, false, 600);
        assert!(!r_runtime.changed);
        assert!(r_runtime.silent_keys.is_empty());
        let r_startup = store.sync_manual_unread(&active_unchanged, &active_ids, true, 600);
        assert!(!r_startup.changed);
        assert!(r_startup.silent_keys.is_empty());
        assert!(store.items.iter().find(|i| i.key == fin.key).unwrap().read);

        // sync_read_from_annotations refuses to auto-mark read while marked_as_unread is true.
        assert!(!store.sync_read_from_annotations(|_| Some((Some(9999), true))));

        // Mark cid-reuse unread with a fresh transition (e.g. after viewing & re-marking unread)
        let active_re = vec![ManualUnreadInput {
            conv_id: "cid-reuse".into(),
            title: "Reused Title".into(),
            mtime_secs: 700,
            mtime_filetime: unix_secs_to_filetime(700),
            last_user_view_secs: Some(650),
            is_fresh_transition: true,
        }];
        let active_ids_re: HashSet<String> = ["cid-reuse".into()].into();
        let r_re = store.sync_manual_unread(&active_re, &active_ids_re, false, 700);
        assert!(r_re.changed);
        assert_eq!(r_re.silent_keys, vec![fin.key.clone()]);
        assert!(!store.items.iter().find(|i| i.key == fin.key).unwrap().read);

        // Antigravity clears marked_as_unread -> PATS automatically marks read even if view time unchanged.
        let r_clear = store.sync_manual_unread(&[], &HashSet::new(), false, 800);
        assert!(r_clear.changed);
        assert!(store.items.iter().find(|i| i.key == fin.key).unwrap().read);
        assert!(store.handled_manual_unread.is_empty());
    }

    #[test]
    fn legacy_history_without_handled_manual_unread_deserializes() {
        let legacy = r#"{"items":[],"dismissed_keys":["k1"]}"#;
        let parsed: HistoryStore = serde_json::from_str(legacy).expect("parse legacy history");
        assert!(parsed.handled_manual_unread.is_empty());
        assert_eq!(parsed.dismissed_keys, vec!["k1"]);
    }
}
