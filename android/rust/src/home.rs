//! Home screen, built in Rust and drawn by the Android WebView.
use std::{path::Path, time::SystemTime};

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn folder(c1: &str, c2: &str, glyph: &str) -> String {
    format!(r##"<svg viewBox="0 0 72 56" width="72"><path d="M0 8Q0 1 7 1H24L33 9H0Z" fill="{c2}"/><rect y="7" width="72" height="49" rx="6" fill="{c1}"/><path d="{glyph}" fill="none" stroke="#fff" stroke-width="3.5"/></svg>"##)
}

fn ago(t: u64) -> String {
    let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    match now.saturating_sub(t) {
        s if s < 3600 => format!("{} min ago", (s / 60).max(1)),
        s if s < 86400 => format!("{} h ago", s / 3600),
        s => format!("{} d ago", s / 86400),
    }
}

type Files = Vec<(u64, String, u64)>;
static CACHE: std::sync::Mutex<(u64, bool, Files)> = std::sync::Mutex::new((0, false, Vec::new()));

/// Returns the cached newest files at once and rescans in the background when older than a minute.
pub fn recent_files(root: &Path) -> (bool, Files) {
    let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let mut c = CACHE.lock().unwrap();
    if !c.1 && now.saturating_sub(c.0) > 60 {
        c.1 = true;
        let root = root.to_path_buf();
        std::thread::spawn(move || {
            let mut v = Vec::new();
            crate::walk(&root, &root, 4, &mut v);
            v.sort_by(|a, b| b.0.cmp(&a.0));
            v.truncate(50);
            *CACHE.lock().unwrap() = (now, false, v);
        });
    }
    (c.0 == 0, c.2.clone())
}

const QUICK: [(&str, &str, &str, &str, &str); 6] = [
    ("Desktop", "Desktop", "#18b4f5", "#0a84e0", "M25 22H47V38H25ZM36 38V45M29 45H43"),
    ("Downloads", "Download", "#12b98f", "#0a9472", "M36 18V40M27 32L36 41L45 32M26 47H46"),
    ("Documents", "Documents", "#7fa9dc", "#5f86bd", "M24 21H34M24 29H34M24 37H48M24 45H48M40 20H48V30H40Z"),
    ("Videos", "Movies", "#9b55f0", "#7b35d8", "M29 21L49 32L29 43Z"),
    ("Pictures", "Pictures", "#ffc93c", "#f5a800", "M22 45L36 24L50 45Z"),
    ("Music", "Music", "#ef6a7a", "#e0503f", "M33 42V20L47 24M33 42A5 4 0 1 1 33 41"),
];

pub fn render(root: &Path, favorites: &str) -> String {
    let mut h = String::from(r#"<details class="card" open><summary>Quick access</summary><div class="quick">"#);
    for (name, dir, c1, c2, glyph) in QUICK {
        h += &format!(r#"<div data-dir="{dir}">{}<b>{name}</b><small>This device</small></div>"#, folder(c1, c2, glyph));
    }
    h += r#"</div></details><div class="card"><h3>⭐ Favorites ›</h3>"#;
    let favs: Vec<String> = serde_json::from_str(favorites).unwrap_or_default();
    if favs.is_empty() { h += "<small>Tap the star to add your favorite folders.</small>"; }
    for p in favs {
        let n = p.rsplit('/').next().unwrap_or("");
        h += &format!(r#"<button data-go="{}">{}</button>"#, esc(&p), esc(n));
    }
    h += r#"</div><div class="card"><h3 data-go="recent">🕘 Recent ›</h3>"#;
    let (loading, files) = recent_files(root);
    if loading { h += "<small data-wait>Scanning…</small>"; }
    for (t, rel, _) in files.into_iter().filter(|f| root.join(&f.1).exists()).take(8) {
        let full = root.join(&rel).to_string_lossy().into_owned();
        let p = Path::new(&rel);
        let name = p.file_name().unwrap_or_default().to_string_lossy();
        let dir = p.parent().and_then(Path::file_name).unwrap_or_default().to_string_lossy();
        let ext = p.extension().unwrap_or_default().to_string_lossy().to_lowercase();
        let icon = if ["jpg", "jpeg", "png", "webp", "gif"].contains(&ext.as_str()) {
            let url = full.replace('%', "%25").replace('#', "%23").replace('?', "%3F");
            format!(r#"<img loading="lazy" decoding="async" src="https://thumb.local{}">"#, esc(&url))
        } else {
            "<i>📄</i>".into()
        };
        h += &format!(r#"<div class="it" data-open="{f}">{icon}<div><b>{}</b><small>{} • {}</small></div><button data-sel="{f}">⋮</button></div>"#,
            esc(&name), ago(t), esc(&dir), f = esc(&full));
    }
    h + "</div>"
}
