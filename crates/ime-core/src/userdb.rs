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

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct UserDb {
    #[serde(default)]
    pub entries: BTreeMap<String, UserEntry>,
    /// Secondary zero-alloc lookup index keyed by canonical `code` -> `(text, count, last_used)`.
    #[serde(skip)]
    index: HashMap<String, Vec<(String, u32, i64)>>,
    /// Secondary zero-alloc personal bigram index keyed by `prev_tail` -> `(cur_text, count, last_used)`.
    #[serde(skip)]
    bigram_index: HashMap<String, Vec<(String, u32, i64)>>,
    #[serde(skip)]
    path: Option<PathBuf>,
    #[serde(skip)]
    dirty: bool,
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
    let total = s.chars().count();
    if total <= n {
        return s;
    }
    let idx = s
        .char_indices()
        .nth(total - n)
        .map(|(i, _)| i)
        .unwrap_or(0);
    &s[idx..]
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
        for (k, e) in &self.entries {
            if let Some(rest) = k.strip_prefix("@bg\t") {
                if let Some((prev_tail, cur_text)) = rest.split_once('\t') {
                    self.bigram_index
                        .entry(prev_tail.to_string())
                        .or_default()
                        .push((cur_text.to_string(), e.count, e.last_used));
                }
            } else if let Some((code, text)) = k.split_once('\t') {
                self.index
                    .entry(code.to_string())
                    .or_default()
                    .push((text.to_string(), e.count, e.last_used));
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
        let (new_count, new_ts) = {
            let e = self.entries.entry(k).or_default();
            e.count = e.count.saturating_add(1);
            e.last_used = e.last_used.max(now_epoch);
            (e.count, e.last_used)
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
        let tails: Vec<&str> = if tail2 != tail1 && !tail2.is_empty() {
            vec![tail1, tail2]
        } else {
            vec![tail1]
        };
        for t in tails {
            let k = Self::bigram_key(t, cur);
            let (new_count, new_ts) = {
                let e = self.entries.entry(k).or_default();
                e.count = e.count.saturating_add(1);
                e.last_used = e.last_used.max(now_epoch);
                (e.count, e.last_used)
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

    /// Remove a wrongly learned `(code, text)` entry and flush immediately.
    pub fn forget(&mut self, code: &str, text: &str) -> bool {
        if code.is_empty() || text.is_empty() {
            return false;
        }
        let k = Self::key(code, text);
        let removed = self.entries.remove(&k).is_some();
        if removed {
            if let Some(bucket) = self.index.get_mut(code) {
                bucket.retain(|(t, _, _)| t != text);
                if bucket.is_empty() {
                    self.index.remove(code);
                }
            }
            self.dirty = true;
            let _ = self.flush();
        }
        removed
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

    /// Return `(phrase_entries, bigram_entries)` counts for settings UI diagnostics.
    pub fn stats(&self) -> (usize, usize) {
        let mut phrases = 0usize;
        let mut bigrams = 0usize;
        for k in self.entries.keys() {
            if k.starts_with("@bg\t") {
                bigrams += 1;
            } else {
                phrases += 1;
            }
        }
        (phrases, bigrams)
    }

    /// Clear all learned phrase frequencies and personal bigrams, persisting immediately.
    pub fn clear_all(&mut self) {
        self.entries.clear();
        self.index.clear();
        self.bigram_index.clear();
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
        self.pending_writes = 0;
        Ok(())
    }

    pub fn save_if_dirty(&mut self) -> Result<(), String> {
        self.flush()
    }

    pub fn save_to(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("userdb mkdir error: {e}"))?;
        }
        let data = serde_json::to_string(self).map_err(|e| format!("userdb json: {e}"))?;
        let tmp = path.with_extension(format!("json.{}.tmp", std::process::id()));
        fs::write(&tmp, data).map_err(|e| format!("userdb write: {e}"))?;
        fs::rename(&tmp, path).map_err(|e| format!("userdb rename: {e}"))?;
        Ok(())
    }

    /// Merge another device's `UserDb` taking `max(count)` and `max(last_used)`.
    pub fn merge_from(&mut self, other: &UserDb) {
        let mut changed = false;
        for (k, oe) in &other.entries {
            let e = self.entries.entry(k.clone()).or_default();
            if oe.count > e.count || oe.last_used > e.last_used {
                e.count = e.count.max(oe.count);
                e.last_used = e.last_used.max(oe.last_used);
                changed = true;
            }
        }
        if changed {
            self.rebuild_index();
            self.dirty = true;
            self.pending_writes = self.pending_writes.saturating_add(1);
        }
    }

    /// Merge updates already persisted on disk by another process (e.g. background cloud sync)
    /// without marking `self.dirty`, avoiding cross-process write loops.
    pub fn merge_from_disk_snapshot(&mut self, other: &UserDb) {
        let mut changed = false;
        for (k, oe) in &other.entries {
            let e = self.entries.entry(k.clone()).or_default();
            if oe.count > e.count || oe.last_used > e.last_used {
                e.count = e.count.max(oe.count);
                e.last_used = e.last_used.max(oe.last_used);
                changed = true;
            }
        }
        if changed {
            self.rebuild_index();
        }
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
}
