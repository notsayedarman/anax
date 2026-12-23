//! `anax consilience`: score a set of sources and render the result as an
//! animated, script-free SVG method.
//!
//! Input JSON is `{"sources": [{"id", "age_yr", "mechanism", "echo", "topic"}]}`
//! or a bare array of the same objects. Without `--input`, the built-in
//! example (Kelvin cooling versus radiometric dating) is used.
//!
//! The score is a ranking hint for the epistemic ledger, not a verifier.

use anax_core::consilience::{Consilience, Source, score};
use anax_core::json::Json;
use anax_core::svg::{render_consilience, verify_svg};
use std::collections::BTreeMap;

fn demo_sources() -> Vec<Source> {
    vec![
        Source::new("kelvin_cooling", Some(2.0e7), 0.2, 0.0, 1.0),
        Source::new("kelvin_echo_blog", Some(2.0e7), 0.2, 1.0, 1.0),
        Source::new("radiometric_dating", Some(4.54e9), 0.8, 0.0, 1.0),
        Source::new("plate_tectonics_gps", None, 0.6, 0.0, 1.0),
        Source::new("sieve_cache_paper", None, 0.9, 0.0, 0.0),
    ]
}

fn parse_sources(body: &Json) -> Result<Vec<Source>, String> {
    let items = body
        .get("sources")
        .and_then(Json::as_array)
        .or_else(|| body.as_array())
        .ok_or("expected an array of sources or {\"sources\": [...]}")?;
    items
        .iter()
        .map(|item| {
            let id = item
                .get("id")
                .and_then(Json::as_str)
                .ok_or("every source needs an id")?;
            let age = item.get("age_yr").and_then(Json::as_f64);
            let mechanism = item.get("mechanism").and_then(Json::as_f64).unwrap_or(0.5);
            let echo = match item.get("echo") {
                Some(Json::Bool(b)) => *b as u8 as f64,
                Some(v) => v.as_f64().unwrap_or(0.0),
                None => 0.0,
            };
            let topic = item.get("topic").and_then(Json::as_f64).unwrap_or(1.0);
            Ok(Source::new(id, age, mechanism, echo, topic))
        })
        .collect()
}

fn to_json(result: &Consilience, labels: &[String]) -> Json {
    let pairs: Vec<Json> = result
        .pairs
        .iter()
        .map(|pair| {
            Json::Obj(
                [
                    ("i", Json::Num(pair.i as f64)),
                    ("j", Json::Num(pair.j as f64)),
                    ("left", Json::Str(labels[pair.i].clone())),
                    ("right", Json::Str(labels[pair.j].clone())),
                    ("support", Json::Num(pair.support)),
                    ("clash", Json::Num(pair.clash)),
                    ("independence", Json::Num(pair.independence)),
                ]
                .into_iter()
                .map(|(k, v)| (k.to_string(), v))
                .collect(),
            )
        })
        .collect();
    Json::Obj(
        [
            ("support", Json::Num(result.support)),
            ("clash", Json::Num(result.clash)),
            ("independence", Json::Num(result.independence)),
            ("score", Json::Num(result.score)),
            ("baseline", Json::Num(result.baseline())),
            ("pairs", Json::Arr(pairs)),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v))
        .collect::<BTreeMap<_, _>>(),
    )
}

pub(crate) fn consilience(args: &[String], json: bool) -> anyhow::Result<()> {
    // `--json` is global, but trailing arguments can capture it for a
    // passthrough command, so accept it in both positions.
    let json = json || args.iter().any(|a| a == "--json");
    let (sources, origin) = match crate::flag(args, "--input") {
        Some(path) => {
            let text =
                std::fs::read_to_string(path).map_err(|e| anyhow::anyhow!("read {path}: {e}"))?;
            let body = Json::parse(&text).map_err(|e| anyhow::anyhow!("{path}: {e}"))?;
            (
                parse_sources(&body).map_err(anyhow::Error::msg)?,
                path.to_string(),
            )
        }
        None => (demo_sources(), "built-in example".to_string()),
    };
    if sources.is_empty() {
        anyhow::bail!("no sources");
    }
    let result = score(&sources);
    let labels: Vec<String> = sources.iter().map(|s| s.id.clone()).collect();

    if json {
        println!("{}", to_json(&result, &labels));
    } else {
        println!("sources      {} ({origin})", sources.len());
        println!("support      {:.3}", result.support);
        println!("clash        {:.3}", result.clash);
        println!("independence {:.3}", result.independence);
        println!(
            "readout      {:.3}   (unvalidated; support - clash: {:.3})",
            result.score,
            result.baseline()
        );
        println!("pairs:");
        for pair in result.pairs.iter().filter(|p| p.i < p.j) {
            println!(
                "  {} <-> {}  support {:.2}  clash {:.2}  indep {:.2}",
                labels[pair.i], labels[pair.j], pair.support, pair.clash, pair.independence
            );
        }
    }

    if let Some(out) = crate::flag(args, "--out") {
        let svg = render_consilience(&result, &labels);
        verify_svg(&svg).map_err(|e| anyhow::anyhow!("generated SVG rejected: {e}"))?;
        std::fs::write(out, svg).map_err(|e| anyhow::anyhow!("write {out}: {e}"))?;
        println!("wrote {out} (verified: script-free, self-contained SVG)");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_both_input_shapes() {
        let wrapped = Json::parse(
            r#"{"sources":[{"id":"a","age_yr":100,"mechanism":0.2,"echo":true,"topic":1}]}"#,
        )
        .unwrap();
        let sources = parse_sources(&wrapped).unwrap();
        assert_eq!(sources.len(), 1);
        assert_eq!(sources[0].id, "a");
        assert_eq!(sources[0].echo, 1.0);

        let bare = Json::parse(r#"[{"id":"b"}]"#).unwrap();
        let sources = parse_sources(&bare).unwrap();
        assert_eq!((sources[0].mechanism, sources[0].topic), (0.5, 1.0));
        assert!(parse_sources(&Json::Null).is_err());
    }

    #[test]
    fn json_output_carries_every_field() {
        let sources = demo_sources();
        let result = score(&sources);
        let labels: Vec<String> = sources.iter().map(|s| s.id.clone()).collect();
        let json = to_json(&result, &labels);
        for key in [
            "support",
            "clash",
            "independence",
            "score",
            "baseline",
            "pairs",
        ] {
            assert!(json.get(key).is_some(), "missing {key}");
        }
        assert_eq!(
            json.get("pairs")
                .and_then(Json::as_array)
                .map(<[Json]>::len),
            Some(25)
        );
    }
}
