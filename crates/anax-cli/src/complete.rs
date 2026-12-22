//! Shell completion and line editing, driven by the actual Clap tree.
//!
//! Completion walks the same `Command` definitions the parser uses, so a new
//! subcommand is completable as soon as it is declared - there is no second
//! command list to keep in sync.

use clap::Command;
use rustyline::completion::{Completer, Pair};
use rustyline::highlight::Highlighter;
use rustyline::hint::Hinter;
use rustyline::history::DefaultHistory;
use rustyline::validate::Validator;
use rustyline::{Context, Editor, Helper, Result};

/// Completion start byte and candidate words for `line[..pos]`.
pub fn complete(root: &Command, line: &str, pos: usize) -> (usize, Vec<String>) {
    let head = &line[..pos];
    let trailing_space = head.ends_with(|c: char| c.is_whitespace());
    let partial = if trailing_space {
        ""
    } else {
        head.split_whitespace().last().unwrap_or("")
    };
    let start = pos - partial.len();
    let mut tokens: Vec<&str> = head.split_whitespace().collect();
    if !trailing_space {
        tokens.pop();
    }
    let mut command = root.clone();
    for token in tokens {
        let next = command
            .get_subcommands()
            .find(|sub| {
                sub.get_name() == token || sub.get_all_aliases().any(|alias| alias == token)
            })
            .cloned();
        match next {
            Some(sub) => command = sub,
            None => return (start, Vec::new()),
        }
    }
    let mut candidates: Vec<String> = command
        .get_subcommands()
        .map(|sub| sub.get_name().to_string())
        .filter(|name| name != "help" && name.starts_with(partial))
        .collect();
    candidates.sort();
    candidates.dedup();
    (start, candidates)
}

/// Completion helper for the interactive shell.
pub struct AnaxCompleter;

impl Completer for AnaxCompleter {
    type Candidate = Pair;

    fn complete(&self, line: &str, pos: usize, _ctx: &Context<'_>) -> Result<(usize, Vec<Pair>)> {
        use clap::CommandFactory;
        let (start, candidates) = complete(&crate::Cli::command(), line, pos);
        Ok((
            start,
            candidates
                .into_iter()
                .map(|candidate| Pair {
                    display: candidate.clone(),
                    replacement: format!("{candidate} "),
                })
                .collect(),
        ))
    }
}

impl Hinter for AnaxCompleter {
    type Hint = String;
}

impl Highlighter for AnaxCompleter {}

impl Validator for AnaxCompleter {}

impl Helper for AnaxCompleter {}

/// An editor with completion, line editing and file-backed history.
pub fn editor() -> Result<Editor<AnaxCompleter, DefaultHistory>> {
    let mut editor = Editor::new()?;
    editor.set_helper(Some(AnaxCompleter));
    Ok(editor)
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    fn root() -> Command {
        crate::Cli::command()
    }

    #[test]
    fn completes_top_level() {
        let (start, candidates) = complete(&root(), "eng", 3);
        assert_eq!(start, 0);
        assert!(candidates.contains(&"engine".to_string()), "{candidates:?}");
    }

    #[test]
    fn completes_nested() {
        let (start, candidates) = complete(&root(), "engine st", 9);
        assert_eq!(start, 7);
        assert!(candidates.contains(&"start".to_string()));
        assert!(candidates.contains(&"status".to_string()));
        let (_, candidates) = complete(&root(), "image ", 6);
        assert!(candidates.contains(&"verify".to_string()));
    }

    #[test]
    fn unknown_prefix_has_no_candidates() {
        let (_, candidates) = complete(&root(), "nope ", 5);
        assert!(candidates.is_empty());
    }
}
