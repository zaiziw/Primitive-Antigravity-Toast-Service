use crate::model::{
    classify_notification, parse_toast_xml, save_history, HistoryStore, ManualUnreadInput,
    NotifItem, NotifKind,
};
use crate::transcript::{AnnotationUnreadScanner, TranscriptResolver};
use rusqlite::types::ValueRef;
use rusqlite::{Connection, OpenFlags};
use std::collections::{HashMap, HashSet};
use std::fs::{self, OpenOptions};
use std::io::Read;
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, SystemTime};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{HWND, LPARAM, WAIT_OBJECT_0, WPARAM};
use windows::Win32::Storage::FileSystem::{
    FindCloseChangeNotification, FindFirstChangeNotificationW, FindNextChangeNotification,
    FILE_NOTIFY_CHANGE_FILE_NAME, FILE_NOTIFY_CHANGE_LAST_WRITE, FILE_NOTIFY_CHANGE_SIZE,
};
use windows::Win32::System::Threading::WaitForSingleObject;
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

pub const WM_APP_NOTIFS_UPDATED: u32 = 0x8001; // WM_APP + 1

const FS_COALESCE_MS: u64 = 15;
const WATCH_POLL_MS: u32 = 150;
const FRESH_LIVE_WINDOW_SECS: i64 = 15;
const ANN_DEBOUNCE_MS: u64 = 40;
const ANN_POLL_MS: u32 = 2_000;
const ANN_BACKFILL_WINDOW_SECS: i64 = 60;
const ANN_MAX_BACKFILL_RETRIES: u8 = 6;
const FILE_SHARE_READ_WRITE_DELETE: u32 = 0x7;

pub struct SharedState {
    pub history: HistoryStore,
    pub silent_keys: HashSet<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct FileStamp {
    len: u64,
    mtime: Option<SystemTime>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ShmStamp {
    hdr: [u8; 48],
    consistent: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct DbStamp {
    db: FileStamp,
    wal: Option<FileStamp>,
    shm: Option<ShmStamp>,
}

pub fn wpn_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("Microsoft").join("Windows").join("Notifications")
}

fn snapshot_dir() -> PathBuf {
    std::env::temp_dir().join("agy-notif-bar-snap")
}

fn file_stamp(path: &Path) -> Option<FileStamp> {
    let meta = fs::metadata(path).ok()?;
    Some(FileStamp {
        len: meta.len(),
        mtime: meta.modified().ok(),
    })
}

fn read_shm_stamp(path: &Path) -> Option<ShmStamp> {
    let mut file = OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ_WRITE_DELETE)
        .open(path)
        .ok()?;
    let mut buf = [0u8; 96];
    let mut read_total = 0usize;
    while read_total < buf.len() {
        match file.read(&mut buf[read_total..]) {
            Ok(0) => return None,
            Ok(n) => read_total += n,
            Err(_) => return None,
        }
    }
    let mut hdr = [0u8; 48];
    hdr.copy_from_slice(&buf[0..48]);
    let consistent = buf[0..48] == buf[48..96];
    Some(ShmStamp { hdr, consistent })
}

fn current_db_stamp(dir: &Path) -> Option<DbStamp> {
    let db = file_stamp(&dir.join("wpndatabase.db"))?;
    let wal = file_stamp(&dir.join("wpndatabase.db-wal"));
    let shm = read_shm_stamp(&dir.join("wpndatabase.db-shm"));
    Some(DbStamp { db, wal, shm })
}

fn save_shared_history(shared: &Arc<Mutex<SharedState>>) {
    let snapshot = {
        let Ok(guard) = shared.lock() else {
            return;
        };
        guard.history.clone()
    };
    save_history(&snapshot);
}

fn enrich_item(resolver: &mut TranscriptResolver, item: &mut NotifItem, check_read: bool) {
    if item.conversation_id.is_none() {
        match item.kind {
            NotifKind::Approval => {
                if let Some(m) =
                    resolver.resolve_approval_match(&item.body, item.arrival_unix_secs)
                {
                    item.apply_conversation_info(Some(m.conversation_id), Some(m.hint));
                }
            }
            NotifKind::Question => {
                if let Some(m) =
                    resolver.resolve_question_match(&item.body, item.arrival_unix_secs)
                {
                    item.apply_conversation_info(Some(m.conversation_id), Some(m.hint));
                }
            }
            NotifKind::Finished => {
                if let Some(title) = item.conversation_hint.as_deref() {
                    if let Some(cid) =
                        resolver.resolve_finished_conversation_id(title, item.arrival_unix_secs)
                    {
                        item.conversation_id = Some(cid);
                    }
                }
            }
            NotifKind::Other if item.is_antigravity() => {
                if let Some(m) = resolver.resolve_other_match(&item.body, item.arrival_unix_secs) {
                    item.apply_conversation_info(Some(m.conversation_id), Some(m.hint));
                }
            }
            NotifKind::ManualUnread | NotifKind::Other => {}
        }
    }
    if check_read {
        if let Some(cid) = item.conversation_id.as_deref() {
            if let Some(meta) = resolver.read_annotation_meta(cid) {
                if !meta.marked_as_unread
                    && meta
                        .last_user_view_secs
                        .is_some_and(|v| v >= item.arrival_unix_secs)
                {
                    item.read = true;
                }
            }
        }
    }
}

fn snapshot_and_query_raw(dir: &Path) -> Result<Vec<NotifItem>, String> {
    let snap = snapshot_dir();
    fs::create_dir_all(&snap).map_err(|e| format!("create snap dir failed: {e}"))?;

    let src_db = dir.join("wpndatabase.db");
    let src_wal = dir.join("wpndatabase.db-wal");
    let src_shm = dir.join("wpndatabase.db-shm");

    let dst_db = snap.join("wpndatabase.db");
    let dst_wal = snap.join("wpndatabase.db-wal");
    let dst_shm = snap.join("wpndatabase.db-shm");

    fs::copy(&src_db, &dst_db).map_err(|e| format!("copy wpndatabase.db failed: {e}"))?;

    if src_wal.exists() {
        fs::copy(&src_wal, &dst_wal).map_err(|e| format!("copy wpndatabase.db-wal failed: {e}"))?;
    } else if dst_wal.exists() {
        let _ = fs::remove_file(&dst_wal);
    }

    if src_shm.exists() {
        fs::copy(&src_shm, &dst_shm).map_err(|e| format!("copy wpndatabase.db-shm failed: {e}"))?;
    } else if dst_shm.exists() {
        let _ = fs::remove_file(&dst_shm);
    }

    let conn = Connection::open_with_flags(&dst_db, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(|e| format!("open sqlite failed: {e}"))?;

    let mut stmt = conn
        .prepare(
            "SELECT n.Id, coalesce(h.PrimaryId, ''), coalesce(n.Tag, ''), n.ArrivalTime, n.Payload \
             FROM Notification n \
             LEFT JOIN NotificationHandler h ON n.HandlerId = h.RecordId \
             WHERE n.Type = 'toast' AND n.Payload IS NOT NULL \
               AND lower(coalesce(h.PrimaryId, '')) LIKE '%antigravity%' \
             ORDER BY n.ArrivalTime DESC \
             LIMIT 100",
        )
        .map_err(|e| format!("prepare query failed: {e}"))?;

    let rows = stmt
        .query_map([], |row| {
            let id: i64 = row.get(0)?;
            let app_id: String = row.get(1)?;
            let tag: String = row.get(2)?;
            let arrival: i64 = row.get(3)?;
            let payload = match row.get_ref(4)? {
                ValueRef::Blob(bytes) => String::from_utf8_lossy(bytes).into_owned(),
                ValueRef::Text(bytes) => String::from_utf8_lossy(bytes).into_owned(),
                _ => String::new(),
            };
            Ok((id, app_id, tag, arrival, payload))
        })
        .map_err(|e| format!("query failed: {e}"))?;

    let mut items = Vec::new();
    for row in rows.flatten() {
        let (id, app_id, tag, arrival, payload) = row;
        if payload.is_empty() {
            continue;
        }
        let texts = parse_toast_xml(&payload);
        if texts.is_empty() {
            continue;
        }
        let item = classify_notification(&app_id, texts, id, &tag, arrival);
        if !item.is_antigravity() {
            continue;
        }
        items.push(item);
    }

    Ok(items)
}

fn fetch_raw_notifications() -> Result<Vec<NotifItem>, String> {
    let dir = wpn_dir();
    let mut last_err = String::new();
    for attempt in 0..3 {
        match snapshot_and_query_raw(&dir) {
            Ok(items) => return Ok(items),
            Err(e) => {
                last_err = e;
                if attempt < 2 {
                    thread::sleep(Duration::from_millis(25));
                }
            }
        }
    }
    Err(last_err)
}

pub fn fetch_notifications() -> Result<Vec<NotifItem>, String> {
    let mut items = fetch_raw_notifications()?;
    let mut resolver = TranscriptResolver::new();
    for item in &mut items {
        enrich_item(&mut resolver, item, true);
    }
    Ok(items)
}

fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn spawn_watcher(
    hwnd_raw: isize,
    shared: Arc<Mutex<SharedState>>,
    force_refresh: Arc<AtomicBool>,
    stop_flag: Arc<AtomicBool>,
) {
    thread::spawn(move || {
        let dir = wpn_dir();
        let mut last_stamp: Option<DbStamp> = None;

        let sync_once = |last_stamp: &mut Option<DbStamp>, force: bool, is_initial: bool| -> bool {
            let mut stamp_before = current_db_stamp(&dir);
            if matches!(
                stamp_before.as_ref().and_then(|s| s.shm.as_ref()),
                Some(shm) if !shm.consistent
            ) {
                thread::sleep(Duration::from_millis(FS_COALESCE_MS));
                stamp_before = current_db_stamp(&dir);
            }
            if !force && stamp_before.is_some() && *last_stamp == stamp_before {
                return false;
            }
            let Ok(raw_items) = fetch_raw_notifications() else {
                return false;
            };
            let stamp_after = current_db_stamp(&dir);
            let need_recheck = stamp_before.is_some() && stamp_after != stamp_before;
            if !need_recheck {
                *last_stamp = stamp_before;
            }

            let known_keys: HashSet<String> = {
                let Ok(guard) = shared.lock() else {
                    return need_recheck;
                };
                guard
                    .history
                    .items
                    .iter()
                    .map(|i| i.key.clone())
                    .chain(guard.history.dismissed_keys.iter().cloned())
                    .collect()
            };

            let mut new_items: Vec<NotifItem> = raw_items
                .into_iter()
                .filter(|item| !known_keys.contains(&item.key))
                .collect();

            if new_items.is_empty() {
                if force {
                    unsafe {
                        let _ = PostMessageW(
                            HWND(hwnd_raw as *mut _),
                            WM_APP_NOTIFS_UPDATED,
                            WPARAM(0),
                            LPARAM(0),
                        );
                    }
                }
                return need_recheck;
            }

            let now_secs = chrono::Utc::now().timestamp();
            let mut resolver = TranscriptResolver::new();
            let mut deferred_finished_keys: Vec<(String, String, i64)> = Vec::new();

            for item in &mut new_items {
                let is_fresh_live = !is_initial
                    && item.arrival_unix_secs > 0
                    && (now_secs - item.arrival_unix_secs) <= FRESH_LIVE_WINDOW_SECS;
                if is_fresh_live && item.kind == NotifKind::Finished {
                    if let Some(title) = item.conversation_hint.clone() {
                        deferred_finished_keys.push((
                            item.key.clone(),
                            title,
                            item.arrival_unix_secs,
                        ));
                    }
                } else if is_fresh_live
                    && matches!(
                        item.kind,
                        NotifKind::Approval | NotifKind::Question | NotifKind::Other
                    )
                {
                    enrich_item(&mut resolver, item, false);
                } else {
                    enrich_item(&mut resolver, item, true);
                }
            }

            let changed = {
                if let Ok(mut guard) = shared.lock() {
                    guard.history.merge_fetched(new_items)
                } else {
                    false
                }
            };

            if changed || force {
                unsafe {
                    let _ = PostMessageW(
                        HWND(hwnd_raw as *mut _),
                        WM_APP_NOTIFS_UPDATED,
                        WPARAM(if changed { 1 } else { 0 }),
                        LPARAM(0),
                    );
                }
            }
            if changed {
                save_shared_history(&shared);
            }

            // Phase 2: immediate post-notify backfill for freshly arrived Finished toasts.
            if !deferred_finished_keys.is_empty() {
                let mut backfilled: Vec<(String, String)> = Vec::new();
                let mut ann_states: HashMap<String, (Option<i64>, bool)> = HashMap::new();
                for (key, title, arrival) in deferred_finished_keys {
                    if let Some(cid) = resolver.resolve_finished_conversation_id(&title, arrival) {
                        if !ann_states.contains_key(&cid) {
                            if let Some(meta) = resolver.read_annotation_meta(&cid) {
                                ann_states.insert(
                                    cid.clone(),
                                    (meta.last_user_view_secs, meta.marked_as_unread),
                                );
                            }
                        }
                        backfilled.push((key, cid));
                    }
                }
                if !backfilled.is_empty() || !ann_states.is_empty() {
                    let updated = {
                        if let Ok(mut guard) = shared.lock() {
                            let mut c = false;
                            for (key, cid) in backfilled {
                                if guard.history.set_conversation_info(&key, Some(cid), None) {
                                    c = true;
                                }
                            }
                            if guard
                                .history
                                .sync_read_from_annotations(|id| ann_states.get(id).copied())
                            {
                                c = true;
                            }
                            c
                        } else {
                            false
                        }
                    };
                    if updated {
                        unsafe {
                            let _ = PostMessageW(
                                HWND(hwnd_raw as *mut _),
                                WM_APP_NOTIFS_UPDATED,
                                WPARAM(0),
                                LPARAM(0),
                            );
                        }
                        save_shared_history(&shared);
                    }
                }
            }

            need_recheck
        };

        // Initial sync immediately on startup.
        let mut need_recheck = sync_once(&mut last_stamp, true, true);
        if need_recheck && !stop_flag.load(Ordering::Relaxed) {
            thread::sleep(Duration::from_millis(20));
            let _ = sync_once(&mut last_stamp, false, false);
        }

        let dir_wide = to_wide(&dir.to_string_lossy());
        let handle = unsafe {
            FindFirstChangeNotificationW(
                PCWSTR(dir_wide.as_ptr()),
                false,
                FILE_NOTIFY_CHANGE_LAST_WRITE
                    | FILE_NOTIFY_CHANGE_SIZE
                    | FILE_NOTIFY_CHANGE_FILE_NAME,
            )
            .ok()
        };

        while !stop_flag.load(Ordering::Relaxed) {
            let forced = force_refresh.swap(false, Ordering::AcqRel);
            if forced {
                need_recheck = sync_once(&mut last_stamp, true, false);
                if need_recheck {
                    thread::sleep(Duration::from_millis(20));
                }
                continue;
            }

            if let Some(h) = handle {
                let res = unsafe { WaitForSingleObject(h, WATCH_POLL_MS) };
                if stop_flag.load(Ordering::Relaxed) {
                    break;
                }
                if res == WAIT_OBJECT_0 {
                    // Re-arm BEFORE sleeping/syncing so writes during this window are never lost.
                    unsafe {
                        let _ = FindNextChangeNotification(h);
                    }
                    thread::sleep(Duration::from_millis(FS_COALESCE_MS));
                    need_recheck = sync_once(&mut last_stamp, false, false);
                } else {
                    let forced_now = force_refresh.swap(false, Ordering::AcqRel);
                    need_recheck = sync_once(&mut last_stamp, forced_now, false);
                }
            } else {
                thread::sleep(Duration::from_millis(WATCH_POLL_MS as u64));
                if stop_flag.load(Ordering::Relaxed) {
                    break;
                }
                let forced_now = force_refresh.swap(false, Ordering::AcqRel);
                need_recheck = sync_once(&mut last_stamp, forced_now, false);
            }

            if need_recheck && !stop_flag.load(Ordering::Relaxed) {
                thread::sleep(Duration::from_millis(20));
                let _ = sync_once(&mut last_stamp, false, false);
            }
        }

        if let Some(h) = handle {
            unsafe {
                let _ = FindCloseChangeNotification(h);
            }
        }
    });
}

fn sync_annotations_once(
    shared: &Arc<Mutex<SharedState>>,
    unread_scanner: &mut AnnotationUnreadScanner,
    is_initial: bool,
    retry_counts: &mut HashMap<String, u8>,
) -> bool {
    let scan = unread_scanner.scan();

    struct SyncSnap {
        key: String,
        kind: NotifKind,
        body: String,
        conversation_hint: Option<String>,
        conversation_id: Option<String>,
        arrival_unix_secs: i64,
        read: bool,
    }

    let snaps: Vec<SyncSnap> = {
        let Ok(guard) = shared.lock() else {
            return false;
        };
        guard
            .history
            .items
            .iter()
            .filter(|i| i.is_antigravity() && (!i.read || (is_initial && i.conversation_id.is_none())))
            .map(|i| SyncSnap {
                key: i.key.clone(),
                kind: i.kind,
                body: i.body.clone(),
                conversation_hint: i.conversation_hint.clone(),
                conversation_id: i.conversation_id.clone(),
                arrival_unix_secs: i.arrival_unix_secs,
                read: i.read,
            })
            .collect()
    };

    let alive_keys: HashSet<&str> = snaps.iter().map(|s| s.key.as_str()).collect();
    retry_counts.retain(|k, _| alive_keys.contains(k.as_str()));

    let now_secs = chrono::Utc::now().timestamp();
    let mut resolver = TranscriptResolver::new();
    let mut backfilled: Vec<(String, String, Option<String>)> = Vec::new();
    let mut ann_states: HashMap<String, (Option<i64>, bool)> = scan
        .meta_by_id
        .iter()
        .map(|(cid, meta)| (cid.clone(), (meta.last_user_view_secs, meta.marked_as_unread)))
        .collect();

    for snap in snaps {
        let mut conv_id = snap.conversation_id;
        let should_try_backfill = if conv_id.is_none() {
            if is_initial {
                true
            } else if snap.arrival_unix_secs > 0
                && (now_secs - snap.arrival_unix_secs) <= ANN_BACKFILL_WINDOW_SECS
            {
                let count = retry_counts.entry(snap.key.clone()).or_insert(0);
                if *count < ANN_MAX_BACKFILL_RETRIES {
                    *count += 1;
                    true
                } else {
                    false
                }
            } else {
                false
            }
        } else {
            false
        };

        if should_try_backfill {
            match snap.kind {
                NotifKind::Approval => {
                    if let Some(m) =
                        resolver.resolve_approval_match(&snap.body, snap.arrival_unix_secs)
                    {
                        conv_id = Some(m.conversation_id.clone());
                        retry_counts.remove(&snap.key);
                        backfilled.push((snap.key, m.conversation_id, Some(m.hint)));
                    }
                }
                NotifKind::Question => {
                    if let Some(m) =
                        resolver.resolve_question_match(&snap.body, snap.arrival_unix_secs)
                    {
                        conv_id = Some(m.conversation_id.clone());
                        retry_counts.remove(&snap.key);
                        backfilled.push((snap.key, m.conversation_id, Some(m.hint)));
                    }
                }
                NotifKind::Finished => {
                    if let Some(title) = snap.conversation_hint.as_deref() {
                        if let Some(cid) = resolver
                            .resolve_finished_conversation_id(title, snap.arrival_unix_secs)
                        {
                            conv_id = Some(cid.clone());
                            retry_counts.remove(&snap.key);
                            backfilled.push((snap.key, cid, None));
                        }
                    }
                }
                NotifKind::Other => {
                    if let Some(m) =
                        resolver.resolve_other_match(&snap.body, snap.arrival_unix_secs)
                    {
                        conv_id = Some(m.conversation_id.clone());
                        retry_counts.remove(&snap.key);
                        backfilled.push((snap.key, m.conversation_id, Some(m.hint)));
                    }
                }
                NotifKind::ManualUnread => {}
            }
        }

        if !snap.read {
            if let Some(cid) = conv_id {
                if !ann_states.contains_key(&cid) {
                    if let Some(meta) = resolver.read_annotation_meta(&cid) {
                        ann_states.insert(cid, (meta.last_user_view_secs, meta.marked_as_unread));
                    }
                }
            }
        }
    }

    let manual_inputs: Vec<ManualUnreadInput> = scan
        .active_unread
        .into_iter()
        .map(|s| ManualUnreadInput {
            conv_id: s.conv_id,
            title: s.title,
            mtime_secs: s.mtime_secs,
            mtime_filetime: s.mtime_filetime,
            last_user_view_secs: s.last_user_view_secs,
            is_fresh_transition: s.is_fresh_transition,
        })
        .collect();

    let changed = {
        let Ok(mut guard) = shared.lock() else {
            return false;
        };
        let mut c = false;
        for (key, cid, hint) in backfilled {
            if guard.history.set_conversation_info(&key, Some(cid), hint) {
                c = true;
            }
        }
        let manual_res = guard.history.sync_manual_unread(
            &manual_inputs,
            &scan.active_unread_ids,
            is_initial,
            now_secs,
        );
        if !manual_res.silent_keys.is_empty() {
            guard.silent_keys.extend(manual_res.silent_keys);
        }
        if manual_res.changed {
            c = true;
        }
        if guard
            .history
            .sync_read_from_annotations(|id| ann_states.get(id).copied())
        {
            c = true;
        }
        c
    };
    changed
}

pub fn spawn_annotation_watcher(
    hwnd_raw: isize,
    shared: Arc<Mutex<SharedState>>,
    stop_flag: Arc<AtomicBool>,
) {
    thread::spawn(move || {
        let mut retry_counts: HashMap<String, u8> = HashMap::new();
        let mut unread_scanner = AnnotationUnreadScanner::new();

        // Initial one-time backfill + manual-unread silent sync + read sync on startup.
        if sync_annotations_once(&shared, &mut unread_scanner, true, &mut retry_counts) {
            unsafe {
                let _ = PostMessageW(
                    HWND(hwnd_raw as *mut _),
                    WM_APP_NOTIFS_UPDATED,
                    WPARAM(0),
                    LPARAM(0),
                );
            }
            save_shared_history(&shared);
        }

        let dirs = crate::transcript::annotation_dirs();
        let handle = dirs.first().and_then(|dir| {
            let dir_wide = to_wide(&dir.to_string_lossy());
            unsafe {
                FindFirstChangeNotificationW(
                    PCWSTR(dir_wide.as_ptr()),
                    false,
                    FILE_NOTIFY_CHANGE_LAST_WRITE | FILE_NOTIFY_CHANGE_FILE_NAME,
                )
                .ok()
            }
        });

        while !stop_flag.load(Ordering::Relaxed) {
            if let Some(h) = handle {
                let res = unsafe { WaitForSingleObject(h, ANN_POLL_MS) };
                if stop_flag.load(Ordering::Relaxed) {
                    break;
                }
                if res == WAIT_OBJECT_0 {
                    // Re-arm BEFORE sleeping/syncing so rapid annotation updates are never lost.
                    unsafe {
                        let _ = FindNextChangeNotification(h);
                    }
                    thread::sleep(Duration::from_millis(ANN_DEBOUNCE_MS));
                }
                if sync_annotations_once(&shared, &mut unread_scanner, false, &mut retry_counts) {
                    unsafe {
                        let _ = PostMessageW(
                            HWND(hwnd_raw as *mut _),
                            WM_APP_NOTIFS_UPDATED,
                            WPARAM(0),
                            LPARAM(0),
                        );
                    }
                    save_shared_history(&shared);
                }
            } else {
                thread::sleep(Duration::from_millis(ANN_POLL_MS as u64));
                if stop_flag.load(Ordering::Relaxed) {
                    break;
                }
                if sync_annotations_once(&shared, &mut unread_scanner, false, &mut retry_counts) {
                    unsafe {
                        let _ = PostMessageW(
                            HWND(hwnd_raw as *mut _),
                            WM_APP_NOTIFS_UPDATED,
                            WPARAM(0),
                            LPARAM(0),
                        );
                    }
                    save_shared_history(&shared);
                }
            }
        }

        if let Some(h) = handle {
            unsafe {
                let _ = FindCloseChangeNotification(h);
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::UNIX_EPOCH;

    #[test]
    fn read_shm_stamp_detects_header_changes_and_inconsistency() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!("agy-notif-bar-shm-test-{stamp}.db-shm"));

        let mut buf = [0u8; 96];
        buf[0..48].fill(0x11);
        buf[48..96].fill(0x11);
        fs::write(&path, buf).unwrap();
        let s1 = read_shm_stamp(&path).expect("valid consistent shm header");
        assert!(s1.consistent);
        assert_eq!(s1.hdr, [0x11; 48]);

        // In-place change of WAL-index header copy with identical file length
        buf[12] = 0x22; // iChange byte changed in copy 1 only -> inconsistent
        fs::write(&path, buf).unwrap();
        let s2 = read_shm_stamp(&path).expect("inconsistent shm header");
        assert!(!s2.consistent);
        assert_ne!(s1, s2);

        // Both copies updated -> consistent again with new header
        buf[48 + 12] = 0x22;
        fs::write(&path, buf).unwrap();
        let s3 = read_shm_stamp(&path).expect("updated consistent shm header");
        assert!(s3.consistent);
        assert_ne!(s1.hdr, s3.hdr);

        // Truncated file -> None
        fs::write(&path, [0u8; 40]).unwrap();
        assert!(read_shm_stamp(&path).is_none());

        let _ = fs::remove_file(&path);
    }
}
