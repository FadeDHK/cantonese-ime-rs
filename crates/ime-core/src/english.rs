//! English mixed typing lookup, HK proper-casing overrides, and HK code-switch lexicon (`melt_eng` parity).

use crate::dict::CompiledBundle;
use std::borrow::Cow;
use std::cmp::Reverse;

#[derive(Debug, Clone)]
pub struct EnglishMatch {
    pub text: String,
    pub is_exact: bool,
    pub weight: u32,
}

/// Curated HK acronyms, brands, and office/tech words with canonical display casing.
/// Sorted strictly ascending by ASCII lowercase `key` for zero-alloc binary search.
/// Intentionally excludes words that collide with common Cantonese syllables/abbrevs
/// (e.g. `ai`, `ha`, `hi`, `ms`, `fb`, `yt`, `qa`, `sim`, `it`, `in`, `am`, `an`, `at`, `on`, `or`, `go`, `do`, `to`, `so`, `no`, `me`).
const HK_EXACT_DISPLAY: &[(&str, &str)] = &[
    ("airpods", "AirPods"),
    ("alipay", "Alipay"),
    ("android", "Android"),
    ("api", "API"),
    ("appstore", "App Store"),
    ("asap", "ASAP"),
    ("atm", "ATM"),
    ("aws", "AWS"),
    ("azure", "Azure"),
    ("b2b", "B2B"),
    ("b2c", "B2C"),
    ("bno", "BNO"),
    ("bochk", "BOCHK"),
    ("btc", "BTC"),
    ("cctv", "CCTV"),
    ("ceo", "CEO"),
    ("cfo", "CFO"),
    ("chatgpt", "ChatGPT"),
    ("chrome", "Chrome"),
    ("citi", "Citi"),
    ("cityu", "CityU"),
    ("claude", "Claude"),
    ("cli", "CLI"),
    ("coo", "COO"),
    ("cpu", "CPU"),
    ("css", "CSS"),
    ("cto", "CTO"),
    ("cuhk", "CUHK"),
    ("cv", "CV"),
    ("deliveroo", "Deliveroo"),
    ("discord", "Discord"),
    ("disney", "Disney"),
    ("diy", "DIY"),
    ("dns", "DNS"),
    ("docker", "Docker"),
    ("donki", "DONKI"),
    ("dse", "DSE"),
    ("dvd", "DVD"),
    ("eduhk", "EdUHK"),
    ("eod", "EOD"),
    ("eta", "ETA"),
    ("eth", "ETH"),
    ("eur", "EUR"),
    ("excel", "Excel"),
    ("facebook", "Facebook"),
    ("faq", "FAQ"),
    ("figma", "Figma"),
    ("firefox", "Firefox"),
    ("foodpanda", "foodpanda"),
    ("fps", "FPS"),
    ("fyi", "FYI"),
    ("gbp", "GBP"),
    ("gcp", "GCP"),
    ("gemini", "Gemini"),
    ("github", "GitHub"),
    ("gitlab", "GitLab"),
    ("gmail", "Gmail"),
    ("google", "Google"),
    ("gpa", "GPA"),
    ("gps", "GPS"),
    ("gpu", "GPU"),
    ("hangseng", "Hang Seng"),
    ("hdd", "HDD"),
    ("hdmi", "HDMI"),
    ("hk", "HK"),
    ("hkbu", "HKBU"),
    ("hkd", "HKD"),
    ("hkid", "HKID"),
    ("hkjc", "HKJC"),
    ("hko", "HKO"),
    ("hkt", "HKT"),
    ("hku", "HKU"),
    ("hkust", "HKUST"),
    ("hr", "HR"),
    ("hsbc", "HSBC"),
    ("html", "HTML"),
    ("http", "HTTP"),
    ("https", "HTTPS"),
    ("icac", "ICAC"),
    ("ide", "IDE"),
    ("ielts", "IELTS"),
    ("ig", "IG"),
    ("ikea", "IKEA"),
    ("imac", "iMac"),
    ("instagram", "Instagram"),
    ("ios", "iOS"),
    ("ip", "IP"),
    ("ipad", "iPad"),
    ("ipados", "iPadOS"),
    ("iphone", "iPhone"),
    ("ipod", "iPod"),
    ("jira", "Jira"),
    ("jpy", "JPY"),
    ("json", "JSON"),
    ("keeta", "Keeta"),
    ("kfc", "KFC"),
    ("kmb", "KMB"),
    ("kol", "KOL"),
    ("kpi", "KPI"),
    ("lcd", "LCD"),
    ("led", "LED"),
    ("linkedin", "LinkedIn"),
    ("linux", "Linux"),
    ("macbook", "MacBook"),
    ("macos", "macOS"),
    ("meta", "Meta"),
    ("mpf", "MPF"),
    ("mtr", "MTR"),
    ("muji", "MUJI"),
    ("netflix", "Netflix"),
    ("nintendo", "Nintendo"),
    ("notion", "Notion"),
    ("npm", "npm"),
    ("ok", "OK"),
    ("openai", "OpenAI"),
    ("os", "OS"),
    ("ot", "OT"),
    ("outlook", "Outlook"),
    ("payme", "PayMe"),
    ("pc", "PC"),
    ("pccw", "PCCW"),
    ("pdf", "PDF"),
    ("polyu", "PolyU"),
    ("pos", "POS"),
    ("powerpoint", "PowerPoint"),
    ("ppt", "PPT"),
    ("pr", "PR"),
    ("ps5", "PS5"),
    ("qr", "QR"),
    ("ram", "RAM"),
    ("rmb", "RMB"),
    ("roi", "ROI"),
    ("rthk", "RTHK"),
    ("saas", "SaaS"),
    ("safari", "Safari"),
    ("sdk", "SDK"),
    ("slack", "Slack"),
    ("sms", "SMS"),
    ("sogo", "SOGO"),
    ("spotify", "Spotify"),
    ("sql", "SQL"),
    ("ssd", "SSD"),
    ("ssh", "SSH"),
    ("ssl", "SSL"),
    ("tbd", "TBD"),
    ("teams", "Teams"),
    ("telegram", "Telegram"),
    ("tesla", "Tesla"),
    ("tiktok", "TikTok"),
    ("tls", "TLS"),
    ("tv", "TV"),
    ("tvb", "TVB"),
    ("uber", "Uber"),
    ("ui", "UI"),
    ("uk", "UK"),
    ("uniqlo", "UNIQLO"),
    ("url", "URL"),
    ("usb", "USB"),
    ("usd", "USD"),
    ("ux", "UX"),
    ("vip", "VIP"),
    ("viutv", "ViuTV"),
    ("vpn", "VPN"),
    ("vr", "VR"),
    ("vscode", "VS Code"),
    ("watchos", "watchOS"),
    ("wechat", "WeChat"),
    ("wfh", "WFH"),
    ("whatsapp", "WhatsApp"),
    ("wifi", "Wi-Fi"),
    ("windows", "Windows"),
    ("xml", "XML"),
    ("yaml", "YAML"),
    ("youtube", "YouTube"),
    ("zoom", "Zoom"),
];

/// Curated HK English-Cantonese code-switch loanwords (`checkhaa`, `sendbeinei`, `oklaa`,
/// `fixjo`, `updatejo`, `confirmjo`, `canceljo`, `bookwai`, `whatsappnei`, etc.).
/// Grouped/ordered by descending key length so longest valid match wins first.
/// Carefully avoids pure Cantonese Jyutping syllables (e.g. `fan`, `man`, `gam`, `sun`, `bin`, `sin`).
const HK_CODESWITCH_WORDS: &[(&str, &str)] = &[
    // 10+ chars
    ("reschedule", "reschedule"),
    ("powerpoint", "PowerPoint"),
    ("instagram", "Instagram"),
    ("foodpanda", "foodpanda"),
    ("deliveroo", "Deliveroo"),
    ("interview", "interview"),
    // 8-9 chars
    ("whatsapp", "WhatsApp"),
    ("download", "download"),
    ("deadline", "deadline"),
    ("postpone", "postpone"),
    ("password", "password"),
    ("facebook", "Facebook"),
    ("telegram", "Telegram"),
    ("linkedin", "LinkedIn"),
    ("schedule", "schedule"),
    ("hangseng", "Hang Seng"),
    // 7 chars
    ("confirm", "confirm"),
    ("meeting", "meeting"),
    ("forward", "forward"),
    ("install", "install"),
    ("restart", "restart"),
    ("refresh", "refresh"),
    ("approve", "approve"),
    ("decline", "decline"),
    ("archive", "archive"),
    ("comment", "comment"),
    ("upgrade", "upgrade"),
    ("invoice", "invoice"),
    ("receipt", "receipt"),
    ("project", "project"),
    ("octopus", "Octopus"),
    ("netflix", "Netflix"),
    ("spotify", "Spotify"),
    ("discord", "Discord"),
    ("youtube", "YouTube"),
    ("outlook", "Outlook"),
    ("chatgpt", "ChatGPT"),
    ("macbook", "MacBook"),
    ("airpods", "AirPods"),
    ("android", "Android"),
    ("windows", "Windows"),
    ("release", "release"),
    // 6 chars
    ("update", "update"),
    ("cancel", "cancel"),
    ("delete", "delete"),
    ("deploy", "deploy"),
    ("upload", "upload"),
    ("backup", "backup"),
    ("reload", "reload"),
    ("reboot", "reboot"),
    ("review", "review"),
    ("reject", "reject"),
    ("submit", "submit"),
    ("assign", "assign"),
    ("follow", "follow"),
    ("attend", "attend"),
    ("invite", "invite"),
    ("accept", "accept"),
    ("remind", "remind"),
    ("attach", "attach"),
    ("export", "export"),
    ("import", "import"),
    ("format", "format"),
    ("search", "search"),
    ("filter", "filter"),
    ("record", "record"),
    ("stream", "stream"),
    ("screen", "screen"),
    ("switch", "switch"),
    ("branch", "branch"),
    ("commit", "commit"),
    ("rebase", "rebase"),
    ("ticket", "ticket"),
    ("sprint", "sprint"),
    ("config", "config"),
    ("refund", "refund"),
    ("charge", "charge"),
    ("budget", "budget"),
    ("salary", "salary"),
    ("report", "report"),
    ("survey", "survey"),
    ("github", "GitHub"),
    ("gitlab", "GitLab"),
    ("google", "Google"),
    ("iphone", "iPhone"),
    ("notion", "Notion"),
    ("chrome", "Chrome"),
    ("safari", "Safari"),
    ("docker", "Docker"),
    ("alipay", "Alipay"),
    ("wechat", "WeChat"),
    ("online", "online"),
    ("office", "office"),
    ("logout", "logout"),
    ("server", "server"),
    ("client", "client"),
    ("laptop", "laptop"),
    ("tablet", "tablet"),
    ("dinner", "dinner"),
    ("coffee", "coffee"),
    ("flight", "flight"),
    ("unlock", "unlock"),
    ("unmute", "unmute"),
    // 5 chars
    ("check", "check"),
    ("payme", "PayMe"),
    ("email", "email"),
    ("gmail", "Gmail"),
    ("reply", "reply"),
    ("share", "share"),
    ("print", "print"),
    ("paste", "paste"),
    ("merge", "merge"),
    ("login", "login"),
    ("teams", "Teams"),
    ("slack", "Slack"),
    ("excel", "Excel"),
    ("build", "build"),
    ("debug", "debug"),
    ("reset", "reset"),
    ("notes", "notes"),
    ("draft", "draft"),
    ("block", "block"),
    ("voice", "voice"),
    ("video", "video"),
    ("photo", "photo"),
    ("image", "image"),
    ("slide", "slide"),
    ("sheet", "sheet"),
    ("drive", "drive"),
    ("cloud", "cloud"),
    ("setup", "setup"),
    ("order", "order"),
    ("claim", "claim"),
    ("bonus", "bonus"),
    ("leave", "leave"),
    ("apply", "apply"),
    ("offer", "offer"),
    ("lunch", "lunch"),
    ("party", "party"),
    ("hotel", "hotel"),
    ("group", "group"),
    ("staff", "staff"),
    ("admin", "admin"),
    ("figma", "Figma"),
    ("keeta", "Keeta"),
    ("apple", "Apple"),
    ("macos", "macOS"),
    ("linux", "Linux"),
    ("phone", "phone"),
    ("close", "close"),
    ("pause", "pause"),
    ("start", "start"),
    ("watch", "watch"),
    // 4 chars
    ("send", "send"),
    ("call", "call"),
    ("book", "book"),
    ("file", "file"),
    ("link", "link"),
    ("scan", "scan"),
    ("copy", "copy"),
    ("save", "save"),
    ("test", "test"),
    ("push", "push"),
    ("pull", "pull"),
    ("sync", "sync"),
    ("zoom", "Zoom"),
    ("uber", "Uber"),
    ("jira", "Jira"),
    ("hsbc", "HSBC"),
    ("hkjc", "HKJC"),
    ("icac", "ICAC"),
    ("wifi", "Wi-Fi"),
    ("ipad", "iPad"),
    ("join", "join"),
    ("note", "note"),
    ("mute", "mute"),
    ("post", "post"),
    ("like", "like"),
    ("chat", "chat"),
    ("text", "text"),
    ("docs", "docs"),
    ("sign", "sign"),
    ("pack", "pack"),
    ("hold", "hold"),
    ("pass", "pass"),
    ("fail", "fail"),
    ("skip", "skip"),
    ("move", "move"),
    ("drop", "drop"),
    ("pick", "pick"),
    ("grab", "grab"),
    ("park", "park"),
    ("trip", "trip"),
    ("shop", "shop"),
    ("sale", "sale"),
    ("deal", "deal"),
    ("card", "card"),
    ("cash", "cash"),
    ("bill", "bill"),
    ("loan", "loan"),
    ("open", "open"),
    ("edit", "edit"),
    ("view", "view"),
    ("show", "show"),
    ("hide", "hide"),
    ("lock", "lock"),
    ("play", "play"),
    ("stop", "stop"),
    ("quit", "quit"),
    ("ping", "ping"),
    ("plan", "plan"),
    ("form", "form"),
    ("list", "list"),
    ("team", "team"),
    ("boss", "boss"),
    ("miss", "miss"),
    ("busy", "busy"),
    ("free", "free"),
    ("late", "late"),
    ("done", "done"),
    ("sure", "sure"),
    ("nice", "nice"),
    ("cool", "cool"),
    // 3 chars
    ("fix", "fix"),
    ("mtr", "MTR"),
    ("fps", "FPS"),
    ("wfh", "WFH"),
    ("pdf", "PDF"),
    ("ppt", "PPT"),
    ("app", "app"),
    ("api", "API"),
    ("url", "URL"),
    ("sql", "SQL"),
    ("css", "CSS"),
    ("vpn", "VPN"),
    ("ssh", "SSH"),
    ("atm", "ATM"),
    ("hkd", "HKD"),
    ("usd", "USD"),
    ("hku", "HKU"),
    ("hko", "HKO"),
    ("sms", "SMS"),
    ("bug", "bug"),
    ("tag", "tag"),
    ("add", "add"),
    ("pay", "pay"),
    ("buy", "buy"),
    ("ask", "ask"),
    ("try", "try"),
    // 2 chars
    ("ok", "OK"),
];

/// Returns canonical HK display casing for an exact standalone English/acronym word
/// (e.g. `"ok" -> "OK"`, `"mtr" -> "MTR"`, `"payme" -> "PayMe"`, `"wfh" -> "WFH"`, `"whatsapp" -> "WhatsApp"`).
/// Case-insensitive, zero heap allocations.
#[inline]
pub fn hk_english_exact_display(word: &str) -> Option<&'static str> {
    if word.is_empty() || word.len() > 24 || !word.is_ascii() {
        return None;
    }
    let wb = word.as_bytes();
    HK_EXACT_DISPLAY
        .binary_search_by(|(k, _)| cmp_ascii_lower_bytes(k.as_bytes(), wb))
        .ok()
        .map(|idx| HK_EXACT_DISPLAY[idx].1)
}

/// Zero-alloc iterator yielding all curated HK code-switch English prefixes of `input`
/// in longest-match-first order. Requires a non-empty tail after the matched prefix.
pub fn hk_codeswitch_prefixes<'a>(
    input: &'a str,
) -> impl Iterator<Item = (&'static str, usize)> + 'a {
    let ib = input.as_bytes();
    HK_CODESWITCH_WORDS.iter().filter_map(move |&(key, display)| {
        let kb = key.as_bytes();
        if ib.len() > kb.len() && ib[..kb.len()].eq_ignore_ascii_case(kb) {
            Some((display, kb.len()))
        } else {
            None
        }
    })
}

/// Returns `(display_word, matched_prefix_byte_len)` if `input` starts with a curated
/// HK code-switch English word (longest match first, case-insensitive, requires non-empty tail).
#[inline]
pub fn match_hk_codeswitch_prefix(input: &str) -> Option<(&'static str, usize)> {
    if input.len() < 3 || !input.is_ascii() {
        return None;
    }
    hk_codeswitch_prefixes(input).next()
}

#[inline]
fn cmp_ascii_lower_bytes(key_lower: &[u8], raw: &[u8]) -> std::cmp::Ordering {
    let n = key_lower.len().min(raw.len());
    for i in 0..n {
        let rb = raw[i].to_ascii_lowercase();
        match key_lower[i].cmp(&rb) {
            std::cmp::Ordering::Equal => continue,
            ord => return ord,
        }
    }
    key_lower.len().cmp(&raw.len())
}

/// Lookup exact + prefix-completed English matches matching our verified filter rules:
/// - Hides 1–2 letter lowercase & 3-letter non-exact completions.
/// - Allows curated HK proper-cased exact acronyms/brands (`ok -> OK`, `mtr -> MTR`, `payme -> PayMe`, `wfh -> WFH`, etc.).
/// - Allows >= 4 letters, exact 3-letter words, uppercase/mixed-case input (`OK`, `API`, `iPhone`, `macOS`).
/// - Allows exact single-letter uppercase `"I"` / `"A"`.
pub fn lookup_english(
    bundle: &CompiledBundle,
    raw_input: &str,
    exact_limit: usize,
    completion_limit: usize,
) -> (Vec<EnglishMatch>, Vec<EnglishMatch>) {
    if raw_input.is_empty() {
        return (vec![], vec![]);
    }
    let has_upper = raw_input.bytes().any(|b| b.is_ascii_uppercase());
    let len = raw_input.len();
    let lower: Cow<'_, str> = if has_upper {
        Cow::Owned(raw_input.to_lowercase())
    } else {
        Cow::Borrowed(raw_input)
    };

    let mut exact = Vec::new();
    let mut completions = Vec::new();

    // Exact uppercase single-letter "I" / "A"
    if len == 1 && (raw_input == "I" || raw_input == "A") {
        for ei in bundle.exact_english_range(&lower) {
            let e = bundle.read_english(ei);
            let text = bundle.en_text(&e);
            if text == raw_input {
                exact.push(EnglishMatch {
                    text: text.to_string(),
                    is_exact: true,
                    weight: e.weight + 1000,
                });
            }
        }
        return (exact, completions);
    }

    let hk_override = hk_english_exact_display(&lower);
    let want_comp = len >= 4 || (len >= 2 && has_upper);
    let (exact_range, comp_entries) =
        bundle.english_lookup_both(&lower, if want_comp { completion_limit } else { 0 });

    // Check exact matches (also allow curated HK exact overrides like `ok -> OK`, `mtr -> MTR`, `payme -> PayMe`)
    if len >= 3 || has_upper || hk_override.is_some() {
        let mut saw_override = false;
        let mut max_seen_wt = 0u32;
        for ei in exact_range {
            let e = bundle.read_english(ei);
            let text = bundle.en_text(&e);
            let is_hk_canon = hk_override == Some(text);
            if is_hk_canon {
                saw_override = true;
            }
            let case_bonus = if text == raw_input {
                10_000
            } else if is_hk_canon {
                20_000
            } else {
                0
            };
            let wt = e.weight.saturating_add(case_bonus);
            if wt > max_seen_wt {
                max_seen_wt = wt;
            }
            exact.push(EnglishMatch {
                text: text.to_string(),
                is_exact: true,
                weight: wt,
            });
        }
        if let Some(disp) = hk_override {
            let boost_wt = max_seen_wt.saturating_add(30_000).max(100_000);
            if saw_override {
                if let Some(m) = exact.iter_mut().find(|m| m.text == disp) {
                    m.weight = m.weight.max(boost_wt);
                }
            } else if !has_upper || raw_input.eq_ignore_ascii_case(disp) {
                exact.push(EnglishMatch {
                    text: disp.to_string(),
                    is_exact: true,
                    weight: boost_wt,
                });
            }
        }
        exact.sort_by_key(|a| Reverse(a.weight));
        // Prefer exact-case / HK canonical match first, then case-insensitive variant (e.g. `OK`, `ok`)
        exact.dedup_by(|a, b| a.text == b.text);
        exact.truncate(exact_limit);
    }

    // Check prefix completions (only for >= 4 letters or uppercase input)
    if want_comp {
        completions.reserve(comp_entries.len());
        for e in comp_entries {
            let text = bundle.en_text(&e);
            if has_upper
                && !text.starts_with(raw_input)
                && !bundle.en_key(&e).starts_with(lower.as_ref())
            {
                continue;
            }
            completions.push(EnglishMatch {
                text: text.to_string(),
                is_exact: false,
                weight: e.weight,
            });
        }
    }

    (exact, completions)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hk_exact_table_is_sorted_and_unique() {
        for w in HK_EXACT_DISPLAY.windows(2) {
            assert!(
                w[0].0 < w[1].0,
                "HK_EXACT_DISPLAY not strictly sorted: {:?} >= {:?}",
                w[0].0,
                w[1].0
            );
        }
        for &(k, v) in HK_EXACT_DISPLAY {
            assert_eq!(hk_english_exact_display(k), Some(v));
            assert_eq!(hk_english_exact_display(&k.to_ascii_uppercase()), Some(v));
        }
    }

    #[test]
    fn hk_codeswitch_table_is_longest_first_and_matches() {
        for w in HK_CODESWITCH_WORDS.windows(2) {
            assert!(
                w[0].0.len() >= w[1].0.len(),
                "HK_CODESWITCH_WORDS not sorted by len desc: {:?} ({}) < {:?} ({})",
                w[0].0,
                w[0].0.len(),
                w[1].0,
                w[1].0.len()
            );
        }
        assert_eq!(match_hk_codeswitch_prefix("checkhaa"), Some(("check", 5)));
        assert_eq!(match_hk_codeswitch_prefix("sendbeinei"), Some(("send", 4)));
        assert_eq!(match_hk_codeswitch_prefix("callnei"), Some(("call", 4)));
        assert_eq!(match_hk_codeswitch_prefix("oklaa"), Some(("OK", 2)));
        assert_eq!(match_hk_codeswitch_prefix("fixjo"), Some(("fix", 3)));
        assert_eq!(match_hk_codeswitch_prefix("updatejo"), Some(("update", 6)));
        assert_eq!(match_hk_codeswitch_prefix("confirmjo"), Some(("confirm", 7)));
        assert_eq!(match_hk_codeswitch_prefix("canceljo"), Some(("cancel", 6)));
        assert_eq!(match_hk_codeswitch_prefix("bookwai"), Some(("book", 4)));
        assert_eq!(
            match_hk_codeswitch_prefix("whatsappnei"),
            Some(("WhatsApp", 8))
        );
        // Empty tail must return None
        assert_eq!(match_hk_codeswitch_prefix("ok"), None);
        assert_eq!(match_hk_codeswitch_prefix("check"), None);
        assert_eq!(match_hk_codeswitch_prefix("whatsapp"), None);
        // Case-insensitive match
        assert_eq!(
            match_hk_codeswitch_prefix("WhatsAppnei"),
            Some(("WhatsApp", 8))
        );
        assert_eq!(match_hk_codeswitch_prefix("OKlaa"), Some(("OK", 2)));
    }
}
