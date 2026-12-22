//! Model-driven planner over the gated tool registry (M8).
//!
//! The organ model emits a line plan (`tool|input` per line), constrained by a
//! GBNF grammar built from the registry. The planner parses the plan, rejects
//! unknown tools before anything runs, and executes through the reversibility
//! gate (A8). Nothing irreversible runs unconfirmed; a dry run executes nothing.

use crate::agent::{ToolError, ToolOutcome, ToolRegistry};

/// One requested tool call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanStep {
    pub tool: String,
    pub input: String,
}

/// Why a plan was rejected.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlanError {
    Empty,
    UnknownTool(String),
    MalformedLine { line: usize, text: String },
}

/// GBNF grammar for one plan. Tool names come from the registry, so the model
/// cannot invent a tool in the first place.
pub fn grammar_for(registry: &ToolRegistry) -> String {
    let tools: Vec<String> = registry
        .names()
        .iter()
        .map(|n| format!("\"{}\"", n.replace('\\', "\\\\").replace('"', "\\\"")))
        .collect();
    format!(
        "root ::= step+\nstep ::= tool \"|\" input \"\\n\"\ntool ::= {}\ninput ::= [a-zA-Z0-9 ._/:-]*\n",
        if tools.is_empty() {
            "\"none\"".to_string()
        } else {
            tools.join(" | ")
        }
    )
}

/// Prompt shown to the decision organ.
pub fn prompt_for(task: &str, registry: &ToolRegistry) -> String {
    let mut tools = String::new();
    for name in registry.names() {
        let class = match registry.class(&name) {
            Some(c) => format!("{c:?}"),
            None => "unknown".into(),
        };
        tools.push_str(&format!("- {name} ({class})\n"));
    }
    format!(
        "You are the planner of Compact Mosaic.\nAvailable tools:\n{tools}\
         Reply with one call per line as `tool|input`. No prose.\nTask: {task}\nPlan:\n"
    )
}

/// Parse and validate a plan. Unknown tools are rejected before execution.
pub fn parse_plan(text: &str, registry: &ToolRegistry) -> Result<Vec<PlanStep>, PlanError> {
    let mut steps = Vec::new();
    for (i, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((tool, input)) = line.split_once('|') else {
            return Err(PlanError::MalformedLine {
                line: i + 1,
                text: line.into(),
            });
        };
        let tool = tool.trim();
        if tool.is_empty() {
            return Err(PlanError::MalformedLine {
                line: i + 1,
                text: line.into(),
            });
        }
        if registry.class(tool).is_none() {
            return Err(PlanError::UnknownTool(tool.into()));
        }
        steps.push(PlanStep {
            tool: tool.into(),
            input: input.trim().into(),
        });
    }
    if steps.is_empty() {
        Err(PlanError::Empty)
    } else {
        Ok(steps)
    }
}

/// One executed plan: the steps and the per-step results (stopping at the first error).
#[derive(Debug)]
pub struct PlanReport {
    pub steps: Vec<PlanStep>,
    pub results: Vec<Result<ToolOutcome, ToolError>>,
}

/// Run a parsed plan through the gate.
pub fn execute(
    registry: &ToolRegistry,
    plan: &[PlanStep],
    confirmed: bool,
    dry_run: bool,
) -> PlanReport {
    let mut results = Vec::new();
    for step in plan {
        let r = registry.call(&step.tool, &step.input, confirmed, dry_run);
        let stop = r.is_err();
        results.push(r);
        if stop {
            break;
        }
    }
    PlanReport {
        steps: plan.to_vec(),
        results,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::action::ActionClass;
    use crate::agent::FnTool;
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
    fn parses_lines_and_skips_blanks() {
        let reg = registry(Rc::new(Cell::new(0)));
        let plan = parse_plan("read|notes.txt\n\n# comment\nread|b.txt\n", &reg).unwrap();
        assert_eq!(plan.len(), 2);
        assert_eq!(
            plan[1],
            PlanStep {
                tool: "read".into(),
                input: "b.txt".into()
            }
        );
    }

    #[test]
    fn rejects_unknown_tool_and_malformed_lines() {
        let reg = registry(Rc::new(Cell::new(0)));
        assert_eq!(
            parse_plan("rm|/\n", &reg),
            Err(PlanError::UnknownTool("rm".into()))
        );
        assert_eq!(
            parse_plan("read notes\n", &reg),
            Err(PlanError::MalformedLine {
                line: 1,
                text: "read notes".into()
            })
        );
        assert_eq!(
            parse_plan("\n# only comments\n", &reg),
            Err(PlanError::Empty)
        );
    }

    #[test]
    fn grammar_lists_every_tool() {
        let reg = registry(Rc::new(Cell::new(0)));
        let g = grammar_for(&reg);
        assert!(g.contains("\"read\""));
        assert!(g.contains("\"purge\""));
        assert!(g.contains("root ::= step+"));
    }

    #[test]
    fn prompt_names_tools_and_classes() {
        let reg = registry(Rc::new(Cell::new(0)));
        let p = prompt_for("tidy notes", &reg);
        assert!(p.contains("read (Read)"));
        assert!(p.contains("purge (Irreversible)"));
        assert!(p.contains("Task: tidy notes"));
    }

    #[test]
    fn execute_respects_the_gate() {
        let ran = Rc::new(Cell::new(0));
        let reg = registry(ran.clone());
        let plan = parse_plan("read|a\npurge|b\nread|c\n", &reg).unwrap();
        let report = execute(&reg, &plan, false, false);
        assert_eq!(
            report.results.len(),
            2,
            "stops at the unconfirmed irreversible call"
        );
        assert_eq!(report.results[1], Err(ToolError::ConfirmationRequired));
        assert_eq!(ran.get(), 1);
    }

    #[test]
    fn dry_run_executes_nothing() {
        let ran = Rc::new(Cell::new(0));
        let reg = registry(ran.clone());
        let plan = parse_plan("read|a\npurge|b\n", &reg).unwrap();
        let report = execute(&reg, &plan, true, true);
        assert_eq!(report.results.len(), 2);
        assert!(
            report
                .results
                .iter()
                .all(|r| matches!(r, Ok(ToolOutcome::DryRun { .. })))
        );
        assert_eq!(ran.get(), 0);
    }
}
