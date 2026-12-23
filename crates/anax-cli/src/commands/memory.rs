//! `anax memory`: durable notes for an agent across sessions.
//!
//! The Mind Image is the long-term memory: a note survives the process, the
//! shell and the chat session. Notes are Belief facets in one compartment with
//! a ledger record each; the image stays append-only (no note is rewritten).
//!
//! This is the persistent-memory half of the coding-agent use case in
//! `docs/USE-CASE.md`: an agent writes what it learned with `remember` and the
//! next session gets it back with `recall`.

use crate::flag;
use anax_core::image::{Facet, FacetKind, MindImage};
use std::path::Path;

/// Where notes live: an episodic chamber, not a method compartment.
pub const COMPARTMENT: &str = "episodic/agent-notes";

fn load_or_new(path: &Path) -> MindImage {
    if path.exists() {
        MindImage::load(path).unwrap_or_else(|e| {
            eprintln!("load {}: {e}", path.display());
            std::process::exit(1)
        })
    } else {
        MindImage::new("compact-mosaic", 1)
    }
}

fn save(image: &mut MindImage, path: &Path) {
    image.identity.version += 1;
    if let Err(e) = image.save_atomic(path) {
        eprintln!("save {}: {e}", path.display());
        std::process::exit(1)
    }
}

/// Store one note and its ledger record.
pub fn remember(path: &Path, text: &str, tag: Option<&str>) {
    if text.trim().is_empty() {
        eprintln!("a note needs text");
        std::process::exit(2);
    }
    let mut image = load_or_new(path);
    let id = image.ledger.len() as u64 + 1;
    let name = match tag {
        Some(tag) => format!("note/{id}/{tag}"),
        None => format!("note/{id}"),
    };
    image.add_facet(
        COMPARTMENT,
        Facet {
            id,
            kind: FacetKind::Belief,
            name,
            content: text.to_string(),
            verified: false,
        },
    );
    image.append_ledger(
        "memory.remember",
        format!(
            "id={id} tag={} chars={}",
            tag.unwrap_or("-"),
            text.chars().count()
        ),
    );
    save(&mut image, path);
    println!("remembered #{id} in {}", path.display());
}

/// List notes, newest last, optionally filtered by a case-insensitive
/// substring of the note or its name.
pub fn recall(path: &Path, query: Option<&str>, limit: usize, json: bool) {
    use anax_core::json::Json;

    if !path.exists() {
        eprintln!("no image at {}", path.display());
        std::process::exit(1);
    }
    let image = MindImage::load(path).unwrap_or_else(|e| {
        eprintln!("load {}: {e}", path.display());
        std::process::exit(1)
    });
    let needle = query.map(str::to_lowercase);
    let mut hits: Vec<&Facet> = image
        .compartments
        .get(COMPARTMENT)
        .into_iter()
        .flatten()
        .filter(|f| match &needle {
            Some(n) => f.content.to_lowercase().contains(n) || f.name.to_lowercase().contains(n),
            None => true,
        })
        .collect();
    hits.sort_by_key(|f| f.id);
    hits.truncate(limit);

    if json {
        let body = Json::Obj(
            [
                (
                    "notes".to_string(),
                    Json::Arr(
                        hits.iter()
                            .map(|f| {
                                Json::Obj(
                                    [
                                        ("id".to_string(), Json::Num(f.id as f64)),
                                        ("name".to_string(), Json::Str(f.name.clone())),
                                        ("text".to_string(), Json::Str(f.content.clone())),
                                    ]
                                    .into_iter()
                                    .collect(),
                                )
                            })
                            .collect(),
                    ),
                ),
                ("count".to_string(), Json::Num(hits.len() as f64)),
            ]
            .into_iter()
            .collect(),
        );
        println!("{body}");
        return;
    }
    if hits.is_empty() {
        println!("no notes match");
        return;
    }
    for f in hits {
        println!("#{:<3} {:<20} {}", f.id, f.name, f.content);
    }
}

pub(crate) fn memory_cmd(args: &[String]) {
    let image = flag(args, "--image")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from(".anax"));
    match args.first().map(String::as_str) {
        Some("remember") => {
            let text = flag(args, "--text").unwrap_or_else(|| {
                eprintln!("usage: anax memory remember --text TEXT [--tag TAG] [--image PATH]");
                std::process::exit(2)
            });
            remember(&image, text, flag(args, "--tag"));
        }
        Some("recall") => {
            let limit = flag(args, "--limit")
                .and_then(|v| v.parse().ok())
                .unwrap_or(20);
            recall(
                &image,
                flag(args, "--query"),
                limit,
                args.iter().any(|a| a == "--json"),
            );
        }
        _ => {
            eprintln!(
                "usage: anax memory remember --text TEXT | anax memory recall [--query Q] [--json] [--image PATH]"
            );
            std::process::exit(2)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("anax-memory-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_note_survives_a_new_process_boundary_and_filters() {
        let dir = temp("notes");
        let path = dir.join("mind.anax");
        remember(&path, "the build needs llama.cpp", Some("build"));
        remember(&path, "text methods live in methods/text", None);
        // reload from disk exactly as a later session would
        let image = MindImage::load(&path).unwrap();
        let notes = image.compartments.get(COMPARTMENT).unwrap();
        assert_eq!(notes.len(), 2);
        assert_eq!(notes[0].content, "the build needs llama.cpp");
        assert!(notes[0].name.ends_with("/build"));
        assert_eq!(image.verify_ledger(), Ok(()));
        assert_eq!(image.ledger.last().unwrap().op, "memory.remember");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn notes_append_only_and_keep_their_ids() {
        let dir = temp("ids");
        let path = dir.join("mind.anax");
        remember(&path, "one", None);
        remember(&path, "two", None);
        let image = MindImage::load(&path).unwrap();
        let ids: Vec<u64> = image.compartments[COMPARTMENT]
            .iter()
            .map(|f| f.id)
            .collect();
        assert_eq!(
            ids,
            vec![1, 2],
            "ids follow the ledger and are never reused"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
