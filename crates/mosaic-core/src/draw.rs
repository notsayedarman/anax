//! Drawing organ v0 (M8, A17): creative output from adopted knowledge.
//!
//! Verified methods in the Mind Image are rendered as SVG: arity-1 methods as
//! curves, arity-2 as grayscale heatmaps, higher arity as formula cards. The
//! output is an executable drawing method (SVG), inspectable and renderable.

use crate::assimilate::Expr;
use crate::image::{FacetKind, MindImage};

/// One verified method selected for drawing.
#[derive(Debug, Clone, PartialEq)]
pub struct Drawn {
    pub name: String,
    pub expr: Expr,
}

/// All verified procedure methods, in compartment order.
pub fn methods(image: &MindImage) -> Vec<Drawn> {
    let mut out = Vec::new();
    for facets in image.compartments.values() {
        for f in facets {
            if f.verified && f.kind == FacetKind::Procedure {
                if let Ok(expr) = Expr::parse(&f.content) {
                    out.push(Drawn {
                        name: f.name.clone(),
                        expr,
                    });
                }
            }
        }
    }
    out
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn map_y(v: f64, min: f64, max: f64, height: f64) -> f64 {
    let t = if max > min {
        (v - min) / (max - min)
    } else {
        0.5
    };
    height - t.clamp(0.0, 1.0) * height
}

fn tile(d: &Drawn, x: u32, y: u32, w: u32, h: u32) -> String {
    let mut s = String::new();
    s.push_str(&format!(
        r##"<text x="{}" y="{}" font-size="10" font-family="monospace">{}</text>"##,
        x + 4,
        y + 14,
        esc(&d.expr.to_text())
    ));
    match d.expr.arity() {
        1 => {
            let (inset, samples) = (8.0, 60);
            let (w, h) = (w as f64 - 16.0, h as f64 - 28.0);
            let (top, bottom) = (y as f64 + 20.0, y as f64 + 20.0 + h);
            let min = -2.0;
            let max = 2.0;
            let mut pts = Vec::new();
            for i in 0..samples {
                let xv = -2.0 + 4.0 * i as f64 / (samples - 1) as f64;
                if let Some(v) = d.expr.eval(&[xv]) {
                    let px = x as f64 + inset + (i as f64 / (samples - 1) as f64) * w;
                    let py = map_y(v, min, max, h) + top;
                    pts.push(format!("{px:.1},{py:.1}"));
                }
            }
            s.push_str(&format!(
                r##"<rect x="{x}" y="{}" width="{w}" height="{}" fill="#f4f4f4"/>"##,
                y + 18,
                h
            ));
            s.push_str(&format!(
                r##"<polyline points="{}" fill="none" stroke="#1a1a1a" stroke-width="1.5"/>"##,
                pts.join(" ")
            ));
            s.push_str(&format!(r##"<text x="{}" y="{}" font-size="8" fill="#666">x in [-2,2], y in [-2,2]</text>"##, x + 4, bottom as u32 + 8));
        }
        2 => {
            let (cols, rows) = (32, 20);
            let (cw, ch) = (w as f64 / cols as f64, (h - 28) as f64 / rows as f64);
            let mut vals: Vec<f64> = Vec::new();
            for i in 0..cols {
                for j in 0..rows {
                    let xv = -2.0 + 4.0 * i as f64 / (cols - 1) as f64;
                    let yv = -2.0 + 4.0 * j as f64 / (rows - 1) as f64;
                    if let Some(v) = d.expr.eval(&[xv, yv]) {
                        vals.push(v);
                    }
                }
            }
            let lo = vals.iter().cloned().fold(f64::INFINITY, f64::min);
            let hi = vals.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
            for i in 0..cols {
                for j in 0..rows {
                    let xv = -2.0 + 4.0 * i as f64 / (cols - 1) as f64;
                    let yv = -2.0 + 4.0 * j as f64 / (rows - 1) as f64;
                    if let Some(v) = d.expr.eval(&[xv, yv]) {
                        let t = if hi > lo { (v - lo) / (hi - lo) } else { 0.5 };
                        let g = (30.0 + (1.0 - t) * 200.0) as u32;
                        s.push_str(&format!(
                            r##"<rect x="{:.1}" y="{:.1}" width="{:.1}" height="{:.1}" fill="rgb({g},{g},{g})"/>"##,
                            x as f64 + i as f64 * cw,
                            y as f64 + 18.0 + j as f64 * ch,
                            cw + 0.4,
                            ch + 0.4
                        ));
                    }
                }
            }
            s.push_str(&format!(r##"<text x="{}" y="{}" font-size="8" fill="#666">heatmap x,y in [-2,2], dark=low</text>"##, x + 4, y + h - 2));
        }
        _ => {
            s.push_str(&format!(r##"<text x="{}" y="{}" font-size="9" fill="#666">arity {}, shown as formula only</text>"##, x + 4, y + 34, d.expr.arity()));
        }
    }
    s
}

/// Render methods into one SVG sheet, three tiles per row.
pub fn render_svg(drawn: &[Drawn], tile_w: u32, tile_h: u32) -> String {
    let cols = 3u32;
    let rows = (drawn.len() as u32).div_ceil(cols).max(1);
    let width = cols * tile_w;
    let height = rows * tile_h;
    let mut s = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}" viewBox="0 0 {width} {height}"><rect width="100%" height="100%" fill="#ffffff"/>"##
    );
    if drawn.is_empty() {
        s.push_str(r##"<text x="10" y="20" font-size="12" font-family="monospace">no verified methods in this image</text>"##);
    }
    for (i, d) in drawn.iter().enumerate() {
        let x = (i as u32 % cols) * tile_w;
        let y = (i as u32 / cols) * tile_h;
        s.push_str(&format!(r##"<rect x="{x}" y="{y}" width="{tile_w}" height="{tile_h}" fill="none" stroke="#cccccc"/>"##));
        s.push_str(&tile(d, x, y, tile_w, tile_h));
    }
    s.push_str("</svg>");
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::image::{Facet, FacetKind};

    fn image_with(contents: &[&str]) -> MindImage {
        let mut img = MindImage::new("compact-mosaic", 1);
        for (i, c) in contents.iter().enumerate() {
            img.add_facet(
                "methods/arity",
                Facet {
                    id: i as u64,
                    kind: FacetKind::Procedure,
                    name: format!("m{i}"),
                    content: (*c).into(),
                    verified: true,
                },
            );
        }
        img
    }

    #[test]
    fn collects_only_verified_parseable_methods() {
        let mut img = image_with(&["(add v0 v1)", "not a method"]);
        img.compartments.get_mut("methods/arity").unwrap()[0].verified = false;
        assert!(methods(&img).is_empty());
    }

    #[test]
    fn renders_curve_and_heatmap() {
        let img = image_with(&["(mul v0 c2)", "(add v0 v1)"]);
        let svg = render_svg(&methods(&img), 200, 120);
        assert!(svg.starts_with("<svg"));
        assert!(svg.ends_with("</svg>"));
        assert!(svg.contains("<polyline"));
        assert!(svg.contains("<rect"));
        assert!(svg.contains("(mul v0 c2)"));
        assert!(svg.contains("(add v0 v1)"));
    }

    #[test]
    fn empty_image_renders_honestly() {
        let svg = render_svg(&[], 200, 120);
        assert!(svg.contains("no verified methods"));
    }

    #[test]
    fn deterministic() {
        let img = image_with(&["(add v0 v1)"]);
        assert_eq!(
            render_svg(&methods(&img), 200, 120),
            render_svg(&methods(&img), 200, 120)
        );
    }
}
