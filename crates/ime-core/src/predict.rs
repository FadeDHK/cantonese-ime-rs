//! Pure-Rust Hong Kong Cantonese + English next-word predictor.
//!
//! Uses curated `hk_predict` first with HK variant normalization and 2-char/1-char
//! suffix fallback, then supplements with `bigram_predict` mined from `essay-cantonese.txt`,
//! filtering out Mandarin-only tails while whitelisting HK words like `的士`/`的確`/`目的`.

use crate::dict::{is_emoji_or_symbol_only, normalize_colloquial_hk, CompiledBundle};
use crate::userdb::UserDb;
use std::collections::HashSet;
use std::ops::Range;

const HK_DE_WHITELIST: [&str; 5] = ["的士", "的確", "目的", "的骰", "波的"];

#[inline]
pub fn is_mandarin_pred(s: &str) -> bool {
    if s.is_empty() || HK_DE_WHITELIST.contains(&s) {
        return false;
    }
    s.chars().any(|c| {
        matches!(
            c,
            '的' | '了' | '們' | '這' | '那' | '嗎' | '吧' | '怎' | '什' | '麼' | '兒' | '啥' | '咱'
                | '著'
        )
    })
}

fn norm_hk_char(c: char) -> char {
    match c {
        '爲' => '為',
        '温' => '溫',
        '説' => '說',
        '衞' => '衛',
        '啓' => '啟',
        '衆' => '眾',
        '裏' => '裡',
        '祕' => '秘',
        '揾' => '搵',
        '脱' => '脫',
        '癡' => '痴',
        '臺' => '台',
        '纔' => '才',
        '擡' => '抬',
        '喫' => '吃',
        '僞' => '偽',
        '悦' => '悅',
        '户' => '戶',
        '牀' => '床',
        '峯' => '峰',
        _ => c,
    }
}

pub fn normalize_hk_variants(s: &str) -> String {
    if !s.chars().any(|c| norm_hk_char(c) != c) {
        return String::new();
    }
    s.chars().map(norm_hk_char).collect()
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

#[inline]
fn resolve_key_range(bundle: &CompiledBundle, trimmed: &str, is_hk: bool) -> Option<Range<usize>> {
    let lookup = |k: &str| {
        if is_hk {
            bundle.hk_predict_range(k)
        } else {
            bundle.bigram_predict_range(k)
        }
    };
    if let Some(r) = lookup(trimmed) {
        return Some(r);
    }
    if trimmed.bytes().any(|b| b.is_ascii_uppercase()) {
        if trimmed.is_ascii() && trimmed.len() <= 64 {
            let mut buf = [0u8; 64];
            for (i, b) in trimmed.bytes().enumerate() {
                buf[i] = b.to_ascii_lowercase();
            }
            if let Ok(s) = std::str::from_utf8(&buf[..trimmed.len()]) {
                if let Some(r) = lookup(s) {
                    return Some(r);
                }
            }
        } else {
            let lower = trimmed.to_lowercase();
            if let Some(r) = lookup(&lower) {
                return Some(r);
            }
        }
    }
    if trimmed.chars().any(|c| norm_hk_char(c) != c) {
        let norm: String = trimmed.chars().map(norm_hk_char).collect();
        if let Some(r) = lookup(&norm) {
            return Some(r);
        }
    }
    let last2 = last_n_chars(trimmed, 2);
    if last2 != trimmed && !last2.is_empty() {
        if let Some(r) = lookup(last2) {
            return Some(r);
        }
        if last2.chars().any(|c| norm_hk_char(c) != c) {
            let norm2: String = last2.chars().map(norm_hk_char).collect();
            if let Some(r) = lookup(&norm2) {
                return Some(r);
            }
        }
    }
    let last1 = last_n_chars(trimmed, 1);
    if !last1.is_empty() && last1 != last2 {
        if let Some(r) = lookup(last1) {
            return Some(r);
        }
        if last1.chars().any(|c| norm_hk_char(c) != c) {
            let norm1: String = last1.chars().map(norm_hk_char).collect();
            if let Some(r) = lookup(&norm1) {
                return Some(r);
            }
        }
    }
    None
}

/// Curated high-frequency spoken HK Cantonese next-word / next-phrase predictions (zero-alloc).
/// Merged seamlessly after personal `UserDb` bigrams and before bundle tables so everyday
/// HK phrases (`唔該 -> 晒`, `而家 -> 去`, `今日 -> 好`, `聽日 -> 見`, `請問 -> 有冇`) feel natural.
fn curated_hk_predictions(key: &str) -> Option<&'static [&'static str]> {
    Some(match key {
        // Politeness, greetings & social
        "唔該" => &["晒", "你", "幫手", "等一等", "講聲", "俾我", "先", "晒你"],
        "唔該晒" => &["你", "呀", "先", "啦", "幫手", "真係"],
        "多謝" => &["你", "晒", "支持", "關心", "提醒", "邀請", "幫忙", "大家"],
        "請問" => &["有冇", "呢度", "你", "點", "係唔係", "可唔可以", "幾錢", "邊度"],
        "唔好意思" => &["呀", "遲到", "打擾", "等耐咗", "阻住", "麻煩", "講錯", "先"],
        "麻煩" => &["你", "晒", "幫手", "跟進", "睇吓", "check 吓", "再", "等一陣"],
        "幫手" => &["睇吓", "跟進", "搞掂", "買", "問吓", "覆", "搵", "搬"],
        "辛苦" => &["晒", "你", "啦", "咗", "喇", "大家"],
        "放心" => &["啦", "晒", "交俾我", "冇事", "唔使擔心", "我會"],
        "加油" => &["呀", "啦", "努力", "你可以", "撐你", "支持你"],
        "晚安" => &["啦", "呀", "早啲瞓", "好夢", "拜拜"],
        "早晨" => &["呀", "各位", "大家", "今日", "食咗早餐未"],
        "再見" => &["啦", "拜拜", "下次見", "聽日見", "小心"],
        "拜拜" => &["啦", "下次見", "聽日見", "晚安", "小心"],
        "歡迎" => &["光臨", "查詢", "大家", "嚟", "隨時"],
        "恭喜" => &["你", "晒", "發財", "恭喜", "成功"],
        "對唔住" => &["呀", "係我錯", "遲到", "阻住你", "唔小心", "真係"],
        "冇問題" => &["呀", "啦", "收到", "OK", "好呀", "隨時", "放心"],
        "好耐冇見" => &["啦", "呀", "近排點", "得閒出嚟", "約飲茶"],

        // Time, dates & aspect
        "而家" => &["去", "喺", "好", "仲未", "準備", "出門口", "返緊", "得閒"],
        "今日" => &["好", "有", "唔", "去", "係", "天氣", "要", "放假"],
        "聽日" => &["見", "去", "有", "唔", "返工", "再", "放假", "下晝"],
        "尋日" => &["去", "已經", "見到", "同", "好", "唔", "問過", "講過"],
        "琴日" => &["去", "已經", "見到", "同", "好", "唔", "問過", "講過"],
        "前日" => &["已經", "去過", "見到", "同", "講過", "問過"],
        "後日" => &["再", "去", "見", "有", "返", "開會"],
        "啱啱" => &["返到", "食完", "收到", "出門口", "睇到", "講完", "去完", "到"],
        "頭先" => &["已經", "講過", "睇到", "打過", "問過", "去過", "佢話", "你話"],
        "遲啲" => &["再", "講", "見", "覆你", "聯絡", "去", "問", "約"],
        "一陣" => &["見", "間", "先", "覆你", "出門口", "再講", "打畀你", "食飯"],
        "已經" => &["搞掂", "收到", "到咗", "返咗", "食咗", "做完", "買咗", "覆咗"],
        "仲未" => &["到", "搞掂", "食飯", "返到", "收到", "覆", "決定", "得閒"],
        "就嚟" => &["到", "夠鐘", "放工", "完", "開始", "落雨", "出發", "好"],
        "成日" => &["都", "唔", "去", "忘記", "遲到", "落雨", "覺得", "好忙"],
        "有時" => &["候", "會", "都", "唔", "覺得", "好", "要"],
        "永遠" => &["都", "唔會", "支持", "記得", "愛你"],
        "今朝" => &["早", "已經", "好", "唔", "起身", "見到", "落雨"],
        "今晚" => &["食咩", "得閒", "去", "見", "約", "唔", "返屋企", "早啲"],
        "聽晚" => &["得閒", "食飯", "見", "去", "約", "唔"],
        "下星期" => &["再", "一", "二", "三", "四", "五", "見", "開會"],
        "呢排" => &["好忙", "點呀", "都", "唔", "天氣", "成日"],
        "星期" => &["一", "二", "三", "四", "五", "六", "日", "幾"],

        // Connectors & discourse
        "其實" => &["我", "係", "唔", "好", "都", "可以", "冇", "仲"],
        "如果" => &["你", "有", "唔", "係", "方便", "得閒", "可以", "冇"],
        "因為" => &["我", "佢", "今日", "係", "唔", "有", "太", "之前"],
        "所以" => &["我", "要", "唔", "就", "係", "可以", "大家", "先"],
        "雖然" => &["係", "有", "唔", "好", "我", "貴啲", "遠啲", "忙"],
        "不過" => &["我", "都", "係", "唔", "好", "要", "仲", "有"],
        "不如" => &["去", "食", "飲", "我哋", "改期", "聽日", "睇吓", "試吓"],
        "點解" => &["嘅", "你", "會", "唔", "冇", "要", "咁", "又"],
        "咁樣" => &["都好", "幾好", "唔得", "最方便", "做", "算", "係唔係", "會唔會"],
        "原來" => &["係咁", "係", "你", "已經", "佢", "冇", "唔"],
        "難怪" => &["啦", "會咁", "你", "佢", "冇見", "咁"],
        "總之" => &["你", "就", "小心", "記住", "放心", "搞掂"],
        "即係" => &["話", "點", "幾時", "邊度", "唔", "係", "有", "要"],
        "無論" => &["點", "如何", "係", "邊度", "幾時", "你"],
        "除非" => &["你", "有", "係", "唔", "否則"],
        "結果" => &["點樣", "係", "都", "好", "冇", "唔"],
        "例如" => &["話", "呢個", "今日", "買嘢", "去"],

        // Modals, attitudes & negations
        "應該" => &["係", "會", "唔會", "得", "好", "要", "可以", "冇問題"],
        "可能" => &["會", "係", "唔", "要", "遲少少", "冇", "太", "去"],
        "一定" => &["要", "會", "係", "得", "好", "冇問題", "記住", "支持"],
        "好想" => &["去", "食", "瞓覺", "放假", "飲茶", "睇", "買", "返屋企"],
        "唔想" => &["去", "食", "返工", "做", "理", "講", "知", "動"],
        "需要" => &["幫手", "時間", "再", "準備", "確認", "你", "啲"],
        "可以" => &["呀", "嗎", "幫手", "試吓", "再", "去", "問吓", "改"],
        "唔可以" => &["呀", "咁", "去", "遲到", "唔", "忘記"],
        "打算" => &["去", "買", "食", "幾時", "點", "唔"],
        "準備" => &["好未", "出發", "去", "食飯", "開會", "返工", "放工"],
        "記得" => &["帶", "覆我", "食飯", "早啲瞓", "交", "問", "鎖門", "講"],
        "唔記得" => &["咗", "帶", "問", "買", "講", "邊度", "幾時"],
        "以為" => &["你", "佢", "係", "已經", "唔", "冇"],
        "覺得" => &["點", "好", "幾好", "唔錯", "係", "有", "太", "好正"],
        "希望" => &["你", "大家", "可以", "冇事", "盡快", "早日", "唔會"],
        "擔心" => &["啦", "你", "唔使", "會", "太", "冇事"],
        "好似" => &["係", "唔", "冇", "有", "要", "會", "之前"],
        "唔好" => &["意思", "客氣", "講", "食", "去", "咁", "忘記", "遲到"],
        "唔係" => &["好", "呀", "掛", "咁", "問題", "好確定", "太", "我"],
        "唔使" => &["客氣", "急", "擔心", "驚", "買", "等", "咁", "麻煩"],
        "唔知" => &["點解", "道", "幾時", "邊度", "係唔係", "有冇", "好唔好", "幾錢"],
        "唔明" => &["白", "你講咩", "點解", "點做", "呀", "呢句"],

        // A-not-A & HK questions
        "有冇" => &["時間", "問題", "介紹", "聽過", "食飯", "空", "意見", "人"],
        "得唔得" => &["閒", "呀", "幫手", "今日", "聽日", "遲啲", "咁", "先"],
        "係唔係" => &["呀", "真㗎", "好", "咁", "呢度", "今日", "你", "佢"],
        "好唔好" => &["呀", "食", "睇", "去", "聽", "意思", "玩"],
        "知唔知" => &["點解", "邊度", "幾時", "幾錢", "佢", "發生咩事", "呢個"],
        "去唔去" => &["呀", "食飯", "飲茶", "睇戲", "旅行", "行街"],
        "食唔食" => &["飯", "得", "呀", "甜品", "辣", "早餐", "宵夜"],
        "想唔想" => &["去", "食", "試", "飲", "買", "瞓"],
        "使唔使" => &["幫手", "買", "帶", "book 位", "改期", "等", "我", "先"],
        "可唔可以" => &["幫手", "問吓", "改", "遲少少", "再講", "影相", "用", "講"],
        "邊度" => &["買", "食", "見", "有", "好玩", "最近", "好食", "方便"],
        "幾點" => &["鐘", "見", "放工", "出發", "開會", "食飯", "到", "返"],
        "幾錢" => &["呀", "一件", "一位", "埋單", "一個", "夠唔夠"],
        "幾多" => &["錢", "人", "點", "號", "日", "個", "歲"],
        "邊個" => &["講", "嚟", "買", "好", "最好", "先", "做"],
        "點樣" => &["做", "去", "用", "搞", "計", "揀", "聯絡", "安排"],
        "做乜" => &["嘢", "呀", "咁", "唔出聲", "笑"],

        // Daily HK life & work
        "返工" => &["啦", "加油", "唔好遲到", "好忙", "先", "時間", "路上小心", "愉快"],
        "放工" => &["未", "啦", "去食飯", "飲嘢", "返屋企", "約", "之後", "再講"],
        "返屋企" => &["未", "啦", "食飯", "休息", "先", "沖涼", "瞓覺"],
        "出街" => &["食飯", "行街", "買嘢", "記得帶遮", "小心", "玩"],
        "食飯" => &["未", "啦", "先", "時間", "好唔好", "去邊", "同邊個", "飲茶"],
        "飲茶" => &["啦", "去邊", "幾點", "好唔好", "定係", "順便"],
        "買嘢" => &["返嚟", "食", "送俾", "記得", "去邊度"],
        "睇戲" => &["好唔好", "去邊度", "幾點", "食飯", "套"],
        "瞓覺" => &["啦", "未", "先", "晚安", "早啲", "好"],
        "起身" => &["未", "啦", "返工", "食早餐", "出發"],
        "做嘢" => &["先", "啦", "好忙", "唔好意思", "緊", "加油"],
        "開會" => &["緊", "先", "遲啲", "幾點", "好忙", "完再覆"],
        "傾偈" => &["啦", "好開心", "飲嘢", "慢慢"],
        "覆機" => &["呀", "唔好意思", "慢咗", "遲啲"],
        "覆我" => &["啦", "呀", "唔該", "好唔好", "得閒"],
        "幫你" => &["睇吓", "買", "問", "搞掂", "book", "check", "搵", "拎"],
        "等你" => &["呀", "啦", "消息", "覆我", "一陣", "喺門口", "到"],
        "搵我" => &["呀", "有咩事", "隨時", "傾", "打電話"],
        "搵你" => &["傾", "食飯", "幫手", "問嘢", "飲茶"],
        "搭車" => &["返", "去", "緊", "過海", "小心"],
        "落雨" => &["呀", "記得帶遮", "好大", "返屋企", "搭車"],
        "好熱" => &["呀", "開冷氣", "飲凍飲", "今日", "出汗"],
        "好凍" => &["呀", "着多件衫", "今日", "注意保暖", "飲暖水"],
        "好攰" => &["呀", "早啲瞓", "休息吓", "今日", "返屋企"],
        "好餓" => &["呀", "去食飯", "食咩好", "買嘢食"],
        "好正" => &["呀", "呢間", "好食", "真係", "下次再去"],
        "好貴" => &["呀", "唔抵", "算啦", "有冇平啲"],
        "好平" => &["呀", "好抵", "買得過", "去睇吓"],
        "好忙" => &["呀", "辛苦晒", "得閒再", "慢慢來", "呢排"],
        "開心" => &["呀", "啦", "見到你", "就好", "最重要", "啲"],
        "鍾意" => &["呢個", "食", "去", "睇", "聽", "你", "好"],
        "知道" => &["啦", "唔該", "收到", "多謝", "明白"],
        "明白" => &["啦", "晒", "唔該", "收到", "好"],
        "收到" => &["啦", "唔該", "多謝", "明白", "好"],

        // Single-char high-frequency HK fallbacks (preserve test invariants!)
        "唔" => &["該", "好意思", "係", "使", "知", "明", "好", "想"],
        "搭" => &["的士", "地鐵", "巴士", "車", "港鐵", "小巴", "渡輪", "船"],
        "都" => &["係", "好", "唔", "可以", "有", "會", "要", "冇"],
        "我" => &["哋", "而家", "想", "會", "覺得", "去", "仲未", "已經"],
        "你" => &["好", "哋", "今日", "而家", "覺得", "有冇", "得唔得", "食飯未"],
        "佢" => &["哋", "話", "而家", "今日", "好", "係", "唔", "已經"],
        "係" => &["唔係", "咪", "呀", "啦", "囉", "喎", "㗎", "咩"],
        "冇" => &["問題", "辦法", "時間", "事", "人", "錯", "計", "得"],
        "有" => &["冇", "啲", "時", "問題", "時間", "機", "興趣", "需要"],
        "好" => &["呀", "啦", "唔好", "開心", "攰", "正", "餓", "多"],
        "去" => &["食飯", "飲茶", "邊度", "買", "睇", "玩", "返工", "屋企"],
        "想" => &["去", "食", "問", "買", "知", "睇", "瞓", "同你"],
        "要" => &["唔要", "買", "去", "食", "做", "記住", "等", "小心"],
        "同" => &["你", "我", "佢", "朋友", "屋企人", "埋", "學", "事"],
        "喺" => &["邊度", "屋企", "公司", "街", "度", "呢度", "嗰度", "車上"],
        "咁" => &["樣", "你", "好啦", "即係", "多", "大", "貴", "快"],
        "就" => &["好啦", "嚟", "係", "得", "去", "算", "夠鐘", "買"],
        "仲" => &["未", "有", "係", "要", "想", "好", "差", "多"],
        "再" => &["見", "講", "問", "睇", "試", "約", "覆你", "聯絡"],
        "先" => &["啦", "呀", "講", "去", "食", "走", "返", "做"],
        "畀" => &["我", "你", "佢", "錢", "面", "時間", "機會", "個"],
        _ => return None,
    })
}

fn push_curated_for_key(
    key: &str,
    avoid_self: &str,
    limit: usize,
    out: &mut Vec<String>,
    seen: &mut HashSet<String>,
) {
    if out.len() >= limit {
        return;
    }
    let try_push = |k: &str, out: &mut Vec<String>, seen: &mut HashSet<String>| {
        if out.len() >= limit {
            return;
        }
        if let Some(items) = curated_hk_predictions(k) {
            for &w in items {
                if out.len() >= limit {
                    break;
                }
                if w.is_empty() || w == avoid_self || is_emoji_or_symbol_only(w) || is_mandarin_pred(w) {
                    continue;
                }
                let nw = normalize_colloquial_hk(w).into_owned();
                if nw == avoid_self {
                    continue;
                }
                if seen.insert(nw.clone()) {
                    out.push(nw);
                }
            }
        }
    };

    try_push(key, out, seen);
    if out.len() < limit && key.chars().any(|c| norm_hk_char(c) != c) {
        let norm: String = key.chars().map(norm_hk_char).collect();
        try_push(&norm, out, seen);
    }
    if out.len() < limit {
        let last2 = last_n_chars(key, 2);
        if last2 != key && !last2.is_empty() {
            try_push(last2, out, seen);
        }
    }
    if out.len() < limit {
        let last1 = last_n_chars(key, 1);
        if !last1.is_empty() && last1 != key {
            try_push(last1, out, seen);
        }
    }
}

/// Predict up to `limit` clean text-only next words (ZERO emojis, Mandarin & self-repeats filtered).
pub fn predict_next(bundle: &CompiledBundle, last_text: &str, limit: usize) -> Vec<String> {
    let trimmed = last_text.trim();
    if trimmed.is_empty() || limit == 0 {
        return vec![];
    }
    let mut out = Vec::new();
    let mut seen = HashSet::new();

    // 1. Curated spoken HK contextual predictions
    push_curated_for_key(trimmed, trimmed, limit, &mut out, &mut seen);
    if out.len() < limit && trimmed.contains('咁') {
        let alt = trimmed.replace('咁', "噉");
        push_curated_for_key(&alt, trimmed, limit, &mut out, &mut seen);
    }

    // 2. Supplement with bundle `hk_predict` and `bigram_predict` tables
    let push_from_key = |k_input: &str, out: &mut Vec<String>, seen: &mut HashSet<String>| {
        if out.len() < limit {
            if let Some(range) = resolve_key_range(bundle, k_input, true) {
                for w in bundle.str_val_iter(range) {
                    if out.len() >= limit {
                        break;
                    }
                    if w.is_empty() || w == trimmed || is_emoji_or_symbol_only(w) || is_mandarin_pred(w) {
                        continue;
                    }
                    let nw = normalize_colloquial_hk(w).into_owned();
                    if nw == trimmed {
                        continue;
                    }
                    if seen.insert(nw.clone()) {
                        out.push(nw);
                    }
                }
            }
        }
        if out.len() < limit {
            if let Some(range) = resolve_key_range(bundle, k_input, false) {
                for w in bundle.str_val_iter(range) {
                    if out.len() >= limit {
                        break;
                    }
                    if w.is_empty() || w == trimmed || is_emoji_or_symbol_only(w) || is_mandarin_pred(w) {
                        continue;
                    }
                    let nw = normalize_colloquial_hk(w).into_owned();
                    if nw == trimmed {
                        continue;
                    }
                    if seen.insert(nw.clone()) {
                        out.push(nw);
                    }
                }
            }
        }
    };

    push_from_key(trimmed, &mut out, &mut seen);
    if out.len() < limit && trimmed.contains('咁') {
        let alt = trimmed.replace('咁', "噉");
        push_from_key(&alt, &mut out, &mut seen);
    }
    out
}

/// Predict up to `limit` clean text-only next words, prioritizing personal `UserDb` bigrams first.
pub fn predict_next_with_userdb(
    bundle: &CompiledBundle,
    userdb: &UserDb,
    last_text: &str,
    limit: usize,
    now_epoch: i64,
) -> Vec<String> {
    let trimmed = last_text.trim();
    if trimmed.is_empty() || limit == 0 {
        return vec![];
    }
    let mut out = Vec::new();
    let mut seen = HashSet::new();

    for w in userdb.top_bigrams(trimmed, now_epoch, limit) {
        if out.len() >= limit {
            break;
        }
        if w.is_empty() || w == trimmed || is_emoji_or_symbol_only(&w) || is_mandarin_pred(&w) {
            continue;
        }
        let nw = normalize_colloquial_hk(&w).into_owned();
        if nw == trimmed {
            continue;
        }
        if seen.insert(nw.clone()) {
            out.push(nw);
        }
    }

    if out.len() < limit {
        for w in predict_next(bundle, trimmed, limit) {
            if out.len() >= limit {
                break;
            }
            if seen.insert(w.clone()) {
                out.push(w);
            }
        }
    }
    out
}

/// Bigram transition bonus for Viterbi long-sentence scoring.
/// Returns `+2.5` for curated HK pairs, `+1.5` for mined essay bigrams, else `0.0`.
#[inline]
pub fn bigram_transition_bonus(bundle: &CompiledBundle, prev_text: &str, next_text: &str) -> f64 {
    if prev_text.is_empty() || next_text.is_empty() {
        return 0.0;
    }
    let first_ch_end = next_text
        .char_indices()
        .nth(1)
        .map(|(i, _)| i)
        .unwrap_or(next_text.len());
    let next_first = &next_text[..first_ch_end];

    if let Some(range) = resolve_key_range(bundle, prev_text, true) {
        if bundle
            .str_val_iter(range)
            .any(|w| w == next_text || w == next_first)
        {
            return 2.5;
        }
    }
    if let Some(range) = resolve_key_range(bundle, prev_text, false) {
        if bundle
            .str_val_iter(range)
            .any(|w| w == next_text || w == next_first)
        {
            return 1.5;
        }
    }
    0.0
}
