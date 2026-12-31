use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

const HEAD_MAX_BYTES: usize = 16 * 1024;
const TAIL_MAX_BYTES: usize = 64 * 1024;
const MAX_APPROVAL_CANDIDATES: usize = 8;
const MAX_FINISHED_CANDIDATES_PER_DIR: usize = 32;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AnnotationMeta {
    pub title: Option<String>,
    pub last_user_view_secs: Option<i64>,
    pub archived: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConversationMatch {
    pub conversation_id: String,
    pub hint: String,
}

fn default_agy_roots() -> Vec<PathBuf> {
    let Some(home) = std::env::var_os("USERPROFILE").map(PathBuf::from) else {
        return Vec::new();
    };
    let candidates = [
        home.join(".gemini").join("antigravity"),
        home.join(".gemini").join("antigravity-ide"),
    ];
    candidates.into_iter().filter(|p| p.is_dir()).collect()
}

pub fn annotation_dirs() -> Vec<PathBuf> {
    default_agy_roots()
        .into_iter()
        .map(|r| r.join("annotations"))
        .filter(|p| p.is_dir())
        .collect()
}

fn is_safe_conv_id(conv_id: &str) -> bool {
    !conv_id.is_empty()
        && !conv_id.contains("..")
        && !conv_id.contains('/')
        && !conv_id.contains('\\')
        && !conv_id.contains('\0')
}

fn is_ident_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

fn find_top_level_field(text: &str, field_with_colon: &str) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut pos = 0;
    while let Some(rel) = text[pos..].find(field_with_colon) {
        let idx = pos + rel;
        let boundary_ok = idx == 0 || !is_ident_char(bytes[idx - 1]);
        if boundary_ok {
            return Some(idx + field_with_colon.len());
        }
        pos = idx + field_with_colon.len();
    }
    None
}

fn parse_pbtxt_quoted_string(s: &str) -> Option<String> {
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() && bytes[i].is_ascii_whitespace() {
        i += 1;
    }
    if i >= bytes.len() || bytes[i] != b'"' {
        return None;
    }
    i += 1;
    let mut out: Vec<u8> = Vec::new();
    while i < bytes.len() {
        match bytes[i] {
            b'"' => return Some(String::from_utf8_lossy(&out).into_owned()),
            b'\\' => {
                i += 1;
                if i >= bytes.len() {
                    break;
                }
                match bytes[i] {
                    b'"' => {
                        out.push(b'"');
                        i += 1;
                    }
                    b'\\' => {
                        out.push(b'\\');
                        i += 1;
                    }
                    b'n' => {
                        out.push(b'\n');
                        i += 1;
                    }
                    b'r' => {
                        out.push(b'\r');
                        i += 1;
                    }
                    b't' => {
                        out.push(b'\t');
                        i += 1;
                    }
                    b'\'' => {
                        out.push(b'\'');
                        i += 1;
                    }
                    b'0'..=b'7' => {
                        let mut val: u8 = bytes[i] - b'0';
                        i += 1;
                        for _ in 0..2 {
                            if i < bytes.len() && matches!(bytes[i], b'0'..=b'7') {
                                val = val.wrapping_mul(8).wrapping_add(bytes[i] - b'0');
                                i += 1;
                            } else {
                                break;
                            }
                        }
                        out.push(val);
                    }
                    other => {
                        out.push(other);
                        i += 1;
                    }
                }
            }
            other => {
                out.push(other);
                i += 1;
            }
        }
    }
    None
}

fn parse_pbtxt_i64(s: &str) -> Option<i64> {
    let trimmed = s.trim_start();
    let end = trimmed
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(trimmed.len());
    if end == 0 {
        return None;
    }
    trimmed[..end].parse::<i64>().ok()
}

pub fn parse_annotation_pbtxt(text: &str) -> AnnotationMeta {
    let mut meta = AnnotationMeta::default();

    if let Some(after_title) = find_top_level_field(text, "title:") {
        if let Some(title) = parse_pbtxt_quoted_string(&text[after_title..]) {
            let trimmed = title.trim();
            if !trimmed.is_empty() {
                meta.title = Some(trimmed.to_string());
            }
        }
    }

    if let Some(after_view) = find_top_level_field(text, "last_user_view_time:") {
        let rest = &text[after_view..];
        if let Some(brace_open) = rest.find('{') {
            let inside = &rest[brace_open + 1..];
            if let Some(brace_close) = inside.find('}') {
                let block = &inside[..brace_close];
                if let Some(after_secs) = find_top_level_field(block, "seconds:") {
                    meta.last_user_view_secs = parse_pbtxt_i64(&block[after_secs..]);
                }
            }
        }
    }

    if let Some(after_archived) = find_top_level_field(text, "archived:") {
        let val = text[after_archived..].trim_start();
        if val.starts_with("true")
            && val
                .as_bytes()
                .get(4)
                .map(|&b| !is_ident_char(b))
                .unwrap_or(true)
        {
            meta.archived = true;
        }
    }

    meta
}

fn read_annotation_file(path: &Path) -> Option<AnnotationMeta> {
    let content = fs::read_to_string(path).ok()?;
    Some(parse_annotation_pbtxt(&content))
}

fn read_annotation_in_roots(roots: &[PathBuf], conv_id: &str) -> Option<AnnotationMeta> {
    if !is_safe_conv_id(conv_id) {
        return None;
    }
    let filename = format!("{conv_id}.pbtxt");
    for root in roots {
        let path = root.join("annotations").join(&filename);
        if let Some(meta) = read_annotation_file(&path) {
            return Some(meta);
        }
    }
    None
}

pub fn read_last_user_view_secs(conv_id: &str) -> Option<i64> {
    let roots = default_agy_roots();
    read_annotation_in_roots(&roots, conv_id).and_then(|m| m.last_user_view_secs)
}

fn mtime_unix_secs(meta: &fs::Metadata) -> i64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn extract_conv_id_from_db_filename(name: &str) -> Option<&str> {
    if let Some(stem) = name.strip_suffix(".db") {
        Some(stem)
    } else if let Some(stem) = name.strip_suffix(".db-wal") {
        Some(stem)
    } else if let Some(stem) = name.strip_suffix(".db-shm") {
        Some(stem)
    } else {
        None
    }
}

fn recent_conversation_ids_from_flat_dir(dir: &Path, limit: usize) -> Vec<(i64, String)> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut best_mtime: HashMap<String, i64> = HashMap::new();
    for entry in entries.flatten() {
        let fname_os = entry.file_name();
        let Some(fname) = fname_os.to_str() else {
            continue;
        };
        let Some(conv_id) = extract_conv_id_from_db_filename(fname) else {
            continue;
        };
        if !is_safe_conv_id(conv_id) {
            continue;
        }
        let mtime = entry.metadata().map(|m| mtime_unix_secs(&m)).unwrap_or(0);
        best_mtime
            .entry(conv_id.to_string())
            .and_modify(|prev| {
                if mtime > *prev {
                    *prev = mtime;
                }
            })
            .or_insert(mtime);
    }

    let mut list: Vec<(i64, String)> = best_mtime.into_iter().map(|(id, ts)| (ts, id)).collect();
    list.sort_by(|a, b| b.0.cmp(&a.0));
    list.truncate(limit);
    list
}

fn recent_annotation_ids_from_flat_dir(dir: &Path, limit: usize) -> Vec<(i64, String)> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut list: Vec<(i64, String)> = Vec::new();
    for entry in entries.flatten() {
        let fname_os = entry.file_name();
        let Some(fname) = fname_os.to_str() else {
            continue;
        };
        let Some(conv_id) = fname.strip_suffix(".pbtxt") else {
            continue;
        };
        if !is_safe_conv_id(conv_id) {
            continue;
        }
        let mtime = entry.metadata().map(|m| mtime_unix_secs(&m)).unwrap_or(0);
        list.push((mtime, conv_id.to_string()));
    }
    list.sort_by(|a, b| b.0.cmp(&a.0));
    list.truncate(limit);
    list
}

fn unwrap_possible_json_string(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.len() >= 2 && trimmed.starts_with('"') && trimmed.ends_with('"') {
        if let Ok(unwrapped) = serde_json::from_str::<String>(trimmed) {
            return unwrapped;
        }
    }
    raw.to_string()
}

fn collapse_ws(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn extract_user_request_snippet(content: &str) -> Option<String> {
    let inner = if let Some(start) = content.find("<USER_REQUEST>") {
        let after_start = &content[start + "<USER_REQUEST>".len()..];
        if let Some(end) = after_start.find("</USER_REQUEST>") {
            &after_start[..end]
        } else {
            after_start
        }
    } else {
        content
    };

    let collapsed = collapse_ws(inner);
    let trimmed = collapsed.trim();
    if trimmed.is_empty() {
        return None;
    }

    let chars: Vec<char> = trimmed.chars().collect();
    let max_len = chars.len().min(32);
    let mut cut = max_len;
    for (idx, &ch) in chars.iter().take(max_len).enumerate() {
        if idx >= 12 && matches!(ch, '。' | '？' | '！' | '?' | '!' | '；' | ';') {
            cut = idx;
            break;
        }
    }

    let snippet: String = chars[..cut].iter().collect();
    let cleaned = snippet
        .trim()
        .trim_end_matches(|c: char| {
            matches!(
                c,
                '，' | '、' | '。' | '？' | '！' | '；' | '：' | ',' | '.' | '?' | '!' | ';' | ':'
            )
        })
        .trim();

    if cleaned.is_empty() {
        None
    } else {
        Some(cleaned.to_string())
    }
}

fn extract_first_user_snippet_from_str(head_text: &str) -> Option<String> {
    for line in head_text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Ok(v) = serde_json::from_str::<Value>(trimmed) else {
            continue;
        };
        if v.get("type").and_then(Value::as_str) == Some("USER_INPUT") {
            if let Some(content) = v.get("content").and_then(Value::as_str) {
                if let Some(snippet) = extract_user_request_snippet(content) {
                    return Some(snippet);
                }
            }
        }
    }
    None
}

fn strip_trailing_ellipsis(s: &str) -> &str {
    let s = s.trim_end();
    if let Some(stripped) = s.strip_suffix('…') {
        stripped.trim_end()
    } else if let Some(stripped) = s.strip_suffix("...") {
        stripped.trim_end()
    } else {
        s
    }
}

fn extract_tool_call_args_from_tail(tail_text: &str) -> Vec<String> {
    let mut arg_norms = Vec::new();
    for line in tail_text.lines().rev() {
        let trimmed = line.trim();
        if trimmed.is_empty() || !trimmed.contains("\"tool_calls\"") {
            continue;
        }
        let Ok(v) = serde_json::from_str::<Value>(trimmed) else {
            continue;
        };
        let Some(tool_calls) = v.get("tool_calls").and_then(Value::as_array) else {
            continue;
        };
        for tc in tool_calls {
            let Some(args) = tc.get("args").and_then(Value::as_object) else {
                continue;
            };
            for val in args.values() {
                let Some(raw) = val.as_str() else {
                    continue;
                };
                let unwrapped = unwrap_possible_json_string(raw);
                let arg_norm = collapse_ws(&unwrapped).to_lowercase();
                if !arg_norm.is_empty() {
                    arg_norms.push(arg_norm);
                }
            }
        }
    }
    arg_norms
}

fn matches_approval_body(arg_norms: &[String], approval_body: &str) -> bool {
    let body_collapsed = collapse_ws(approval_body);
    let body_clean = strip_trailing_ellipsis(&body_collapsed);
    if body_clean.chars().count() < 4 {
        return false;
    }

    let needle_full = body_clean.to_lowercase();
    let needle_prefix: String = body_clean.chars().take(48).collect::<String>().to_lowercase();
    let needle_prefix_len = needle_prefix.chars().count();

    for arg_norm in arg_norms {
        if arg_norm.contains(&needle_full)
            || (needle_prefix_len >= 4 && arg_norm.contains(&needle_prefix))
            || (arg_norm.chars().count() >= 6 && needle_full.contains(arg_norm.as_str()))
        {
            return true;
        }
    }

    false
}

#[cfg(test)]
fn transcript_tail_matches_body(tail_text: &str, approval_body: &str) -> bool {
    let arg_norms = extract_tool_call_args_from_tail(tail_text);
    matches_approval_body(&arg_norms, approval_body)
}

fn read_head_utf8(path: &Path, max_bytes: usize) -> Option<String> {
    let mut file = File::open(path).ok()?;
    let mut buf = vec![0u8; max_bytes];
    let n = file.read(&mut buf).ok()?;
    buf.truncate(n);
    Some(String::from_utf8_lossy(&buf).into_owned())
}

fn read_tail_utf8(path: &Path, max_bytes: usize) -> Option<String> {
    let mut file = File::open(path).ok()?;
    let len = file.metadata().ok()?.len();
    let max_u64 = max_bytes as u64;
    let mut dropped_partial = false;
    if len > max_u64 {
        file.seek(SeekFrom::Start(len - max_u64)).ok()?;
        dropped_partial = true;
    }
    let mut buf = Vec::new();
    file.read_to_end(&mut buf).ok()?;
    let slice = if dropped_partial {
        match buf.iter().position(|&b| b == b'\n') {
            Some(pos) => &buf[pos + 1..],
            None => &buf[..],
        }
    } else {
        &buf[..]
    };
    Some(String::from_utf8_lossy(slice).into_owned())
}

struct ApprovalCandidate {
    mtime: i64,
    conv_id: String,
    root_idx: usize,
    transcript_path: PathBuf,
}

pub struct TranscriptResolver {
    roots: Vec<PathBuf>,
    approval_candidates: Option<Vec<ApprovalCandidate>>,
    tail_args_cache: HashMap<PathBuf, Vec<String>>,
    head_snippet_cache: HashMap<PathBuf, Option<String>>,
    finished_candidates: Option<Vec<(usize, i64, String)>>,
    annotation_cache: HashMap<(usize, String), Option<AnnotationMeta>>,
}

impl TranscriptResolver {
    pub fn new() -> Self {
        Self::with_roots(default_agy_roots())
    }

    pub fn with_roots(roots: Vec<PathBuf>) -> Self {
        Self {
            roots,
            approval_candidates: None,
            tail_args_cache: HashMap::new(),
            head_snippet_cache: HashMap::new(),
            finished_candidates: None,
            annotation_cache: HashMap::new(),
        }
    }

    fn read_annotation_cached(&mut self, root_idx: usize, conv_id: &str) -> Option<&AnnotationMeta> {
        let key = (root_idx, conv_id.to_string());
        let root = &self.roots[root_idx];
        self.annotation_cache
            .entry(key)
            .or_insert_with(|| {
                let ann_path = root.join("annotations").join(format!("{conv_id}.pbtxt"));
                read_annotation_file(&ann_path)
            })
            .as_ref()
    }

    fn ensure_approval_candidates(&mut self) {
        if self.approval_candidates.is_some() {
            return;
        }
        let mut candidates: Vec<ApprovalCandidate> = Vec::new();
        for (root_idx, root) in self.roots.iter().enumerate() {
            let conv_dir = root.join("conversations");
            let brain_dir = root.join("brain");
            if conv_dir.is_dir() {
                for (conv_mtime, conv_id) in
                    recent_conversation_ids_from_flat_dir(&conv_dir, MAX_APPROVAL_CANDIDATES * 2)
                {
                    let transcript_path = brain_dir
                        .join(&conv_id)
                        .join(".system_generated")
                        .join("logs")
                        .join("transcript.jsonl");
                    let Ok(meta) = fs::metadata(&transcript_path) else {
                        continue;
                    };
                    let tx_mtime = mtime_unix_secs(&meta).max(conv_mtime);
                    candidates.push(ApprovalCandidate {
                        mtime: tx_mtime,
                        conv_id,
                        root_idx,
                        transcript_path,
                    });
                }
            } else if brain_dir.is_dir() {
                let Ok(entries) = fs::read_dir(&brain_dir) else {
                    continue;
                };
                for entry in entries.flatten() {
                    let id_os = entry.file_name();
                    let Some(conv_id) = id_os.to_str() else {
                        continue;
                    };
                    if !is_safe_conv_id(conv_id) {
                        continue;
                    }
                    let transcript_path = entry
                        .path()
                        .join(".system_generated")
                        .join("logs")
                        .join("transcript.jsonl");
                    let Ok(meta) = fs::metadata(&transcript_path) else {
                        continue;
                    };
                    candidates.push(ApprovalCandidate {
                        mtime: mtime_unix_secs(&meta),
                        conv_id: conv_id.to_string(),
                        root_idx,
                        transcript_path,
                    });
                }
            }
        }
        candidates.sort_by(|a, b| b.mtime.cmp(&a.mtime));
        candidates.truncate(MAX_APPROVAL_CANDIDATES);
        self.approval_candidates = Some(candidates);
    }

    fn candidate_tail_args(&mut self, path: &Path) -> &[String] {
        if !self.tail_args_cache.contains_key(path) {
            let args = read_tail_utf8(path, TAIL_MAX_BYTES)
                .map(|tail| extract_tool_call_args_from_tail(&tail))
                .unwrap_or_default();
            self.tail_args_cache.insert(path.to_path_buf(), args);
        }
        self.tail_args_cache
            .get(path)
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }

    fn candidate_head_snippet(&mut self, path: &Path) -> Option<String> {
        if !self.head_snippet_cache.contains_key(path) {
            let snippet = read_head_utf8(path, HEAD_MAX_BYTES)
                .and_then(|head| extract_first_user_snippet_from_str(&head));
            self.head_snippet_cache.insert(path.to_path_buf(), snippet);
        }
        self.head_snippet_cache.get(path).cloned().flatten()
    }

    fn build_match_for_candidate_idx(&mut self, idx: usize) -> Option<ConversationMatch> {
        let (root_idx, conv_id, transcript_path) = {
            let c = self.approval_candidates.as_ref()?.get(idx)?;
            (c.root_idx, c.conv_id.clone(), c.transcript_path.clone())
        };
        let official_title = self
            .read_annotation_cached(root_idx, &conv_id)
            .and_then(|m| m.title.clone());
        let hint = if let Some(title) = official_title {
            title
        } else {
            self.candidate_head_snippet(&transcript_path)?
        };
        Some(ConversationMatch {
            conversation_id: conv_id,
            hint,
        })
    }

    pub fn resolve_approval_match(
        &mut self,
        approval_body: &str,
        arrival_unix_secs: i64,
    ) -> Option<ConversationMatch> {
        if self.roots.is_empty() {
            return None;
        }
        self.ensure_approval_candidates();
        let meta_list: Vec<(usize, i64, PathBuf)> = self
            .approval_candidates
            .as_ref()?
            .iter()
            .enumerate()
            .map(|(idx, c)| (idx, c.mtime, c.transcript_path.clone()))
            .collect();
        if meta_list.is_empty() {
            return None;
        }

        // Pass 1a: command match within 1 hour of arrival.
        if arrival_unix_secs > 0 {
            for (idx, mtime, tx_path) in &meta_list {
                if (*mtime - arrival_unix_secs).abs() > 3600 {
                    continue;
                }
                if matches_approval_body(self.candidate_tail_args(tx_path), approval_body) {
                    if let Some(m) = self.build_match_for_candidate_idx(*idx) {
                        return Some(m);
                    }
                }
            }
        }

        // Pass 1b: command match across remaining top candidates.
        for (idx, mtime, tx_path) in &meta_list {
            if arrival_unix_secs > 0 && (*mtime - arrival_unix_secs).abs() <= 3600 {
                continue;
            }
            if matches_approval_body(self.candidate_tail_args(tx_path), approval_body) {
                if let Some(m) = self.build_match_for_candidate_idx(*idx) {
                    return Some(m);
                }
            }
        }

        // Pass 2: unique fresh mtime fallback.
        if arrival_unix_secs > 0 {
            let matched_fresh: Vec<usize> = meta_list
                .iter()
                .filter(|(_, mtime, _)| {
                    *mtime >= arrival_unix_secs - 10 && *mtime <= arrival_unix_secs + 15
                })
                .map(|(idx, _, _)| *idx)
                .collect();
            if matched_fresh.len() == 1 {
                return self.build_match_for_candidate_idx(matched_fresh[0]);
            }
        }

        None
    }

    fn ensure_finished_candidates(&mut self) {
        if self.finished_candidates.is_some() {
            return;
        }
        let mut seen: HashSet<(usize, String)> = HashSet::new();
        let mut collected: Vec<(usize, i64, String)> = Vec::new();
        for (root_idx, root) in self.roots.iter().enumerate() {
            let mut id_mtimes: Vec<(i64, String)> = Vec::new();
            let conv_dir = root.join("conversations");
            let ann_dir = root.join("annotations");
            if conv_dir.is_dir() {
                id_mtimes.extend(recent_conversation_ids_from_flat_dir(
                    &conv_dir,
                    MAX_FINISHED_CANDIDATES_PER_DIR,
                ));
            }
            if ann_dir.is_dir() {
                id_mtimes.extend(recent_annotation_ids_from_flat_dir(
                    &ann_dir,
                    MAX_FINISHED_CANDIDATES_PER_DIR,
                ));
            }
            for (mtime, conv_id) in id_mtimes {
                if seen.insert((root_idx, conv_id.clone())) {
                    collected.push((root_idx, mtime, conv_id));
                }
            }
        }
        self.finished_candidates = Some(collected);
    }

    pub fn resolve_finished_conversation_id(
        &mut self,
        title: &str,
        arrival_unix_secs: i64,
    ) -> Option<String> {
        let needle = title.trim();
        if needle.is_empty() || self.roots.is_empty() {
            return None;
        }
        let needle_lower = needle.to_lowercase();
        self.ensure_finished_candidates();
        let candidates = self.finished_candidates.clone().unwrap_or_default();

        let mut best: Option<(bool, bool, i64, String)> = None;
        // Tuple ordering: (exact_match desc, not_archived desc, abs_diff asc)
        for (root_idx, mtime, conv_id) in candidates {
            let Some(meta) = self.read_annotation_cached(root_idx, &conv_id) else {
                continue;
            };
            let Some(cand_title) = meta.title.as_deref() else {
                continue;
            };
            let exact = cand_title == needle;
            let ci = exact || cand_title.to_lowercase() == needle_lower;
            if !ci {
                continue;
            }
            let not_archived = !meta.archived;
            let ref_ts = if mtime > 0 {
                mtime
            } else {
                meta.last_user_view_secs.unwrap_or(0)
            };
            let diff = if arrival_unix_secs > 0 && ref_ts > 0 {
                (ref_ts - arrival_unix_secs).abs()
            } else {
                i64::MAX / 2
            };
            let is_better = match &best {
                None => true,
                Some((b_exact, b_not_arch, b_diff, _)) => {
                    (exact, not_archived, !diff) > (*b_exact, *b_not_arch, !*b_diff)
                }
            };
            if is_better {
                best = Some((exact, not_archived, diff, conv_id));
            }
        }

        best.map(|(_, _, _, id)| id)
    }

    pub fn read_last_user_view_secs(&mut self, conv_id: &str) -> Option<i64> {
        if !is_safe_conv_id(conv_id) {
            return None;
        }
        for root_idx in 0..self.roots.len() {
            if let Some(meta) = self.read_annotation_cached(root_idx, conv_id) {
                return meta.last_user_view_secs;
            }
        }
        None
    }
}

impl Default for TranscriptResolver {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
fn resolve_approval_in_agy_roots(
    agy_roots: &[PathBuf],
    approval_body: &str,
    arrival_unix_secs: i64,
) -> Option<ConversationMatch> {
    TranscriptResolver::with_roots(agy_roots.to_vec())
        .resolve_approval_match(approval_body, arrival_unix_secs)
}

pub fn resolve_approval_match(
    approval_body: &str,
    arrival_unix_secs: i64,
) -> Option<ConversationMatch> {
    TranscriptResolver::new().resolve_approval_match(approval_body, arrival_unix_secs)
}

#[cfg(test)]
fn resolve_finished_in_agy_roots(
    agy_roots: &[PathBuf],
    title: &str,
    arrival_unix_secs: i64,
) -> Option<String> {
    TranscriptResolver::with_roots(agy_roots.to_vec())
        .resolve_finished_conversation_id(title, arrival_unix_secs)
}

pub fn resolve_finished_conversation_id(title: &str, arrival_unix_secs: i64) -> Option<String> {
    TranscriptResolver::new().resolve_finished_conversation_id(title, arrival_unix_secs)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::SystemTime;

    #[test]
    fn unwrap_double_encoded_tool_call_and_match_body() {
        let line = r#"{"type":"PLANNER_RESPONSE","tool_calls":[{"name":"run_command","args":{"CommandLine":"\"Get-ChildItem -Path C:\\workspace\\demo && cargo test\""}}]}"#;
        assert!(transcript_tail_matches_body(
            line,
            r"Get-ChildItem -Path C:\workspace\demo && cargo test"
        ));
        assert!(transcript_tail_matches_body(
            line,
            r"Get-ChildItem -Path C:\workspace\demo…"
        ));
        assert!(!transcript_tail_matches_body(line, "npm run build"));
    }

    #[test]
    fn extract_user_request_snippet_from_tagged_content() {
        let content = "<USER_REQUEST>\n  我还是想知道能不能做到\n直接跳转。后面还有很长一段说明文字用来测试截断行为\n</USER_REQUEST>\n<ADDITIONAL_METADATA>ignored</ADDITIONAL_METADATA>";
        assert_eq!(
            extract_user_request_snippet(content).as_deref(),
            Some("我还是想知道能不能做到 直接跳转")
        );

        let long_en = "<USER_REQUEST>Please refactor the authentication middleware token refresh logic across all handlers</USER_REQUEST>";
        assert_eq!(
            extract_user_request_snippet(long_en).as_deref(),
            Some("Please refactor the authenticati")
        );
    }

    #[test]
    fn parse_pbtxt_handles_utf8_octal_and_multiple_seconds() {
        let raw_utf8 = r#"title:"反重力通知栏" archived:true archival_status_timestamp:{seconds:1798035671 nanos:100} last_user_view_time:{seconds:1798483951 nanos:698000000} side_question_titles:{key:"x" value:"Wrong"}"#;
        let meta = parse_annotation_pbtxt(raw_utf8);
        assert_eq!(meta.title.as_deref(), Some("反重力通知栏"));
        assert_eq!(meta.last_user_view_secs, Some(1798483951));
        assert!(meta.archived);

        // "中文" in UTF-8 octal bytes: \344\270\255\346\226\207
        let octal = r#"side_question_titles:{key:"a" value:"NotTitle"} title:"\344\270\255\346\226\207" last_user_view_time:{seconds: 1798000123 nanos: 0}"#;
        let meta_oct = parse_annotation_pbtxt(octal);
        assert_eq!(meta_oct.title.as_deref(), Some("中文"));
        assert_eq!(meta_oct.last_user_view_secs, Some(1798000123));
        assert!(!meta_oct.archived);
    }

    #[test]
    fn resolve_finished_and_approval_with_annotations() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!("agy-notif-bar-ann-test-{stamp}"));
        let conv_dir = root.join("conversations");
        let ann_dir = root.join("annotations");
        let log_a = root.join("brain").join("conv-a").join(".system_generated").join("logs");
        let log_b = root.join("brain").join("conv-b").join(".system_generated").join("logs");
        fs::create_dir_all(&conv_dir).unwrap();
        fs::create_dir_all(&ann_dir).unwrap();
        fs::create_dir_all(&log_a).unwrap();
        fs::create_dir_all(&log_b).unwrap();

        fs::write(conv_dir.join("conv-a.db"), b"").unwrap();
        fs::write(conv_dir.join("conv-b.db"), b"").unwrap();

        let tx_a = [
            r#"{"type":"USER_INPUT","content":"<USER_REQUEST>帮我修一下音频驱动的问题</USER_REQUEST>"}"#,
            r#"{"type":"PLANNER_RESPONSE","tool_calls":[{"name":"run_command","args":{"CommandLine":"\"pnputil /enum-drivers\""}}]}"#,
        ]
        .join("\n");
        let tx_b = [
            r#"{"type":"USER_INPUT","content":"<USER_REQUEST>实现反重力通知侧边栏跳转功能</USER_REQUEST>"}"#,
            r#"{"type":"PLANNER_RESPONSE","tool_calls":[{"name":"run_command","args":{"CommandLine":"\"cargo build --release\""}}]}"#,
        ]
        .join("\n");
        fs::write(log_a.join("transcript.jsonl"), tx_a).unwrap();
        fs::write(log_b.join("transcript.jsonl"), tx_b).unwrap();

        // Duplicate title on conv-a (archived) vs conv-b (active)
        fs::write(
            ann_dir.join("conv-a.pbtxt"),
            r#"title:"Same Title" archived:true last_user_view_time:{seconds:1798000001 nanos:0}"#,
        )
        .unwrap();
        fs::write(
            ann_dir.join("conv-b.pbtxt"),
            r#"title:"Same Title" last_user_view_time:{seconds:1798483951 nanos:0}"#,
        )
        .unwrap();

        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs() as i64;

        let appr = resolve_approval_in_agy_roots(&[root.clone()], "cargo build --release", now)
            .expect("approval should match conv-b");
        assert_eq!(appr.conversation_id, "conv-b");
        assert_eq!(appr.hint, "Same Title");

        let finished_id = resolve_finished_in_agy_roots(&[root.clone()], "Same Title", now);
        assert_eq!(finished_id.as_deref(), Some("conv-b"));

        let ann = read_annotation_in_roots(&[root.clone()], "conv-b").unwrap();
        assert_eq!(ann.last_user_view_secs, Some(1798483951));

        // Repeated calls through a shared TranscriptResolver should match identically from cache.
        let mut resolver = TranscriptResolver::with_roots(vec![root.clone()]);
        assert_eq!(
            resolver.resolve_approval_match("cargo build --release", now),
            Some(appr.clone())
        );
        assert_eq!(
            resolver.resolve_approval_match("cargo build --release", now),
            Some(appr)
        );
        assert_eq!(
            resolver.resolve_finished_conversation_id("Same Title", now).as_deref(),
            Some("conv-b")
        );
        assert_eq!(
            resolver.resolve_finished_conversation_id("Same Title", now).as_deref(),
            Some("conv-b")
        );
        assert_eq!(resolver.read_last_user_view_secs("conv-b"), Some(1798483951));

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn tool_calls_prefilter_skips_non_tool_lines_and_keeps_matches() {
        let tail = [
            r#"not-json-at-all without marker"#,
            r#"{"type":"USER_INPUT","content":"cargo test"}"#,
            r#"{"type":"PLANNER_RESPONSE","tool_calls":[{"name":"run_command","args":{"CommandLine":"\"cargo test --release\""}}]}"#,
        ]
        .join("\n");
        let args = extract_tool_call_args_from_tail(&tail);
        assert_eq!(args, vec!["cargo test --release".to_string()]);
        assert!(matches_approval_body(&args, "cargo test --release"));
        assert!(!matches_approval_body(&args, "cargo test --debug"));
    }
}
