//! User-defined custom words (`custom_words.json`) with conflict-free LWW merge (Win + Mac).

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CustomWordEntry {
    pub code: String,
    pub text: String,
    #[serde(default = "default_weight")]
    pub weight: u32,
    #[serde(default)]
    pub updated_at: i64,
    #[serde(default)]
    pub deleted: bool,
}

fn default_weight() -> u32 {
    500_000
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CustomWords {
    #[serde(default)]
    pub entries: Vec<CustomWordEntry>,
    #[serde(skip)]
    index: HashMap<String, Vec<(String, u32)>>,
    #[serde(skip)]
    path: Option<PathBuf>,
}

impl CustomWords {
    pub fn in_memory() -> Self {
        Self::default()
    }

    pub fn load_or_create(path: PathBuf) -> Self {
        let mut cw = if path.is_file() {
            fs::read_to_string(&path)
                .ok()
                .and_then(|s| serde_json::from_str::<CustomWords>(&s).ok())
                .unwrap_or_default()
        } else {
            Self::default()
        };
        cw.rebuild_index();
        cw.path = Some(path);
        cw
    }

    pub fn rebuild_index(&mut self) {
        self.index.clear();
        for e in &self.entries {
            if e.deleted || e.code.is_empty() || e.text.is_empty() {
                continue;
            }
            let key = e.code.to_lowercase();
            self.index
                .entry(key)
                .or_default()
                .push((e.text.clone(), e.weight));
        }
        for bucket in self.index.values_mut() {
            bucket.sort_by(|a, b| b.1.cmp(&a.1));
        }
    }

    #[inline]
    pub fn lookup(&self, code_lower: &str) -> &[(String, u32)] {
        self.index
            .get(code_lower)
            .map(|v| v.as_slice())
            .unwrap_or(&[])
    }

    pub fn active_count(&self) -> usize {
        self.entries.iter().filter(|e| !e.deleted).count()
    }

    pub fn upsert(&mut self, code: &str, text: &str, weight: u32, now_epoch: i64) {
        let code_norm = code.trim().to_lowercase();
        let text_norm = text.trim().to_string();
        if code_norm.is_empty() || text_norm.is_empty() {
            return;
        }
        if let Some(existing) = self
            .entries
            .iter_mut()
            .find(|e| e.code.eq_ignore_ascii_case(&code_norm) && e.text == text_norm)
        {
            existing.code = code_norm;
            existing.weight = weight;
            existing.updated_at = now_epoch;
            existing.deleted = false;
        } else {
            self.entries.push(CustomWordEntry {
                code: code_norm,
                text: text_norm,
                weight,
                updated_at: now_epoch,
                deleted: false,
            });
        }
        self.rebuild_index();
    }

    pub fn remove(&mut self, code: &str, text: &str, now_epoch: i64) {
        let code_norm = code.trim().to_lowercase();
        if let Some(existing) = self
            .entries
            .iter_mut()
            .find(|e| e.code.eq_ignore_ascii_case(&code_norm) && e.text == text)
        {
            existing.deleted = true;
            existing.updated_at = now_epoch;
            self.rebuild_index();
        }
    }

    /// Last-write-wins merge keyed by `(code_lower, text)`. Returns true if local state changed.
    pub fn merge_from(&mut self, other: &CustomWords) -> bool {
        let mut changed = false;
        for oe in &other.entries {
            let oe_code = oe.code.trim().to_lowercase();
            if oe_code.is_empty() || oe.text.is_empty() {
                continue;
            }
            if let Some(cur) = self
                .entries
                .iter_mut()
                .find(|e| e.code.eq_ignore_ascii_case(&oe_code) && e.text == oe.text)
            {
                if oe.updated_at > cur.updated_at {
                    cur.code = oe_code;
                    cur.weight = oe.weight;
                    cur.updated_at = oe.updated_at;
                    cur.deleted = oe.deleted;
                    changed = true;
                }
            } else {
                let mut cloned = oe.clone();
                cloned.code = oe_code;
                self.entries.push(cloned);
                changed = true;
            }
        }
        if changed {
            self.entries.sort_by(|a, b| a.code.cmp(&b.code).then_with(|| a.text.cmp(&b.text)));
            self.rebuild_index();
        }
        changed
    }

    pub fn save_to_self(&self) -> Result<(), String> {
        let Some(ref p) = self.path else {
            return Ok(());
        };
        self.save_to(p)
    }

    pub fn save_to(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("建立自訂詞庫目錄失敗：{e}"))?;
        }
        let data = serde_json::to_string_pretty(self).map_err(|e| format!("序列化自訂詞庫失敗：{e}"))?;
        let tmp = path.with_extension(format!("json.{}.tmp", std::process::id()));
        fs::write(&tmp, data).map_err(|e| format!("寫入自訂詞庫失敗：{e}"))?;
        fs::rename(&tmp, path).map_err(|e| format!("更新自訂詞庫失敗：{e}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn custom_words_lww_merge_and_tombstone() {
        let mut a = CustomWords::in_memory();
        a.upsert("tst", "尖沙咀", 500_000, 100);
        a.upsert("abc", "測試詞", 500_000, 100);

        let mut b = CustomWords::in_memory();
        b.upsert("tst", "尖沙咀", 600_000, 200);
        b.upsert("abc", "測試詞", 500_000, 100);
        b.remove("abc", "測試詞", 250);
        b.upsert("xyz", "新詞彙", 500_000, 300);

        assert!(a.merge_from(&b));
        assert_eq!(a.lookup("tst")[0].1, 600_000);
        assert!(a.lookup("abc").is_empty());
        assert_eq!(a.lookup("xyz")[0].0, "新詞彙");
    }
}
