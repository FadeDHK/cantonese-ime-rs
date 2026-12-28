//! Persistent user frequency & personal bigram database (`userdb.json`)
//! with conflict-free Win+Mac sync merge and recency-aware smart ranking.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct UserEntry {
    pub count: u32,
    pub last_used: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserDbRow {
    pub raw_key: String,
    pub code: String,
    pub text: String,
    pub count: u32,
    pub last_used: i64,
    pub is_bigram: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct UserDb {
    #[serde(default)]
    pub entries: BTreeMap<String, UserEntry>,
    #[serde(default)]
    pub cleared_at: i64,
    #[serde(default)]
    pub deleted_keys: BTreeMap<String, i64>,
    /// Secondary zero-alloc lookup index keyed by canonical `code` -> `(text, count, last_used)`.
    #[serde(skip)]
    index: HashMap<String, Vec<(String, u32, i64)>>,
    /// Secondary zero-alloc personal bigram index keyed by `prev_tail` -> `(cur_text, count, last_used)`.
    #[serde(skip)]
    bigram_index: HashMap<String, Vec<(String, u32, i64)>>,
    #[serde(skip)]
    phrase_count: usize,
    #[serde(skip)]
    bigram_count: usize,
    #[serde(skip)]
    path: Option<PathBuf>,
    #[serde(skip)]
    dirty: bool,
    #[serde(skip)]
    just_flushed: bool,
    #[serde(skip)]
    pending_writes: usize,
    #[serde(skip)]
    last_save_epoch: i64,
}

#[inline]
fn recency_bonus(now_epoch: i64, last_used: i64) -> u64 {
    if now_epoch <= 0 || last_used <= 0 {
        return 0;
    }
    let age = now_epoch.saturating_sub(last_used);
    if age <= 3_600 {
        120_000
    } else if age <= 86_400 {
        50_000
    } else if age <= 604_800 {
        15_000
    } else {
        0
    }
}

fn last_n_chars(s: &str, n: usize) -> &str {
    if n == 0 {
        return "";
    }
    match s.char_indices().rev().nth(n - 1) {
        Some((i, _)) => &s[i..],
        None => s,
    }
}

impl UserDb {
    pub fn in_memory() -> Self {
        Self::default()
    }

    pub fn load_or_create(path: PathBuf) -> Self {
        let mut db = if path.is_file() {
            fs::read_to_string(&path)
                .ok()
                .and_then(|s| serde_json::from_str::<UserDb>(&s).ok())
                .unwrap_or_default()
        } else {
            Self::default()
        };
        db.rebuild_index();
        db.path = Some(path);
        db.dirty = false;
        db.pending_writes = 0;
        db.last_save_epoch = 0;
        db
    }

    fn rebuild_index(&mut self) {
        self.index.clear();
        self.bigram_index.clear();
        let mut phrases = 0usize;
        let mut bigrams = 0usize;
        for (k, e) in &self.entries {
            if let Some(rest) = k.strip_prefix("@bg\t") {
                bigrams += 1;
                if let Some((prev_tail, cur_text)) = rest.split_once('\t') {
                    self.bigram_index
                        .entry(prev_tail.to_string())
                        .or_default()
                        .push((cur_text.to_string(), e.count, e.last_used));
                }
            } else {
                phrases += 1;
                if let Some((code, text)) = k.split_once('\t') {
                    self.index
                        .entry(code.to_string())
                        .or_default()
                        .push((text.to_string(), e.count, e.last_used));
                }
            }
        }
        self.phrase_count = phrases;
        self.bigram_count = bigrams;
    }

    fn remove_from_bucket(
        map: &mut HashMap<String, Vec<(String, u32, i64)>>,
        key: &str,
        text: &str,
    ) {
        if let Some(bucket) = map.get_mut(key) {
            bucket.retain(|(t, _, _)| t != text);
            if bucket.is_empty() {
                map.remove(key);
            }
        }
    }

    fn update_bucket(
        map: &mut HashMap<String, Vec<(String, u32, i64)>>,
        key: &str,
        text: &str,
        count: u32,
        last_used: i64,
    ) {
        if let Some(bucket) = map.get_mut(key) {
            if let Some((_, c, ts)) = bucket.iter_mut().find(|(t, _, _)| t == text) {
                *c = count;
                *ts = last_used;
                return;
            }
            bucket.push((text.to_string(), count, last_used));
        } else {
            map.insert(key.to_string(), vec![(text.to_string(), count, last_used)]);
        }
    }

    fn key(code: &str, text: &str) -> String {
        format!("{code}\t{text}")
    }

    fn bigram_key(prev_tail: &str, cur_text: &str) -> String {
        format!("@bg\t{prev_tail}\t{cur_text}")
    }

    pub fn record(&mut self, code: &str, text: &str, now_epoch: i64) {
        if code.is_empty() || text.is_empty() {
            return;
        }
        let k = Self::key(code, text);
        if self.deleted_keys.get(&k).is_some_and(|&ts| now_epoch > ts) {
            self.deleted_keys.remove(&k);
        }
        let (new_count, new_ts) = {
            if let Some(e) = self.entries.get_mut(&k) {
                e.count = e.count.saturating_add(1);
                e.last_used = e.last_used.max(now_epoch);
                (e.count, e.last_used)
            } else {
                self.entries.insert(
                    k,
                    UserEntry {
                        count: 1,
                        last_used: now_epoch.max(0),
                    },
                );
                self.phrase_count += 1;
                (1, now_epoch.max(0))
            }
        };
        Self::update_bucket(&mut self.index, code, text, new_count, new_ts);
        self.dirty = true;
        self.pending_writes = self.pending_writes.saturating_add(1);
    }

    /// Learn personal two-word transition (`prev_commit` -> `cur_text`), indexing last 1 and 2 chars.
    pub fn record_bigram(&mut self, prev_commit: &str, cur_text: &str, now_epoch: i64) {
        let prev = prev_commit.trim();
        let cur = cur_text.trim();
        if prev.is_empty() || cur.is_empty() {
            return;
        }
        let tail1 = last_n_chars(prev, 1);
        let tail2 = last_n_chars(prev, 2);
        let (tails, count) = if tail2 != tail1 && !tail2.is_empty() {
            ([tail1, tail2], 2)
        } else {
            ([tail1, ""], 1)
        };
        for &t in &tails[..count] {
            let k = Self::bigram_key(t, cur);
            if self.deleted_keys.get(&k).is_some_and(|&ts| now_epoch > ts) {
                self.deleted_keys.remove(&k);
            }
            let (new_count, new_ts) = {
                if let Some(e) = self.entries.get_mut(&k) {
                    e.count = e.count.saturating_add(1);
                    e.last_used = e.last_used.max(now_epoch);
                    (e.count, e.last_used)
                } else {
                    self.entries.insert(
                        k,
                        UserEntry {
                            count: 1,
                            last_used: now_epoch.max(0),
                        },
                    );
                    self.bigram_count += 1;
                    (1, now_epoch.max(0))
                }
            };
            Self::update_bucket(&mut self.bigram_index, t, cur, new_count, new_ts);
        }
        self.dirty = true;
        self.pending_writes = self.pending_writes.saturating_add(1);
    }

    /// Frequency + recency boost applied in segmenter ranking (zero-allocation fast path).
    #[inline]
    pub fn boost(&self, code: &str, text: &str, now_epoch: i64) -> u64 {
        if self.index.is_empty() {
            return 0;
        }
        let Some(bucket) = self.index.get(code) else {
            return 0;
        };
        let Some((_, count, last_used)) = bucket.iter().find(|(t, _, _)| t == text) else {
            return 0;
        };
        let b = (1.0 + *count as f64).ln() * 160_000.0;
        (b as u64) + recency_bonus(now_epoch, *last_used)
    }

    /// Personal context boost when `text` follows `prev_commit` (zero-allocation fast path).
    #[inline]
    pub fn bigram_boost(&self, prev_commit: &str, text: &str, now_epoch: i64) -> u64 {
        if self.bigram_index.is_empty() {
            return 0;
        }
        let prev = prev_commit.trim();
        if prev.is_empty() {
            return 0;
        }
        let mut best = 0u64;
        let tail2 = last_n_chars(prev, 2);
        if let Some(bucket) = self.bigram_index.get(tail2) {
            if let Some((_, count, last_used)) = bucket.iter().find(|(t, _, _)| t == text) {
                let b = (1.0 + *count as f64).ln() * 240_000.0;
                best = best.max((b as u64) + recency_bonus(now_epoch, *last_used));
            }
        }
        let tail1 = last_n_chars(prev, 1);
        if tail1 != tail2 {
            if let Some(bucket) = self.bigram_index.get(tail1) {
                if let Some((_, count, last_used)) = bucket.iter().find(|(t, _, _)| t == text) {
                    let b = (1.0 + *count as f64).ln() * 200_000.0;
                    best = best.max((b as u64) + recency_bonus(now_epoch, *last_used));
                }
            }
        }
        best
    }

    fn now_epoch_sys() -> i64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0)
    }

    /// List learned phrases and/or personal bigrams for Settings management UI.
    pub fn list_entries(&self, query: &str, filter_bigram: Option<bool>) -> Vec<UserDbRow> {
        self.list_entries_limited(query, filter_bigram, usize::MAX)
    }

    /// List up to `limit` top-ranked learned entries without sorting the entire database.
    pub fn list_entries_limited(
        &self,
        query: &str,
        filter_bigram: Option<bool>,
        limit: usize,
    ) -> Vec<UserDbRow> {
        if limit == 0 {
            return Vec::new();
        }
        let q = query.trim().to_lowercase();
        let mut rows = Vec::new();
        for (raw_key, entry) in &self.entries {
            let (is_bigram, code, text) = if let Some(rest) = raw_key.strip_prefix("@bg\t") {
                if let Some((prev, next)) = rest.split_once('\t') {
                    (true, prev.to_string(), next.to_string())
                } else {
                    continue;
                }
            } else if let Some((c, t)) = raw_key.split_once('\t') {
                (false, c.to_string(), t.to_string())
            } else {
                continue;
            };
            if let Some(want_bg) = filter_bigram {
                if is_bigram != want_bg {
                    continue;
                }
            }
            if !q.is_empty()
                && !code.to_lowercase().contains(&q)
                && !text.to_lowercase().contains(&q)
            {
                continue;
            }
            rows.push(UserDbRow {
                raw_key: raw_key.clone(),
                code,
                text,
                count: entry.count,
                last_used: entry.last_used,
                is_bigram,
            });
        }
        let cmp = |a: &UserDbRow, b: &UserDbRow| {
            b.count
                .cmp(&a.count)
                .then_with(|| b.last_used.cmp(&a.last_used))
                .then_with(|| a.code.cmp(&b.code))
        };
        if rows.len() > limit {
            rows.select_nth_unstable_by(limit, cmp);
            rows.truncate(limit);
        }
        rows.sort_by(cmp);
        rows
    }

    /// Remove a single learned entry (phrase or bigram) by raw key with a sync-safe tombstone.
    pub fn remove_key(&mut self, raw_key: &str) -> bool {
        self.remove_key_at(raw_key, Self::now_epoch_sys())
    }

    pub fn remove_key_at(&mut self, raw_key: &str, now_epoch: i64) -> bool {
        if raw_key.is_empty() {
            return false;
        }
        let removed = self.entries.remove(raw_key).is_some();
        if removed {
            if let Some(prev) = self.deleted_keys.get_mut(raw_key) {
                if now_epoch > *prev {
                    *prev = now_epoch;
                }
            } else {
                self.deleted_keys.insert(raw_key.to_string(), now_epoch);
            }
            if let Some(rest) = raw_key.strip_prefix("@bg\t") {
                self.bigram_count = self.bigram_count.saturating_sub(1);
                if let Some((prev_tail, cur_text)) = rest.split_once('\t') {
                    Self::remove_from_bucket(&mut self.bigram_index, prev_tail, cur_text);
                }
            } else {
                self.phrase_count = self.phrase_count.saturating_sub(1);
                if let Some((code, text)) = raw_key.split_once('\t') {
                    Self::remove_from_bucket(&mut self.index, code, text);
                }
            }
            self.dirty = true;
            let _ = self.flush();
        }
        removed
    }

    /// Softly demote a learned `(code, text)` entry after a user correction (no immediate disk flush).
    /// Decrements `count` if `> 1`, or removes it if `count == 1`. Uses a sync-safe tombstone at
    /// `now_epoch.saturating_sub(1)` when removed so an immediate re-commit at `now_epoch` clears it.
    pub fn demote_soft(&mut self, code: &str, text: &str, now_epoch: i64) -> bool {
        if code.is_empty() || text.is_empty() {
            return false;
        }
        let k = Self::key(code, text);
        let Some(entry) = self.entries.get_mut(&k) else {
            return false;
        };
        if entry.count > 1 {
            entry.count -= 1;
            let (c, ts) = (entry.count, entry.last_used);
            Self::update_bucket(&mut self.index, code, text, c, ts);
        } else {
            self.entries.remove(&k);
            self.phrase_count = self.phrase_count.saturating_sub(1);
            Self::remove_from_bucket(&mut self.index, code, text);
            if now_epoch > 0 {
                let tomb_ts = now_epoch.saturating_sub(1);
                self.deleted_keys
                    .entry(k)
                    .and_modify(|prev| {
                        if tomb_ts > *prev {
                            *prev = tomb_ts;
                        }
                    })
                    .or_insert(tomb_ts);
            }
        }
        self.dirty = true;
        self.pending_writes = self.pending_writes.saturating_add(1);
        true
    }

    /// Softly demote a personal bigram transition after a user correction (no immediate disk flush).
    pub fn demote_bigram_soft(&mut self, prev_commit: &str, cur_text: &str, now_epoch: i64) -> bool {
        let prev = prev_commit.trim();
        let cur = cur_text.trim();
        if prev.is_empty() || cur.is_empty() {
            return false;
        }
        let tail1 = last_n_chars(prev, 1);
        let tail2 = last_n_chars(prev, 2);
        let (tails, count) = if tail2 != tail1 && !tail2.is_empty() {
            ([tail1, tail2], 2)
        } else {
            ([tail1, ""], 1)
        };
        let mut changed = false;
        for &t in &tails[..count] {
            let k = Self::bigram_key(t, cur);
            let Some(entry) = self.entries.get_mut(&k) else {
                continue;
            };
            changed = true;
            if entry.count > 1 {
                entry.count -= 1;
                let (c, ts) = (entry.count, entry.last_used);
                Self::update_bucket(&mut self.bigram_index, t, cur, c, ts);
            } else {
                self.entries.remove(&k);
                self.bigram_count = self.bigram_count.saturating_sub(1);
                Self::remove_from_bucket(&mut self.bigram_index, t, cur);
                if now_epoch > 0 {
                    let tomb_ts = now_epoch.saturating_sub(1);
                    self.deleted_keys
                        .entry(k)
                        .and_modify(|prev_ts| {
                            if tomb_ts > *prev_ts {
                                *prev_ts = tomb_ts;
                            }
                        })
                        .or_insert(tomb_ts);
                }
            }
        }
        if changed {
            self.dirty = true;
            self.pending_writes = self.pending_writes.saturating_add(1);
        }
        changed
    }

    /// Boost an explicit user correction so it immediately outranks the mistakenly committed candidate.
    pub fn record_correction(&mut self, code: &str, text: &str, now_epoch: i64) {
        if code.is_empty() || text.is_empty() {
            return;
        }
        let k = Self::key(code, text);
        if self.deleted_keys.get(&k).is_some_and(|&ts| now_epoch > ts) {
            self.deleted_keys.remove(&k);
        }
        let (new_count, new_ts) = if let Some(e) = self.entries.get_mut(&k) {
            e.count = e.count.saturating_add(2);
            e.last_used = e.last_used.max(now_epoch);
            (e.count, e.last_used)
        } else {
            self.entries.insert(
                k,
                UserEntry {
                    count: 2,
                    last_used: now_epoch.max(0),
                },
            );
            self.phrase_count += 1;
            (2, now_epoch.max(0))
        };
        Self::update_bucket(&mut self.index, code, text, new_count, new_ts);
        self.dirty = true;
        self.pending_writes = self.pending_writes.saturating_add(1);
    }

    /// Remove a wrongly learned `(code, text)` entry with a sync-safe tombstone and flush immediately.
    pub fn forget(&mut self, code: &str, text: &str) -> bool {
        if code.is_empty() || text.is_empty() {
            return false;
        }
        let k = Self::key(code, text);
        self.remove_key(&k)
    }

    /// Return top personal bigram next-word predictions following `prev_commit`.
    pub fn top_bigrams(&self, prev_commit: &str, now_epoch: i64, limit: usize) -> Vec<String> {
        if self.bigram_index.is_empty() || limit == 0 {
            return Vec::new();
        }
        let prev = prev_commit.trim();
        if prev.is_empty() {
            return Vec::new();
        }
        let mut scored: HashMap<&str, u64> = HashMap::new();
        let tail2 = last_n_chars(prev, 2);
        if let Some(bucket) = self.bigram_index.get(tail2) {
            for (text, count, last_used) in bucket {
                let s = ((1.0 + *count as f64).ln() * 240_000.0) as u64
                    + recency_bonus(now_epoch, *last_used);
                let entry = scored.entry(text.as_str()).or_insert(0);
                if s > *entry {
                    *entry = s;
                }
            }
        }
        let tail1 = last_n_chars(prev, 1);
        if tail1 != tail2 {
            if let Some(bucket) = self.bigram_index.get(tail1) {
                for (text, count, last_used) in bucket {
                    let s = ((1.0 + *count as f64).ln() * 200_000.0) as u64
                        + recency_bonus(now_epoch, *last_used);
                    let entry = scored.entry(text.as_str()).or_insert(0);
                    if s > *entry {
                        *entry = s;
                    }
                }
            }
        }
        let mut items: Vec<(&str, u64)> = scored.into_iter().collect();
        items.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)));
        items
            .into_iter()
            .take(limit)
            .map(|(t, _)| t.to_string())
            .collect()
    }

    /// Return `(phrase_entries, bigram_entries)` counts for settings UI diagnostics (O(1)).
    #[inline]
    pub fn stats(&self) -> (usize, usize) {
        (self.phrase_count, self.bigram_count)
    }

    /// Clear all learned phrase frequencies and personal bigrams, persisting immediately.
    pub fn clear_all(&mut self) {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        self.clear_all_at(now);
    }

    /// Clear all entries and advance `cleared_at` so stale merges/sync snapshots cannot resurrect them.
    pub fn clear_all_at(&mut self, ts: i64) {
        self.cleared_at = self.cleared_at.max(ts);
        self.entries.clear();
        self.deleted_keys.clear();
        self.index.clear();
        self.bigram_index.clear();
        self.phrase_count = 0;
        self.bigram_count = 0;
        self.dirty = true;
        let _ = self.flush();
    }

    /// Debounced flush: writes only every 20 commits or 30 seconds to avoid blocking Space on disk I/O.
    pub fn maybe_flush(&mut self, now_epoch: i64) -> Result<(), String> {
        if !self.dirty {
            return Ok(());
        }
        if self.pending_writes >= 20
            || self.last_save_epoch == 0
            || (now_epoch - self.last_save_epoch) >= 30
        {
            self.flush()?;
            self.last_save_epoch = now_epoch;
        }
        Ok(())
    }

    pub fn flush(&mut self) -> Result<(), String> {
        if !self.dirty {
            return Ok(());
        }
        let Some(path) = self.path.clone() else {
            self.dirty = false;
            self.pending_writes = 0;
            return Ok(());
        };
        self.save_to(&path)?;
        self.dirty = false;
        self.just_flushed = true;
        self.pending_writes = 0;
        Ok(())
    }

    pub fn take_just_flushed(&mut self) -> bool {
        std::mem::replace(&mut self.just_flushed, false)
    }

    pub fn save_if_dirty(&mut self) -> Result<(), String> {
        self.flush()
    }

    pub fn save_to(&self, path: &Path) -> Result<(), String> {
        let data = serde_json::to_string(self).map_err(|e| format!("userdb json: {e}"))?;
        crate::fs_util::atomic_write(path, data.as_bytes(), false)
    }

    fn merge_inner(&mut self, other: &UserDb, mark_dirty: bool) {
        let mut changed = false;
        let effective_clear = self.cleared_at.max(other.cleared_at);
        if effective_clear > self.cleared_at {
            self.cleared_at = effective_clear;
            let before = self.entries.len();
            self.entries.retain(|_, e| e.last_used > effective_clear);
            self.deleted_keys.retain(|_, &mut ts| ts > effective_clear);
            if self.entries.len() != before {
                changed = true;
            }
        }
        for (k, &ots) in &other.deleted_keys {
            if ots <= effective_clear {
                continue;
            }
            if let Some(cur) = self.deleted_keys.get_mut(k) {
                if ots > *cur {
                    *cur = ots;
                    changed = true;
                }
            } else {
                self.deleted_keys.insert(k.clone(), ots);
                changed = true;
            }
        }
        let before_prune = self.entries.len();
        self.entries.retain(|k, e| {
            self.deleted_keys
                .get(k)
                .is_none_or(|&dt| e.last_used > dt)
        });
        if self.entries.len() != before_prune {
            changed = true;
        }
        for (k, oe) in &other.entries {
            if oe.last_used <= effective_clear {
                continue;
            }
            if self.deleted_keys.get(k).is_some_and(|&dt| oe.last_used <= dt) {
                continue;
            }
            if let Some(e) = self.entries.get_mut(k) {
                if oe.count > e.count || oe.last_used > e.last_used {
                    e.count = e.count.max(oe.count);
                    e.last_used = e.last_used.max(oe.last_used);
                    changed = true;
                }
            } else if oe.count > 0 || oe.last_used > 0 {
                self.entries.insert(k.clone(), oe.clone());
                changed = true;
            }
        }
        if changed {
            self.rebuild_index();
            if mark_dirty {
                self.dirty = true;
                self.pending_writes = self.pending_writes.saturating_add(1);
            }
        }
    }

    /// Merge another device's `UserDb` taking `max(count)` and `max(last_used)` while respecting `cleared_at`.
    pub fn merge_from(&mut self, other: &UserDb) {
        self.merge_inner(other, true);
    }

    /// Merge updates already persisted on disk by another process (e.g. background cloud sync)
    /// without marking `self.dirty`, avoiding cross-process write loops.
    pub fn merge_from_disk_snapshot(&mut self, other: &UserDb) {
        self.merge_inner(other, false);
    }

    /// Conflict-free Win+Mac sync: write `{device_id}.userdb.json` into `sync_dir`,
    /// merge every `*.userdb.json` in `sync_dir`, and persist local userdb.
    pub fn sync_with_dir(&mut self, sync_dir: &Path, device_id: &str) -> Result<usize, String> {
        fs::create_dir_all(sync_dir).map_err(|e| format!("sync mkdir error: {e}"))?;
        let safe_id: String = device_id
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
            .collect();
        let safe_id = if safe_id.is_empty() {
            "device".to_string()
        } else {
            safe_id
        };

        let mut merged_files = 0usize;
        for entry in fs::read_dir(sync_dir).map_err(|e| format!("sync read_dir: {e}"))? {
            let Ok(entry) = entry else { continue };
            let p = entry.path();
            if p.extension().and_then(|e| e.to_str()) == Some("json")
                && p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.ends_with(".userdb.json"))
            {
                if let Ok(raw) = fs::read_to_string(&p) {
                    if let Ok(other) = serde_json::from_str::<UserDb>(&raw) {
                        self.merge_from(&other);
                        merged_files += 1;
                    }
                }
            }
        }

        let mine = sync_dir.join(format!("{safe_id}.userdb.json"));
        self.save_to(&mine)?;
        self.dirty = true;
        self.save_if_dirty()?;
        Ok(merged_files)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merge_uses_max() {
        let mut a = UserDb::in_memory();
        a.record("m goi", "唔該", 100);
        a.record("m goi", "唔該", 120);

        let mut b = UserDb::in_memory();
        b.record("m goi", "唔該", 110);
        b.record("ji gaa", "而家", 200);

        a.merge_from(&b);
        assert_eq!(a.entries["m goi\t唔該"].count, 2);
        assert_eq!(a.entries["m goi\t唔該"].last_used, 120);
        assert_eq!(a.entries["ji gaa\t而家"].count, 1);
    }

    #[test]
    fn personal_bigram_and_recency_boost() {
        let mut db = UserDb::in_memory();
        db.record("sik", "食", 10_000);
        db.record_bigram("去", "食", 10_000);
        let recent = db.boost("sik", "食", 10_100);
        let old = db.boost("sik", "食", 10_000 + 30 * 86_400);
        assert!(recent > old, "recent={recent} should beat old={old}");
        assert!(db.bigram_boost("去", "食", 10_100) > 200_000);
        assert_eq!(db.bigram_boost("買", "食", 10_100), 0);
        assert_eq!(db.stats(), (1, 1));
        assert_eq!(db.top_bigrams("去", 10_100, 3), vec!["食"]);
        assert!(db.forget("sik", "食"));
        assert!(!db.forget("sik", "食"));
        assert_eq!(db.boost("sik", "食", 10_100), 0);
        db.clear_all();
        assert_eq!(db.stats(), (0, 0));
    }

    #[test]
    fn merge_from_disk_snapshot_does_not_mark_dirty() {
        let mut local = UserDb::in_memory();
        local.record("m goi", "唔該", 100);
        local.dirty = false;
        local.pending_writes = 0;

        let mut disk = UserDb::in_memory();
        disk.record("m goi", "唔該", 200);
        disk.record("m goi", "唔該", 250);
        disk.record("m goi", "唔該", 300);
        disk.record("ji gaa", "而家", 400);

        local.merge_from_disk_snapshot(&disk);
        assert!(!local.dirty);
        assert_eq!(local.pending_writes, 0);
        assert_eq!(local.entries["m goi\t唔該"].count, 3);
        assert_eq!(local.entries["m goi\t唔該"].last_used, 300);
        assert_eq!(local.entries["ji gaa\t而家"].count, 1);
    }

    #[test]
    fn cleared_at_prevents_resurrection_on_merge_and_disk_snapshot() {
        let mut local = UserDb::in_memory();
        local.record("m goi", "唔該", 100);
        local.record("ji gaa", "而家", 250);
        local.clear_all_at(200);
        assert_eq!(local.cleared_at, 200);
        assert!(local.entries.is_empty());
        local.dirty = false;

        let mut stale = UserDb::in_memory();
        stale.record("m goi", "唔該", 150);
        stale.record("hou", "好", 250);
        local.merge_from_disk_snapshot(&stale);
        assert!(!local.dirty);
        assert!(!local.entries.contains_key("m goi\t唔該"));
        assert_eq!(local.entries["hou\t好"].count, 1);

        let mut cleared_remote = UserDb::in_memory();
        cleared_remote.clear_all_at(300);
        local.merge_from(&cleared_remote);
        assert_eq!(local.cleared_at, 300);
        assert!(local.entries.is_empty());
    }

    #[test]
    fn individual_remove_key_tombstone_prevents_resurrection() {
        let mut local = UserDb::in_memory();
        local.record("m goi", "唔該", 100);
        local.record_bigram("去", "食", 100);
        assert_eq!(local.list_entries("", None).len(), 2);
        assert_eq!(local.list_entries("", Some(true)).len(), 1);
        assert_eq!(local.list_entries("m goi", Some(false)).len(), 1);
        assert_eq!(local.stats(), (1, 1));

        assert!(local.remove_key_at("m goi\t唔該", 200));
        assert!(!local.entries.contains_key("m goi\t唔該"));
        assert!(local.entries.contains_key("@bg\t去\t食"));
        assert_eq!(local.stats(), (0, 1));
        assert_eq!(local.boost("m goi", "唔該", 200), 0);

        let mut stale = UserDb::in_memory();
        stale.record("m goi", "唔該", 150);
        local.merge_from(&stale);
        assert!(!local.entries.contains_key("m goi\t唔該"));
        assert_eq!(local.stats(), (0, 1));

        // Re-learning after deletion timestamp clears the tombstone
        local.record("m goi", "唔該", 250);
        assert_eq!(local.entries["m goi\t唔該"].count, 1);
        assert!(!local.deleted_keys.contains_key("m goi\t唔該"));
        assert_eq!(local.stats(), (1, 1));
    }

    #[test]
    fn self_healing_demote_soft_and_record_correction() {
        let mut db = UserDb::in_memory();
        db.record("seung heoi", "上虛", 1000);
        db.record_bigram("我", "上虛", 1000);
        assert_eq!(db.stats(), (1, 1));
        assert!(db.boost("seung heoi", "上虛", 1005) > 0);

        // Soft demote count=1 removes entry & bigram without wiping future re-learn at same epoch
        assert!(db.demote_soft("seung heoi", "上虛", 1005));
        assert!(db.demote_bigram_soft("我", "上虛", 1005));
        assert_eq!(db.stats(), (0, 0));
        assert_eq!(db.boost("seung heoi", "上虛", 1005), 0);
        assert_eq!(db.bigram_boost("我", "上虛", 1005), 0);

        // Correction boosts count by +2 so it outranks a single commit
        db.record_correction("seung heoi", "想去", 1005);
        assert_eq!(db.entries["seung heoi\t想去"].count, 2);
        let corr_boost = db.boost("seung heoi", "想去", 1005);

        db.record("seung heoi", "上虛", 1005);
        assert_eq!(db.entries["seung heoi\t上虛"].count, 1);
        assert!(!db.deleted_keys.contains_key("seung heoi\t上虛"));
        assert!(corr_boost > db.boost("seung heoi", "上虛", 1005));

        // Soft demote when count > 1 decrements rather than deletes
        db.record("m goi", "唔該", 1000);
        db.record("m goi", "唔該", 1001);
        db.record("m goi", "唔該", 1002);
        assert!(db.demote_soft("m goi", "唔該", 1005));
        assert_eq!(db.entries["m goi\t唔該"].count, 2);
    }

    #[test]
    fn list_entries_limited_caps_and_orders_top_rows() {
        let mut db = UserDb::in_memory();
        for i in 0..10u32 {
            let code = format!("c{i}");
            let text = format!("詞{i}");
            for k in 0..=i {
                db.record(&code, &text, 1000 + k as i64);
            }
        }
        assert!(db.list_entries_limited("", None, 0).is_empty());
        let top3 = db.list_entries_limited("", None, 3);
        assert_eq!(top3.len(), 3);
        assert_eq!(top3[0].code, "c9");
        assert_eq!(top3[1].code, "c8");
        assert_eq!(top3[2].code, "c7");
        assert_eq!(db.list_entries_limited("", None, 50).len(), 10);
        assert_eq!(db.list_entries("", None).len(), 10);
    }
}
