//! Date / Time shortcuts and safe pure-Rust recursive-descent calculator (`=expr`).

use chrono::{Datelike, Local, Timelike};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShortcutPriority {
    /// Triggered by `rq`, `/rq`, `ddate`, `/date`, `sj`, `/sj`, `ttime`, `/time`, `xq`, `/xq`, `/fh`, `=expr` -> ranks #1.
    High,
    /// Triggered by exact English `"date"` / `"time"` -> ranks AFTER English words.
    Low,
}

#[derive(Debug, Clone)]
pub struct ShortcutCandidate {
    pub text: String,
    pub comment: String,
    pub priority: ShortcutPriority,
}

const WEEKDAY_HK: [&str; 7] = ["日", "一", "二", "三", "四", "五", "六"];

const HK_SYMBOL_PALETTE: [&str; 18] = [
    "✓", "✗", "→", "←", "↑", "↓", "•", "★", "☆", "℃", "HK$", "—", "…", "±", "×", "÷", "°", "※",
];

pub fn lookup_shortcuts(input: &str) -> Vec<ShortcutCandidate> {
    match input {
        "rq" | "/rq" | "ddate" | "/date" => date_candidates(ShortcutPriority::High),
        "date" => date_candidates(ShortcutPriority::Low),
        "sj" | "/sj" | "ttime" | "/time" => time_candidates(ShortcutPriority::High),
        "time" => time_candidates(ShortcutPriority::Low),
        "xq" | "/xq" | "/week" => weekday_candidates(ShortcutPriority::High),
        "/fh" | "/sym" | "/symbol" => symbol_palette_candidates(ShortcutPriority::High),
        _ if is_calc_input(input) => calc_candidates(&input[1..]),
        _ => vec![],
    }
}

pub fn is_calc_input(input: &str) -> bool {
    let Some(rest) = input.strip_prefix('=') else {
        return false;
    };
    let mut bytes = rest.bytes();
    let Some(first) = bytes.next() else {
        // Bare '=' MUST fall through to punctuator!
        return false;
    };
    if first == b'-' {
        // Allow unary minus like `=-5+10` or `=-(2+3)`, reject bare `=-`.
        let Some(second) = bytes.next() else {
            return false;
        };
        if !(second.is_ascii_digit() || second == b'(' || second == b'.') {
            return false;
        }
    } else if !(first.is_ascii_digit() || first == b'(') {
        return false;
    }
    rest.bytes()
        .all(|b| b.is_ascii_digit() || b"+-*/^().% ".contains(&b))
}

fn date_candidates(priority: ShortcutPriority) -> Vec<ShortcutCandidate> {
    let now = Local::now();
    let y = now.year();
    let m = now.month();
    let d = now.day();
    let wday = WEEKDAY_HK[now.weekday().num_days_from_sunday() as usize];
    vec![
        format!("{y:04}年{m:02}月{d:02}日"),
        format!("{y:04}-{m:02}-{d:02}"),
        format!("{y:04}/{m:02}/{d:02}"),
        format!("{y:04}年{m:02}月{d:02}日 星期{wday}"),
        format!("{d:02}/{m:02}/{y:04}"),
    ]
    .into_iter()
    .map(|text| ShortcutCandidate {
        text,
        comment: String::new(),
        priority,
    })
    .collect()
}

fn time_candidates(priority: ShortcutPriority) -> Vec<ShortcutCandidate> {
    let now = Local::now();
    vec![
        format!("{:02}:{:02}", now.hour(), now.minute()),
        format!("{:02}:{:02}:{:02}", now.hour(), now.minute(), now.second()),
        format!("{:02}時{:02}分", now.hour(), now.minute()),
    ]
    .into_iter()
    .map(|text| ShortcutCandidate {
        text,
        comment: String::new(),
        priority,
    })
    .collect()
}

fn weekday_candidates(priority: ShortcutPriority) -> Vec<ShortcutCandidate> {
    let now = Local::now();
    let y = now.year();
    let m = now.month();
    let d = now.day();
    let wday = WEEKDAY_HK[now.weekday().num_days_from_sunday() as usize];
    vec![
        format!("星期{wday}"),
        format!("週{wday}"),
        format!("禮拜{wday}"),
        format!("{y:04}年{m:02}月{d:02}日 星期{wday}"),
    ]
    .into_iter()
    .map(|text| ShortcutCandidate {
        text,
        comment: String::new(),
        priority,
    })
    .collect()
}

fn symbol_palette_candidates(priority: ShortcutPriority) -> Vec<ShortcutCandidate> {
    HK_SYMBOL_PALETTE
        .iter()
        .map(|&s| ShortcutCandidate {
            text: s.to_string(),
            comment: "符號".to_string(),
            priority,
        })
        .collect()
}

fn format_thousands(int_str: &str) -> Option<String> {
    let (sign, digits) = if let Some(rest) = int_str.strip_prefix('-') {
        ("-", rest)
    } else {
        ("", int_str)
    };
    if digits.len() < 4 || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let mut out = String::with_capacity(int_str.len() + digits.len() / 3);
    out.push_str(sign);
    for (i, ch) in digits.bytes().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch as char);
    }
    Some(out)
}

fn calc_candidates(expr: &str) -> Vec<ShortcutCandidate> {
    let Some(val) = eval_expr(expr) else {
        return vec![];
    };
    if !val.is_finite() {
        return vec![];
    }
    let rounded_int = (val + if val >= 0.0 { 0.5 } else { -0.5 }).trunc();
    let is_int = (val - rounded_int).abs() < 1e-12 && rounded_int.abs() < 1e15;
    let out = if is_int {
        let s = format!("{rounded_int:.0}");
        if s == "-0" {
            "0".to_string()
        } else {
            s
        }
    } else {
        format_sig10(val)
    };
    let mut res = vec![ShortcutCandidate {
        text: out.clone(),
        comment: "計算".to_string(),
        priority: ShortcutPriority::High,
    }];
    if is_int {
        if let Some(comma) = format_thousands(&out) {
            res.push(ShortcutCandidate {
                text: comma,
                comment: "千分位".to_string(),
                priority: ShortcutPriority::High,
            });
        }
    } else if let Some(dot) = out.find('.') {
        if out.len() - dot - 1 > 2 {
            let out2 = format!("{val:.2}");
            if out2 != out {
                res.push(ShortcutCandidate {
                    text: out2,
                    comment: "四捨五入".to_string(),
                    priority: ShortcutPriority::High,
                });
            }
        }
    }
    res
}

fn format_sig10(v: f64) -> String {
    // Format with 10 significant digits matching Lua "%.10g" (e.g. 0.1+0.2 -> "0.3", 10/3 -> "3.333333333")
    if v == 0.0 {
        return "0".to_string();
    }
    let abs = v.abs();
    let exp = abs.log10().floor() as i32;
    if (-4..10).contains(&exp) {
        let dec = (9 - exp).max(0) as usize;
        let s = format!("{v:.dec$}");
        if s.contains('.') {
            s.trim_end_matches('0').trim_end_matches('.').to_string()
        } else {
            s
        }
    } else {
        format!("{v:.9e}")
    }
}

struct Parser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Parser<'a> {
    fn skip_ws(&mut self) {
        while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_whitespace() {
            self.pos += 1;
        }
    }

    fn peek(&mut self) -> Option<u8> {
        self.skip_ws();
        self.bytes.get(self.pos).copied()
    }

    fn parse_expr(&mut self) -> Option<f64> {
        let mut left = self.parse_term()?;
        while let Some(op) = self.peek() {
            match op {
                b'+' => {
                    self.pos += 1;
                    left += self.parse_term()?;
                }
                b'-' => {
                    self.pos += 1;
                    left -= self.parse_term()?;
                }
                _ => break,
            }
        }
        Some(left)
    }

    fn parse_term(&mut self) -> Option<f64> {
        let mut left = self.parse_unary()?;
        while let Some(op) = self.peek() {
            match op {
                b'*' => {
                    self.pos += 1;
                    left *= self.parse_unary()?;
                }
                b'/' => {
                    self.pos += 1;
                    let rhs = self.parse_unary()?;
                    if rhs == 0.0 {
                        return None;
                    }
                    left /= rhs;
                }
                // Implicit multiplication: `2(3+4)` or `(1+2)(3+4)` or `(1+2)3`
                b'(' => {
                    left *= self.parse_power()?;
                }
                b'0'..=b'9' | b'.' => {
                    left *= self.parse_power()?;
                }
                _ => break,
            }
        }
        Some(left)
    }

    fn parse_unary(&mut self) -> Option<f64> {
        match self.peek() {
            Some(b'+') => {
                self.pos += 1;
                self.parse_unary()
            }
            Some(b'-') => {
                self.pos += 1;
                Some(-self.parse_unary()?)
            }
            _ => self.parse_power(),
        }
    }

    fn parse_power(&mut self) -> Option<f64> {
        let base = self.parse_primary()?;
        if self.peek() == Some(b'^') {
            self.pos += 1;
            let exp = self.parse_unary()?;
            Some(base.powf(exp))
        } else {
            Some(base)
        }
    }

    fn parse_primary(&mut self) -> Option<f64> {
        match self.peek()? {
            b'(' => {
                self.pos += 1;
                let v = self.parse_expr()?;
                if self.peek() != Some(b')') {
                    return None;
                }
                self.pos += 1;
                if self.peek() == Some(b'%') {
                    self.pos += 1;
                    Some(v / 100.0)
                } else {
                    Some(v)
                }
            }
            b'0'..=b'9' | b'.' => {
                let start = self.pos;
                let mut seen_dot = false;
                while self.pos < self.bytes.len() {
                    let b = self.bytes[self.pos];
                    if b.is_ascii_digit() {
                        self.pos += 1;
                    } else if b == b'.' && !seen_dot {
                        seen_dot = true;
                        self.pos += 1;
                    } else {
                        break;
                    }
                }
                let num_str = std::str::from_utf8(&self.bytes[start..self.pos]).ok()?;
                let mut val: f64 = num_str.parse().ok()?;
                if self.peek() == Some(b'%') {
                    self.pos += 1;
                    val /= 100.0;
                }
                Some(val)
            }
            _ => None,
        }
    }
}

pub fn eval_expr(expr: &str) -> Option<f64> {
    let mut p = Parser {
        bytes: expr.as_bytes(),
        pos: 0,
    };
    let val = p.parse_expr()?;
    p.skip_ws();
    if p.pos != p.bytes.len() {
        return None;
    }
    Some(val)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calc_basics() {
        assert!(!is_calc_input("="));
        assert!(!is_calc_input("=-"));
        assert!(is_calc_input("=125*8"));
        assert!(is_calc_input("=(1+2)*3"));
        assert!(is_calc_input("=-5+10"));
        let mul = lookup_shortcuts("=125*8");
        assert_eq!(mul[0].text, "1000");
        assert_eq!(mul[1].text, "1,000");
        assert_eq!(lookup_shortcuts("=100*12%")[0].text, "12");
        assert_eq!(lookup_shortcuts("=0.1+0.2")[0].text, "0.3");
        assert_eq!(lookup_shortcuts("=2^10")[0].text, "1024");
        assert_eq!(lookup_shortcuts("=-5+10")[0].text, "5");
        assert_eq!(lookup_shortcuts("=2(3+4)")[0].text, "14");
        assert_eq!(lookup_shortcuts("=(1+2)(3+4)")[0].text, "21");
        let div = lookup_shortcuts("=10/3");
        assert_eq!(div[0].text, "3.333333333");
        assert_eq!(div[1].text, "3.33");
        assert_eq!(div.len(), 2);
        assert!(lookup_shortcuts("=1/0").is_empty());
        assert!(lookup_shortcuts("=(").is_empty());
    }

    #[test]
    fn hk_offline_shortcuts() {
        let rq = lookup_shortcuts("/rq");
        assert!(!rq.is_empty());
        assert_eq!(rq[0].priority, ShortcutPriority::High);
        assert!(rq[0].text.contains('年'));
        assert!(rq.iter().any(|c| c.text.contains('/')));

        let sj = lookup_shortcuts("/sj");
        assert!(!sj.is_empty());
        assert!(sj[0].text.contains(':'));
        assert!(sj.iter().any(|c| c.text.contains('時')));

        let xq = lookup_shortcuts("xq");
        assert!(xq[0].text.starts_with("星期"));
        assert_eq!(lookup_shortcuts("/xq")[0].text, xq[0].text);

        let fh = lookup_shortcuts("/fh");
        assert!(fh.iter().any(|c| c.text == "✓"));
        assert!(fh.iter().any(|c| c.text == "HK$"));
        assert!(fh.iter().any(|c| c.text == "℃"));
        assert!(fh.iter().any(|c| c.text == "…"));
    }
}
