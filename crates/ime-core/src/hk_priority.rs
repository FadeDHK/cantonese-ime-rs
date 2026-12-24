//! Curated Hong Kong Cantonese single-syllable priority & wrong-reading guard table.
//!
//! Fixes standalone character frequency distortions in `jyutime.dat` where forum typos
//! (`gei -> 既`, `can -> 哂`), Mandarin leakage (`saa -> 啥`), wrong-reading cross-contamination
//! (`daam -> 噉`, `deng -> 地`, `haan -> 間`, `koi -> 嘅`, `pei -> 比/不`, `fau -> 不`,
//! `mik -> 日`, `laap -> 錯`, `kin -> 身`, `kwaa -> 喎`, `jip -> 嘩`, `pik -> 副`),
//! or onomatopoeia/rare names (`dong -> 噹`, `jing -> 凝`, `ping -> 砰`, `hang -> 哼`,
//! `wu -> 嗚`, `zeon -> 俊`) outrank core Hong Kong everyday characters.

/// Return curated HK priority characters (highest priority first) for audited syllables.
#[inline]
pub fn hk_priority_chars(canon: &str) -> Option<&'static [&'static str]> {
    match canon {
        "gam" => Some(&["咁", "敢", "感", "今", "金", "甘", "撳"]),
        "daam" => Some(&["擔", "啖", "膽", "淡"]),
        "gei" => Some(&["幾", "記", "機", "既", "己", "基"]),
        "dong" => Some(&["當", "檔", "擋", "黨", "蕩"]),
        "can" => Some(&["親", "陳", "趁", "襯", "塵"]),
        "jing" => Some(&["應", "影", "型", "英", "形", "認", "凝"]),
        "jyu" => Some(&["如", "於", "與", "魚", "雨", "預", "遇"]),
        "jin" => Some(&["現", "然", "言", "煙", "演", "研", "賢"]),
        "deng" => Some(&["頂", "定", "訂", "掟", "釘"]),
        "saa" => Some(&["沙", "灑", "耍"]),
        "ping" => Some(&["平", "評", "瓶", "萍", "聘"]),
        "hang" => Some(&["行", "肯", "杏", "哼"]),
        "haan" => Some(&["閒", "慳", "限", "閑"]),
        "koi" => Some(&["概", "蓋", "咳", "鈣"]),
        "pei" => Some(&["皮", "被", "譬", "脾", "疲"]),
        "fau" => Some(&["否", "浮", "埠", "剖"]),
        "mik" => Some(&["覓", "冪", "糸"]),
        "laap" => Some(&["立", "蠟", "拉"]),
        "kin" => Some(&["乾", "虔"]),
        "lak" => Some(&["嘞", "叻", "勒"]),
        "laat" => Some(&["辣", "喇"]),
        "kwaa" => Some(&["誇", "跨", "垮"]),
        "jip" => Some(&["業", "葉", "頁"]),
        "soi" => Some(&["腮", "鰓"]),
        "wing" => Some(&["永", "泳", "榮", "穎", "詠"]),
        "ceon" => Some(&["春", "蠢", "純", "秦"]),
        "zeon" => Some(&["進", "盡", "准", "樽", "俊"]),
        "dyut" => Some(&["奪", "嘟"]),
        "daat" => Some(&["達", "笪"]),
        "zat" => Some(&["質", "窒", "疾"]),
        "zam" => Some(&["針", "浸", "枕", "斟"]),
        "got" => Some(&["割", "葛"]),
        "kok" => Some(&["確", "殼"]),
        "zyut" => Some(&["絕", "啜"]),
        "leot" => Some(&["律", "栗"]),
        "pik" => Some(&["癖", "闢", "噼"]),
        "po" => Some(&["破", "婆", "頗", "棵"]),
        "ngoi" => Some(&["外", "呆"]),
        "wu" => Some(&["互", "護", "戶", "湖", "烏", "壺"]),
        "faat" => Some(&["發", "法", "髮"]),
        "goi" => Some(&["該", "改", "蓋"]),
        "biu" => Some(&["表", "標", "錶"]),
        "caa" => Some(&["差", "茶", "查", "叉", "搽"]),
        "kau" => Some(&["求", "球", "扣", "購", "溝"]),
        "lo" => Some(&["囉", "攞", "羅", "蘿", "裸"]),
        "kam" => Some(&["琴", "擒"]),
        "gik" => Some(&["極", "激", "擊"]),
        "gaam" => Some(&["減", "監", "尷"]),
        "kim" => Some(&["鉗", "黔"]),
        "naap" => Some(&["納", "鈉"]),
        "cak" => Some(&["測", "廁", "惻"]),
        "pat" => Some(&["匹"]),
        "cip" => Some(&["妾"]),
        "kaai" => Some(&["楷"]),
        "lyut" => Some(&["劣"]),
        "zaang" => Some(&["爭", "掙"]),
        "hit" => Some(&["歇", "挈"]),
        "baang" => Some(&["蹦", "繃"]),
        _ => None,
    }
}

/// 0-based priority rank for a character under canonical untoned syllable `canon`.
#[inline]
pub fn hk_char_priority_rank(canon: &str, ch: &str) -> Option<usize> {
    hk_priority_chars(canon)?.iter().position(|&c| c == ch)
}

/// Score bonus ensuring curated HK #1 characters beat distorted standalone dictionary weights
/// while still allowing repeated UserDB learning to override.
#[inline]
pub fn hk_char_priority_bonus(canon: &str, ch: &str, max_group_weight: u64) -> u64 {
    if let Some(rank) = hk_char_priority_rank(canon, ch) {
        max_group_weight + ((16usize.saturating_sub(rank)) as u64) * 60_000
    } else {
        0
    }
}

/// True for blatantly wrong/foreign cross-contaminated readings in `jyut6ping3`.
#[inline]
pub fn hk_demoted_wrong_reading(canon: &str, ch: &str) -> bool {
    matches!(
        (canon, ch),
        ("daam", "噉")
            | ("deng", "地")
            | ("haan", "間")
            | ("koi", "嘅")
            | ("pei", "比")
            | ("pei", "不")
            | ("fau", "不")
            | ("mik", "日")
            | ("laap", "錯")
            | ("kin", "身")
            | ("kwaa", "喎")
            | ("jip", "嘩")
            | ("pik", "副")
            | ("saa", "啥")
            | ("can", "哂")
    )
}
