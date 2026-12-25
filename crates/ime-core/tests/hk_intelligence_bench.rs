//! Hong Kong Cantonese IME Intelligence Benchmark (`hk_intelligence_scoreboard`).
//!
//! Covers 8 realistic HK typing categories (~120 cases):
//!   Cat 1: Everyday HK spoken sentences & 2–4 char colloquial phrases
//!   Cat 2: Cantonese A-not-A grammar
//!   Cat 3: Sentence-final particles
//!   Cat 4: HK lazy & non-standard spelling (ch/sh/j, eu/eo, yu/u, n/l, ng/∅, aa/a, y/j)
//!   Cat 5: Fast-typing typos, transpositions & doubled final keys
//!   Cat 6: HK English-Cantonese code-switching & proper HK English casing
//!   Cat 7: Cantonese initials / abbreviations
//!   Cat 8: Contextual post-commit prediction, smart numeric punctuation & auto-phrase learning
//!
//! Run:
//!   cargo test -p ime-core --test hk_intelligence_bench --release -- --nocapture

use ime_core::{CompiledBundle, Config, Engine, KeyCode, KeyEvent, UserDb};
use std::path::PathBuf;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Category {
    SpokenEveryday,
    ANotAGrammar,
    FinalParticles,
    LazySpelling,
    TyposTranspositions,
    CodeSwitchAndEnglish,
    InitialsAbbrev,
    ContextPunctLearning,
}

impl Category {
    fn label(self) -> &'static str {
        match self {
            Self::SpokenEveryday => "Cat 1: Spoken HK Sentences & Phrases",
            Self::ANotAGrammar => "Cat 2: Cantonese A-not-A Grammar",
            Self::FinalParticles => "Cat 3: Sentence-Final Particles",
            Self::LazySpelling => "Cat 4: HK Lazy & Non-Standard Spelling",
            Self::TyposTranspositions => "Cat 5: Fast-Typing Typos & Swaps",
            Self::CodeSwitchAndEnglish => "Cat 6: Code-Switch & HK English Casing",
            Self::InitialsAbbrev => "Cat 7: Cantonese Initials / Abbrevs",
            Self::ContextPunctLearning => "Cat 8: Context Pred, Punct & Learning",
        }
    }

    fn owner(self) -> &'static str {
        match self {
            Self::SpokenEveryday => "@hk-ranking",
            Self::ANotAGrammar => "@hk-ranking",
            Self::FinalParticles => "@hk-ranking",
            Self::LazySpelling => "@fuzzy-codeswitch/@hk-ranking",
            Self::TyposTranspositions => "@fuzzy-codeswitch/@hk-ranking",
            Self::CodeSwitchAndEnglish => "@fuzzy-codeswitch/@hk-ranking/@ux-predict",
            Self::InitialsAbbrev => "@hk-ranking",
            Self::ContextPunctLearning => "@ux-predict",
        }
    }
}

struct QueryCase {
    cat: Category,
    input: &'static str,
    /// Acceptable expected outputs (first is canonical).
    expected: &'static [&'static str],
    /// If true, compare case-sensitively (for HK English casing like `OK`, `WhatsApp`, `MTR`).
    case_sensitive: bool,
}

struct CaseResult {
    cat: Category,
    input: String,
    expected_desc: String,
    rank: Option<usize>, // 1-based rank across top 27 (3 pages)
    top3: Vec<String>,
}

fn load_engine() -> Engine {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let dat = manifest.join("../../data/jyutime.dat");
    let bundle = CompiledBundle::load_from_file(&dat).expect("failed to load jyutime.dat");
    Engine::new(Arc::new(bundle), Config::default(), UserDb::in_memory())
}

fn type_and_collect(eng: &mut Engine, input: &str, max_pages: usize) -> Vec<String> {
    eng.reset();
    for ch in input.chars() {
        eng.process_key(KeyEvent::char(ch));
    }
    let st = eng.state();
    let mut all: Vec<String> = st.page_candidates.into_iter().map(|c| c.text).collect();
    for _ in 1..max_pages {
        if !eng.state().has_next_page {
            break;
        }
        eng.process_key(KeyEvent::key(KeyCode::PageDown));
        all.extend(eng.state().page_candidates.into_iter().map(|c| c.text));
    }
    all
}

fn matches_expected(cand: &str, expected: &[&str], case_sensitive: bool) -> bool {
    if case_sensitive {
        expected.contains(&cand)
    } else {
        let cand_low = cand.to_lowercase();
        expected.iter().any(|&e| cand_low == e.to_lowercase())
    }
}

fn query_cases() -> Vec<QueryCase> {
    let mut v = Vec::new();
    let mut add = |cat, input, expected: &'static [&'static str], cs: bool| {
        v.push(QueryCase {
            cat,
            input,
            expected,
            case_sensitive: cs,
        });
    };

    // -----------------------------------------------------------------------
    // Cat 1: Everyday HK spoken sentences & 2–4 char colloquial phrases (25)
    // -----------------------------------------------------------------------
    let c1 = Category::SpokenEveryday;
    add(c1, "ngoseungheuisikfaan", &["我想去食飯"], false);
    add(c1, "yigaahougui", &["而家好攰"], false);
    add(c1, "ngoheuisikfaanlaa", &["我去食飯啦"], false);
    add(c1, "camyatmgoinei", &["尋日唔該你"], false);
    add(c1, "neisikjofaanmei", &["你食咗飯未"], false);
    add(c1, "ngodeiheuiyamcaa", &["我哋去飲茶"], false);
    add(c1, "neihaibindou", &["你喺邊度"], false);
    add(c1, "hounoimougin", &["好耐冇見"], false);
    add(c1, "mhouyisi", &["唔好意思"], false);
    add(c1, "moumantai", &["冇問題"], false);
    add(c1, "seungheui", &["想去"], false);
    add(c1, "seungtai", &["想睇"], false);
    add(c1, "bunye", &["半夜"], false);
    add(c1, "gamnei", &["咁你"], false);
    add(c1, "yigaa", &["而家"], false);
    add(c1, "mgoi", &["唔該"], false);
    add(c1, "mgoisai", &["唔該晒"], false);
    add(c1, "wangan", &["搵緊", "揾緊"], false);
    add(c1, "cisin", &["痴線", "癡線"], false);
    add(c1, "houzeng", &["好正"], false);
    add(c1, "hougui", &["好攰"], false);
    add(c1, "haibin", &["喺邊"], false);
    add(c1, "dimgaai", &["點解"], false);
    add(c1, "sikfaan", &["食飯"], false);
    add(c1, "yamcaa", &["飲茶"], false);
    add(c1, "faangung", &["返工"], false);
    add(c1, "fonggung", &["放工"], false);

    // -----------------------------------------------------------------------
    // Cat 2: Cantonese A-not-A grammar (16)
    // -----------------------------------------------------------------------
    let c2 = Category::ANotAGrammar;
    add(c2, "dakmdak", &["得唔得"], false);
    add(c2, "haimhai", &["係唔係"], false);
    add(c2, "yaumou", &["有冇"], false);
    add(c2, "houmhou", &["好唔好"], false);
    add(c2, "zimzi", &["知唔知"], false);
    add(c2, "heuimheui", &["去唔去"], false);
    add(c2, "sikmsik", &["食唔食"], false);
    add(c2, "seungmseung", &["想唔想"], false);
    add(c2, "saimsai", &["使唔使", "駛唔駛"], false);
    add(c2, "ngaammngaam", &["啱唔啱"], false);
    add(c2, "gaumgau", &["夠唔夠"], false);
    add(c2, "mingmming", &["明唔明"], false);
    add(c2, "homhoji", &["可唔可以"], false);
    add(c2, "zoumzou", &["做唔做"], false);
    add(c2, "maaimmaai", &["買唔買"], false);
    add(c2, "taimtai", &["睇唔睇"], false);

    // -----------------------------------------------------------------------
    // Cat 3: Sentence-final particles (15)
    // -----------------------------------------------------------------------
    let c3 = Category::FinalParticles;
    add(c3, "houlaa", &["好啦", "好喇"], false);
    add(c3, "houaa", &["好呀", "好啊"], false);
    add(c3, "hailo", &["係囉"], false);
    add(c3, "haiwo", &["係喎"], false);
    add(c3, "haime", &["係咩"], false);
    add(c3, "haimaa", &["係嘛", "係嗎"], false);
    add(c3, "gamze", &["咁啫"], false);
    add(c3, "haigaa", &["係㗎", "係架"], false);
    add(c3, "haigwaa", &["係啩"], false);
    add(c3, "haigaamaa", &["係㗎嘛", "係架嘛"], false);
    add(c3, "hailaigaa", &["係嚟㗎", "係黎㗎"], false);
    add(c3, "zausinlaa", &["走先啦"], false);
    add(c3, "sikfaansinlaa", &["食飯先啦"], false);
    add(c3, "heuisinlaa", &["去先啦"], false);
    add(c3, "mgoisailaa", &["唔該晒啦"], false);

    // -----------------------------------------------------------------------
    // Cat 4: HK lazy & non-standard spelling (18)
    // -----------------------------------------------------------------------
    let c4 = Category::LazySpelling;
    add(c4, "chut", &["出"], false);
    add(c4, "shui", &["水"], false);
    add(c4, "cheung", &["張"], false);
    add(c4, "shun", &["信"], false);
    add(c4, "jaumou", &["有冇"], false);
    add(c4, "jigaa", &["而家"], false);
    add(c4, "mhoujisi", &["唔好意思"], false);
    add(c4, "seungheoi", &["想去"], false);
    add(c4, "heoidou", &["去到"], false);
    add(c4, "huidou", &["去到"], false);
    add(c4, "leung", &["兩"], false);
    add(c4, "duen", &["短"], false);
    add(c4, "huet", &["血"], false);
    add(c4, "lei", &["你"], false);
    add(c4, "o", &["我"], false);
    add(c4, "yiga", &["而家"], false);
    add(c4, "houa", &["好呀", "好啊"], false);
    add(c4, "yinggoi", &["應該"], false);

    // -----------------------------------------------------------------------
    // Cat 5: Fast-typing typos, transpositions & doubled final keys (12)
    // -----------------------------------------------------------------------
    let c5 = Category::TyposTranspositions;
    add(c5, "ngoseugn", &["我想"], false);
    add(c5, "mogi", &["唔該"], false);
    add(c5, "heiu", &["去"], false);
    add(c5, "sikfana", &["食飯"], false);
    add(c5, "gmanei", &["咁你"], false);
    add(c5, "mgoii", &["唔該"], false);
    add(c5, "seugnheui", &["想去"], false);
    add(c5, "ngoseunghui", &["我想去"], false);
    add(c5, "mhouyisii", &["唔好意思"], false);
    add(c5, "sikfaann", &["食飯"], false);
    add(c5, "haibni", &["喺邊"], false);
    add(c5, "yaumuo", &["有冇"], false);

    // -----------------------------------------------------------------------
    // Cat 6: HK English-Cantonese code-switching & proper HK English casing (18)
    // -----------------------------------------------------------------------
    let c6 = Category::CodeSwitchAndEnglish;
    add(c6, "checkhaa", &["check 吓", "check吓"], false);
    add(c6, "sendbeinei", &["send 畀你", "send畀你"], false);
    add(c6, "callnei", &["call 你", "call你"], false);
    add(c6, "oklaa", &["OK 啦", "OK啦", "ok 啦"], false);
    add(c6, "fixjo", &["fix 咗", "fix咗"], false);
    add(c6, "updatejo", &["update 咗", "update咗"], false);
    add(c6, "confirmjo", &["confirm 咗", "confirm咗"], false);
    add(c6, "canceljo", &["cancel 咗", "cancel咗"], false);
    add(c6, "bookwai", &["book 位", "book位"], false);
    add(c6, "whatsappnei", &["WhatsApp 你", "WhatsApp你"], true);
    // Pure HK English proper casing (case-sensitive!)
    add(c6, "ok", &["OK"], true);
    add(c6, "whatsapp", &["WhatsApp"], true);
    add(c6, "mtr", &["MTR"], true);
    add(c6, "payme", &["PayMe"], true);
    add(c6, "fps", &["FPS"], true);
    add(c6, "wfh", &["WFH"], true);
    add(c6, "pdf", &["PDF"], true);
    add(c6, "github", &["GitHub"], true);

    // -----------------------------------------------------------------------
    // Cat 7: Cantonese initials / abbreviations (12)
    // -----------------------------------------------------------------------
    let c7 = Category::InitialsAbbrev;
    add(c7, "mgs", &["唔該晒"], false);
    add(c7, "yg", &["而家"], false);
    add(c7, "mh", &["唔係"], false);
    add(c7, "ms", &["唔使", "唔駛"], false);
    add(c7, "mz", &["唔知"], false);
    add(c7, "mm", &["唔明"], false);
    add(c7, "dg", &["點解"], false);
    add(c7, "mmt", &["冇問題"], false);
    add(c7, "mhys", &["唔好意思"], false);
    add(c7, "gmy", &["咁樣"], false);
    add(c7, "dmd", &["得唔得"], false);
    add(c7, "ym", &["有冇"], false);

    v
}

/// Evaluate Cat 8: contextual post-commit prediction, smart punctuation & auto-phrase learning.
fn run_cat8_cases(eng: &mut Engine) -> Vec<CaseResult> {
    let mut results = Vec::new();
    let cat = Category::ContextPunctLearning;

    // 1. Contextual post-commit predictions (commit via typing word + Space, or direct commit check)
    let pred_cases: &[(&str, &str, &[&str])] = &[
        ("mgoi", "唔該", &["晒", "你", "幫手"]),
        ("yigaa", "而家", &["好", "去", "喺", "仲", "未", "唔"]),
        ("gamyat", "今日", &["好", "有", "唔", "去", "係", "天氣"]),
        ("tingyat", "聽日", &["見", "去", "有", "唔", "返工", "再"]),
        ("cingman", "請問", &["有冇", "呢度", "你", "點", "係唔係", "可唔可以"]),
    ];
    for &(code, expected_word, expected_preds) in pred_cases {
        eng.reset();
        let all = type_and_collect(eng, code, 3);
        let commit_idx = all.iter().position(|c| c == expected_word);
        let preds = if let Some(idx) = commit_idx {
            // Reset and retype to select exact candidate
            eng.reset();
            for ch in code.chars() {
                eng.process_key(KeyEvent::char(ch));
            }
            let page = idx / 9;
            let on_page = idx % 9;
            for _ in 0..page {
                eng.process_key(KeyEvent::key(KeyCode::PageDown));
            }
            let digit = char::from_digit((on_page + 1) as u32, 10).unwrap();
            let resp = eng.process_key(KeyEvent::char(digit));
            let _ = resp;
            let st = eng.state();
            if st.is_prediction {
                st.page_candidates.into_iter().map(|c| c.text).collect()
            } else {
                vec![]
            }
        } else {
            vec![]
        };
        let rank = preds
            .iter()
            .position(|p| expected_preds.iter().any(|e| p == e || p.starts_with(e)))
            .map(|i| i + 1);
        results.push(CaseResult {
            cat,
            input: format!("pred({expected_word})"),
            expected_desc: expected_preds.join("/"),
            rank,
            top3: preds.into_iter().take(3).collect(),
        });
    }

    // 2. Smart numeric punctuation in Chinese mode (`3.14`, `12:30`, `1,000`)
    for &(seq, expected) in &[
        ("3.14", "3.14"),
        ("12:30", "12:30"),
        ("1,000", "1,000"),
    ] {
        eng.reset();
        let mut out = String::new();
        for ch in seq.chars() {
            let r = eng.process_key(KeyEvent::char(ch));
            if let Some(t) = r.commit_text {
                out.push_str(&t);
            } else if !r.handled {
                out.push(ch);
            }
        }
        let ok = out == expected;
        results.push(CaseResult {
            cat,
            input: format!("punct({seq})"),
            expected_desc: expected.to_string(),
            rank: if ok { Some(1) } else { None },
            top3: vec![out],
        });
    }

    // 3. Auto-phrase learning across partial commits (`我想` + `去食飯` -> retype `ngoseungheuisikfaan`)
    {
        eng.reset();
        let full_code = "ngoseungheuisikfaan";
        let mut committed = String::new();
        // Force a 2-step partial commit by typing `ngoseung` -> pick `我想`, then `heuisikfaan` -> pick `去食飯`
        // First check if a single composition partial-commit works:
        for ch in full_code.chars() {
            eng.process_key(KeyEvent::char(ch));
        }
        // Navigate to a partial candidate (`我想` or any shorter match) if available
        let mut found_partial = false;
        'outer: for _page in 0..5 {
            let st = eng.state();
            for (i, c) in st.page_candidates.iter().enumerate() {
                if c.text == "我想" {
                    let digit = char::from_digit((i + 1) as u32, 10).unwrap();
                    let r = eng.process_key(KeyEvent::char(digit));
                    if let Some(t) = r.commit_text {
                        committed.push_str(&t);
                    }
                    found_partial = true;
                    break 'outer;
                }
            }
            if !st.has_next_page {
                break;
            }
            eng.process_key(KeyEvent::key(KeyCode::PageDown));
        }
        if found_partial && !eng.state().preedit.is_empty() {
            let r = eng.process_key(KeyEvent::key(KeyCode::Space));
            if let Some(t) = r.commit_text {
                committed.push_str(&t);
            }
        }
        // Also test via explicit 2-step check: commit a non-top-1 phrase `我想去` then `食飯`
        let top_after = type_and_collect(eng, full_code, 3);
        let rank = top_after.iter().position(|c| c == "我想去食飯").map(|i| i + 1);
        results.push(CaseResult {
            cat,
            input: "auto_learn(我想+去食飯)".to_string(),
            expected_desc: "我想去食飯".to_string(),
            rank: if found_partial { rank } else { None },
            top3: if found_partial {
                top_after.into_iter().take(3).collect()
            } else {
                vec![format!("(no partial '我想' offered; committed={committed:?})")]
            },
        });
    }

    // 4. Self-healing correction check: commit #1 for `seungheoi`, backspace, retype, commit `想去` twice, verify #1
    {
        eng.reset();
        let code = "seungheoi";
        let before = type_and_collect(eng, code, 3);
        let first_is_target = before.first().map(|s| s.as_str()) == Some("想去");
        let (rank, top3) = if !first_is_target {
            // Simulate user committing wrong #1, hitting backspace, retyping and picking `想去`
            let _ = eng.process_key(KeyEvent::key(KeyCode::Space));
            let _ = eng.process_key(KeyEvent::key(KeyCode::BackSpace));
            let _ = eng.process_key(KeyEvent::key(KeyCode::BackSpace));
            let list = type_and_collect(eng, code, 3);
            if let Some(idx) = list.iter().position(|c| c == "想去") {
                eng.reset();
                for ch in code.chars() {
                    eng.process_key(KeyEvent::char(ch));
                }
                for _ in 0..(idx / 9) {
                    eng.process_key(KeyEvent::key(KeyCode::PageDown));
                }
                let digit = char::from_digit(((idx % 9) + 1) as u32, 10).unwrap();
                let _ = eng.process_key(KeyEvent::char(digit));
            }
            let after = type_and_collect(eng, code, 3);
            let r = after.iter().position(|c| c == "想去").map(|i| i + 1);
            (r, after.into_iter().take(3).collect())
        } else {
            (Some(1), before.into_iter().take(3).collect())
        };
        results.push(CaseResult {
            cat,
            input: "self_heal(seungheoi->想去)".to_string(),
            expected_desc: "想去".to_string(),
            rank,
            top3,
        });
    }

    results
}

fn evaluate_all() -> Vec<CaseResult> {
    let mut eng = load_engine();
    let cases = query_cases();
    let mut results = Vec::with_capacity(cases.len() + 10);

    for qc in cases {
        let cands = type_and_collect(&mut eng, qc.input, 3);
        let rank = cands
            .iter()
            .position(|c| matches_expected(c, qc.expected, qc.case_sensitive))
            .map(|i| i + 1);
        results.push(CaseResult {
            cat: qc.cat,
            input: qc.input.to_string(),
            expected_desc: qc.expected.join("/"),
            rank,
            top3: cands.into_iter().take(3).collect(),
        });
    }

    // Fresh engine for Cat 8 stateful checks so earlier queries don't pollute UserDb
    let mut eng8 = load_engine();
    results.extend(run_cat8_cases(&mut eng8));
    results
}

fn print_scoreboard(results: &[CaseResult]) {
    let cats = [
        Category::SpokenEveryday,
        Category::ANotAGrammar,
        Category::FinalParticles,
        Category::LazySpelling,
        Category::TyposTranspositions,
        Category::CodeSwitchAndEnglish,
        Category::InitialsAbbrev,
        Category::ContextPunctLearning,
    ];

    let total = results.len();
    let top1 = results.iter().filter(|r| r.rank == Some(1)).count();
    let top3 = results
        .iter()
        .filter(|r| r.rank.is_some_and(|x| x <= 3))
        .count();
    let found = results.iter().filter(|r| r.rank.is_some()).count();
    let mrr: f64 = results
        .iter()
        .map(|r| r.rank.map(|x| 1.0 / x as f64).unwrap_or(0.0))
        .sum::<f64>()
        / total.max(1) as f64;

    println!("\n==================== HK CANTONESE IME INTELLIGENCE SCOREBOARD ====================");
    println!(
        "{:<42} {:>3} {:>9} {:>9} {:>7}  Owner",
        "Category", "N", "Top-1", "Top-3", "MRR"
    );
    println!("{}", "-".repeat(100));

    for cat in cats {
        let sub: Vec<&CaseResult> = results.iter().filter(|r| r.cat == cat).collect();
        let n = sub.len();
        let c1 = sub.iter().filter(|r| r.rank == Some(1)).count();
        let c3 = sub
            .iter()
            .filter(|r| r.rank.is_some_and(|x| x <= 3))
            .count();
        let cmrr: f64 = sub
            .iter()
            .map(|r| r.rank.map(|x| 1.0 / x as f64).unwrap_or(0.0))
            .sum::<f64>()
            / n.max(1) as f64;
        println!(
            "{:<42} {:>3} {:>2}/{:<2} {:>3.0}% {:>2}/{:<2} {:>3.0}% {:>6.3}  {}",
            cat.label(),
            n,
            c1,
            n,
            100.0 * c1 as f64 / n.max(1) as f64,
            c3,
            n,
            100.0 * c3 as f64 / n.max(1) as f64,
            cmrr,
            cat.owner()
        );
    }

    println!("{}", "-".repeat(100));
    println!(
        "{:<42} {:>3} {:>3}/{:<3} {:>4.1}% {:>3}/{:<3} {:>4.1}% {:>6.3}  (Found {found}/{total})",
        "OVERALL",
        total,
        top1,
        total,
        100.0 * top1 as f64 / total.max(1) as f64,
        top3,
        total,
        100.0 * top3 as f64 / total.max(1) as f64,
        mrr
    );

    println!("\n--- FAILING / NON-TOP-1 CASES ---");
    for cat in cats {
        let fails: Vec<&CaseResult> = results
            .iter()
            .filter(|r| r.cat == cat && r.rank != Some(1))
            .collect();
        if fails.is_empty() {
            continue;
        }
        println!("\n[{}] ({} non-Top-1):", cat.label(), fails.len());
        for f in fails {
            let rank_str = match f.rank {
                Some(r) => format!("#{r}"),
                None => "MISS".to_string(),
            };
            println!(
                "  {:<26} exp={:<16} rank={:<5} top3={:?}",
                f.input, f.expected_desc, rank_str, f.top3
            );
        }
    }
    println!("==================================================================================\n");
}

/// Non-failing scoreboard test: prints full BEFORE/AFTER metrics cleanly.
#[test]
fn hk_intelligence_scoreboard() {
    let results = evaluate_all();
    print_scoreboard(&results);
}

/// Strict post-upgrade intelligence gate (run manually with `--ignored`).
#[test]
#[ignore]
fn hk_intelligence_strict_targets() {
    let results = evaluate_all();
    print_scoreboard(&results);
    let total = results.len();
    let top1 = results.iter().filter(|r| r.rank == Some(1)).count();
    let top3 = results
        .iter()
        .filter(|r| r.rank.is_some_and(|x| x <= 3))
        .count();
    let top1_pct = 100.0 * top1 as f64 / total as f64;
    let top3_pct = 100.0 * top3 as f64 / total as f64;
    let mrr: f64 = results
        .iter()
        .map(|r| r.rank.map(|x| 1.0 / x as f64).unwrap_or(0.0))
        .sum::<f64>()
        / total as f64;
    assert!(top1_pct >= 85.0, "Top-1% {top1_pct:.1}% < 85.0% target");
    assert!(top3_pct >= 94.0, "Top-3% {top3_pct:.1}% < 94.0% target");
    assert!(mrr >= 0.88, "MRR {mrr:.3} < 0.880 target");
}
