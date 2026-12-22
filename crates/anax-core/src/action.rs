//! Reversibility-gated action (A8, MRQ-05). Every action is classified as
//! read, reversible or irreversible. Irreversible actions require explicit
//! confirmation; no confirmation means no execution. Dry runs never execute.

/// How an action can be undone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActionClass {
    /// Observes only.
    Read,
    /// Can be undone by the system.
    Reversible,
    /// Cannot be undone: needs explicit confirmation.
    Irreversible,
}

/// What happened.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome<T> {
    Executed(T),
    DryRun,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConfirmationRequired;

/// Run `act` only if policy allows it.
///
/// - `Read` and `Reversible` run, unless this is a dry run.
/// - `Irreversible` runs only with `confirmed == true`, and never in a dry run.
pub fn gate<T, F: FnOnce() -> T>(
    class: ActionClass,
    confirmed: bool,
    dry_run: bool,
    act: F,
) -> Result<Outcome<T>, ConfirmationRequired> {
    if dry_run {
        return Ok(Outcome::DryRun);
    }
    match class {
        ActionClass::Read | ActionClass::Reversible => Ok(Outcome::Executed(act())),
        ActionClass::Irreversible if confirmed => Ok(Outcome::Executed(act())),
        ActionClass::Irreversible => Err(ConfirmationRequired),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn irreversible_without_confirmation_does_not_run() {
        let ran = Cell::new(false);
        let r = gate(ActionClass::Irreversible, false, false, || ran.set(true));
        assert_eq!(r, Err(ConfirmationRequired));
        assert!(!ran.get());
    }

    #[test]
    fn irreversible_with_confirmation_runs() {
        let ran = Cell::new(false);
        let r = gate(ActionClass::Irreversible, true, false, || ran.set(true));
        assert_eq!(r, Ok(Outcome::Executed(())));
        assert!(ran.get());
    }

    #[test]
    fn dry_run_never_executes() {
        let ran = Cell::new(false);
        for class in [
            ActionClass::Read,
            ActionClass::Reversible,
            ActionClass::Irreversible,
        ] {
            let r = gate(class, true, true, || ran.set(true));
            assert_eq!(r, Ok(Outcome::DryRun));
        }
        assert!(!ran.get());
    }

    #[test]
    fn reversible_runs_without_confirmation() {
        let ran = Cell::new(false);
        let r = gate(ActionClass::Reversible, false, false, || ran.set(true));
        assert_eq!(r, Ok(Outcome::Executed(())));
        assert!(ran.get());
    }
}
