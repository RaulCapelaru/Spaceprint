#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    En,
    Ro,
}

impl Lang {
    pub fn label(self) -> &'static str {
        match self {
            Lang::En => "English",
            Lang::Ro => "Română",
        }
    }
    pub fn code(self) -> &'static str {
        match self {
            Lang::En => "en",
            Lang::Ro => "ro",
        }
    }
    pub fn from_code(s: &str) -> Lang {
        if s.trim() == "ro" {
            Lang::Ro
        } else {
            Lang::En
        }
    }
}

/// Inline translation: `tr(lang, "English", "Română")`.
pub fn tr(l: Lang, en: &'static str, ro: &'static str) -> &'static str {
    match l {
        Lang::En => en,
        Lang::Ro => ro,
    }
}

pub fn fmt_time(secs: u64) -> String {
    if secs == 0 {
        return String::new();
    }
    chrono::DateTime::from_timestamp(secs as i64, 0)
        .map(|d| d.with_timezone(&chrono::Local).format("%Y-%m-%d %H:%M").to_string())
        .unwrap_or_default()
}

pub fn fmt_n(l: Lang, n: u64) -> String {
    let sep = if l == Lang::En { ',' } else { '.' };
    let s = n.to_string();
    let mut out = String::new();
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(sep);
        }
        out.push(ch);
    }
    out
}

fn config_path() -> Option<std::path::PathBuf> {
    let base = std::env::var_os("APPDATA").or_else(|| std::env::var_os("HOME"))?;
    Some(std::path::PathBuf::from(base).join("Spaceprint").join("lang.txt"))
}

pub fn load_lang() -> Lang {
    config_path()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .map(|s| Lang::from_code(&s))
        .unwrap_or(Lang::En)
}

pub fn save_lang(l: Lang) {
    if let Some(p) = config_path() {
        if let Some(d) = p.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let _ = std::fs::write(p, l.code());
    }
}

/// 1.28M / 12.3k style counts for small cards.
pub fn fmt_compact(n: u64) -> String {
    match n {
        0..=9_999 => n.to_string(),
        10_000..=999_999 => format!("{:.1}k", n as f64 / 1e3),
        _ => format!("{:.2}M", n as f64 / 1e6),
    }
}
