use std::fs;

pub fn normalize_netscape_domain(domain: &str, name: &str) -> (String, &'static str) {
    let trimmed = domain.trim();
    let bare = trimmed.trim_start_matches('.');
    if name.starts_with("__Host-") {
        return (bare.to_string(), "FALSE");
    }
    if trimmed.starts_with('.') {
        return (trimmed.to_string(), "TRUE");
    }
    let lower = bare.to_ascii_lowercase();
    if matches!(
        lower.as_str(),
        "youtube.com" | "google.com" | "youtu.be" | "googlevideo.com"
    ) {
        return (format!(".{lower}"), "TRUE");
    }
    (trimmed.to_string(), "FALSE")
}

/// Repairs Netscape `cookies.txt` files where apex domains (`youtube.com`, `google.com`)
/// were saved as host-only (`FALSE`), preventing `yt-dlp` from sending auth cookies to
/// `www.youtube.com`.
pub fn repair_netscape_cookies_file(path: &str) {
    let Ok(contents) = fs::read_to_string(path) else {
        return;
    };
    let mut changed = false;
    let mut out = String::with_capacity(contents.len() + 64);

    for raw_line in contents.lines() {
        let trimmed = raw_line.trim_end_matches('\r');
        let (prefix, body) = if let Some(rest) = trimmed.strip_prefix("#HttpOnly_") {
            ("#HttpOnly_", rest)
        } else {
            ("", trimmed)
        };

        if body.is_empty() || body.starts_with('#') {
            out.push_str(trimmed);
            out.push('\n');
            continue;
        }

        let cols: Vec<&str> = body.split('\t').collect();
        if cols.len() >= 7 {
            let (norm_domain, norm_subdomains) = normalize_netscape_domain(cols[0], cols[5]);
            if norm_domain != cols[0] || norm_subdomains != cols[1] {
                changed = true;
                out.push_str(prefix);
                out.push_str(&norm_domain);
                out.push('\t');
                out.push_str(norm_subdomains);
                for col in &cols[2..] {
                    out.push('\t');
                    out.push_str(col);
                }
                out.push('\n');
                continue;
            }
        }

        out.push_str(trimmed);
        out.push('\n');
    }

    if changed {
        let _ = fs::write(path, out);
    }
}
