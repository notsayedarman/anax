//! `anax completions <shell>`: completion scripts generated from the Clap tree.
//!
//! One source of truth: the command definitions. A new subcommand is
//! completable as soon as it is declared.

use clap::CommandFactory;
use clap_complete::Shell;

/// Write the completion script for `shell` to stdout.
pub fn run(shell: Shell) -> anyhow::Result<()> {
    let mut command = crate::Cli::command();
    let name = command.get_name().to_string();
    clap_complete::generate(shell, &mut command, name, &mut std::io::stdout());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rendered(shell: Shell) -> String {
        let mut command = crate::Cli::command();
        let mut out = Vec::new();
        clap_complete::generate(shell, &mut command, "anax", &mut out);
        String::from_utf8(out).unwrap()
    }

    #[test]
    fn bash_script_defines_the_anax_function_and_commands() {
        let text = rendered(Shell::Bash);
        assert!(text.contains("_anax"), "{:.200}", text);
        for cmd in ["engine", "runtime", "assimilate", "tui", "completions"] {
            assert!(text.contains(cmd), "bash completion misses {cmd}");
        }
    }

    #[test]
    fn zsh_script_is_compdef_anax() {
        let text = rendered(Shell::Zsh);
        assert!(text.contains("#compdef anax"), "{:.200}", text);
        assert!(text.contains("runtime"));
    }

    #[test]
    fn fish_script_completes_anax() {
        let text = rendered(Shell::Fish);
        assert!(text.contains("complete -c anax"), "{:.200}", text);
        assert!(text.contains("engine"));
    }
}
