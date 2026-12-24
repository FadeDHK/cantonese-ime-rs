//! Interactive REPL and scripted test harness for JyutIME core engine.

use ime_core::{CompiledBundle, Config, Engine, KeyCode, KeyEvent, UserDb};
use std::io::{self, BufRead, Write};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut data_path = PathBuf::from("data/jyutime.dat");
    let mut eval_inputs: Vec<String> = Vec::new();

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--data" => {
                if let Some(v) = args.get(i + 1) {
                    data_path = PathBuf::from(v);
                    i += 1;
                }
            }
            "--eval" => {
                if let Some(v) = args.get(i + 1) {
                    eval_inputs.push(v.clone());
                    i += 1;
                }
            }
            _ => {}
        }
        i += 1;
    }

    let t0 = Instant::now();
    let bundle = CompiledBundle::load_from_file(&data_path).expect("failed to load jyutime.dat");
    eprintln!(
        "Loaded {} in {:.1} ms ({} phrases, {} English words)",
        data_path.display(),
        t0.elapsed().as_secs_f64() * 1000.0,
        bundle.phrase_count(),
        bundle.english_count(),
    );
    let mut eng = Engine::new(Arc::new(bundle), Config::default(), UserDb::in_memory());

    if !eval_inputs.is_empty() {
        for q in eval_inputs {
            eng.reset();
            let t = Instant::now();
            for ch in q.chars() {
                eng.process_key(KeyEvent::char(ch));
            }
            let us = t.elapsed().as_micros();
            let st = eng.state();
            let cands: Vec<String> = st
                .page_candidates
                .iter()
                .map(|c| {
                    if c.comment.is_empty() {
                        format!("{}.{}", c.label, c.text)
                    } else {
                        format!("{}.{}({})", c.label, c.text, c.comment)
                    }
                })
                .collect();
            println!("{q:12} [{us:5} µs] pre={:?} -> {}", st.preedit, cands.join("  "));
        }
        return;
    }

    println!("JyutIME Rust CLI (type Jyutping/English/=calc/rq/sj, or :q to quit, :shift to toggle ASCII)");
    let stdin = io::stdin();
    let mut stdout = io::stdout();
    loop {
        print!("jyut> ");
        let _ = stdout.flush();
        let mut line = String::new();
        if stdin.lock().read_line(&mut line).unwrap_or(0) == 0 {
            break;
        }
        let s = line.trim_end_matches(&['\r', '\n'][..]);
        if s == ":q" || s == ":quit" {
            break;
        }
        if s == ":shift" {
            let r = eng.handle_shift_tap();
            println!("  ascii_mode = {}", r.state.ascii_mode);
            continue;
        }
        eng.reset();
        for ch in s.chars() {
            eng.process_key(KeyEvent::char(ch));
        }
        let st = eng.state();
        if st.page_candidates.is_empty() {
            println!("  (no candidates)");
        } else {
            let line_out: Vec<String> = st
                .page_candidates
                .iter()
                .map(|c| format!("{}. {}", c.label, c.text))
                .collect();
            println!("  [{}]  {}", st.preedit, line_out.join("   "));
            if st.has_next_page {
                eng.process_key(KeyEvent::key(KeyCode::PageDown));
                let p2: Vec<String> = eng
                    .state()
                    .page_candidates
                    .iter()
                    .map(|c| format!("{}. {}", c.label, c.text))
                    .collect();
                println!("  (p2) {}", p2.join("   "));
            }
        }
    }
}
