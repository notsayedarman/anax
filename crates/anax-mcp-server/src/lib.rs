//! Wiki-restricted search shared by the MCP server.
//!
//! Internet access (when the operator allows it) is limited to wiki and
//! knowledge sites. Nothing else on the internet is reachable.

pub mod server;

/// Domains the MCP server may fetch. Read-only internet access is limited to
/// these wiki and knowledge sites; nothing else on the internet is reachable.
pub const WIKI_DOMAINS: &[&str] = &[
    "wikipedia.org",
    "encyclopedia.com",
    "scholarpedia.org",
    "citizendium.org",
    "eol.org",
    "wikiversity.org",
    "wikibooks.org",
    "wikisource.org",
    "wiktionary.org",
    "wikidata.org",
    "wiki.archlinux.org",
    "wiki.gentoo.org",
    "wiki.nixos.org",
    "wiki.debian.org",
    "wiki.ubuntu.com",
    "fedoraproject.org",
    "wiki.python.org",
    "www.emacswiki.org",
    "emacswiki.org",
    "vim.fandom.com",
    "wiki.freebsd.org",
    "wiki.rust-lang.org",
    "kubernetes.io",
    "ncatlab.org",
    "mathworld.wolfram.com",
    "proofwiki.org",
    "planetmath.org",
    "openwetware.org",
    "metaculus.com",
    "minecraft.wiki",
    "www.fandom.com",
    "fandom.com",
    "liquipedia.net",
    "bulbapedia.bulbagarden.net",
    "wowpedia.fandom.com",
    "oldschool.runescape.wiki",
    "strategywiki.org",
    "tcrf.net",
    "tvtropes.org",
    "animenewsnetwork.com",
    "huggingface.co",
    "paperswithcode.com",
    "aiwiki.ai",
    "mlwiki.org",
    "cookbook.openai.com",
    "www.deeplearning.ai",
    "deeplearning.ai",
    "ai.google.dev",
    "www.eleuther.ai",
    "eleuther.ai",
    "www.alignmentforum.org",
    "alignmentforum.org",
    "www.lesswrong.com",
    "lesswrong.com",
    "mediawiki.org",
    "wiki.openstreetmap.org",
    "directory.fsf.org",
    "libreplanet.org",
    "openwrt.org",
    "wiki.gnome.org",
    "community.kde.org",
    "www.raspberrypi.com",
    "raspberrypi.com",
    "miraheze.org",
    "wiki.gg",
    "www.shoutwiki.com",
    "shoutwiki.com",
    "www.wikidot.com",
    "wikidot.com",
    "mywikis.com",
    "www.pbworks.com",
    "pbworks.com",
    "tiddlywiki.com",
    "www.dokuwiki.org",
    "dokuwiki.org",
    "www.bookstackapp.com",
    "bookstackapp.com",
    "js.wiki",
    "www.xwiki.org",
    "xwiki.org",
    "rationalwiki.org",
    "www.conservapedia.com",
    "conservapedia.com",
    "uncyclopedia.com",
    "ballotpedia.org",
    "www.appropedia.org",
    "appropedia.org",
    "wikivoyage.org",
    "wikiquote.org",
    "species.wikimedia.org",
    "wikimedia.org",
    "starwars.fandom.com",
    "memory-alpha.fandom.com",
];

pub fn host_allowed(host: &str) -> bool {
    WIKI_DOMAINS.iter().any(|&d| host == d || host.ends_with(&format!(".{d}")))
}

/// Percent-encode a string for use in a URL query value.
pub fn percent_encode(s: &str) -> String {
    let mut out = String::new();
    for byte in s.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char);
            }
            b' ' => out.push('+'),
            other => out.push_str(&format!("%{other:02X}")),
        }
    }
    out
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'A'..=b'F' => Some(b - b'A' + 10),
        b'a'..=b'f' => Some(b - b'a' + 10),
        _ => None,
    }
}

/// Decode a percent-encoded string.
pub fn url_decode(s: &str) -> String {
    let mut out = String::new();
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len()
            && let (Some(h), Some(l)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2]))
        {
            out.push((h * 16 + l) as char);
            i += 3;
            continue;
        }
        out.push(if bytes[i] == b'+' { ' ' } else { bytes[i] as char });
        i += 1;
    }
    out
}

/// Extract the real URL from a DuckDuckGo redirect link (`uddg=...`).
pub fn extract_uddg(href: &str) -> Option<String> {
    let idx = href.find("uddg=")?;
    let start = idx + 5;
    let end = href[start..].find('&').map(|e| start + e).unwrap_or(href.len());
    Some(url_decode(&href[start..end]))
}

/// Extract the text between the first occurrence of `open` and `close`.
pub fn between(text: &str, open: &str, close: &str) -> Option<String> {
    let start = text.find(open)?;
    let after = &text[start + open.len()..];
    let end = after.find(close)?;
    Some(after[..end].to_string())
}

/// Strip HTML tags and unescape common entities from a snippet.
pub fn clean_html(text: &str) -> String {
    let mut out = String::new();
    let mut in_tag = false;
    for ch in text.chars() {
        if ch == '<' {
            in_tag = true;
        } else if ch == '>' {
            in_tag = false;
        } else if !in_tag {
            out.push(ch);
        }
    }
    out
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&nbsp;", " ")
        .trim()
        .to_string()
}

/// Search DuckDuckGo HTML and keep only results on allowed wiki domains.
pub fn search_wiki(query: &str) -> anyhow::Result<String> {
    let encoded = percent_encode(query);
    let url = format!("https://html.duckduckgo.com/html/?q={encoded}");
    let mut cmd = std::process::Command::new("curl");
    cmd.args(["-sS", "-L", "-m", "30", "-A", "Mozilla/5.0", &url])
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    let out = cmd.output()?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        anyhow::bail!("duckduckgo request failed: {err}");
    }
    let html = String::from_utf8_lossy(&out.stdout);
    let mut results = Vec::new();
    let mut search_from = 0usize;
    let marker = r#"class="result__a""#;
    while results.len() < 8 {
        let Some(tag_start) = html[search_from..].find(marker) else {
            break;
        };
        let abs_start = search_from + tag_start;
        let after_a = &html[abs_start + marker.len()..];
        let href = between(after_a, "href=\"", "\"");
        let title = between(after_a, ">", "</a>")
            .map(|t| clean_html(&t))
            .unwrap_or_default();
        let snippet = between(after_a, r#"class="result__snippet""#, "</a>")
            .or_else(|| between(after_a, r#"class="result__snippet""#, "</div>"))
            .map(|s| clean_html(&s))
            .unwrap_or_default();
        search_from = abs_start + marker.len();
        let url_str = match &href {
            Some(h) => extract_uddg(h).unwrap_or_else(|| h.trim_start_matches('/').to_string()),
            None => continue,
        };
        let host = url_str
            .strip_prefix("http://")
            .or_else(|| url_str.strip_prefix("https://"))
            .and_then(|s| s.split('/').next())
            .unwrap_or("");
        if !host_allowed(host) {
            continue;
        }
        if title.is_empty() && snippet.is_empty() {
            continue;
        }
        let mut entry = format!("- {title}\n  {url_str}");
        if !snippet.is_empty() {
            entry.push_str(&format!("\n  {snippet}"));
        }
        results.push(entry);
    }
    if results.is_empty() {
        Ok("no wiki results".to_string())
    } else {
        Ok(results.join("\n\n"))
    }
}

/// Fetch one URL and return its visible text. The host must be allowed.
pub fn fetch_page(url: &str) -> anyhow::Result<String> {
    let host = url
        .strip_prefix("http://")
        .or_else(|| url.strip_prefix("https://"))
        .and_then(|s| s.split('/').next())
        .unwrap_or("");
    if !host_allowed(host) {
        anyhow::bail!("domain not allowed: {host}");
    }
    let mut cmd = std::process::Command::new("curl");
    cmd.args(["-sS", "-L", "-m", "30", "-A", "Mozilla/5.0", url])
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    let out = cmd.output()?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        anyhow::bail!("fetch failed for {url}: {err}");
    }
    let html = String::from_utf8_lossy(&out.stdout);
    let text = clean_html(&html);
    if text.is_empty() {
        Ok(format!("no readable text at {url}"))
    } else {
        Ok(format!("{url}\n{text}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_allowlist_matches_exact_and_subdomain() {
        assert!(host_allowed("wikipedia.org"));
        assert!(host_allowed("en.wikipedia.org"));
        assert!(host_allowed("wiki.rust-lang.org"));
        assert!(!host_allowed("example.com"));
        assert!(!host_allowed("evil.wikipedia.org.example.com"));
    }

    #[test]
    fn percent_encode_and_decode_round_trip() {
        let q = "hello world & rust";
        let enc = percent_encode(q);
        assert_eq!(url_decode(&enc), q);
    }

    #[test]
    fn extract_uddg_decodes_redirect() {
        let href = "/l/?uddg=https%3A%2F%2Fen.wikipedia.org%2Fwiki%2FRust&amp;_encoding=utf-8";
        let got = extract_uddg(href).unwrap();
        assert_eq!(got, "https://en.wikipedia.org/wiki/Rust");
    }

    #[test]
    fn clean_html_strips_tags() {
        let out = clean_html("<p>a <b>b</b> c</p>");
        assert_eq!(out, "a b c");
    }
}
