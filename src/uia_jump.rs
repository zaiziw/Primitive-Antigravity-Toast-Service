use crate::win_util::{
    bring_window_to_foreground, get_window_title, list_antigravity_windows, sanitize_jump_query,
    select_antigravity_window, WindowCandidate,
};
use std::collections::HashSet;
use std::fmt;
use std::thread;
use std::time::{Duration, Instant};
use windows::core::{BSTR, VARIANT};
use windows::Win32::Foundation::{HWND, RPC_E_CHANGED_MODE, S_FALSE, S_OK};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
};
use windows::Win32::UI::Accessibility::{
    CUIAutomation, ExpandCollapseState_Collapsed, ExpandCollapseState_Expanded, IUIAutomation,
    IUIAutomationCacheRequest, IUIAutomationCondition, IUIAutomationElement,
    IUIAutomationExpandCollapsePattern, IUIAutomationInvokePattern,
    IUIAutomationScrollItemPattern, IUIAutomationScrollPattern,
    IUIAutomationSelectionItemPattern, IUIAutomationTextPattern, IUIAutomationTreeWalker,
    IUIAutomationValuePattern, ScrollAmount_LargeIncrement, ScrollAmount_NoAmount,
    TreeScope_Descendants, UIA_ButtonControlTypeId, UIA_ClassNamePropertyId,
    UIA_ComboBoxControlTypeId, UIA_ControlTypePropertyId, UIA_DocumentControlTypeId,
    UIA_EditControlTypeId, UIA_ExpandCollapsePatternId, UIA_GroupControlTypeId,
    UIA_HyperlinkControlTypeId, UIA_InvokePatternId, UIA_IsEnabledPropertyId,
    UIA_IsExpandCollapsePatternAvailablePropertyId, UIA_IsScrollItemPatternAvailablePropertyId,
    UIA_IsScrollPatternAvailablePropertyId, UIA_ListControlTypeId, UIA_ListItemControlTypeId,
    UIA_NamePropertyId, UIA_NativeWindowHandlePropertyId, UIA_ScrollItemPatternId,
    UIA_ScrollPatternId, UIA_SelectionItemPatternId, UIA_TextControlTypeId, UIA_TextPatternId,
    UIA_ValuePatternId, UIA_ValueValuePropertyId, UIA_WindowControlTypeId,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, GetWindowThreadProcessId, IsIconic,
};

const COLD_START_WARMUP_MAX_MS: u64 = 1200;
const COLD_START_POLL_INTERVAL_MS: u64 = 80;

#[derive(Debug, Clone)]
pub struct JumpTarget {
    pub conversation_id: Option<String>,
    pub conversation_hint: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JumpOutcome {
    Tier1SidebarId { hwnd: isize, elapsed_ms: u128 },
    Tier1SidebarTitle { hwnd: isize, elapsed_ms: u128 },
    Tier1CollapsedGroupId { hwnd: isize, elapsed_ms: u128 },
    Tier1CollapsedGroupTitle { hwnd: isize, elapsed_ms: u128 },
    Tier1CollapsedSidebarId { hwnd: isize, elapsed_ms: u128 },
    Tier1CollapsedSidebarTitle { hwnd: isize, elapsed_ms: u128 },
    Tier2SearchPalette { hwnd: isize, elapsed_ms: u128 },
    FocusedOnly { hwnd: isize },
    WindowNotFound,
}

impl JumpOutcome {
    fn jumped_hwnd(&self) -> Option<HWND> {
        let raw = match *self {
            JumpOutcome::Tier1SidebarId { hwnd, .. }
            | JumpOutcome::Tier1SidebarTitle { hwnd, .. }
            | JumpOutcome::Tier1CollapsedGroupId { hwnd, .. }
            | JumpOutcome::Tier1CollapsedGroupTitle { hwnd, .. }
            | JumpOutcome::Tier1CollapsedSidebarId { hwnd, .. }
            | JumpOutcome::Tier1CollapsedSidebarTitle { hwnd, .. }
            | JumpOutcome::Tier2SearchPalette { hwnd, .. } => hwnd,
            JumpOutcome::FocusedOnly { .. } | JumpOutcome::WindowNotFound => return None,
        };
        Some(HWND(raw as *mut _))
    }
}

impl fmt::Display for JumpOutcome {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            JumpOutcome::Tier1SidebarId { hwnd, elapsed_ms } => {
                write!(f, "Tier1SidebarId (hwnd=0x{hwnd:X}, elapsed={elapsed_ms}ms)")
            }
            JumpOutcome::Tier1SidebarTitle { hwnd, elapsed_ms } => {
                write!(
                    f,
                    "Tier1SidebarTitle (hwnd=0x{hwnd:X}, elapsed={elapsed_ms}ms)"
                )
            }
            JumpOutcome::Tier1CollapsedGroupId { hwnd, elapsed_ms } => {
                write!(
                    f,
                    "Tier1CollapsedGroupId (hwnd=0x{hwnd:X}, elapsed={elapsed_ms}ms)"
                )
            }
            JumpOutcome::Tier1CollapsedGroupTitle { hwnd, elapsed_ms } => {
                write!(
                    f,
                    "Tier1CollapsedGroupTitle (hwnd=0x{hwnd:X}, elapsed={elapsed_ms}ms)"
                )
            }
            JumpOutcome::Tier1CollapsedSidebarId { hwnd, elapsed_ms } => {
                write!(
                    f,
                    "Tier1CollapsedSidebarId (hwnd=0x{hwnd:X}, elapsed={elapsed_ms}ms)"
                )
            }
            JumpOutcome::Tier1CollapsedSidebarTitle { hwnd, elapsed_ms } => {
                write!(
                    f,
                    "Tier1CollapsedSidebarTitle (hwnd=0x{hwnd:X}, elapsed={elapsed_ms}ms)"
                )
            }
            JumpOutcome::Tier2SearchPalette { hwnd, elapsed_ms } => {
                write!(
                    f,
                    "Tier2SearchPalette (hwnd=0x{hwnd:X}, elapsed={elapsed_ms}ms)"
                )
            }
            JumpOutcome::FocusedOnly { hwnd } => write!(f, "FocusedOnly (hwnd=0x{hwnd:X})"),
            JumpOutcome::WindowNotFound => write!(f, "WindowNotFound"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SidebarMatch {
    Id,
    Title,
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum PaletteMatchRank {
    None = 0,
    TitleContains = 1,
    TitlePrefix = 2,
    ExactTitle = 3,
    ExactId = 4,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ListFingerprint {
    count: i32,
    samples: Vec<String>,
}

#[derive(Debug, Clone, Default)]
pub struct JumpTrace {
    pub cold_start_wait_ms: u128,
    pub cold_start_retried: bool,
    pub tier1_ms: u128,
    pub tier15_ms: u128,
    pub tier15_groups_checked: u32,
    pub tier18_sidebar_expanded: bool,
    pub tier18_ms: u128,
    pub tier2_discover_ms: u128,
    pub tier2_open_ms: u128,
    pub tier2_poll_ms: u128,
    pub tier2_poll_iters: u32,
    pub palette_reused: bool,
    pub palette_via_focus: bool,
    pub scrolled_to_bottom: bool,
    pub post_scroll_ms: u128,
}

#[derive(Debug, Clone)]
pub struct JumpReport {
    pub outcome: JumpOutcome,
    pub trace: JumpTrace,
}

/// Sidebar project anchor harvested during Tier-1 (`?project=` hyperlink inside the sidebar)
/// so Tier-1.5 can jump straight to the compact virtualized sidebar list without re-scanning
/// the entire window.
struct SidebarAnchor {
    hwnd: HWND,
    project_link: IUIAutomationElement,
}

/// RAII guard that guarantees a temporarily expanded sidebar project group is collapsed back
/// to its original state even on early return, error, or cancellation.
struct CollapseGroupGuard {
    pattern: IUIAutomationExpandCollapsePattern,
    should_collapse: bool,
}

impl CollapseGroupGuard {
    fn expand(pattern: IUIAutomationExpandCollapsePattern) -> Option<Self> {
        unsafe {
            if pattern.CurrentExpandCollapseState().ok()? != ExpandCollapseState_Collapsed {
                return None;
            }
            pattern.Expand().ok()?;
        }
        Some(Self {
            pattern,
            should_collapse: true,
        })
    }
}

impl Drop for CollapseGroupGuard {
    fn drop(&mut self) {
        if self.should_collapse {
            unsafe {
                let _ = self.pattern.Collapse();
            }
        }
    }
}

/// RAII guard that temporarily expands a collapsed left sidebar and guarantees it is
/// collapsed back to its original state even on early return, error, or cancellation.
struct ExpandSidebarGuard {
    pattern: IUIAutomationExpandCollapsePattern,
    should_collapse: bool,
}

impl ExpandSidebarGuard {
    fn expand(pattern: IUIAutomationExpandCollapsePattern) -> Option<Self> {
        unsafe {
            if pattern.CurrentExpandCollapseState().ok()? != ExpandCollapseState_Collapsed {
                return None;
            }
            pattern.Expand().ok()?;
        }
        Some(Self {
            pattern,
            should_collapse: true,
        })
    }
}

impl Drop for ExpandSidebarGuard {
    fn drop(&mut self) {
        if self.should_collapse {
            unsafe {
                let _ = self.pattern.Collapse();
            }
        }
    }
}

/// Snapshot harvested for `best_hwnd` at the start of Tier-2 in a single UIA pass.
struct Tier2Discover {
    root: IUIAutomationElement,
    search_btn: Option<IUIAutomationElement>,
    pre_existing_dialogs: Vec<IUIAutomationElement>,
}

/// RAII guard for MTA COM initialization on background jump worker threads.
/// Only pairs `CoUninitialize` when `CoInitializeEx` returned `S_OK` or `S_FALSE`.
struct ComGuard {
    should_uninit: bool,
}

impl ComGuard {
    fn init_mta() -> windows::core::Result<Self> {
        let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        if hr == S_OK || hr == S_FALSE {
            Ok(Self {
                should_uninit: true,
            })
        } else if hr == RPC_E_CHANGED_MODE {
            Ok(Self {
                should_uninit: false,
            })
        } else {
            Err(windows::core::Error::from(hr))
        }
    }
}

impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.should_uninit {
            unsafe {
                CoUninitialize();
            }
        }
    }
}

/// Extracts the `<segment>` from a `/c/<segment>` URL path, stripping `?query`, `#hash`,
/// and trailing `/`. Returns `None` if the path does not end with `/c/<segment>`.
pub fn extract_conversation_id_from_href(href: &str) -> Option<&str> {
    let trimmed = href.trim();
    if trimmed.is_empty() {
        return None;
    }
    let without_qf = trimmed.split(['?', '#']).next().unwrap_or("");
    let path = if let Some((_, after_scheme)) = without_qf.split_once("://") {
        let slash = after_scheme.find('/')?;
        &after_scheme[slash..]
    } else {
        without_qf
    };
    let path = path.trim_end_matches('/');
    let (prefix, segment) = path.rsplit_once('/')?;
    if segment.is_empty() {
        return None;
    }
    if prefix == "/c" || prefix.ends_with("/c") {
        Some(segment)
    } else {
        None
    }
}

/// Exact case-insensitive match of the `/c/<segment>` path segment in `href` against `conv_id`.
/// Prevents substring or prefix false positives.
pub fn href_matches_conversation_id(href: &str, conv_id: &str) -> bool {
    let expected = conv_id.trim();
    if expected.is_empty() || expected.contains('/') {
        return false;
    }
    extract_conversation_id_from_href(href)
        .map(|seg| seg.eq_ignore_ascii_case(expected))
        .unwrap_or(false)
}

/// Normalizes a sidebar title or notification hint for exact fallback comparison:
/// replaces control chars with spaces, collapses whitespace, and lowercases.
pub fn normalize_title_for_match(raw: &str) -> String {
    raw.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

pub fn title_matches_hint(candidate_name: &str, hint: &str) -> bool {
    let norm_hint = normalize_title_for_match(hint);
    if norm_hint.is_empty() {
        return false;
    }
    let norm_cand = normalize_title_for_match(candidate_name);
    !norm_cand.is_empty() && norm_cand == norm_hint
}

pub fn is_agy_button_class(class_name: &str) -> bool {
    class_name.to_ascii_lowercase().contains("agy-button")
}

/// Matches the Antigravity top-bar conversation search button across both
/// Chinese localized ("搜索对话") and original English ("Search Conversations") builds.
pub fn is_search_conversations_button_name(name: &str) -> bool {
    let norm = normalize_title_for_match(name);
    norm == "搜索对话"
        || norm == "search conversations"
        || norm.starts_with("搜索对话 (")
        || norm.starts_with("搜索对话（")
        || norm.starts_with("search conversations (")
}

/// Matches the left sidebar toggle button across zh-CN and English builds,
/// while explicitly rejecting the right sidebar toggle ("显示/隐藏侧边栏").
pub fn is_left_sidebar_toggle_name(name: &str) -> bool {
    let norm = normalize_title_for_match(name);
    let base = norm
        .split(['(', '（'])
        .next()
        .unwrap_or("")
        .trim();
    matches!(
        base,
        "显示/隐藏边栏"
            | "展开边栏"
            | "打开边栏"
            | "show/hide sidebar"
            | "toggle sidebar"
            | "toggle left sidebar"
            | "show sidebar"
            | "open sidebar"
    )
}

pub fn is_scroll_to_top_button_name(name: &str) -> bool {
    let norm = normalize_title_for_match(name);
    matches!(norm.as_str(), "滚动到顶部" | "回到顶部" | "scroll to top")
}

pub fn is_scroll_to_bottom_button_name(name: &str) -> bool {
    let norm = normalize_title_for_match(name);
    matches!(norm.as_str(), "滚动到底部" | "回到底部" | "scroll to bottom")
}

/// Identifies the **visible** scroll-to-bottom floating button inside Antigravity's chat pane.
/// Excludes the scroll-to-top button (which reuses the `agy-scroll-bottom` class with `top-4`)
/// and hidden buttons (`opacity-0` / `pointer-events-none`).
pub fn is_scroll_to_bottom_button(class_name: &str, name: &str) -> bool {
    let tokens: Vec<String> = class_name
        .split_whitespace()
        .map(|t| t.to_ascii_lowercase())
        .collect();
    if tokens
        .iter()
        .any(|t| t == "opacity-0" || t == "pointer-events-none")
    {
        return false;
    }
    if tokens.iter().any(|t| t == "top-4" || t.starts_with("top-"))
        || is_scroll_to_top_button_name(name)
    {
        return false;
    }
    let has_scroll_cls = tokens.iter().any(|t| t == "agy-scroll-bottom");
    let has_bottom_cls = tokens.iter().any(|t| t == "bottom-4");
    (has_scroll_cls && (has_bottom_cls || is_scroll_to_bottom_button_name(name)))
        || (is_agy_button_class(class_name) && is_scroll_to_bottom_button_name(name))
}

pub fn is_chat_scroll_container_class(class_name: &str) -> bool {
    class_name.to_ascii_lowercase().contains("md-table-bleed")
}

/// Chromium reports `VerticalScrollPercent > 100.0` when already at bottom and `-1.0` when
/// non-scrollable; only values strictly in `[0.0, 98.5)` indicate the viewport is above bottom.
pub fn is_scroll_percent_above_bottom(v_scrollable: bool, v_pct: f64) -> bool {
    v_scrollable && v_pct.is_finite() && (0.0..98.5).contains(&v_pct)
}

pub fn window_title_already_matches_hint(win_title: &str, hint: Option<&str>) -> bool {
    let Some(raw_hint) = hint.map(str::trim).filter(|s| !s.is_empty()) else {
        return false;
    };
    let norm_hint = normalize_title_for_match(raw_hint);
    if norm_hint.is_empty() {
        return false;
    }
    let stripped_app = win_title
        .trim()
        .strip_suffix(" - Antigravity")
        .unwrap_or(win_title.trim());
    let before_project = stripped_app
        .split_once(" - ")
        .map(|(head, _)| head)
        .unwrap_or(stripped_app);
    let (title_no_ellipsis, _) = strip_trailing_ellipsis(before_project);
    let title_stem = normalize_title_for_match(title_no_ellipsis);
    if title_stem.is_empty() {
        return false;
    }
    title_stem == norm_hint
        || (title_stem.chars().count() >= 6 && norm_hint.starts_with(&title_stem))
        || (norm_hint.chars().count() >= 6 && title_stem.starts_with(&norm_hint))
}

/// Matches the accessible name / placeholder of Antigravity's search palette input
/// when checking if the palette is already mounted.
fn is_search_palette_input_placeholder(name: &str) -> bool {
    let norm = normalize_title_for_match(name);
    let stripped = norm.trim_end_matches(['…', '.']).trim();
    stripped == "搜索对话" || stripped == "search conversations"
}

fn strip_trailing_ellipsis(text: &str) -> (&str, bool) {
    let trimmed = text.trim();
    if let Some(s) = trimmed.strip_suffix('…') {
        (s.trim_end(), true)
    } else if let Some(s) = trimmed.strip_suffix("...") {
        (s.trim_end(), true)
    } else {
        (trimmed, false)
    }
}

/// Prepares the search query written into the Tier-2 command palette via `ValuePattern::SetValue`.
/// Reuses `sanitize_jump_query` (control stripping + 48-char cap) and strips trailing ellipsis so
/// truncated toast titles still match full conversation names.
pub fn prepare_palette_query(hint: &str) -> Option<String> {
    let sanitized = sanitize_jump_query(hint)?;
    let (without_ellipsis, had_ellipsis) = strip_trailing_ellipsis(&sanitized);
    if had_ellipsis && !without_ellipsis.is_empty() {
        Some(without_ellipsis.to_string())
    } else {
        Some(sanitized)
    }
}

/// Identifies a sidebar project-group anchor URL (`/?project=<uuid>`) harvested during Tier-1.
pub fn is_project_anchor_href(href: &str) -> bool {
    let trimmed = href.trim();
    !trimmed.is_empty() && trimmed.contains("?project=")
}

/// Returns true if a sidebar collapsible group header represents a real collapsible project
/// or section toggle rather than an icon dropdown menu (`agy-button` like "项目选项" / "更多选项").
pub fn is_sidebar_group_toggle(class_name: &str, name: &str) -> bool {
    if is_agy_button_class(class_name) {
        return false;
    }
    !name.trim().is_empty()
}

fn is_projects_section_name(name: &str) -> bool {
    let norm = normalize_title_for_match(name);
    norm == "项目" || norm == "projects"
}

/// Filters out pagination rows like "再显示 224 项…" or "Show 224 more…".
fn is_show_more_placeholder(name: &str) -> bool {
    let norm = normalize_title_for_match(name);
    if norm.is_empty() {
        return true;
    }
    (norm.starts_with("再显示") && (norm.contains("项") || norm.ends_with('…')))
        || (norm.starts_with("show ") && norm.contains(" more"))
}

fn classify_sidebar_node(
    class_name: &str,
    href: Option<&str>,
    name: &str,
    target_id: Option<&str>,
    target_hint: Option<&str>,
) -> SidebarMatch {
    if !is_agy_button_class(class_name) {
        return SidebarMatch::None;
    }
    if let Some(conv_id) = target_id.map(str::trim).filter(|s| !s.is_empty()) {
        if let Some(url) = href {
            if let Some(node_id) = extract_conversation_id_from_href(url) {
                return if node_id.eq_ignore_ascii_case(conv_id) {
                    SidebarMatch::Id
                } else {
                    // Node explicitly advertises a different /c/<id>; never mis-jump by title.
                    SidebarMatch::None
                };
            }
        }
    }
    if let Some(hint) = target_hint.map(str::trim).filter(|s| !s.is_empty()) {
        if title_matches_hint(name, hint) {
            return SidebarMatch::Title;
        }
    }
    SidebarMatch::None
}

/// Fast pre-filter on `ListItem.Name` to skip child-tree IPC lookups for items that cannot
/// possibly match `target_hint`. Because Chromium concatenates child `Text` nodes into
/// `ListItem.Name` (`"<title> <project> [snippet] <time>"`), if `norm_item` does not even
/// contain the leading probe of `hint_stem`, its `primary_title` cannot match.
fn item_name_could_match_hint(item_name: &str, norm_hint: &str) -> bool {
    let norm_item = normalize_title_for_match(item_name);
    if norm_item.is_empty() || is_show_more_placeholder(&norm_item) {
        return false;
    }
    let (hint_stem, _) = strip_trailing_ellipsis(norm_hint);
    if hint_stem.is_empty() {
        return false;
    }
    if norm_item.contains(hint_stem) {
        return true;
    }
    // Also allow the case where `norm_hint` is slightly longer than `primary_title` (>= 6 chars).
    let prefix: String = hint_stem.chars().take(6).collect();
    !prefix.is_empty() && norm_item.starts_with(&prefix)
}

/// Ranks a search-palette result item against `target_id` and `target_hint`.
///
/// Key safety invariant: Antigravity's search palette performs full-text search and appends
/// matching message snippets inside `ListItem.Name`. When `primary_title` (the first `Text`
/// child of the `ListItem`) is present, we ONLY match against `primary_title` so a message
/// snippet mentioning another conversation's title never causes a false match.
fn score_palette_candidate(
    target_id: Option<&str>,
    target_hint: Option<&str>,
    href: Option<&str>,
    primary_title: Option<&str>,
    item_name: &str,
) -> PaletteMatchRank {
    if is_show_more_placeholder(item_name) {
        return PaletteMatchRank::None;
    }

    if let (Some(conv_id), Some(url)) = (
        target_id.map(str::trim).filter(|s| !s.is_empty()),
        href.map(str::trim).filter(|s| !s.is_empty()),
    ) {
        if let Some(node_id) = extract_conversation_id_from_href(url) {
            return if node_id.eq_ignore_ascii_case(conv_id) {
                PaletteMatchRank::ExactId
            } else {
                PaletteMatchRank::None
            };
        }
    }

    let Some(raw_hint) = target_hint.map(str::trim).filter(|s| !s.is_empty()) else {
        return PaletteMatchRank::None;
    };
    let norm_hint = normalize_title_for_match(raw_hint);
    if norm_hint.is_empty() {
        return PaletteMatchRank::None;
    }
    let (hint_stem, had_ellipsis) = strip_trailing_ellipsis(&norm_hint);

    if let Some(title) = primary_title.map(str::trim).filter(|s| !s.is_empty()) {
        if is_show_more_placeholder(title) {
            return PaletteMatchRank::None;
        }
        let norm_title = normalize_title_for_match(title);
        if norm_title.is_empty() {
            return PaletteMatchRank::None;
        }
        if norm_title == norm_hint {
            return PaletteMatchRank::ExactTitle;
        }
        if had_ellipsis && !hint_stem.is_empty() && norm_title.starts_with(hint_stem) {
            return PaletteMatchRank::TitlePrefix;
        }
        if norm_title.starts_with(&norm_hint)
            || (norm_title.chars().count() >= 6 && norm_hint.starts_with(&norm_title))
        {
            return PaletteMatchRank::TitlePrefix;
        }
        if norm_hint.chars().count() >= 4 && norm_title.contains(&norm_hint) {
            return PaletteMatchRank::TitleContains;
        }
        return PaletteMatchRank::None;
    }

    // Fallback when a ListItem has no Text children (future UI layout change):
    // only allow exact or leading-prefix match on item_name (title is always first,
    // never match arbitrary substrings that could appear in snippets).
    let norm_item = normalize_title_for_match(item_name);
    if norm_item.is_empty() {
        return PaletteMatchRank::None;
    }
    if norm_item == norm_hint {
        PaletteMatchRank::ExactTitle
    } else if had_ellipsis && !hint_stem.is_empty() && norm_item.starts_with(hint_stem) {
        PaletteMatchRank::TitlePrefix
    } else if norm_item.starts_with(&norm_hint) {
        PaletteMatchRank::TitlePrefix
    } else {
        PaletteMatchRank::None
    }
}

fn invoke_element(hwnd: HWND, el: &IUIAutomationElement) -> bool {
    let Ok(invoke_pat) =
        (unsafe { el.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId) })
    else {
        return false;
    };
    let _ = bring_window_to_foreground(hwnd);
    unsafe { invoke_pat.Invoke().is_ok() }
}

fn invoke_or_select_palette_item(el: &IUIAutomationElement) -> bool {
    if let Ok(invoke_pat) =
        unsafe { el.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId) }
    {
        if unsafe { invoke_pat.Invoke().is_ok() } {
            return true;
        }
    }
    if let Ok(sel_pat) = unsafe {
        el.GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(UIA_SelectionItemPatternId)
    } {
        if unsafe { sel_pat.Select().is_ok() } {
            return true;
        }
    }
    false
}

fn is_same_element(
    automation: &IUIAutomation,
    a: &IUIAutomationElement,
    b: &IUIAutomationElement,
) -> bool {
    unsafe {
        automation
            .CompareElements(a, b)
            .map(|res| res.as_bool())
            .unwrap_or(false)
    }
}

fn is_same_as_any(
    automation: &IUIAutomation,
    el: &IUIAutomationElement,
    list: &[IUIAutomationElement],
) -> bool {
    list.iter().any(|other| is_same_element(automation, el, other))
}

fn collect_elements_by_control_type(
    automation: &IUIAutomation,
    scope_el: &IUIAutomationElement,
    control_type_id: i32,
) -> Vec<IUIAutomationElement> {
    let Ok(cond) = (unsafe {
        automation.CreatePropertyCondition(
            UIA_ControlTypePropertyId,
            &VARIANT::from(control_type_id),
        )
    }) else {
        return Vec::new();
    };
    let Ok(arr) = (unsafe { scope_el.FindAll(TreeScope_Descendants, &cond) }) else {
        return Vec::new();
    };
    let len = unsafe { arr.Length() }.unwrap_or(0);
    let mut out = Vec::with_capacity(len.max(0) as usize);
    for idx in 0..len {
        if let Ok(el) = unsafe { arr.GetElement(idx) } {
            out.push(el);
        }
    }
    out
}

fn collect_inner_dialog_windows(
    automation: &IUIAutomation,
    root: &IUIAutomationElement,
) -> Vec<IUIAutomationElement> {
    collect_elements_by_control_type(automation, root, UIA_WindowControlTypeId.0)
        .into_iter()
        .filter(|w| {
            unsafe { w.CurrentNativeWindowHandle() }
                .map(|h| h.0.is_null())
                .unwrap_or(false)
        })
        .collect()
}

fn collect_input_controls(
    automation: &IUIAutomation,
    container: &IUIAutomationElement,
) -> Vec<IUIAutomationElement> {
    let mut out = collect_elements_by_control_type(automation, container, UIA_EditControlTypeId.0);
    out.extend(collect_elements_by_control_type(
        automation,
        container,
        UIA_ComboBoxControlTypeId.0,
    ));
    out
}

/// Verifies whether `el` is a genuine editable search input inside the search palette
/// (supports `ValuePattern` and `TextPattern` for `ComboBox`, excludes `agy-button` category
/// dropdowns and any excluded pre-existing element).
fn is_palette_search_input(
    automation: &IUIAutomation,
    el: &IUIAutomationElement,
    excluded_inputs: &[IUIAutomationElement],
) -> bool {
    let Ok(ct) = (unsafe { el.CurrentControlType() }) else {
        return false;
    };
    if ct != UIA_EditControlTypeId && ct != UIA_ComboBoxControlTypeId {
        return false;
    }
    if is_same_as_any(automation, el, excluded_inputs) {
        return false;
    }
    let class_name = unsafe { el.CurrentClassName() }
        .map(|b| b.to_string())
        .unwrap_or_default();
    if is_agy_button_class(&class_name) {
        return false;
    }
    let has_value = unsafe {
        el.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId)
            .is_ok()
    };
    if !has_value {
        return false;
    }
    if ct == UIA_ComboBoxControlTypeId {
        // Distinguish the text-input ComboBox (has TextPattern) from dropdown ComboBox buttons
        // like the "对话" category selector (which has SelectionPattern, no TextPattern).
        let has_text = unsafe {
            el.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId)
                .is_ok()
        };
        if !has_text {
            return false;
        }
    }
    true
}

fn find_search_input_in_container(
    automation: &IUIAutomation,
    container: &IUIAutomationElement,
    excluded_inputs: &[IUIAutomationElement],
) -> Option<IUIAutomationElement> {
    for cand in collect_input_controls(automation, container) {
        if is_palette_search_input(automation, &cand, excluded_inputs) {
            return Some(cand);
        }
    }
    None
}

fn container_has_list(automation: &IUIAutomation, container: &IUIAutomationElement) -> bool {
    let Ok(list_cond) = (unsafe {
        automation.CreatePropertyCondition(
            UIA_ControlTypePropertyId,
            &VARIANT::from(UIA_ListControlTypeId.0),
        )
    }) else {
        return false;
    };
    if unsafe { container.FindFirst(TreeScope_Descendants, &list_cond).is_ok() } {
        return true;
    }
    let Ok(li_cond) = (unsafe {
        automation.CreatePropertyCondition(
            UIA_ControlTypePropertyId,
            &VARIANT::from(UIA_ListItemControlTypeId.0),
        )
    }) else {
        return false;
    };
    unsafe { container.FindFirst(TreeScope_Descendants, &li_cond).is_ok() }
}

/// Checks whether one of the already-harvested inner dialog `Window`s is an open
/// Antigravity conversation search palette so we can reuse it directly instead of
/// toggling it closed.
fn find_already_open_search_palette(
    automation: &IUIAutomation,
    dialogs: &[IUIAutomationElement],
) -> Option<(IUIAutomationElement, IUIAutomationElement)> {
    for dialog in dialogs {
        for cand in collect_input_controls(automation, dialog) {
            if !is_palette_search_input(automation, &cand, &[]) {
                continue;
            }
            let name = unsafe { cand.CurrentName() }
                .map(|b| b.to_string())
                .unwrap_or_default();
            if is_search_palette_input_placeholder(&name) {
                return Some((dialog.clone(), cand));
            }
        }
    }
    None
}

/// Walks up from a focused element to locate the enclosing **newly opened** in-DOM dialog
/// `Window` (`ControlType == Window && NativeWindowHandle == 0` and not in `pre_existing_dialogs`),
/// stopping before crossing the top-level OS window or `Document` root.
///
/// Only falls back to a non-Window list container when `allow_placeholder_fallback` is true
/// (i.e. `start` itself is already verified to have the "搜索对话" / "Search Conversations"
/// input placeholder name). This guarantees embedded WebView search inputs and the chat composer (`消息输入框`) can never
/// be selected.
fn find_enclosing_palette_dialog(
    automation: &IUIAutomation,
    walker: &IUIAutomationTreeWalker,
    start: &IUIAutomationElement,
    pre_existing_dialogs: &[IUIAutomationElement],
    allow_placeholder_fallback: bool,
) -> Option<IUIAutomationElement> {
    let mut cur = start.clone();
    let mut fallback_container: Option<IUIAutomationElement> = None;

    for depth in 0..8 {
        let Ok(parent) = (unsafe { walker.GetParentElement(&cur) }) else {
            break;
        };
        let native_hwnd = unsafe { parent.CurrentNativeWindowHandle() }
            .map(|h| !h.0.is_null())
            .unwrap_or(false);
        if native_hwnd {
            break;
        }
        let Ok(ct) = (unsafe { parent.CurrentControlType() }) else {
            break;
        };
        if ct == UIA_DocumentControlTypeId {
            break;
        }
        if ct == UIA_WindowControlTypeId {
            if !is_same_as_any(automation, &parent, pre_existing_dialogs) {
                return Some(parent);
            }
            break;
        }
        if allow_placeholder_fallback
            && fallback_container.is_none()
            && depth >= 1
            && container_has_list(automation, &parent)
        {
            fallback_container = Some(parent.clone());
        }
        cur = parent;
    }

    fallback_container
}

fn find_top_bar_search_button_fallback(
    automation: &IUIAutomation,
    root: &IUIAutomationElement,
) -> Option<IUIAutomationInvokePattern> {
    let buttons = collect_elements_by_control_type(automation, root, UIA_ButtonControlTypeId.0);
    for btn in buttons {
        let class_name = unsafe { btn.CurrentClassName() }
            .map(|b| b.to_string())
            .unwrap_or_default();
        if !is_agy_button_class(&class_name) {
            continue;
        }
        let name = unsafe { btn.CurrentName() }
            .map(|b| b.to_string())
            .unwrap_or_default();
        if !is_search_conversations_button_name(&name) {
            continue;
        }
        if let Ok(inv) =
            unsafe { btn.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId) }
        {
            return Some(inv);
        }
    }
    None
}

/// Polls for the newly opened search palette dialog & editable search input after clicking
/// the top-bar search button.
///
/// Safety guarantees (preventing mutation of embedded WebView search inputs or chat composer `消息输入框`):
/// 1. Primary anchor uses `automation.GetFocusedElement()` (checking `CurrentProcessId == target_pid`
///    and `CurrentHasKeyboardFocus == true`). Because Base UI Combobox uses `aria-activedescendant`,
///    Chromium may report either the `ComboBox`/`Edit` itself OR the highlighted `ListItem` inside
///    the dialog `Window` as focused; both paths must resolve strictly inside a brand-new inner
///    dialog `Window` not present before clicking the search button (and never the previously
///    focused element).
/// 2. Secondary path (only after 120ms if Windows foreground lock prevented keyboard focus)
///    requires a brand-new inner dialog `Window` (`NativeWindowHandle == 0`, not in
///    `pre_existing_dialogs`) containing both a `List` and a valid search input.
fn wait_for_search_palette(
    automation: &IUIAutomation,
    root: &IUIAutomationElement,
    target_pid: u32,
    pre_focused: &[IUIAutomationElement],
    pre_existing_dialogs: &[IUIAutomationElement],
    cancel_check: &dyn Fn() -> bool,
) -> Option<(IUIAutomationElement, IUIAutomationElement, bool)> {
    let walker = unsafe { automation.RawViewWalker() }.ok()?;
    let started = Instant::now();
    let max_wait = Duration::from_millis(900);
    let mut last_secondary_scan: Option<Instant> = None;

    loop {
        if cancel_check() {
            return None;
        }

        // Primary path: follow keyboard focus inside target_pid.
        if let Ok(focused) = unsafe { automation.GetFocusedElement() } {
            let pid_ok = unsafe { focused.CurrentProcessId() }
                .map(|p| p as u32 == target_pid)
                .unwrap_or(false);
            let focus_ok = unsafe { focused.CurrentHasKeyboardFocus() }
                .map(|b| b.as_bool())
                .unwrap_or(false);
            if pid_ok && focus_ok && !is_same_as_any(automation, &focused, pre_focused) {
                if is_palette_search_input(automation, &focused, pre_focused) {
                    let focused_name = unsafe { focused.CurrentName() }
                        .map(|b| b.to_string())
                        .unwrap_or_default();
                    let allow_placeholder_fallback =
                        is_search_palette_input_placeholder(&focused_name);
                    if let Some(dialog) = find_enclosing_palette_dialog(
                        automation,
                        &walker,
                        &focused,
                        pre_existing_dialogs,
                        allow_placeholder_fallback,
                    ) {
                        return Some((dialog, focused, true));
                    }
                } else if let Some(dialog) = find_enclosing_palette_dialog(
                    automation,
                    &walker,
                    &focused,
                    pre_existing_dialogs,
                    false,
                ) {
                    if let Some(input) =
                        find_search_input_in_container(automation, &dialog, pre_focused)
                    {
                        return Some((dialog, input, true));
                    }
                }
            }
        }

        // Secondary path (only after 220ms if Windows foreground lock prevented keyboard focus):
        // locate a brand-new inner dialog Window that was not present before clicking the search button.
        let secondary_due = started.elapsed() >= Duration::from_millis(220)
            && last_secondary_scan
                .map(|t| t.elapsed() >= Duration::from_millis(150))
                .unwrap_or(true);
        if secondary_due {
            last_secondary_scan = Some(Instant::now());
            for dialog in collect_inner_dialog_windows(automation, root) {
                if is_same_as_any(automation, &dialog, pre_existing_dialogs) {
                    continue;
                }
                if !container_has_list(automation, &dialog) {
                    continue;
                }
                if let Some(input) =
                    find_search_input_in_container(automation, &dialog, pre_focused)
                {
                    return Some((dialog, input, false));
                }
            }
        }

        if started.elapsed() >= max_wait {
            return None;
        }
        thread::sleep(Duration::from_millis(20));
    }
}

fn extract_first_text_child(
    walker: &IUIAutomationTreeWalker,
    item: &IUIAutomationElement,
) -> Option<String> {
    let mut child = unsafe { walker.GetFirstChildElement(item) }.ok()?;
    for _ in 0..8 {
        if let Ok(ct) = unsafe { child.CurrentControlType() } {
            if ct == UIA_TextControlTypeId {
                let text = unsafe { child.CurrentName() }
                    .map(|b| b.to_string())
                    .unwrap_or_default();
                let trimmed = text.trim();
                if !trimmed.is_empty() {
                    return Some(trimmed.to_string());
                }
            }
        }
        match unsafe { walker.GetNextSiblingElement(&child) } {
            Ok(next) => child = next,
            Err(_) => break,
        }
    }
    None
}

fn create_name_cache_request(automation: &IUIAutomation) -> Option<IUIAutomationCacheRequest> {
    let req = unsafe { automation.CreateCacheRequest() }.ok()?;
    unsafe {
        let _ = req.AddProperty(UIA_NamePropertyId);
    }
    Some(req)
}

fn create_hyperlink_cache_request(
    automation: &IUIAutomation,
    include_name: bool,
    include_value: bool,
) -> Option<IUIAutomationCacheRequest> {
    let req = unsafe { automation.CreateCacheRequest() }.ok()?;
    unsafe {
        let _ = req.AddProperty(UIA_ClassNamePropertyId);
        if include_name {
            let _ = req.AddProperty(UIA_NamePropertyId);
        }
        if include_value {
            let _ = req.AddProperty(UIA_ValueValuePropertyId);
            let _ = req.AddPattern(UIA_ValuePatternId);
        }
    }
    Some(req)
}

fn read_cached_href(el: &IUIAutomationElement) -> Option<String> {
    let val = unsafe {
        el.GetCachedPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId)
            .and_then(|vp| vp.CachedValue())
    }
    .ok()?
    .to_string();
    if extract_conversation_id_from_href(&val).is_some() {
        Some(val)
    } else {
        None
    }
}

fn collect_palette_list_items_cached(
    automation: &IUIAutomation,
    dialog: &IUIAutomationElement,
    list_item_cond: &IUIAutomationCondition,
    hyperlink_cond: &IUIAutomationCondition,
    name_cache: &IUIAutomationCacheRequest,
    hyperlink_cache: &IUIAutomationCacheRequest,
) -> Vec<(IUIAutomationElement, String, Option<String>)> {
    let scope = unsafe {
        automation
            .CreatePropertyCondition(
                UIA_ControlTypePropertyId,
                &VARIANT::from(UIA_ListControlTypeId.0),
            )
            .ok()
            .and_then(|cond| dialog.FindFirst(TreeScope_Descendants, &cond).ok())
    };
    let container = scope.as_ref().unwrap_or(dialog);

    let mut out = Vec::new();
    if let Ok(arr) =
        unsafe { container.FindAllBuildCache(TreeScope_Descendants, list_item_cond, name_cache) }
    {
        let len = unsafe { arr.Length() }.unwrap_or(0);
        out.reserve(len.max(0) as usize);
        for idx in 0..len {
            if let Ok(el) = unsafe { arr.GetElement(idx) } {
                let name = unsafe { el.CachedName() }
                    .map(|b| b.to_string())
                    .unwrap_or_default();
                out.push((el, name, None));
            }
        }
    }

    if !out.is_empty() || scope.is_none() {
        return out;
    }

    // Fallback if a future palette list renders Hyperlinks directly inside the List container.
    if let Ok(arr) = unsafe {
        container.FindAllBuildCache(TreeScope_Descendants, hyperlink_cond, hyperlink_cache)
    } {
        let len = unsafe { arr.Length() }.unwrap_or(0);
        for idx in 0..len {
            if let Ok(el) = unsafe { arr.GetElement(idx) } {
                let name = unsafe { el.CachedName() }
                    .map(|b| b.to_string())
                    .unwrap_or_default();
                let href = read_cached_href(&el);
                out.push((el, name, href));
            }
        }
    }
    out
}

fn build_list_fingerprint(
    items: &[(IUIAutomationElement, String, Option<String>)],
) -> ListFingerprint {
    let samples = items.iter().take(3).map(|(_, name, _)| name.clone()).collect();
    ListFingerprint {
        count: items.len() as i32,
        samples,
    }
}

struct Tier1ScanResult {
    outcome: Option<JumpOutcome>,
    anchors: Vec<SidebarAnchor>,
    total_hyperlinks_seen: usize,
    sidebar_conv_links_seen: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum UiaTreeProbe {
    NotReady,
    HasHyperlinks,
    HasSearchButtonOnly,
}

fn should_retry_tier1_after_probe(probe: UiaTreeProbe) -> bool {
    matches!(probe, UiaTreeProbe::HasHyperlinks)
}

fn create_search_button_condition(automation: &IUIAutomation) -> Option<IUIAutomationCondition> {
    let btn_cond = unsafe {
        automation.CreatePropertyCondition(
            UIA_ControlTypePropertyId,
            &VARIANT::from(UIA_ButtonControlTypeId.0),
        )
    }
    .ok()?;
    let zh_name = unsafe {
        automation.CreatePropertyCondition(UIA_NamePropertyId, &VARIANT::from("搜索对话"))
    }
    .ok()?;
    let en_name = unsafe {
        automation.CreatePropertyCondition(
            UIA_NamePropertyId,
            &VARIANT::from("Search Conversations"),
        )
    }
    .ok()?;
    let name_or = unsafe { automation.CreateOrCondition(&zh_name, &en_name) }.ok()?;
    unsafe { automation.CreateAndCondition(&btn_cond, &name_or) }.ok()
}

/// Discovers pre-existing in-DOM dialog `Window`s and the top-bar `"搜索对话"` /
/// `"Search Conversations"` button in a SINGLE cached UIA pass (~150ms total),
/// called only when Tier 1 misses.
fn discover_tier2_targets(
    automation: &IUIAutomation,
    hwnd: HWND,
) -> Option<Tier2Discover> {
    let root = unsafe { automation.ElementFromHandle(hwnd) }.ok()?;
    let win_cond = unsafe {
        automation.CreatePropertyCondition(
            UIA_ControlTypePropertyId,
            &VARIANT::from(UIA_WindowControlTypeId.0),
        )
    }
    .ok()?;
    let search_btn_cond = create_search_button_condition(automation)?;
    let combined = unsafe { automation.CreateOrCondition(&win_cond, &search_btn_cond) }.ok()?;

    let cache_req = unsafe { automation.CreateCacheRequest() }.ok()?;
    unsafe {
        let _ = cache_req.AddProperty(UIA_ControlTypePropertyId);
        let _ = cache_req.AddProperty(UIA_ClassNamePropertyId);
        let _ = cache_req.AddProperty(UIA_NamePropertyId);
        let _ = cache_req.AddProperty(UIA_NativeWindowHandlePropertyId);
    }

    let mut search_btn: Option<IUIAutomationElement> = None;
    let mut pre_existing_dialogs: Vec<IUIAutomationElement> = Vec::new();

    if let Ok(nodes) =
        unsafe { root.FindAllBuildCache(TreeScope_Descendants, &combined, &cache_req) }
    {
        let len = unsafe { nodes.Length() }.unwrap_or(0);
        for idx in 0..len {
            let Ok(el) = (unsafe { nodes.GetElement(idx) }) else {
                continue;
            };
            let Ok(ct) = (unsafe { el.CachedControlType() }) else {
                continue;
            };
            if ct == UIA_WindowControlTypeId {
                let is_in_dom = unsafe { el.CachedNativeWindowHandle() }
                    .map(|h| h.0.is_null())
                    .unwrap_or(false);
                if is_in_dom {
                    pre_existing_dialogs.push(el);
                }
            } else if ct == UIA_ButtonControlTypeId && search_btn.is_none() {
                let class_name = unsafe { el.CachedClassName() }
                    .map(|b| b.to_string())
                    .unwrap_or_default();
                let name = unsafe { el.CachedName() }
                    .map(|b| b.to_string())
                    .unwrap_or_default();
                if is_agy_button_class(&class_name) && is_search_conversations_button_name(&name) {
                    search_btn = Some(el);
                }
            }
        }
    }

    Some(Tier2Discover {
        root,
        search_btn,
        pre_existing_dialogs,
    })
}

/// Walks up from a sidebar `/?project=<uuid>` hyperlink to the compact virtualized sidebar list
/// container (`Group` holding all project headers and conversation rows, ~20-40 elements,
/// scanning in ~10-20ms instead of 200-400ms for the full window).
///
/// Verified DOM hierarchy in `Antigravity.exe`:
/// `Hyperlink (?project=)` -> `Group (actions)` -> `Group (group/header)` -> `Group (bg-sidebar)` -> `Group (w-full relative)` [sidebar list].
fn resolve_sidebar_list_container(
    walker: &IUIAutomationTreeWalker,
    project_link: &IUIAutomationElement,
) -> Option<IUIAutomationElement> {
    let p0 = unsafe { walker.GetParentElement(project_link) }.ok()?;
    let header = unsafe { walker.GetParentElement(&p0) }.ok()?;
    let header_ct = unsafe { header.CurrentControlType() }.ok()?;
    let header_cls = unsafe { header.CurrentClassName() }
        .map(|b| b.to_string())
        .unwrap_or_default();
    if header_ct != UIA_GroupControlTypeId || !header_cls.contains("group/header") {
        return None;
    }
    let section = unsafe { walker.GetParentElement(&header) }.ok()?;
    unsafe { walker.GetParentElement(&section) }.ok()
}

/// Finds all currently `Collapsed` project/section toggle buttons inside `sidebar_list`.
/// Excludes `agy-button` action dropdowns ("项目选项", "更多选项", "创建新项目", "自定义边栏").
fn collect_collapsed_sidebar_groups(
    automation: &IUIAutomation,
    sidebar_list: &IUIAutomationElement,
) -> Vec<(String, IUIAutomationExpandCollapsePattern)> {
    let Ok(btn_cond) = (unsafe {
        automation.CreatePropertyCondition(
            UIA_ControlTypePropertyId,
            &VARIANT::from(UIA_ButtonControlTypeId.0),
        )
    }) else {
        return Vec::new();
    };
    let Ok(ec_avail_cond) = (unsafe {
        automation.CreatePropertyCondition(
            UIA_IsExpandCollapsePatternAvailablePropertyId,
            &VARIANT::from(true),
        )
    }) else {
        return Vec::new();
    };
    let Ok(cond) = (unsafe { automation.CreateAndCondition(&btn_cond, &ec_avail_cond) }) else {
        return Vec::new();
    };
    let Ok(cache_req) = (unsafe { automation.CreateCacheRequest() }) else {
        return Vec::new();
    };
    unsafe {
        let _ = cache_req.AddProperty(UIA_ClassNamePropertyId);
        let _ = cache_req.AddProperty(UIA_NamePropertyId);
    }

    let Ok(arr) = (unsafe { sidebar_list.FindAllBuildCache(TreeScope_Descendants, &cond, &cache_req) })
    else {
        return Vec::new();
    };

    let mut out = Vec::new();
    let len = unsafe { arr.Length() }.unwrap_or(0);
    for idx in 0..len {
        let Ok(el) = (unsafe { arr.GetElement(idx) }) else {
            continue;
        };
        let class_name = unsafe { el.CachedClassName() }
            .map(|b| b.to_string())
            .unwrap_or_default();
        let name = unsafe { el.CachedName() }
            .map(|b| b.to_string())
            .unwrap_or_default();
        if !is_sidebar_group_toggle(&class_name, &name) {
            continue;
        }
        let Ok(ec_pat) = (unsafe {
            el.GetCurrentPatternAs::<IUIAutomationExpandCollapsePattern>(UIA_ExpandCollapsePatternId)
        }) else {
            continue;
        };
        let is_collapsed = unsafe { ec_pat.CurrentExpandCollapseState() }
            .map(|s| s == ExpandCollapseState_Collapsed)
            .unwrap_or(false);
        if is_collapsed {
            out.push((name, ec_pat));
        }
    }

    // Prioritize the top-level "项目" / "Projects" section if collapsed.
    out.sort_by_key(|(name, _)| !is_projects_section_name(name));
    out
}

/// Scans cached `Hyperlink`s strictly inside `sidebar_list` for a conversation match.
/// Returns `(total_hyperlinks_seen, matched_kind, matched_element)`.
fn scan_sidebar_list_for_target(
    sidebar_list: &IUIAutomationElement,
    hyperlink_cond: &IUIAutomationCondition,
    hl_cache: &IUIAutomationCacheRequest,
    target_id: Option<&str>,
    target_hint: Option<&str>,
) -> (i32, SidebarMatch, Option<IUIAutomationElement>) {
    let Ok(nodes) =
        (unsafe { sidebar_list.FindAllBuildCache(TreeScope_Descendants, hyperlink_cond, hl_cache) })
    else {
        return (0, SidebarMatch::None, None);
    };

    let len = unsafe { nodes.Length() }.unwrap_or(0);
    let mut title_fallback: Option<IUIAutomationElement> = None;

    for idx in 0..len {
        let Ok(el) = (unsafe { nodes.GetElement(idx) }) else {
            continue;
        };
        let class_name = unsafe { el.CachedClassName() }
            .map(|b| b.to_string())
            .unwrap_or_default();
        if !is_agy_button_class(&class_name) {
            continue;
        }

        let href = if target_id.is_some() {
            unsafe {
                el.GetCachedPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId)
                    .and_then(|vp| vp.CachedValue())
            }
            .ok()
            .map(|b| b.to_string())
        } else {
            None
        };

        if let (Some(conv_id), Some(url)) = (target_id, href.as_deref()) {
            if href_matches_conversation_id(url, conv_id) {
                return (len, SidebarMatch::Id, Some(el));
            }
        }

        if target_hint.is_none() || title_fallback.is_some() {
            continue;
        }
        if target_id.is_some()
            && href
                .as_deref()
                .and_then(extract_conversation_id_from_href)
                .is_some()
        {
            continue;
        }

        let name = unsafe { el.CachedName() }
            .map(|b| b.to_string())
            .unwrap_or_default();
        match classify_sidebar_node(&class_name, href.as_deref(), &name, target_id, target_hint) {
            SidebarMatch::Id => return (len, SidebarMatch::Id, Some(el)),
            SidebarMatch::Title => {
                if target_id.is_none() {
                    return (len, SidebarMatch::Title, Some(el));
                }
                title_fallback = Some(el);
            }
            SidebarMatch::None => {}
        }
    }

    if let Some(el) = title_fallback {
        (len, SidebarMatch::Title, Some(el))
    } else {
        (len, SidebarMatch::None, None)
    }
}

/// Tier-1.5 popup-free UIAutomation path:
/// When Tier-1 misses because the target conversation belongs to a collapsed project group
/// (e.g. a workspace project group is `Collapsed`), temporarily expands each collapsed group in the
/// compact sidebar list (~15ms/scan), invokes the exact `/c/<conversation_id>` (or title fallback)
/// hyperlink, and immediately collapses the group back via RAII guard — zero search-box popup.
#[allow(clippy::too_many_arguments)]
fn try_invoke_via_collapsed_sidebar_groups(
    automation: &IUIAutomation,
    anchors: &[SidebarAnchor],
    best_hwnd: HWND,
    target_id: Option<&str>,
    target_hint: Option<&str>,
    started: Instant,
    cancel_check: &dyn Fn() -> bool,
    trace: &mut JumpTrace,
) -> Option<JumpOutcome> {
    if anchors.is_empty() || (target_id.is_none() && target_hint.is_none()) {
        return None;
    }

    let walker = unsafe { automation.RawViewWalker() }.ok()?;
    let hyperlink_cond = unsafe {
        automation.CreatePropertyCondition(
            UIA_ControlTypePropertyId,
            &VARIANT::from(UIA_HyperlinkControlTypeId.0),
        )
    }
    .ok()?;
    let hl_cache = create_hyperlink_cache_request(
        automation,
        target_hint.is_some(),
        target_id.is_some(),
    )?;

    // Deduplicate per window (`best_hwnd` first), skipping non-sidebar `?project=` links
    // such as the top breadcrumb bar whose ancestors do not match `group/header`.
    let mut ordered_indices: Vec<usize> = (0..anchors.len()).collect();
    ordered_indices.sort_by_key(|&idx| anchors[idx].hwnd != best_hwnd);
    let mut checked_hwnds: Vec<isize> = Vec::new();

    for idx in ordered_indices {
        if cancel_check() {
            return None;
        }
        let anchor = &anchors[idx];
        let hwnd_key = anchor.hwnd.0 as isize;
        if checked_hwnds.contains(&hwnd_key) {
            continue;
        }
        let Some(sidebar_list) = resolve_sidebar_list_container(&walker, &anchor.project_link)
        else {
            continue;
        };
        checked_hwnds.push(hwnd_key);

        let (base_count, _, _) = scan_sidebar_list_for_target(
            &sidebar_list,
            &hyperlink_cond,
            &hl_cache,
            target_id,
            target_hint,
        );

        // Re-query collapsed groups fresh on each iteration: Antigravity's sidebar is
        // virtualized, so expanding group #1 unmounts lower groups and collapsing group #1
        // remounts them with brand-new DOM/UIA nodes (invalidating previously cached COM pointers).
        let mut tried_groups: HashSet<String> = HashSet::new();
        for _ in 0..12 {
            if cancel_check() {
                return None;
            }
            let next_group = collect_collapsed_sidebar_groups(automation, &sidebar_list)
                .into_iter()
                .find(|(name, _)| !tried_groups.contains(&normalize_title_for_match(name)));
            let Some((group_name, ec_pat)) = next_group else {
                break;
            };
            tried_groups.insert(normalize_title_for_match(&group_name));

            let Some(guard) = CollapseGroupGuard::expand(ec_pat.clone()) else {
                continue;
            };
            trace.tier15_groups_checked += 1;

            let expand_started = Instant::now();
            let mut saw_expanded_state_at: Option<Instant> = None;

            loop {
                if cancel_check() {
                    drop(guard);
                    return None;
                }

                let (cur_count, match_kind, matched_el) = scan_sidebar_list_for_target(
                    &sidebar_list,
                    &hyperlink_cond,
                    &hl_cache,
                    target_id,
                    target_hint,
                );

                if let Some(el) = matched_el {
                    let invoked = invoke_element(anchor.hwnd, &el);
                    if invoked {
                        // Brief pause so Chromium/React dispatches the click route change
                        // before the RAII guard collapses the group back to its original state.
                        thread::sleep(Duration::from_millis(25));
                        drop(guard);
                        let elapsed_ms = started.elapsed().as_millis();
                        return Some(match match_kind {
                            SidebarMatch::Id => JumpOutcome::Tier1CollapsedGroupId {
                                hwnd: anchor.hwnd.0 as isize,
                                elapsed_ms,
                            },
                            _ => JumpOutcome::Tier1CollapsedGroupTitle {
                                hwnd: anchor.hwnd.0 as isize,
                                elapsed_ms,
                            },
                        });
                    }
                }

                // Once React mounts the group's children (`cur_count > base_count`), all visible
                // conversations of this group are already present; if unmatched, move on quickly.
                if cur_count > base_count {
                    break;
                }

                let is_expanded = unsafe { ec_pat.CurrentExpandCollapseState() }
                    .map(|s| s == ExpandCollapseState_Expanded)
                    .unwrap_or(false);
                if is_expanded {
                    let since = *saw_expanded_state_at.get_or_insert_with(Instant::now);
                    if since.elapsed() >= Duration::from_millis(60) {
                        break;
                    }
                }

                if expand_started.elapsed() >= Duration::from_millis(260) {
                    break;
                }
                thread::sleep(Duration::from_millis(20));
            }

            // Restore collapsed state and wait briefly for virtualized siblings below this group
            // to remount into `sidebar_list` before querying the next untried collapsed group.
            drop(guard);
            let collapse_started = Instant::now();
            while collapse_started.elapsed() < Duration::from_millis(200) {
                if cancel_check() {
                    return None;
                }
                let is_collapsed = unsafe { ec_pat.CurrentExpandCollapseState() }
                    .map(|s| s == ExpandCollapseState_Collapsed)
                    .unwrap_or(true);
                if is_collapsed {
                    let (cur_count, _, _) = scan_sidebar_list_for_target(
                        &sidebar_list,
                        &hyperlink_cond,
                        &hl_cache,
                        None,
                        None,
                    );
                    if cur_count <= base_count {
                        break;
                    }
                }
                thread::sleep(Duration::from_millis(15));
            }
        }
    }

    None
}

/// Tier-1 UIAutomation fast path: scans all visible `Antigravity.exe` top-level windows using a
/// pure `Hyperlink`-only `FindAllBuildCache` (never triggering `Name` computation on unrelated
/// `Button`s inside embedded WebViews), while also harvesting a sidebar `?project=` anchor per
/// window for zero-extra-cost Tier-1.5 collapsed-group expansion if Tier-1 misses.
///
/// Priority:
/// 1. Exact `/c/<conversation_id>` match from cached `IUIAutomationValuePattern::CachedValue` across all windows.
/// 2. Title fallback (`CachedName == conversation_hint`, whitespace/case normalized) when no ID is given
///    or no sidebar node matched by ID across all windows (never overriding an explicit conflicting `/c/<id>`).
fn probe_windows_uia_readiness(
    automation: &IUIAutomation,
    windows: &[WindowCandidate],
    hyperlink_cond: &IUIAutomationCondition,
    search_btn_cond: &IUIAutomationCondition,
) -> UiaTreeProbe {
    let mut saw_search_btn = false;
    for cand in windows {
        let Ok(root) = (unsafe { automation.ElementFromHandle(cand.hwnd) }) else {
            continue;
        };
        if unsafe { root.FindFirst(TreeScope_Descendants, hyperlink_cond).is_ok() } {
            return UiaTreeProbe::HasHyperlinks;
        }
        if !saw_search_btn
            && unsafe { root.FindFirst(TreeScope_Descendants, search_btn_cond).is_ok() }
        {
            saw_search_btn = true;
        }
    }
    if saw_search_btn {
        UiaTreeProbe::HasSearchButtonOnly
    } else {
        UiaTreeProbe::NotReady
    }
}

/// Waits briefly for Chromium/Electron to finish hydrating its lazy accessibility tree
/// after the very first UIA query on a freshly launched Antigravity window.
fn wait_for_uia_tree_ready(
    automation: &IUIAutomation,
    windows: &[WindowCandidate],
    best_hwnd: HWND,
    cancel_check: &dyn Fn() -> bool,
) -> UiaTreeProbe {
    let Some(hyperlink_cond) = (unsafe {
        automation
            .CreatePropertyCondition(
                UIA_ControlTypePropertyId,
                &VARIANT::from(UIA_HyperlinkControlTypeId.0),
            )
            .ok()
    }) else {
        return UiaTreeProbe::NotReady;
    };
    let Some(search_btn_cond) = create_search_button_condition(automation) else {
        return UiaTreeProbe::NotReady;
    };

    if unsafe { IsIconic(best_hwnd).as_bool() } {
        let _ = bring_window_to_foreground(best_hwnd);
    }

    let started = Instant::now();
    let max_wait = Duration::from_millis(COLD_START_WARMUP_MAX_MS);
    loop {
        if cancel_check() {
            return UiaTreeProbe::NotReady;
        }
        let probe =
            probe_windows_uia_readiness(automation, windows, &hyperlink_cond, &search_btn_cond);
        if probe != UiaTreeProbe::NotReady {
            return probe;
        }
        if started.elapsed() >= max_wait {
            return UiaTreeProbe::NotReady;
        }
        thread::sleep(Duration::from_millis(COLD_START_POLL_INTERVAL_MS));
    }
}

fn try_invoke_sidebar_fast(
    automation: &IUIAutomation,
    windows: &[WindowCandidate],
    target_id: Option<&str>,
    target_hint: Option<&str>,
    started: Instant,
    cancel_check: &dyn Fn() -> bool,
) -> Tier1ScanResult {
    if target_id.is_none() && target_hint.is_none() {
        return Tier1ScanResult {
            outcome: None,
            anchors: Vec::new(),
            total_hyperlinks_seen: 0,
            sidebar_conv_links_seen: 0,
        };
    }

    let Some(hyperlink_cond) = (unsafe {
        automation
            .CreatePropertyCondition(
                UIA_ControlTypePropertyId,
                &VARIANT::from(UIA_HyperlinkControlTypeId.0),
            )
            .ok()
    }) else {
        return Tier1ScanResult {
            outcome: None,
            anchors: Vec::new(),
            total_hyperlinks_seen: 0,
            sidebar_conv_links_seen: 0,
        };
    };
    // Always cache ValuePattern so we can both match `/c/<id>` and harvest `/?project=` anchors.
    let Some(cache_req) = create_hyperlink_cache_request(automation, target_hint.is_some(), true)
    else {
        return Tier1ScanResult {
            outcome: None,
            anchors: Vec::new(),
            total_hyperlinks_seen: 0,
            sidebar_conv_links_seen: 0,
        };
    };

    let mut title_fallback: Option<(HWND, IUIAutomationInvokePattern)> = None;
    let mut anchors: Vec<SidebarAnchor> = Vec::new();
    let mut total_hyperlinks_seen: usize = 0;
    let mut sidebar_conv_links_seen: usize = 0;

    for cand in windows {
        if cancel_check() {
            return Tier1ScanResult {
                outcome: None,
                anchors,
                total_hyperlinks_seen,
                sidebar_conv_links_seen,
            };
        }
        let Ok(root) = (unsafe { automation.ElementFromHandle(cand.hwnd) }) else {
            continue;
        };
        let Ok(nodes) =
            (unsafe { root.FindAllBuildCache(TreeScope_Descendants, &hyperlink_cond, &cache_req) })
        else {
            continue;
        };

        let len = unsafe { nodes.Length() }.unwrap_or(0);
        total_hyperlinks_seen += len.max(0) as usize;
        for idx in 0..len {
            let Ok(el) = (unsafe { nodes.GetElement(idx) }) else {
                continue;
            };
            let class_name = unsafe { el.CachedClassName() }
                .map(|b| b.to_string())
                .unwrap_or_default();
            if !is_agy_button_class(&class_name) {
                continue;
            }

            let href = unsafe {
                el.GetCachedPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId)
                    .and_then(|vp| vp.CachedValue())
            }
            .ok()
            .map(|b| b.to_string());

            if let Some(url) = href.as_deref() {
                if is_project_anchor_href(url) {
                    anchors.push(SidebarAnchor {
                        hwnd: cand.hwnd,
                        project_link: el.clone(),
                    });
                    continue;
                }
                if extract_conversation_id_from_href(url).is_some() {
                    sidebar_conv_links_seen += 1;
                }
            }

            // Fast-path ID hit without reading CachedName.
            if let (Some(conv_id), Some(url)) = (target_id, href.as_deref()) {
                if href_matches_conversation_id(url, conv_id) {
                    if invoke_element(cand.hwnd, &el) {
                        return Tier1ScanResult {
                            outcome: Some(JumpOutcome::Tier1SidebarId {
                                hwnd: cand.hwnd.0 as isize,
                                elapsed_ms: started.elapsed().as_millis(),
                            }),
                            anchors,
                            total_hyperlinks_seen,
                            sidebar_conv_links_seen,
                        };
                    }
                    continue;
                }
            }

            if target_hint.is_none() || (target_id.is_some() && title_fallback.is_some()) {
                continue;
            }
            if target_id.is_some()
                && href
                    .as_deref()
                    .and_then(extract_conversation_id_from_href)
                    .is_some()
            {
                continue;
            }

            let name = unsafe { el.CachedName() }
                .map(|b| b.to_string())
                .unwrap_or_default();
            match classify_sidebar_node(
                &class_name,
                href.as_deref(),
                &name,
                target_id,
                target_hint,
            ) {
                SidebarMatch::Id => {
                    if invoke_element(cand.hwnd, &el) {
                        return Tier1ScanResult {
                            outcome: Some(JumpOutcome::Tier1SidebarId {
                                hwnd: cand.hwnd.0 as isize,
                                elapsed_ms: started.elapsed().as_millis(),
                            }),
                            anchors,
                            total_hyperlinks_seen,
                            sidebar_conv_links_seen,
                        };
                    }
                }
                SidebarMatch::Title => {
                    if target_id.is_none() {
                        if invoke_element(cand.hwnd, &el) {
                            return Tier1ScanResult {
                                outcome: Some(JumpOutcome::Tier1SidebarTitle {
                                    hwnd: cand.hwnd.0 as isize,
                                    elapsed_ms: started.elapsed().as_millis(),
                                }),
                                anchors,
                                total_hyperlinks_seen,
                                sidebar_conv_links_seen,
                            };
                        }
                    } else if title_fallback.is_none() {
                        if let Ok(inv) = unsafe {
                            el.GetCurrentPatternAs::<IUIAutomationInvokePattern>(
                                UIA_InvokePatternId,
                            )
                        } {
                            title_fallback = Some((cand.hwnd, inv));
                        }
                    }
                }
                SidebarMatch::None => {}
            }
        }
    }

    if let Some((hwnd, invoke_pat)) = title_fallback {
        let _ = bring_window_to_foreground(hwnd);
        if unsafe { invoke_pat.Invoke().is_ok() } {
            return Tier1ScanResult {
                outcome: Some(JumpOutcome::Tier1SidebarTitle {
                    hwnd: hwnd.0 as isize,
                    elapsed_ms: started.elapsed().as_millis(),
                }),
                anchors,
                total_hyperlinks_seen,
                sidebar_conv_links_seen,
            };
        }
    }

    Tier1ScanResult {
        outcome: None,
        anchors,
        total_hyperlinks_seen,
        sidebar_conv_links_seen,
    }
}

/// Locates the left sidebar toggle button if and only if it is currently `Collapsed`.
/// Rejects any candidate whose ancestor chain contains `"right-0"` (right sidebar guard).
fn find_collapsed_left_sidebar_toggle(
    automation: &IUIAutomation,
    hwnd: HWND,
) -> Option<IUIAutomationExpandCollapsePattern> {
    let root = unsafe { automation.ElementFromHandle(hwnd) }.ok()?;
    let btn_cond = unsafe {
        automation.CreatePropertyCondition(
            UIA_ControlTypePropertyId,
            &VARIANT::from(UIA_ButtonControlTypeId.0),
        )
    }
    .ok()?;
    let ec_avail_cond = unsafe {
        automation.CreatePropertyCondition(
            UIA_IsExpandCollapsePatternAvailablePropertyId,
            &VARIANT::from(true),
        )
    }
    .ok()?;
    let cond = unsafe { automation.CreateAndCondition(&btn_cond, &ec_avail_cond) }.ok()?;
    let cache_req = unsafe { automation.CreateCacheRequest() }.ok()?;
    unsafe {
        let _ = cache_req.AddProperty(UIA_ClassNamePropertyId);
        let _ = cache_req.AddProperty(UIA_NamePropertyId);
    }

    let arr = unsafe { root.FindAllBuildCache(TreeScope_Descendants, &cond, &cache_req) }.ok()?;
    let walker = unsafe { automation.RawViewWalker() }.ok()?;
    let len = unsafe { arr.Length() }.unwrap_or(0);

    let mut preferred: Option<IUIAutomationExpandCollapsePattern> = None;
    let mut fallback: Option<IUIAutomationExpandCollapsePattern> = None;

    for idx in 0..len {
        let Ok(el) = (unsafe { arr.GetElement(idx) }) else {
            continue;
        };
        let class_name = unsafe { el.CachedClassName() }
            .map(|b| b.to_string())
            .unwrap_or_default();
        if !is_agy_button_class(&class_name) {
            continue;
        }
        let name = unsafe { el.CachedName() }
            .map(|b| b.to_string())
            .unwrap_or_default();
        if !is_left_sidebar_toggle_name(&name) {
            continue;
        }

        let mut is_right_sidebar = false;
        let mut is_left_top = false;
        let mut cur = el.clone();
        for _ in 0..2 {
            let Ok(parent) = (unsafe { walker.GetParentElement(&cur) }) else {
                break;
            };
            let pcls = unsafe { parent.CurrentClassName() }
                .map(|b| b.to_string())
                .unwrap_or_default();
            if pcls.contains("right-0") {
                is_right_sidebar = true;
                break;
            }
            if pcls.contains("left-0") && pcls.contains("top-0") {
                is_left_top = true;
            }
            cur = parent;
        }
        if is_right_sidebar {
            continue;
        }

        let Ok(ec_pat) = (unsafe {
            el.GetCurrentPatternAs::<IUIAutomationExpandCollapsePattern>(UIA_ExpandCollapsePatternId)
        }) else {
            continue;
        };
        let is_collapsed = unsafe { ec_pat.CurrentExpandCollapseState() }
            .map(|s| s == ExpandCollapseState_Collapsed)
            .unwrap_or(false);
        if !is_collapsed {
            continue;
        }

        if is_left_top {
            preferred = Some(ec_pat);
            break;
        } else if fallback.is_none() {
            fallback = Some(ec_pat);
        }
    }

    preferred.or(fallback)
}

/// Tier-1.8 RAII jump path for when Antigravity's left sidebar is closed (which unmounts all
/// `/c/<id>` hyperlinks after ~300ms). Temporarily expands the left sidebar, invokes the exact
/// `/c/<id>` (or collapsed project group / title fallback) link, and collapses the sidebar back.
#[allow(clippy::too_many_arguments)]
fn try_invoke_via_collapsed_left_sidebar(
    automation: &IUIAutomation,
    windows: &[WindowCandidate],
    best_hwnd: HWND,
    target_id: Option<&str>,
    target_hint: Option<&str>,
    started: Instant,
    cancel_check: &dyn Fn() -> bool,
    trace: &mut JumpTrace,
) -> Option<JumpOutcome> {
    if target_id.is_none() && target_hint.is_none() {
        return None;
    }

    let mut ordered: Vec<&WindowCandidate> = windows.iter().collect();
    ordered.sort_by_key(|c| c.hwnd != best_hwnd);

    for cand in ordered {
        if cancel_check() {
            return None;
        }
        let Some(ec_pat) = find_collapsed_left_sidebar_toggle(automation, cand.hwnd) else {
            continue;
        };

        let _ = bring_window_to_foreground(cand.hwnd);
        let Some(guard) = ExpandSidebarGuard::expand(ec_pat.clone()) else {
            continue;
        };
        trace.tier18_sidebar_expanded = true;

        let poll_started = Instant::now();
        let mut mounted_since: Option<Instant> = None;
        let mut last_anchors: Vec<SidebarAnchor> = Vec::new();

        while poll_started.elapsed() < Duration::from_millis(750) {
            if cancel_check() {
                drop(guard);
                return None;
            }
            let scan = try_invoke_sidebar_fast(
                automation,
                std::slice::from_ref(cand),
                target_id,
                target_hint,
                started,
                cancel_check,
            );
            if let Some(outcome) = scan.outcome {
                thread::sleep(Duration::from_millis(40));
                drop(guard);
                let mapped = match outcome {
                    JumpOutcome::Tier1SidebarId { hwnd, .. } => {
                        JumpOutcome::Tier1CollapsedSidebarId {
                            hwnd,
                            elapsed_ms: started.elapsed().as_millis(),
                        }
                    }
                    JumpOutcome::Tier1SidebarTitle { hwnd, .. } => {
                        JumpOutcome::Tier1CollapsedSidebarTitle {
                            hwnd,
                            elapsed_ms: started.elapsed().as_millis(),
                        }
                    }
                    other => other,
                };
                return Some(mapped);
            }

            if scan.sidebar_conv_links_seen > 0 || !scan.anchors.is_empty() {
                last_anchors = scan.anchors;
                let since = *mounted_since.get_or_insert_with(Instant::now);
                if since.elapsed() >= Duration::from_millis(80) {
                    break;
                }
            }
            thread::sleep(Duration::from_millis(25));
        }

        if !cancel_check() && !last_anchors.is_empty() {
            if let Some(outcome) = try_invoke_via_collapsed_sidebar_groups(
                automation,
                &last_anchors,
                cand.hwnd,
                target_id,
                target_hint,
                started,
                cancel_check,
                trace,
            ) {
                thread::sleep(Duration::from_millis(20));
                drop(guard);
                return Some(outcome);
            }
        }

        drop(guard);
        let collapse_started = Instant::now();
        while collapse_started.elapsed() < Duration::from_millis(150) {
            if cancel_check() {
                break;
            }
            let is_collapsed = unsafe { ec_pat.CurrentExpandCollapseState() }
                .map(|s| s == ExpandCollapseState_Collapsed)
                .unwrap_or(true);
            if is_collapsed {
                break;
            }
            thread::sleep(Duration::from_millis(20));
        }
    }

    None
}

fn sleep_cancellable(total_ms: u64, cancel_check: &dyn Fn() -> bool) {
    let started = Instant::now();
    let total = Duration::from_millis(total_ms);
    while started.elapsed() < total {
        if cancel_check() {
            return;
        }
        let rem = total.saturating_sub(started.elapsed());
        thread::sleep(rem.min(Duration::from_millis(40)));
    }
}

fn find_visible_scroll_to_bottom_button(
    automation: &IUIAutomation,
    root: &IUIAutomationElement,
) -> Option<IUIAutomationInvokePattern> {
    let btn_cond = unsafe {
        automation.CreatePropertyCondition(
            UIA_ControlTypePropertyId,
            &VARIANT::from(UIA_ButtonControlTypeId.0),
        )
    }
    .ok()?;
    let cache_req = unsafe { automation.CreateCacheRequest() }.ok()?;
    unsafe {
        let _ = cache_req.AddProperty(UIA_ClassNamePropertyId);
        let _ = cache_req.AddProperty(UIA_NamePropertyId);
        let _ = cache_req.AddProperty(UIA_IsEnabledPropertyId);
    }
    let arr = unsafe { root.FindAllBuildCache(TreeScope_Descendants, &btn_cond, &cache_req) }.ok()?;
    let len = unsafe { arr.Length() }.unwrap_or(0);
    for idx in 0..len {
        let Ok(el) = (unsafe { arr.GetElement(idx) }) else {
            continue;
        };
        let is_enabled = unsafe { el.CachedIsEnabled() }
            .map(|b| b.as_bool())
            .unwrap_or(false);
        if !is_enabled {
            continue;
        }
        let class_name = unsafe { el.CachedClassName() }
            .map(|b| b.to_string())
            .unwrap_or_default();
        let name = unsafe { el.CachedName() }
            .map(|b| b.to_string())
            .unwrap_or_default();
        if !is_scroll_to_bottom_button(&class_name, &name) {
            continue;
        }
        if let Ok(inv) =
            unsafe { el.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId) }
        {
            return Some(inv);
        }
    }
    None
}

fn find_chat_scroll_container(
    automation: &IUIAutomation,
    root: &IUIAutomationElement,
) -> Option<(IUIAutomationElement, IUIAutomationScrollPattern)> {
    let grp_cond = unsafe {
        automation.CreatePropertyCondition(
            UIA_ControlTypePropertyId,
            &VARIANT::from(UIA_GroupControlTypeId.0),
        )
    }
    .ok()?;
    let scroll_avail = unsafe {
        automation.CreatePropertyCondition(
            UIA_IsScrollPatternAvailablePropertyId,
            &VARIANT::from(true),
        )
    }
    .ok()?;
    let cond = unsafe { automation.CreateAndCondition(&grp_cond, &scroll_avail) }.ok()?;
    let cache_req = unsafe { automation.CreateCacheRequest() }.ok()?;
    unsafe {
        let _ = cache_req.AddProperty(UIA_ClassNamePropertyId);
    }
    let arr = unsafe { root.FindAllBuildCache(TreeScope_Descendants, &cond, &cache_req) }.ok()?;
    let len = unsafe { arr.Length() }.unwrap_or(0);
    for idx in 0..len {
        let Ok(el) = (unsafe { arr.GetElement(idx) }) else {
            continue;
        };
        let class_name = unsafe { el.CachedClassName() }
            .map(|b| b.to_string())
            .unwrap_or_default();
        if !is_chat_scroll_container_class(&class_name) {
            continue;
        }
        if let Ok(sp) =
            unsafe { el.GetCurrentPatternAs::<IUIAutomationScrollPattern>(UIA_ScrollPatternId) }
        {
            return Some((el, sp));
        }
    }
    None
}

fn read_scroll_state(sp: &IUIAutomationScrollPattern) -> (bool, f64) {
    let v_scrollable = unsafe { sp.CurrentVerticallyScrollable() }
        .map(|b| b.as_bool())
        .unwrap_or(false);
    let v_pct = unsafe { sp.CurrentVerticalScrollPercent() }.unwrap_or(-1.0);
    (v_scrollable, v_pct)
}

fn scroll_chat_container_to_bottom(
    automation: &IUIAutomation,
    chat_scroll: &IUIAutomationElement,
    sp: &IUIAutomationScrollPattern,
    cancel_check: &dyn Fn() -> bool,
) -> bool {
    let mut did_scroll = false;

    if let Ok(si_cond) = unsafe {
        automation.CreatePropertyCondition(
            UIA_IsScrollItemPatternAvailablePropertyId,
            &VARIANT::from(true),
        )
    } {
        if let Ok(arr) = unsafe { chat_scroll.FindAll(TreeScope_Descendants, &si_cond) } {
            let len = unsafe { arr.Length() }.unwrap_or(0);
            if len > 0 {
                if let Ok(last) = unsafe { arr.GetElement(len - 1) } {
                    if let Ok(sip) = unsafe {
                        last.GetCurrentPatternAs::<IUIAutomationScrollItemPattern>(
                            UIA_ScrollItemPatternId,
                        )
                    } {
                        if unsafe { sip.ScrollIntoView().is_ok() } {
                            did_scroll = true;
                        }
                    }
                }
            }
        }
    }

    sleep_cancellable(80, cancel_check);
    if cancel_check() {
        return did_scroll;
    }

    let (mut v_scrollable, mut v_pct) = read_scroll_state(sp);
    for _ in 0..6 {
        if cancel_check() || !is_scroll_percent_above_bottom(v_scrollable, v_pct) {
            break;
        }
        let prev_pct = v_pct;
        if unsafe {
            sp.Scroll(ScrollAmount_NoAmount, ScrollAmount_LargeIncrement)
                .is_err()
        } {
            break;
        }
        did_scroll = true;
        sleep_cancellable(35, cancel_check);
        let next = read_scroll_state(sp);
        v_scrollable = next.0;
        v_pct = next.1;
        if v_pct <= prev_pct + 0.1 {
            break;
        }
    }

    did_scroll
}

/// Ensures the target conversation's chat viewport is scrolled to the bottom after a jump.
/// Uses the visible `滚动到底部` (`bottom-4`) button first, falling back to `ScrollItem::ScrollIntoView`
/// on the last chat item and `Scroll(NoAmount, LargeIncrement)` (never `SetScrollPercent`, which is a
/// no-op in Chromium on this container).
fn ensure_conversation_scrolled_to_bottom(
    automation: &IUIAutomation,
    hwnd: HWND,
    prev_win_title: &str,
    target_hint: Option<&str>,
    cancel_check: &dyn Fn() -> bool,
    trace: &mut JumpTrace,
) {
    let started = Instant::now();

    // Phase A: wait for route switch & initial message hydration.
    if !prev_win_title.is_empty() && !window_title_already_matches_hint(prev_win_title, target_hint) {
        let wait_started = Instant::now();
        while wait_started.elapsed() < Duration::from_millis(800) {
            if cancel_check() {
                trace.post_scroll_ms = started.elapsed().as_millis();
                return;
            }
            if get_window_title(hwnd) != prev_win_title {
                break;
            }
            thread::sleep(Duration::from_millis(30));
        }
        sleep_cancellable(200, cancel_check);
    } else {
        sleep_cancellable(120, cancel_check);
    }

    if cancel_check() {
        trace.post_scroll_ms = started.elapsed().as_millis();
        return;
    }

    let Ok(root) = (unsafe { automation.ElementFromHandle(hwnd) }) else {
        trace.post_scroll_ms = started.elapsed().as_millis();
        return;
    };

    // Phase B: scroll to bottom + 1 confirmation/retry pass, bounded to 950ms.
    let phase_b_started = Instant::now();
    let mut actions_taken: u32 = 0;
    let mut first_seen_at_bottom: Option<Instant> = None;

    while phase_b_started.elapsed() < Duration::from_millis(950) && !cancel_check() {
        if let Some(inv) = find_visible_scroll_to_bottom_button(automation, &root) {
            if unsafe { inv.Invoke().is_ok() } {
                trace.scrolled_to_bottom = true;
                actions_taken += 1;
                first_seen_at_bottom = None;
                if actions_taken >= 2 {
                    break;
                }
                sleep_cancellable(220, cancel_check);
                continue;
            }
        }

        if let Some((cs_el, sp)) = find_chat_scroll_container(automation, &root) {
            let (v_scrollable, v_pct) = read_scroll_state(&sp);
            if is_scroll_percent_above_bottom(v_scrollable, v_pct) {
                if scroll_chat_container_to_bottom(automation, &cs_el, &sp, cancel_check) {
                    trace.scrolled_to_bottom = true;
                    actions_taken += 1;
                    first_seen_at_bottom = None;
                    if actions_taken >= 2 {
                        break;
                    }
                    sleep_cancellable(180, cancel_check);
                    continue;
                }
            } else {
                if actions_taken > 0 {
                    break;
                }
                let since = *first_seen_at_bottom.get_or_insert_with(Instant::now);
                if since.elapsed() >= Duration::from_millis(160) {
                    break;
                }
            }
        } else if actions_taken > 0 || phase_b_started.elapsed() >= Duration::from_millis(450) {
            break;
        }

        sleep_cancellable(80, cancel_check);
    }

    trace.post_scroll_ms = started.elapsed().as_millis();
}

/// Tier-2 keyboardless UIAutomation fallback via the top-bar "搜索对话" / "Search Conversations"
/// command palette:
/// 1. Brings target window to foreground and discovers pre-existing dialogs + top-bar search
///    button (`agy-button`) in a single cached UIA pass.
/// 2. Locates the newly focused dialog & search input (`ValuePattern` + `TextPattern`), safely
///    excluding pre-existing dialogs and previously focused WebView/chat inputs.
/// 3. Writes the query via `IUIAutomationValuePattern::SetValue` (zero keyboard simulation).
/// 4. Polls result items every 25ms (up to `search_timeout_ms.clamp(300, 3000)`) with cached names
///    and invokes the matched conversation immediately; never blindly clicks an unmatched item.
#[allow(clippy::too_many_arguments)]
fn try_invoke_via_search_palette(
    automation: &IUIAutomation,
    hwnd: HWND,
    target_id: Option<&str>,
    target_hint: Option<&str>,
    query: &str,
    search_timeout_ms: u64,
    started: Instant,
    cancel_check: &dyn Fn() -> bool,
    trace: &mut JumpTrace,
) -> Option<JumpOutcome> {
    let mut target_pid: u32 = 0;
    unsafe {
        GetWindowThreadProcessId(hwnd, Some(&mut target_pid));
    }
    if target_pid == 0 {
        return None;
    }

    let _ = bring_window_to_foreground(hwnd);
    let fg_wait_started = Instant::now();
    while fg_wait_started.elapsed() < Duration::from_millis(100) {
        if cancel_check() {
            return None;
        }
        if unsafe { GetForegroundWindow() == hwnd } {
            break;
        }
        thread::sleep(Duration::from_millis(15));
    }

    let t_disc = Instant::now();
    let discovered = discover_tier2_targets(automation, hwnd)?;
    trace.tier2_discover_ms = t_disc.elapsed().as_millis();

    let t_open = Instant::now();
    let (dialog, search_input) = if let Some(existing) =
        find_already_open_search_palette(automation, &discovered.pre_existing_dialogs)
    {
        trace.palette_reused = true;
        existing
    } else {
        let search_btn = discovered
            .search_btn
            .and_then(|el| unsafe {
                el.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId)
                    .ok()
            })
            .or_else(|| find_top_bar_search_button_fallback(automation, &discovered.root))?;

        let mut pre_focused = Vec::new();
        if let Ok(cur_focus) = unsafe { automation.GetFocusedElement() } {
            pre_focused.push(cur_focus);
        }

        if cancel_check() {
            return None;
        }
        if unsafe { search_btn.Invoke().is_err() } {
            return None;
        }

        let Some((dlg, inp, via_focus)) = wait_for_search_palette(
            automation,
            &discovered.root,
            target_pid,
            &pre_focused,
            &discovered.pre_existing_dialogs,
            cancel_check,
        ) else {
            trace.tier2_open_ms = t_open.elapsed().as_millis();
            return None;
        };
        trace.palette_via_focus = via_focus;
        (dlg, inp)
    };
    trace.tier2_open_ms = t_open.elapsed().as_millis();

    if cancel_check() {
        return None;
    }

    let list_item_cond = unsafe {
        automation.CreatePropertyCondition(
            UIA_ControlTypePropertyId,
            &VARIANT::from(UIA_ListItemControlTypeId.0),
        )
    }
    .ok()?;
    let hyperlink_cond = unsafe {
        automation.CreatePropertyCondition(
            UIA_ControlTypePropertyId,
            &VARIANT::from(UIA_HyperlinkControlTypeId.0),
        )
    }
    .ok()?;
    let name_cache = create_name_cache_request(automation)?;
    let hyperlink_cache = create_hyperlink_cache_request(automation, true, true)?;

    let initial_items = collect_palette_list_items_cached(
        automation,
        &dialog,
        &list_item_cond,
        &hyperlink_cond,
        &name_cache,
        &hyperlink_cache,
    );
    let initial_fp = build_list_fingerprint(&initial_items);

    let value_pat = unsafe {
        search_input.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId)
    }
    .ok()?;
    if unsafe { value_pat.SetValue(&BSTR::from(query)).is_err() } {
        return None;
    }

    let walker = unsafe { automation.RawViewWalker() }.ok()?;
    let norm_hint = target_hint.map(normalize_title_for_match);
    let max_timeout = Duration::from_millis(search_timeout_ms.clamp(300, 3000));
    let poll_started = Instant::now();
    let mut empty_since: Option<Instant> = None;

    loop {
        if cancel_check() {
            trace.tier2_poll_ms = poll_started.elapsed().as_millis();
            return None;
        }
        trace.tier2_poll_iters += 1;

        let items = collect_palette_list_items_cached(
            automation,
            &dialog,
            &list_item_cond,
            &hyperlink_cond,
            &name_cache,
            &hyperlink_cache,
        );
        let cur_fp = build_list_fingerprint(&items);
        let list_changed = cur_fp != initial_fp;

        let mut best_rank = PaletteMatchRank::None;
        let mut best_el: Option<IUIAutomationElement> = None;

        for (item, item_name, cached_href) in &items {
            if is_show_more_placeholder(item_name) {
                continue;
            }
            let maybe_hint_match = norm_hint
                .as_deref()
                .map(|nh| item_name_could_match_hint(item_name, nh))
                .unwrap_or(false);
            let has_id_candidate = target_id.is_some() && cached_href.is_some();
            if !maybe_hint_match && !has_id_candidate {
                continue;
            }

            let primary_title = if maybe_hint_match {
                extract_first_text_child(&walker, item)
            } else {
                None
            };

            let rank = score_palette_candidate(
                target_id,
                target_hint,
                cached_href.as_deref(),
                primary_title.as_deref(),
                item_name,
            );
            if rank > best_rank {
                best_rank = rank;
                best_el = Some(item.clone());
                if rank == PaletteMatchRank::ExactId {
                    break;
                }
            }
        }

        let should_click = match best_rank {
            PaletteMatchRank::ExactId | PaletteMatchRank::ExactTitle => true,
            PaletteMatchRank::TitlePrefix | PaletteMatchRank::TitleContains => {
                list_changed || poll_started.elapsed() >= Duration::from_millis(500)
            }
            PaletteMatchRank::None => false,
        };

        if should_click {
            if let Some(el) = best_el {
                if invoke_or_select_palette_item(&el) {
                    trace.tier2_poll_ms = poll_started.elapsed().as_millis();
                    return Some(JumpOutcome::Tier2SearchPalette {
                        hwnd: hwnd.0 as isize,
                        elapsed_ms: started.elapsed().as_millis(),
                    });
                }
            }
        }

        if items.is_empty() && poll_started.elapsed() >= Duration::from_millis(450) {
            let since = *empty_since.get_or_insert_with(Instant::now);
            if since.elapsed() >= Duration::from_millis(250) {
                trace.tier2_poll_ms = poll_started.elapsed().as_millis();
                return None;
            }
        } else {
            empty_since = None;
        }

        if poll_started.elapsed() >= max_timeout {
            trace.tier2_poll_ms = poll_started.elapsed().as_millis();
            return None;
        }
        thread::sleep(Duration::from_millis(25));
    }
}

/// Executes the full two-tier keyboardless UIAutomation jump synchronously:
/// - Tier 1: Direct sidebar hyperlink invoke by `/c/<conversation_id>` (exact) or title fallback.
/// - Tier 2: Top-bar "搜索对话" / "Search Conversations" command palette + `ValuePattern::SetValue`
///   + 25ms result polling (bounded by `search_timeout_ms.clamp(300, 3000)`).
/// - Fallback: Focuses the best Antigravity window without blindly clicking unrelated items.
pub fn execute_jump_sync(
    target: &JumpTarget,
    search_timeout_ms: u64,
    cancel_check: &dyn Fn() -> bool,
) -> JumpOutcome {
    execute_jump_sync_with_report(target, search_timeout_ms, cancel_check).outcome
}

pub fn execute_jump_sync_with_report(
    target: &JumpTarget,
    search_timeout_ms: u64,
    cancel_check: &dyn Fn() -> bool,
) -> JumpReport {
    let mut trace = JumpTrace::default();
    let windows = list_antigravity_windows();
    if windows.is_empty() {
        return JumpReport {
            outcome: JumpOutcome::WindowNotFound,
            trace,
        };
    }

    let target_id = target
        .conversation_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let target_hint = target
        .conversation_hint
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());

    let best_hwnd = select_antigravity_window(&windows, target_hint).hwnd;

    if target_id.is_none() && target_hint.is_none() {
        let _ = bring_window_to_foreground(best_hwnd);
        return JumpReport {
            outcome: JumpOutcome::FocusedOnly {
                hwnd: best_hwnd.0 as isize,
            },
            trace,
        };
    }

    let Ok(_com) = ComGuard::init_mta() else {
        let _ = bring_window_to_foreground(best_hwnd);
        return JumpReport {
            outcome: JumpOutcome::FocusedOnly {
                hwnd: best_hwnd.0 as isize,
            },
            trace,
        };
    };

    // Keep all COM interface pointers inside this inner scope so they drop before CoUninitialize.
    let outcome = execute_jump_with_com(
        &windows,
        best_hwnd,
        target_id,
        target_hint,
        search_timeout_ms,
        cancel_check,
        &mut trace,
    );
    JumpReport { outcome, trace }
}

fn execute_jump_with_com(
    windows: &[WindowCandidate],
    best_hwnd: HWND,
    target_id: Option<&str>,
    target_hint: Option<&str>,
    search_timeout_ms: u64,
    cancel_check: &dyn Fn() -> bool,
    trace: &mut JumpTrace,
) -> JumpOutcome {
    let Ok(automation) =
        (unsafe { CoCreateInstance::<_, IUIAutomation>(&CUIAutomation, None, CLSCTX_INPROC_SERVER) })
    else {
        let _ = bring_window_to_foreground(best_hwnd);
        return JumpOutcome::FocusedOnly {
            hwnd: best_hwnd.0 as isize,
        };
    };

    let outcome = perform_jump_tiers(
        &automation,
        windows,
        best_hwnd,
        target_id,
        target_hint,
        search_timeout_ms,
        cancel_check,
        trace,
    );

    if let Some(jumped_hwnd) = outcome.jumped_hwnd() {
        if !cancel_check() {
            let prev_title = windows
                .iter()
                .find(|w| w.hwnd == jumped_hwnd)
                .map(|w| w.title.as_str())
                .unwrap_or("");
            ensure_conversation_scrolled_to_bottom(
                &automation,
                jumped_hwnd,
                prev_title,
                target_hint,
                cancel_check,
                trace,
            );
        }
    }

    outcome
}

#[allow(clippy::too_many_arguments)]
fn perform_jump_tiers(
    automation: &IUIAutomation,
    windows: &[WindowCandidate],
    best_hwnd: HWND,
    target_id: Option<&str>,
    target_hint: Option<&str>,
    search_timeout_ms: u64,
    cancel_check: &dyn Fn() -> bool,
    trace: &mut JumpTrace,
) -> JumpOutcome {
    let started = Instant::now();

    let t1 = Instant::now();
    let mut tier1 = try_invoke_sidebar_fast(
        automation,
        windows,
        target_id,
        target_hint,
        started,
        cancel_check,
    );
    trace.tier1_ms = t1.elapsed().as_millis();
    if let Some(outcome) = tier1.outcome {
        return outcome;
    }

    if cancel_check() {
        return JumpOutcome::FocusedOnly {
            hwnd: best_hwnd.0 as isize,
        };
    }

    // Chromium/Electron lazily builds its accessibility tree on the first UIA query,
    // which can return 0 hyperlinks on a freshly launched Antigravity window.
    if tier1.total_hyperlinks_seen == 0 {
        let t_warm = Instant::now();
        let probe = wait_for_uia_tree_ready(automation, windows, best_hwnd, cancel_check);
        trace.cold_start_wait_ms = t_warm.elapsed().as_millis();
        if !cancel_check() && should_retry_tier1_after_probe(probe) {
            trace.cold_start_retried = true;
            let t1_retry = Instant::now();
            tier1 = try_invoke_sidebar_fast(
                automation,
                windows,
                target_id,
                target_hint,
                started,
                cancel_check,
            );
            trace.tier1_ms += t1_retry.elapsed().as_millis();
            if let Some(outcome) = tier1.outcome {
                return outcome;
            }
        }
    }

    if cancel_check() {
        return JumpOutcome::FocusedOnly {
            hwnd: best_hwnd.0 as isize,
        };
    }

    // Tier-1.5: temporarily expand collapsed sidebar project groups, invoke exact match,
    // and immediately collapse back via RAII guard — avoids popping up the search palette
    // for conversations belonging to collapsed project groups.
    let t15 = Instant::now();
    if let Some(outcome) = try_invoke_via_collapsed_sidebar_groups(
        automation,
        &tier1.anchors,
        best_hwnd,
        target_id,
        target_hint,
        started,
        cancel_check,
        trace,
    ) {
        trace.tier15_ms = t15.elapsed().as_millis();
        return outcome;
    }
    trace.tier15_ms = t15.elapsed().as_millis();

    if cancel_check() {
        return JumpOutcome::FocusedOnly {
            hwnd: best_hwnd.0 as isize,
        };
    }

    // Tier-1.8: if the left sidebar is collapsed, temporarily expand it via RAII, click exact
    // `/c/<id>` (or collapsed group / title fallback), and restore it to collapsed before Tier-2.
    let t18 = Instant::now();
    if let Some(outcome) = try_invoke_via_collapsed_left_sidebar(
        automation,
        windows,
        best_hwnd,
        target_id,
        target_hint,
        started,
        cancel_check,
        trace,
    ) {
        trace.tier18_ms = t18.elapsed().as_millis();
        return outcome;
    }
    trace.tier18_ms = t18.elapsed().as_millis();

    if cancel_check() {
        return JumpOutcome::FocusedOnly {
            hwnd: best_hwnd.0 as isize,
        };
    }

    if let Some(query) = target_hint.and_then(prepare_palette_query) {
        if let Some(outcome) = try_invoke_via_search_palette(
            automation,
            best_hwnd,
            target_id,
            target_hint,
            &query,
            search_timeout_ms,
            started,
            cancel_check,
            trace,
        ) {
            return outcome;
        }
    } else {
        let _ = bring_window_to_foreground(best_hwnd);
    }

    JumpOutcome::FocusedOnly {
        hwnd: best_hwnd.0 as isize,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn href_matches_exact_conversation_id_variants() {
        let uuid = "11111111-2222-3333-4444-555555555555";

        // Standard localhost Antigravity route
        assert!(href_matches_conversation_id(
            &format!("http://127.0.0.1:54321/c/{uuid}"),
            uuid
        ));
        // Trailing slash
        assert!(href_matches_conversation_id(
            &format!("http://127.0.0.1:54321/c/{uuid}/"),
            uuid
        ));
        // Query string and hash fragment
        assert!(href_matches_conversation_id(
            &format!("http://127.0.0.1:54321/c/{uuid}?tab=diff&view=1#bottom"),
            uuid
        ));
        assert!(href_matches_conversation_id(
            &format!("http://127.0.0.1:54321/c/{uuid}/?foo=bar"),
            uuid
        ));
        assert!(href_matches_conversation_id(
            &format!("http://127.0.0.1:54321/c/{uuid}#sec?ignored=1"),
            uuid
        ));
        // Relative path and base-prefixed path
        assert!(href_matches_conversation_id(&format!("/c/{uuid}"), uuid));
        assert!(href_matches_conversation_id(
            &format!("http://127.0.0.1:54321/app/c/{uuid}"),
            uuid
        ));
        // Case-insensitive UUID & surrounding whitespace
        assert!(href_matches_conversation_id(
            &format!("  http://127.0.0.1:54321/c/{}  ", uuid.to_uppercase()),
            &format!(" {uuid} ")
        ));
    }

    #[test]
    fn href_rejects_prefix_substring_and_wrong_routes() {
        let uuid = "11111111-2222-3333-4444-555555555555";

        // Short prefix must never match longer UUID
        assert!(!href_matches_conversation_id(
            &format!("http://127.0.0.1:54321/c/{uuid}"),
            "11111111"
        ));
        // Longer ID must never match shorter segment
        assert!(!href_matches_conversation_id(
            "http://127.0.0.1:54321/c/11111111",
            uuid
        ));
        // Extra trailing path segment
        assert!(!href_matches_conversation_id(
            &format!("http://127.0.0.1:54321/c/{uuid}/files"),
            uuid
        ));
        // Wrong parent segment (/chat/ or /ac/)
        assert!(!href_matches_conversation_id(
            &format!("http://127.0.0.1:54321/chat/{uuid}"),
            uuid
        ));
        assert!(!href_matches_conversation_id(
            &format!("http://127.0.0.1:54321/ac/{uuid}"),
            uuid
        ));
        // /c/<id> smuggled inside query string or hash
        assert!(!href_matches_conversation_id(
            &format!("http://127.0.0.1:54321/other?next=/c/{uuid}"),
            uuid
        ));
        assert!(!href_matches_conversation_id(
            &format!("http://127.0.0.1:54321#/c/{uuid}"),
            uuid
        ));
        // Malformed double slash or empty inputs
        assert!(!href_matches_conversation_id(
            &format!("http://127.0.0.1:54321/c//{uuid}"),
            uuid
        ));
        assert!(!href_matches_conversation_id("http://127.0.0.1:54321/c/", ""));
        assert!(!href_matches_conversation_id("", uuid));
        assert!(!href_matches_conversation_id(
            &format!("http://127.0.0.1:54321/c/{uuid}"),
            "   "
        ));
        assert!(!href_matches_conversation_id(
            &format!("http://127.0.0.1:54321/c/{uuid}"),
            "c/other"
        ));
    }

    #[test]
    fn title_matching_normalizes_whitespace_case_and_rejects_partial() {
        assert!(title_matches_hint("反重力通知栏优化", "反重力通知栏优化"));
        assert!(title_matches_hint(
            "  Fix   Auth\tToken\nRefresh  ",
            "fix auth token refresh"
        ));
        assert!(title_matches_hint("PATS\r\nUIA Jump", "pats uia jump"));

        // Exact normalized match only: no prefix/substring false positives
        assert!(!title_matches_hint("反重力通知栏优化 2", "反重力通知栏优化"));
        assert!(!title_matches_hint("反重力通知栏", "反重力通知栏优化"));
        assert!(!title_matches_hint("", "反重力通知栏"));
        assert!(!title_matches_hint("反重力通知栏", "   \n\t "));
    }

    #[test]
    fn classify_sidebar_node_prioritizes_id_and_blocks_conflicting_same_title() {
        // Non agy-button hyperlinks are ignored
        assert_eq!(
            classify_sidebar_node(
                "external-link",
                Some("http://127.0.0.1:9999/c/conv-1"),
                "Same Title",
                Some("conv-1"),
                Some("Same Title"),
            ),
            SidebarMatch::None
        );

        // Exact ID match wins
        assert_eq!(
            classify_sidebar_node(
                "agy-button sidebar-item",
                Some("http://127.0.0.1:9999/c/conv-1"),
                "Different Display Name",
                Some("conv-1"),
                Some("Same Title"),
            ),
            SidebarMatch::Id
        );

        // Conflicting /c/<other_id> with identical title must NOT fall back to title match
        assert_eq!(
            classify_sidebar_node(
                "flex agy-button",
                Some("http://127.0.0.1:9999/c/conv-old"),
                "Same Title",
                Some("conv-new"),
                Some("Same Title"),
            ),
            SidebarMatch::None
        );

        // Without conversation_id, normalized title fallback matches
        assert_eq!(
            classify_sidebar_node(
                "agy-button",
                Some("http://127.0.0.1:9999/c/conv-any"),
                "  Same   Title ",
                None,
                Some("same title"),
            ),
            SidebarMatch::Title
        );

        // With conversation_id, if node exposes no /c/<id> href, title fallback is still allowed
        assert_eq!(
            classify_sidebar_node(
                "agy-button",
                None,
                "Same Title",
                Some("conv-new"),
                Some("Same Title"),
            ),
            SidebarMatch::Title
        );
    }

    #[test]
    fn search_button_matcher_supports_zh_and_en_and_rejects_webview_buttons() {
        assert!(is_search_conversations_button_name("搜索对话"));
        assert!(is_search_conversations_button_name("  搜索对话  "));
        assert!(is_search_conversations_button_name("Search Conversations"));
        assert!(is_search_conversations_button_name("search   conversations"));
        assert!(is_search_conversations_button_name(
            "Search Conversations (Ctrl+K)"
        ));
        assert!(is_search_conversations_button_name("搜索对话 (Ctrl+K)"));

        // Must reject embedded WebView search buttons
        assert!(!is_search_conversations_button_name("搜索跳转… Ctrl+K"));
        assert!(!is_search_conversations_button_name(
            "🔍 搜索组件、模板、规则…"
        ));
        assert!(!is_search_conversations_button_name("排序和筛选对话"));
        assert!(!is_search_conversations_button_name("Search"));
    }

    #[test]
    fn palette_candidate_scoring_avoids_snippet_false_positives_and_pagination() {
        // Exact primary title match wins
        assert_eq!(
            score_palette_candidate(
                None,
                Some("自动刷新间隔参数调整"),
                None,
                Some("自动刷新间隔参数调整"),
                "自动刷新间隔参数调整 workspace-alpha 1d",
            ),
            PaletteMatchRank::ExactTitle
        );

        // Message snippet mentioning the target title in a DIFFERENT conversation must NOT match
        assert_eq!(
            score_palette_candidate(
                None,
                Some("自动刷新间隔参数调整"),
                None,
                Some("排查定时器触发逻辑"),
                "排查定时器触发逻辑 workspace-alpha - [自动刷新间隔参数调整](conversation://abc) 6d",
            ),
            PaletteMatchRank::None
        );

        // Pagination row must never match
        assert_eq!(
            score_palette_candidate(
                None,
                Some("再显示"),
                None,
                Some("再显示 224 项…"),
                "再显示 224 项…",
            ),
            PaletteMatchRank::None
        );
        assert_eq!(
            score_palette_candidate(
                None,
                Some("Show 10 more"),
                None,
                Some("Show 10 more…"),
                "Show 10 more…",
            ),
            PaletteMatchRank::None
        );

        // Ellipsis-truncated hint matches full title as TitlePrefix
        assert_eq!(
            score_palette_candidate(
                None,
                Some("Notification Layout Refac..."),
                None,
                Some("Notification Layout Refactoring"),
                "Notification Layout Refactoring workspace-alpha 20m",
            ),
            PaletteMatchRank::TitlePrefix
        );

        // Exact /c/<id> outranks title, and conflicting /c/<id> blocks match
        assert_eq!(
            score_palette_candidate(
                Some("conv-42"),
                Some("Some Title"),
                Some("http://127.0.0.1:54321/c/conv-42"),
                Some("Renamed Title"),
                "Renamed Title proj now",
            ),
            PaletteMatchRank::ExactId
        );
        assert_eq!(
            score_palette_candidate(
                Some("conv-42"),
                Some("Same Title"),
                Some("http://127.0.0.1:54321/c/conv-99"),
                Some("Same Title"),
                "Same Title proj now",
            ),
            PaletteMatchRank::None
        );
    }

    #[test]
    fn prepare_palette_query_strips_ellipsis_and_caps_length() {
        assert_eq!(
            prepare_palette_query("Notification Layout Refac..."),
            Some("Notification Layout Refac".to_string())
        );
        assert_eq!(
            prepare_palette_query("自动刷新间隔参数调整…"),
            Some("自动刷新间隔参数调整".to_string())
        );
        assert_eq!(prepare_palette_query("   \t\n  "), None);
    }

    #[test]
    fn item_name_prefilter_skips_unrelated_rows_without_dropping_matches() {
        assert!(item_name_could_match_hint(
            "Faster Input Methods For Project Primitive-Antigravity-Toast-Service 15m",
            "faster input methods for project"
        ));
        assert!(item_name_could_match_hint(
            "Notification Layout Refactoring workspace-alpha 20m",
            "notification layout refac..."
        ));
        assert!(!item_name_could_match_hint(
            "Debugging Build Cache Issues workspace-alpha 17h",
            "faster input methods for project"
        ));
        assert!(!item_name_could_match_hint(
            "再显示 224 项…",
            "再显示"
        ));
    }

    #[test]
    fn sidebar_group_toggle_filters_out_agy_button_menus() {
        assert!(is_sidebar_group_toggle(
            "flex items-center select-none cursor-pointer w-full bg-sidebar",
            "workspace-alpha"
        ));
        assert!(is_sidebar_group_toggle(
            "flex min-w-0 items-center border-none bg-transparent",
            "项目"
        ));
        assert!(!is_sidebar_group_toggle(
            "agy-button agy-button-icon inline-flex items-center",
            "项目选项"
        ));
        assert!(!is_sidebar_group_toggle(
            "agy-button agy-button-icon-sm inline-flex items-center",
            "创建新项目"
        ));
        assert!(!is_sidebar_group_toggle("bg-sidebar", "   "));

        assert!(is_project_anchor_href(
            "http://127.0.0.1:54321/?project=22222222-3333-4444-5555-666666666666"
        ));
        assert!(!is_project_anchor_href(
            "http://127.0.0.1:54321/c/11111111-2222-3333-4444-555555555555"
        ));
    }

    #[test]
    fn cold_start_probe_only_retries_tier1_when_hyperlinks_appear() {
        assert!(should_retry_tier1_after_probe(UiaTreeProbe::HasHyperlinks));
        assert!(!should_retry_tier1_after_probe(
            UiaTreeProbe::HasSearchButtonOnly
        ));
        assert!(!should_retry_tier1_after_probe(UiaTreeProbe::NotReady));
    }

    #[test]
    fn left_sidebar_toggle_name_excludes_right_sidebar_and_other_controls() {
        assert!(is_left_sidebar_toggle_name("显示/隐藏边栏"));
        assert!(is_left_sidebar_toggle_name("Toggle Sidebar"));
        assert!(is_left_sidebar_toggle_name("Toggle Sidebar (Ctrl+B)"));
        assert!(is_left_sidebar_toggle_name("Show/Hide Sidebar"));

        assert!(!is_left_sidebar_toggle_name("显示/隐藏侧边栏"));
        assert!(!is_left_sidebar_toggle_name("显示/隐藏概览面板"));
        assert!(!is_left_sidebar_toggle_name("自定义边栏"));
        assert!(!is_left_sidebar_toggle_name("搜索对话"));
    }

    #[test]
    fn scroll_to_bottom_button_excludes_top_button_and_hidden_states() {
        let bottom_vis = "agy-button agy-button-custom bg-muted border border-border agy-scroll-bottom absolute left-1/2 h-8 w-8 rounded-full z-20 bottom-4 opacity-100 pointer-events-auto shadow-lg";
        let top_vis = "agy-button agy-button-custom bg-muted border border-border agy-scroll-bottom absolute left-1/2 h-8 w-8 rounded-full z-20 top-4 opacity-100 pointer-events-auto shadow-lg";
        let bottom_hidden = "agy-button agy-button-custom agy-scroll-bottom bottom-4 opacity-0 pointer-events-none shadow-none";
        let top_hidden = "agy-button agy-button-custom agy-scroll-bottom top-4 opacity-0 pointer-events-none shadow-none";

        assert!(is_scroll_to_bottom_button(bottom_vis, "滚动到底部"));
        assert!(is_scroll_to_bottom_button(bottom_vis, "Scroll to bottom"));
        assert!(!is_scroll_to_bottom_button(top_vis, "滚动到顶部"));
        assert!(!is_scroll_to_bottom_button(bottom_hidden, "滚动到底部"));
        assert!(!is_scroll_to_bottom_button(top_hidden, "滚动到顶部"));
    }

    #[test]
    fn scroll_percent_above_bottom_handles_chromium_overshoot_and_nan() {
        assert!(is_scroll_percent_above_bottom(true, 0.0));
        assert!(is_scroll_percent_above_bottom(true, 46.8));
        assert!(is_scroll_percent_above_bottom(true, 98.4));

        assert!(!is_scroll_percent_above_bottom(false, 50.0));
        assert!(!is_scroll_percent_above_bottom(true, -1.0));
        assert!(!is_scroll_percent_above_bottom(true, 99.0));
        assert!(!is_scroll_percent_above_bottom(true, 100.0));
        assert!(!is_scroll_percent_above_bottom(true, 114.29));
        assert!(!is_scroll_percent_above_bottom(true, 133.1));
        assert!(!is_scroll_percent_above_bottom(true, f64::NAN));
    }

    #[test]
    fn window_title_matches_hint_across_truncation_and_project_suffix() {
        assert!(window_title_already_matches_hint(
            "Split Screen Text Alignme...",
            Some("Split Screen Text Alignment Issue")
        ));
        assert!(window_title_already_matches_hint(
            "UI贴边功能实现 - agy-notif-bar ...",
            Some("UI贴边功能实现")
        ));
        assert!(!window_title_already_matches_hint(
            "UI贴边功能实现 - agy-notif-bar ...",
            Some("Split Screen Text Alignment Issue")
        ));
    }
}
