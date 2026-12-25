//! Curated Hong Kong Cantonese priority tables, A-not-A grammar patterns,
//! sentence-final particles, initials/abbreviations, and wrong-reading guards.
//!
//! Fixes frequency distortions in `jyutime.dat` where forum typos (`gei -> 既`, `can -> 哂`),
//! Mandarin/written leakage (`好耐無見`, `我地`, `你食喲返未`, `唔該洗`), wrong-reading
//! cross-contamination, or onomatopoeia/rare names outrank core spoken Hong Kong Cantonese.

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

/// True for single-character and multi-character HK sentence-final particles.
#[inline]
pub fn is_hk_final_particle(s: &str) -> bool {
    matches!(
        s,
        "呀" | "啊"
            | "吖"
            | "啦"
            | "喇"
            | "嘞"
            | "囉"
            | "喎"
            | "㗎"
            | "架"
            | "啫"
            | "咩"
            | "咪"
            | "呢"
            | "嘛"
            | "啩"
            | "㗎嘛"
            | "㗎啦"
            | "㗎喇"
            | "嚟㗎"
            | "先啦"
            | "先喇"
            | "架嘛"
    )
}

/// True when a canonical Jyutping syllable is a recognized HK sentence-final particle.
#[inline]
pub fn is_hk_final_particle_syl(syl: &str) -> bool {
    matches!(
        syl,
        "laa" | "la" | "laat" | "lak" | "aa" | "a" | "lo" | "wo" | "me" | "maa" | "ze" | "gaa"
            | "gwaa" | "ne"
    )
}

/// True when a trailing canonical syllable slice forms a 1- or 2-syllable HK sentence-final particle.
#[inline]
pub fn is_hk_final_particle_syls(syls: &[&str]) -> bool {
    match syls {
        [s] => is_hk_final_particle_syl(s),
        ["gaa", "maa"]
        | ["gaa", "laa"]
        | ["gaa", "la"]
        | ["gaa", "laat"]
        | ["lai", "gaa"]
        | ["sin", "laa"]
        | ["sin", "la"]
        | ["sin", "laat"] => true,
        _ => false,
    }
}

/// True when `(s1, s2, s3)` matches a Cantonese A-not-A grammar frame (`V 唔 V`).
#[inline]
pub fn is_hk_a_not_a_3syl(s1: &str, s2: &str, s3: &str) -> bool {
    s2 == "m" && !s1.is_empty() && s1 == s3
}

/// Curated high-frequency HK spoken 2-syllable compositions that are overshadowed
/// by rarer literal/written/homophone dictionary entries.
#[inline]
pub fn hk_priority_2syl(s1: &str, s2: &str) -> Option<&'static [&'static str]> {
    match (s1, s2) {
        // Core colloquial pronouns & locations (spoken HK over written Chinese)
        ("ngo", "dei") => Some(&["我哋"]),
        ("nei", "dei") => Some(&["你哋"]),
        ("keoi", "dei") => Some(&["佢哋"]),
        ("hai", "bin") => Some(&["喺邊"]),
        ("hai", "dou") => Some(&["喺度"]),
        ("hai", "ni") => Some(&["喺呢"]),
        ("go", "dou") => Some(&["嗰度"]),
        ("ni", "dou") => Some(&["呢度"]),
        ("ji", "gaa") => Some(&["而家"]),
        // Core HK verbs / desires / everyday phrases
        ("ngo", "soeng") => Some(&["我想"]),
        ("soeng", "heoi") => Some(&["想去"]),
        ("soeng", "tai") => Some(&["想睇"]),
        ("soeng", "sik") => Some(&["想食"]),
        ("soeng", "zou") => Some(&["想做"]),
        ("soeng", "maai") => Some(&["想買"]),
        ("soeng", "wan") => Some(&["想搵"]),
        ("heoi", "dou") => Some(&["去到"]),
        ("heoi", "laa") => Some(&["去啦"]),
        ("zau", "sin") => Some(&["走先"]),
        ("wan", "gan") => Some(&["搵緊", "揾緊"]),
        ("ci", "sin") => Some(&["痴線", "癡線"]),
        ("bun", "je") => Some(&["半夜"]),
        ("gam", "nei") => Some(&["咁你"]),
        ("gam", "joeng") => Some(&["咁樣"]),
        ("gam", "jat") => Some(&["今日"]),
        ("ting", "jat") => Some(&["聽日"]),
        ("cam", "jat") => Some(&["尋日"]),
        ("m", "goi") => Some(&["唔該"]),
        ("do", "ze") => Some(&["多謝"]),
        ("m", "hou") => Some(&["唔好"]),
        ("m", "hai") => Some(&["唔係"]),
        ("m", "zi") => Some(&["唔知"]),
        ("m", "sai") => Some(&["唔使", "唔駛"]),
        ("m", "ming") => Some(&["唔明"]),
        ("m", "dak") => Some(&["唔得"]),
        ("m", "soeng") => Some(&["唔想"]),
        ("m", "heoi") => Some(&["唔去"]),
        ("m", "sik") => Some(&["唔食"]),
        ("m", "zou") => Some(&["唔做"]),
        ("m", "maai") => Some(&["唔買"]),
        ("m", "tai") => Some(&["唔睇"]),
        ("m", "gau") => Some(&["唔夠"]),
        ("m", "ngaam") => Some(&["唔啱"]),
        ("m", "wui") => Some(&["唔會"]),
        ("m", "hang") => Some(&["唔肯"]),
        ("m", "gei") => Some(&["唔記"]),
        ("m", "gin") => Some(&["唔見"]),
        ("mou", "gin") => Some(&["冇見"]),
        ("mou", "si") => Some(&["冇事"]),
        ("mou", "cin") => Some(&["冇錢"]),
        ("mou", "saai") => Some(&["冇晒"]),
        ("mou", "co") => Some(&["冇錯"]),
        ("mou", "jung") => Some(&["冇用"]),
        ("dim", "gaai") => Some(&["點解"]),
        ("dim", "joeng") => Some(&["點樣"]),
        ("bin", "dou") => Some(&["邊度"]),
        ("gei", "dim") => Some(&["幾點"]),
        ("gei", "cin") => Some(&["幾錢"]),
        ("sik", "faan") => Some(&["食飯"]),
        ("jam", "caa") => Some(&["飲茶"]),
        ("faan", "gung") => Some(&["返工"]),
        ("fong", "gung") => Some(&["放工"]),
        ("hou", "zeng") => Some(&["好正"]),
        ("hou", "gui") => Some(&["好攰"]),
        ("hou", "noi") => Some(&["好耐"]),
        ("hou", "gwai") => Some(&["好貴"]),
        ("hou", "peng") => Some(&["好平"]),
        ("hou", "leng") => Some(&["好靚"]),
        ("hou", "maang") | ("hou", "mong") => Some(&["好忙"]),
        ("hou", "mun") => Some(&["好悶"]),
        ("hou", "dung") => Some(&["好凍"]),
        ("hou", "jit") => Some(&["好熱"]),
        ("hou", "ngo") => Some(&["好餓"]),
        ("hou", "baau") => Some(&["好飽"]),
        ("hou", "geng") => Some(&["好驚"]),
        ("hou", "siu") => Some(&["好笑"]),
        ("dang", "zan") => Some(&["等陣"]),
        ("zan", "gaan") => Some(&["陣間"]),
        ("zou", "san") => Some(&["早晨"]),
        ("zou", "tau") => Some(&["早唞"]),
        ("baan", "gong") => Some(&["辦公"]),
        ("hoi", "wui") => Some(&["開會"]),
        ("fuk", "gei") => Some(&["覆機"]),
        ("gwo", "sou") => Some(&["過數"]),
        ("zyun", "sou") => Some(&["轉數"]),
        ("bei", "cin") => Some(&["畀錢", "俾錢"]),
        ("gaa", "jau") => Some(&["加油"]),
        ("fong", "sam") => Some(&["放心"]),
        ("ging", "gai") | ("king", "gai") => Some(&["傾偈"]),
        ("ceoi", "seoi") => Some(&["吹水"]),
        ("daa", "gei") => Some(&["打機"]),
        ("tai", "hei") => Some(&["睇戲"]),
        ("haang", "gaai") => Some(&["行街"]),
        ("maai", "je") => Some(&["買嘢"]),
        ("fan", "gaau") => Some(&["瞓覺"]),
        ("hei", "san") => Some(&["起身"]),
        ("ceot", "gaai") => Some(&["出街"]),
        // A-not-A 2-syl
        ("jau", "mou") => Some(&["有冇"]),
        // Sentence-final particle combinations (Note: do NOT override `gam ze` -> `感謝`)
        ("hou", "laa") | ("hou", "la") => Some(&["好啦", "好喇"]),
        ("hou", "aa") | ("hou", "a") => Some(&["好呀", "好啊"]),
        ("hai", "lo") => Some(&["係囉"]),
        ("hai", "wo") => Some(&["係喎"]),
        ("hai", "me") => Some(&["係咩"]),
        ("hai", "maa") => Some(&["係嘛", "係嗎"]),
        ("hai", "gaa") => Some(&["係㗎", "係架"]),
        ("hai", "gwaa") => Some(&["係啩"]),
        ("gaa", "laa") | ("gaa", "la") => Some(&["㗎啦", "㗎喇"]),
        ("lai", "gaa") => Some(&["嚟㗎"]),
        ("sin", "laa") | ("sin", "la") => Some(&["先啦", "先喇"]),
        _ => None,
    }
}

/// Curated HK spoken 3-syllable compositions, A-not-A grammar patterns, and particle combos.
#[inline]
pub fn hk_priority_3syl(s1: &str, s2: &str, s3: &str) -> Option<&'static [&'static str]> {
    match (s1, s2, s3) {
        // High-frequency spoken HK 3-syllable phrases
        ("m", "goi", "sai") | ("m", "goi", "saai") => Some(&["唔該晒"]),
        ("do", "ze", "sai") | ("do", "ze", "saai") => Some(&["多謝晒"]),
        ("mou", "man", "tai") => Some(&["冇問題"]),
        ("hai", "bin", "dou") => Some(&["喺邊度"]),
        ("hai", "gaa", "maa") => Some(&["係㗎嘛", "係架嘛"]),
        ("hai", "lai", "gaa") => Some(&["係嚟㗎", "係黎㗎"]),
        ("zau", "sin", "laa") | ("zau", "sin", "la") => Some(&["走先啦", "走先喇"]),
        ("heoi", "sin", "laa") | ("heoi", "sin", "la") => Some(&["去先啦", "去先喇"]),
        ("sik", "sin", "laa") | ("sik", "sin", "la") => Some(&["食先啦", "食先喇"]),
        ("ngo", "dei", "heoi") => Some(&["我哋去"]),
        ("ngo", "soeng", "heoi") => Some(&["我想去"]),
        ("heoi", "sik", "faan") => Some(&["去食飯"]),
        ("sik", "zo", "faan") | ("sik", "jo", "faan") => Some(&["食咗飯"]),
        ("faan", "uk", "kei") => Some(&["返屋企"]),
        ("yat", "zan", "gaan") => Some(&["一陣間"]),
        ("gei", "do", "cin") => Some(&["幾多錢"]),
        ("m", "hou", "ji") => Some(&["唔好意"]),
        ("m", "gwai", "si") | ("m", "gwaan", "si") => Some(&["唔關事"]),
        ("hou", "noi", "mou") => Some(&["好耐冇"]),
        ("mou", "dak", "deng") | ("mou", "dak", "ding") => Some(&["冇得頂"]),
        // Cantonese A-not-A grammar patterns (`V 唔 V`)
        ("dak", "m", "dak") => Some(&["得唔得"]),
        ("hai", "m", "hai") => Some(&["係唔係"]),
        ("hou", "m", "hou") => Some(&["好唔好"]),
        ("zi", "m", "zi") => Some(&["知唔知"]),
        ("heoi", "m", "heoi") => Some(&["去唔去"]),
        ("sik", "m", "sik") => Some(&["食唔食", "識唔識"]),
        ("soeng", "m", "soeng") => Some(&["想唔想"]),
        ("sai", "m", "sai") => Some(&["使唔使", "駛唔駛"]),
        ("ngaam", "m", "ngaam") => Some(&["啱唔啱"]),
        ("gau", "m", "gau") => Some(&["夠唔夠", "久唔久"]),
        ("ming", "m", "ming") => Some(&["明唔明"]),
        ("zou", "m", "zou") => Some(&["做唔做"]),
        ("maai", "m", "maai") => Some(&["買唔買", "賣唔賣"]),
        ("tai", "m", "tai") => Some(&["睇唔睇"]),
        ("gong", "m", "gong") => Some(&["講唔講"]),
        ("teng", "m", "teng") => Some(&["聽唔聽"]),
        ("se", "m", "se") => Some(&["寫唔寫"]),
        ("jam", "m", "jam") => Some(&["飲唔飲"]),
        ("faan", "m", "faan") => Some(&["返唔返"]),
        ("zau", "m", "zau") => Some(&["走唔走"]),
        ("lai", "m", "lai") => Some(&["嚟唔嚟"]),
        ("dang", "m", "dang") => Some(&["等唔等"]),
        ("wan", "m", "wan") => Some(&["搵唔搵"]),
        ("si", "m", "si") => Some(&["試唔試"]),
        ("jiu", "m", "jiu") => Some(&["要唔要"]),
        ("paa", "m", "paa") => Some(&["怕唔怕"]),
        ("geng", "m", "geng") => Some(&["驚唔驚"]),
        ("gwaan", "m", "gwaan") => Some(&["慣唔慣", "關唔關"]),
        ("mong", "m", "mong") => Some(&["忙唔忙"]),
        ("gui", "m", "gui") => Some(&["攰唔攰"]),
        ("dung", "m", "dung") => Some(&["凍唔凍"]),
        ("jit", "m", "jit") => Some(&["熱唔熱"]),
        ("gwai", "m", "gwai") => Some(&["貴唔貴"]),
        ("peng", "m", "peng") => Some(&["平唔平"]),
        ("leng", "m", "leng") => Some(&["靚唔靚"]),
        ("jyun", "m", "jyun") => Some(&["遠唔遠"]),
        ("gan", "m", "gan") => Some(&["近唔近"]),
        ("faai", "m", "faai") => Some(&["快唔快"]),
        ("maan", "m", "maan") => Some(&["慢唔慢"]),
        ("do", "m", "do") => Some(&["多唔多"]),
        ("siu", "m", "siu") => Some(&["少唔少"]),
        ("daai", "m", "daai") => Some(&["大唔大"]),
        ("zan", "m", "zan") => Some(&["真唔真"]),
        ("gaa", "m", "gaa") => Some(&["假唔假"]),
        ("zeon", "m", "zeon") => Some(&["準唔準"]),
        ("naan", "m", "naan") => Some(&["難唔難"]),
        ("ji", "m", "ji") => Some(&["易唔易"]),
        ("ngo", "m", "ngo") => Some(&["餓唔餓"]),
        ("baau", "m", "baau") => Some(&["飽唔飽"]),
        ("fan", "m", "fan") => Some(&["瞓唔瞓"]),
        ("hoi", "m", "hoi") => Some(&["開唔開"]),
        ("wun", "m", "wun") => Some(&["換唔換"]),
        ("goi", "m", "goi") => Some(&["改唔改"]),
        ("bong", "m", "bong") => Some(&["幫唔幫"]),
        ("waan", "m", "waan") => Some(&["玩唔玩"]),
        ("oi", "m", "oi") => Some(&["愛唔愛"]),
        ("seon", "m", "seon") => Some(&["信唔信"]),
        ("gam", "m", "gam") => Some(&["敢唔敢"]),
        ("hang", "m", "hang") => Some(&["肯唔肯"]),
        ("gaap", "m", "gaap") => Some(&["夾唔夾"]),
        ("zeng", "m", "zeng") => Some(&["正唔正"]),
        ("dim", "m", "dim") => Some(&["掂唔掂"]),
        ("co", "m", "co") => Some(&["錯唔錯"]),
        ("ci", "m", "ci") => Some(&["似唔似"]),
        ("zik", "m", "zik") => Some(&["值唔值"]),
        ("syun", "m", "syun") => Some(&["算唔算"]),
        ("deoi", "m", "deoi") => Some(&["對唔對"]),
        ("zing", "m", "zing") => Some(&["整唔整"]),
        ("daat", "m", "daat") => Some(&["達唔達"]),
        ("gin", "m", "gin") => Some(&["見唔見"]),
        ("sung", "m", "sung") => Some(&["送唔送"]),
        ("gaau", "m", "gaau") => Some(&["交唔交"]),
        ("caam", "m", "caam") => Some(&["參唔參"]),
        _ => None,
    }
}

/// Curated HK spoken 4-syllable compositions and A-not-A phrases.
#[inline]
pub fn hk_priority_4syl(
    s1: &str,
    s2: &str,
    s3: &str,
    s4: &str,
) -> Option<&'static [&'static str]> {
    match (s1, s2, s3, s4) {
        ("m", "hou", "ji", "si") => Some(&["唔好意思"]),
        ("hou", "noi", "mou", "gin") => Some(&["好耐冇見"]),
        ("ho", "m", "ho", "ji") => Some(&["可唔可以"]),
        ("nei", "hai", "bin", "dou") => Some(&["你喺邊度"]),
        ("ji", "gaa", "hou", "gui") => Some(&["而家好攰"]),
        ("sik", "faan", "sin", "laa") | ("sik", "faan", "sin", "la") => Some(&["食飯先啦"]),
        ("m", "goi", "sai", "laa")
        | ("m", "goi", "saai", "laa")
        | ("m", "goi", "sai", "la")
        | ("m", "goi", "saai", "la") => Some(&["唔該晒啦"]),
        ("m", "sai", "m", "goi") => Some(&["唔使唔該"]),
        ("m", "sai", "haak", "hei") => Some(&["唔使客氣"]),
        ("gei", "m", "gei", "dak") => Some(&["記唔記得"]),
        ("zung", "m", "zung", "ji") => Some(&["鍾唔鍾意"]),
        ("ming", "m", "ming", "baak") => Some(&["明唔明白"]),
        ("fong", "m", "fong", "bin") => Some(&["方唔方便"]),
        ("hoi", "m", "hoi", "sam") => Some(&["開唔開心"]),
        ("sik", "zo", "faan", "mei") | ("sik", "jo", "faan", "mei") => Some(&["食咗飯未"]),
        ("ngo", "dei", "heoi", "laa") => Some(&["我哋去啦"]),
        ("deng", "m", "deng", "dak") => Some(&["定唔定得"]),
        ("haang", "m", "haang", "dak") => Some(&["行唔行得"]),
        ("sik", "m", "sik", "dak") => Some(&["食唔食得"]),
        ("zou", "m", "zou", "dak") => Some(&["做唔做得"]),
        ("heoi", "m", "heoi", "dak") => Some(&["去唔去得"]),
        ("maai", "m", "maai", "dak") => Some(&["買唔買得"]),
        ("jam", "m", "jam", "dak") => Some(&["飲唔飲得"]),
        _ => None,
    }
}

/// Curated HK spoken phrase lookup across 2-, 3-, 4-, and 5-syllable canonical spans.
#[inline]
pub fn hk_priority_phrase(syls: &[&str]) -> Option<&'static [&'static str]> {
    match syls {
        [s1, s2] => hk_priority_2syl(s1, s2),
        [s1, s2, s3] => hk_priority_3syl(s1, s2, s3),
        [s1, s2, s3, s4] => hk_priority_4syl(s1, s2, s3, s4),
        ["ngo", "soeng", "heoi", "sik", "faan"] => Some(&["我想去食飯"]),
        ["ngo", "heoi", "sik", "faan", "laa"] => Some(&["我去食飯啦"]),
        ["ngo", "dei", "heoi", "jam", "caa"] => Some(&["我哋去飲茶"]),
        ["nei", "sik", "zo", "faan", "mei"] | ["nei", "sik", "jo", "faan", "mei"] => {
            Some(&["你食咗飯未"])
        }
        ["cam", "jat", "m", "goi", "nei"] => Some(&["尋日唔該你"]),
        _ => None,
    }
}

/// Curated HK Cantonese initials / abbreviations (2–5 lowercase ASCII letters).
#[inline]
pub fn hk_priority_abbrev(abbr: &str) -> Option<&'static [&'static str]> {
    match abbr {
        "mgs" => Some(&["唔該晒"]),
        "mhys" => Some(&["唔好意思"]),
        "mmt" => Some(&["冇問題"]),
        "yg" => Some(&["而家"]),
        "mh" => Some(&["唔係"]),
        "ms" => Some(&["唔使", "唔駛"]),
        "mz" => Some(&["唔知"]),
        "mm" => Some(&["唔明"]),
        "dg" => Some(&["點解"]),
        "gmy" => Some(&["咁樣"]),
        "dmd" => Some(&["得唔得"]),
        "ym" => Some(&["有冇"]),
        "hmh" => Some(&["係唔係", "好唔好"]),
        "zmz" => Some(&["知唔知"]),
        "sms" => Some(&["食唔食", "想唔想"]),
        "hoh" | "hmhj" => Some(&["可唔可以"]),
        "hnm" | "hnmg" => Some(&["好耐冇見"]),
        "gdy" => Some(&["嗰啲"]),
        "ndy" => Some(&["呢啲"]),
        "dmy" => Some(&["點樣"]),
        "bd" => Some(&["邊度"]),
        "gd" => Some(&["幾點"]),
        "gq" | "gc" => Some(&["幾錢"]),
        "mdd" => Some(&["冇得頂"]),
        "hg" => Some(&["好攰"]),
        "hz" => Some(&["好正"]),
        "hh" => Some(&["學校"]),
        "ss" => Some(&["笑死"]),
        "cs" => Some(&["痴線"]),
        "fg" => Some(&["返工", "放工"]),
        "sf" => Some(&["食飯"]),
        "yc" => Some(&["飲茶"]),
        "gy" => Some(&["今日"]),
        "ty" => Some(&["聽日"]),
        "cy" => Some(&["尋日"]),
        "dz" => Some(&["多謝"]),
        "dzs" => Some(&["多謝晒"]),
        "mg" => Some(&["唔該"]),
        _ => None,
    }
}

/// Exact colloquial Cantonese tail overrides for HK English+Cantonese code-switching
/// (e.g. `fixjo -> fix 咗`, `checkhaa -> check 吓`, `sendbeinei -> send 畀你`).
#[inline]
pub fn hk_codeswitch_tail_override(tail: &str) -> Option<&'static str> {
    match tail {
        "jo" | "zo" => Some("咗"),
        "haa" | "ha" => Some("吓"),
        "bei" | "be" => Some("畀"),
        "beinei" => Some("畀你"),
        "beingo" => Some("畀我"),
        "beikeoi" => Some("畀佢"),
        "nei" => Some("你"),
        "ngo" => Some("我"),
        "keoi" => Some("佢"),
        "wai" => Some("位"),
        "laa" | "la" => Some("啦"),
        "lo" => Some("囉"),
        "wo" => Some("喎"),
        "me" => Some("咩"),
        "maa" => Some("嘛"),
        "ze" => Some("啫"),
        "gaa" => Some("㗎"),
        "gwaa" => Some("啩"),
        "aa" | "a" => Some("呀"),
        "gaamaa" => Some("㗎嘛"),
        "gaalaa" => Some("㗎啦"),
        "laigaa" => Some("嚟㗎"),
        "sinlaa" => Some("先啦"),
        "gan" => Some("緊"),
        "saai" | "sai" => Some("晒"),
        "gwo" => Some("過"),
        "dak" => Some("得"),
        "mdak" => Some("唔得"),
        "di" => Some("啲"),
        "sin" => Some("先"),
        "dou" => Some("到"),
        "faan" => Some("返"),
        "jyun" => Some("完"),
        "hou" => Some("好"),
        "mei" => Some("未"),
        _ => None,
    }
}
