//! Script-free SVG artifacts and their structural verifier.
//!
//! An SVG method is a plain-text, inspectable artifact: it renders anywhere,
//! needs no runtime, and can be stored in the Mind Image as a facet. The
//! animation is declarative SMIL only. [`verify_svg`] is the gate that keeps it
//! that way: no scripts, no event handlers, no external or embedded resources.

use crate::consilience::Consilience;

/// Why an SVG was rejected.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SvgError {
    Empty,
    TooLarge,
    NotSvg,
    Unclosed,
    ForbiddenElement(String),
    ForbiddenAttribute(String),
    ForbiddenReference(String),
    MismatchedTag { open: String, close: String },
}

impl std::fmt::Display for SvgError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SvgError::Empty => write!(f, "empty SVG"),
            SvgError::TooLarge => write!(f, "SVG exceeds 1 MiB"),
            SvgError::NotSvg => write!(f, "not an SVG document"),
            SvgError::Unclosed => write!(f, "missing closing </svg>"),
            SvgError::ForbiddenElement(e) => write!(f, "forbidden element: {e}"),
            SvgError::ForbiddenAttribute(a) => write!(f, "forbidden attribute: {a}"),
            SvgError::ForbiddenReference(r) => write!(f, "forbidden reference: {r}"),
            SvgError::MismatchedTag { open, close } => {
                write!(f, "mismatched tag: <{open}> closed by </{close}>")
            }
        }
    }
}

/// Elements an Anax SVG may contain: static drawing plus SMIL animation.
const ALLOWED: &[&str] = &[
    "svg",
    "g",
    "rect",
    "circle",
    "ellipse",
    "line",
    "polyline",
    "polygon",
    "path",
    "text",
    "tspan",
    "title",
    "desc",
    "defs",
    "style",
    "animate",
    "animatetransform",
    "set",
    "lineargradient",
    "radialgradient",
    "stop",
    "clippath",
    "mask",
    "marker",
];

/// Check that `svg` is a well-formed, self-contained, script-free SVG.
pub fn verify_svg(svg: &str) -> Result<(), SvgError> {
    if svg.trim().is_empty() {
        return Err(SvgError::Empty);
    }
    if svg.len() > 1024 * 1024 {
        return Err(SvgError::TooLarge);
    }
    let lower = svg.to_lowercase();
    let head = lower.trim_start();
    if !(head.starts_with("<svg") || head.starts_with("<?xml")) {
        return Err(SvgError::NotSvg);
    }
    if !lower.trim_end().ends_with("</svg>") {
        return Err(SvgError::Unclosed);
    }
    for bad in [
        "<script",
        "<foreignobject",
        "<image",
        "<iframe",
        "<object",
        "<embed",
    ] {
        if lower.contains(bad) {
            return Err(SvgError::ForbiddenElement(
                bad.trim_start_matches('<').to_string(),
            ));
        }
    }
    for bad in ["javascript:", "@import", "url(http", "url(file", "data:"] {
        if lower.contains(bad) {
            return Err(SvgError::ForbiddenReference(bad.to_string()));
        }
    }

    let mut stack: Vec<String> = Vec::new();
    for tag in tags(svg) {
        let tag = tag.trim();
        if tag.starts_with('!') || tag.starts_with('?') {
            continue;
        }
        if let Some(rest) = tag.strip_prefix('/') {
            let name = first_word(rest);
            match stack.pop() {
                Some(open) if open == name => {}
                Some(open) => return Err(SvgError::MismatchedTag { open, close: name }),
                None => {
                    return Err(SvgError::MismatchedTag {
                        open: String::new(),
                        close: name,
                    });
                }
            }
            continue;
        }
        let self_closing = tag.ends_with('/');
        let name = first_word(tag.trim_end_matches('/'));
        if !ALLOWED.contains(&name.as_str()) {
            return Err(SvgError::ForbiddenElement(name));
        }
        for attribute in attributes(tag) {
            if attribute.starts_with("on") {
                return Err(SvgError::ForbiddenAttribute(attribute));
            }
            if attribute == "href" || attribute == "xlink:href" {
                return Err(SvgError::ForbiddenReference(attribute));
            }
        }
        if !self_closing {
            stack.push(name);
        }
    }
    if let Some(open) = stack.pop() {
        return Err(SvgError::MismatchedTag {
            open,
            close: "end of document".into(),
        });
    }
    Ok(())
}

fn first_word(text: &str) -> String {
    text.split_whitespace().next().unwrap_or("").to_lowercase()
}

/// Attribute names of one tag body, ignoring quoted values.
fn attributes(tag: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut token = String::new();
    let mut quote: Option<char> = None;
    for c in tag.chars() {
        match quote {
            Some(q) => {
                if c == q {
                    quote = None;
                }
            }
            None => match c {
                '"' | '\'' => quote = Some(c),
                '=' => {
                    let name = token.trim().to_lowercase();
                    if !name.is_empty() {
                        out.push(name);
                    }
                    token.clear();
                }
                c if c.is_whitespace() => token.clear(),
                c => token.push(c),
            },
        }
    }
    out
}

/// Tag bodies between `<` and `>`, skipping comments, CDATA, processing
/// instructions and doctypes.
fn tags(svg: &str) -> Vec<String> {
    let bytes = svg.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] != b'<' {
            i += 1;
            continue;
        }
        let rest = &svg[i..];
        if rest.starts_with("<!--") {
            match rest.find("-->") {
                Some(end) => {
                    i += end + 3;
                    continue;
                }
                None => break,
            }
        }
        if rest.starts_with("<![CDATA[") {
            match rest.find("]]>") {
                Some(end) => {
                    i += end + 3;
                    continue;
                }
                None => break,
            }
        }
        let mut j = i + 1;
        let mut quote: Option<u8> = None;
        while j < bytes.len() {
            match quote {
                Some(q) => {
                    if bytes[j] == q {
                        quote = None;
                    }
                }
                None => match bytes[j] {
                    b'"' | b'\'' => quote = Some(bytes[j]),
                    b'>' => break,
                    _ => {}
                },
            }
            j += 1;
        }
        if j >= bytes.len() {
            break;
        }
        out.push(svg[i + 1..j].to_string());
        i = j + 1;
    }
    out
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// Render a consilience result as an animated, script-free SVG method.
///
/// Bars grow and pair lines fade in with SMIL; nothing runs. `labels` names
/// the sources, indexed like the result's pairs.
pub fn render_consilience(result: &Consilience, labels: &[String]) -> String {
    let mut s = String::new();
    s.push_str(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="960" height="560" viewBox="0 0 960 560" role="img" aria-label="Consilience of a claim's sources">"##,
    );
    s.push_str(r##"<title>Consilience</title>"##);
    s.push_str(r##"<rect width="960" height="560" fill="#F4F1E8"/>"##);
    s.push_str(r##"<text x="60" y="72" font-family="Georgia, serif" font-size="36" fill="#191813">Consilience</text>"##);
    s.push_str(&format!(
        r##"<text x="900" y="66" text-anchor="end" font-family="'Space Mono', monospace" font-size="26" fill="#2D5A4C">{:.3}</text>"##,
        result.score
    ));
    s.push_str(&format!(
        r##"<text x="900" y="86" text-anchor="end" font-family="'Space Mono', monospace" font-size="12" fill="#7C776A">READOUT · UNVALIDATED · S-C {:+.3}</text>"##,
        result.baseline()
    ));
    s.push_str(r##"<line x1="60" y1="92" x2="900" y2="92" stroke="#D4CEC0"/>"##);

    let bars = [
        ("SUPPORT", result.support, "#2D5A4C"),
        ("CLASH", result.clash, "#8A3B32"),
        ("INDEPENDENCE", result.independence, "#56534A"),
    ];
    for (k, (label, value, color)) in bars.iter().enumerate() {
        let y = 130.0 + k as f64 * 66.0;
        let width = value.clamp(0.0, 1.0) * 520.0;
        s.push_str(&format!(
            r##"<text x="60" y="{:.0}" font-family="'Space Mono', monospace" font-size="15" fill="#7C776A">{label}</text>"##,
            y + 18.0
        ));
        s.push_str(&format!(
            r##"<rect x="230" y="{y:.0}" width="520" height="24" fill="#ECE8DC"/>"#
        ));
        s.push_str(&format!(
            r##"<rect x="230" y="{y:.0}" width="0" height="24" fill="{color}"><animate attributeName="width" from="0" to="{width:.1}" dur="0.8s" begin="{:.1}s" fill="freeze"/></rect>"##,
            0.2 + k as f64 * 0.2
        ));
        s.push_str(&format!(
            r##"<text x="{:.0}" y="{:.0}" font-family="'Space Mono', monospace" font-size="15" fill="#191813" opacity="0">{value:.3}<animate attributeName="opacity" from="0" to="1" dur="0.3s" begin="{:.1}s" fill="freeze"/></text>"##,
            240.0 + width,
            y + 18.0,
            0.9 + k as f64 * 0.2
        ));
    }

    s.push_str(r##"<text x="60" y="360" font-family="'Space Mono', monospace" font-size="13" fill="#7C776A">PAIRS · SUPPORT / CLASH / INDEPENDENCE</text>"##);
    for (n, pair) in result
        .pairs
        .iter()
        .filter(|p| p.i < p.j)
        .take(8)
        .enumerate()
    {
        let y = 390.0 + n as f64 * 22.0;
        let left = labels.get(pair.i).map(String::as_str).unwrap_or("?");
        let right = labels.get(pair.j).map(String::as_str).unwrap_or("?");
        s.push_str(&format!(
            r##"<text x="60" y="{y:.0}" font-family="'Space Mono', monospace" font-size="13" fill="#56534A" opacity="0">{} / {} · {:.2} / {:.2} / {:.2}<animate attributeName="opacity" from="0" to="1" dur="0.3s" begin="{:.2}s" fill="freeze"/></text>"##,
            escape(left),
            escape(right),
            pair.support,
            pair.clash,
            pair.independence,
            1.2 + n as f64 * 0.12
        ));
    }
    s.push_str(r##"</svg>"##);
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::consilience::{Source, score};

    fn demo() -> (Consilience, Vec<String>) {
        let sources = vec![
            Source::new("kelvin_cooling", Some(2.0e7), 0.2, 0.0, 1.0),
            Source::new("kelvin_echo_blog", Some(2.0e7), 0.2, 1.0, 1.0),
            Source::new("radiometric_dating", Some(4.54e9), 0.8, 0.0, 1.0),
        ];
        let labels = sources.iter().map(|s| s.id.clone()).collect();
        (score(&sources), labels)
    }

    #[test]
    fn a_rendered_artifact_passes_the_verifier() {
        let (result, labels) = demo();
        let svg = render_consilience(&result, &labels);
        assert_eq!(verify_svg(&svg), Ok(()), "{svg}");
        assert!(svg.contains("<animate"), "the method is animated");
        assert!(svg.contains("kelvin_cooling"));
    }

    #[test]
    fn scripts_and_handlers_are_rejected() {
        let base =
            r##"<svg xmlns="http://www.w3.org/2000/svg"><rect width="10" height="10"/></svg>"##;
        assert_eq!(verify_svg(base), Ok(()));
        for bad in [
            r##"<svg xmlns="http://www.w3.org/2000/svg"><script>alert(1)</script></svg>"##,
            r##"<svg xmlns="http://www.w3.org/2000/svg" onload="x()"></svg>"##,
            r##"<svg xmlns="http://www.w3.org/2000/svg"><image href="http://x/y.png"/></svg>"##,
            r##"<svg xmlns="http://www.w3.org/2000/svg"><rect width="1" height="1"><animate attributeName="x" to="javascript:1"/></rect></svg>"##,
            r##"<svg xmlns="http://www.w3.org/2000/svg"><rect/></g></svg>"##,
            r##"<svg xmlns="http://www.w3.org/2000/svg"><rect/>"##,
        ] {
            assert!(verify_svg(bad).is_err(), "{bad}");
        }
        assert_eq!(verify_svg(""), Err(SvgError::Empty));
        assert_eq!(verify_svg("hello"), Err(SvgError::NotSvg));
    }

    #[test]
    fn smil_animation_is_allowed() {
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg"><rect width="0" height="4"><animate attributeName="width" from="0" to="9" dur="1s" fill="freeze"/></rect></svg>"##;
        assert_eq!(verify_svg(svg), Ok(()));
    }

    #[test]
    fn quotes_do_not_confuse_the_tag_scanner() {
        let svg =
            r##"<svg xmlns="http://www.w3.org/2000/svg"><text x="1" y="2">a &gt; b</text></svg>"##;
        assert_eq!(verify_svg(svg), Ok(()));
    }
}
