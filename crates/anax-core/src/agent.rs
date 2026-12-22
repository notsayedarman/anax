//! Agent/tool loop (M8): a registry of typed tools invoked through the
//! reversibility gate (A8). Every call declares its class; irreversible calls
//! need explicit confirmation; dry runs never execute.

use crate::action::{ActionClass, ConfirmationRequired, Outcome, gate};
use std::collections::BTreeMap;

/// A callable tool with a declared reversibility class.
pub trait Tool {
    fn name(&self) -> &str;
    fn class(&self) -> ActionClass;
    fn run(&self, input: &str) -> Result<String, String>;
}

/// Closure-backed tool.
pub struct FnTool<F: Fn(&str) -> Result<String, String>> {
    name: String,
    class: ActionClass,
    f: F,
}

impl<F: Fn(&str) -> Result<String, String>> FnTool<F> {
    pub fn new(name: impl Into<String>, class: ActionClass, f: F) -> Self {
        FnTool {
            name: name.into(),
            class,
            f,
        }
    }
}

impl<F: Fn(&str) -> Result<String, String>> Tool for FnTool<F> {
    fn name(&self) -> &str {
        &self.name
    }
    fn class(&self) -> ActionClass {
        self.class
    }
    fn run(&self, input: &str) -> Result<String, String> {
        (self.f)(input)
    }
}

/// Result of an allowed call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ToolOutcome {
    Executed(String),
    DryRun { name: String, class: ActionClass },
}

/// Why a call did not run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ToolError {
    Unknown(String),
    ConfirmationRequired,
    Failed(String),
}

/// Named tools available to the agent loop.
#[derive(Default)]
pub struct ToolRegistry {
    tools: BTreeMap<String, Box<dyn Tool>>,
}

impl ToolRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(&mut self, tool: impl Tool + 'static) {
        self.tools.insert(tool.name().to_string(), Box::new(tool));
    }

    pub fn names(&self) -> Vec<String> {
        self.tools.keys().cloned().collect()
    }

    pub fn class(&self, name: &str) -> Option<ActionClass> {
        self.tools.get(name).map(|t| t.class())
    }

    /// One gated call.
    pub fn call(
        &self,
        name: &str,
        input: &str,
        confirmed: bool,
        dry_run: bool,
    ) -> Result<ToolOutcome, ToolError> {
        let tool = self
            .tools
            .get(name)
            .ok_or_else(|| ToolError::Unknown(name.to_string()))?;
        match gate(tool.class(), confirmed, dry_run, || tool.run(input)) {
            Err(ConfirmationRequired) => Err(ToolError::ConfirmationRequired),
            Ok(Outcome::DryRun) => Ok(ToolOutcome::DryRun {
                name: name.to_string(),
                class: tool.class(),
            }),
            Ok(Outcome::Executed(Ok(out))) => Ok(ToolOutcome::Executed(out)),
            Ok(Outcome::Executed(Err(e))) => Err(ToolError::Failed(e)),
        }
    }

    /// Run a plan in order, stopping at the first refusal or failure.
    pub fn run_plan(
        &self,
        plan: &[(String, String)],
        confirmed: bool,
        dry_run: bool,
    ) -> Vec<Result<ToolOutcome, ToolError>> {
        let mut results = Vec::new();
        for (name, input) in plan {
            let r = self.call(name, input, confirmed, dry_run);
            let stop = r.is_err();
            results.push(r);
            if stop {
                break;
            }
        }
        results
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::rc::Rc;

    fn registry(ran: Rc<Cell<usize>>) -> ToolRegistry {
        let mut reg = ToolRegistry::new();
        let r = ran.clone();
        reg.register(FnTool::new("read", ActionClass::Read, move |i: &str| {
            r.set(r.get() + 1);
            Ok(format!("read {i}"))
        }));
        let r = ran.clone();
        reg.register(FnTool::new(
            "write",
            ActionClass::Reversible,
            move |i: &str| {
                r.set(r.get() + 1);
                Ok(format!("wrote {i}"))
            },
        ));
        let r = ran.clone();
        reg.register(FnTool::new(
            "purge",
            ActionClass::Irreversible,
            move |i: &str| {
                r.set(r.get() + 1);
                Ok(format!("purged {i}"))
            },
        ));
        reg
    }

    #[test]
    fn classes_are_declared() {
        let reg = registry(Rc::new(Cell::new(0)));
        assert_eq!(reg.names(), vec!["purge", "read", "write"]);
        assert_eq!(reg.class("read"), Some(ActionClass::Read));
        assert_eq!(reg.class("purge"), Some(ActionClass::Irreversible));
        assert_eq!(reg.class("nope"), None);
    }

    #[test]
    fn irreversible_needs_confirmation_and_does_not_run_without_it() {
        let ran = Rc::new(Cell::new(0));
        let reg = registry(ran.clone());
        assert_eq!(
            reg.call("purge", "x", false, false),
            Err(ToolError::ConfirmationRequired)
        );
        assert_eq!(ran.get(), 0);
        assert_eq!(
            reg.call("purge", "x", true, false),
            Ok(ToolOutcome::Executed("purged x".into()))
        );
        assert_eq!(ran.get(), 1);
    }

    #[test]
    fn dry_run_never_executes_any_class() {
        let ran = Rc::new(Cell::new(0));
        let reg = registry(ran.clone());
        for name in ["read", "write", "purge"] {
            let r = reg.call(name, "x", true, true).unwrap();
            assert!(matches!(r, ToolOutcome::DryRun { .. }), "{name}: {r:?}");
        }
        assert_eq!(ran.get(), 0);
    }

    #[test]
    fn unknown_tool_and_failure_are_reported() {
        let mut reg = ToolRegistry::new();
        reg.register(FnTool::new("boom", ActionClass::Read, |_: &str| {
            Err("kaput".to_string())
        }));
        assert_eq!(
            reg.call("nope", "x", false, false),
            Err(ToolError::Unknown("nope".into()))
        );
        assert_eq!(
            reg.call("boom", "x", false, false),
            Err(ToolError::Failed("kaput".into()))
        );
    }

    #[test]
    fn plan_stops_at_first_refusal() {
        let ran = Rc::new(Cell::new(0));
        let reg = registry(ran.clone());
        let plan = vec![
            ("read".to_string(), "a".to_string()),
            ("purge".to_string(), "b".to_string()),
            ("read".to_string(), "c".to_string()),
        ];
        let out = reg.run_plan(&plan, false, false);
        assert_eq!(
            out.len(),
            2,
            "must stop at the unconfirmed irreversible step"
        );
        assert_eq!(out[0], Ok(ToolOutcome::Executed("read a".into())));
        assert_eq!(out[1], Err(ToolError::ConfirmationRequired));
        assert_eq!(ran.get(), 1, "nothing after the refusal runs");
    }
}
