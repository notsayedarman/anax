//! The generator as a pipeline of components.
//!
//! One organ, several roles: the language faculty is not a monolith but a set
//! of typed components over the Mind Image. Most are code; only the planner
//! and the explainer need a language model, and the judge uses one only at its
//! last tier.
//!
//! Reasoning is a property of the loop, not a component:
//! - latent: the model's forward pass (planner, explainer);
//! - search: the synthesizer (`assimilate`, `text`) and the environment learners;
//! - verification: the [`Judge`] ladder;
//! - memory: the [`RuleRouter`] over the Mind Image;
//! - control: [`Deliberation`], which decides how much of that to engage.

use crate::image::MindImage;
use crate::json::Json;
use crate::routing::{self, Route};

/// One step of a plan over the tool registry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanStep {
    pub tool: String,
    pub input: String,
}

/// What a request asks of the generator pipeline.
#[derive(Debug, Clone, PartialEq)]
pub enum GeneratorRequest {
    Plan { task: String },
    Explain { result: Json },
}

/// What came back.
#[derive(Debug, Clone, PartialEq)]
pub enum GeneratorResponse {
    Plan(Vec<PlanStep>),
    Text(String),
}

/// How much deliberation a request deserves (principle A11: route by
/// uncertainty and cost).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effort {
    /// Answer from reflex: one step, no search.
    Reflex,
    /// Make a plan first.
    Plan,
    /// Search memory or the method space.
    Search,
    /// Verify the candidate before answering.
    Verify,
    /// Stop and ask the user.
    Ask,
}

/// Signals other components already produce. No component invents them.
#[derive(Debug, Clone, Copy)]
pub struct Signals {
    /// 1.0 = the judge is certain; 0.0 = no evidence.
    pub judge_margin: f64,
    /// No stored method applied to the request.
    pub method_miss: bool,
    /// Steps the current plan would take.
    pub plan_steps: usize,
    /// Fraction of the step budget already spent.
    pub budget_used: f64,
}

impl Default for Signals {
    fn default() -> Self {
        Signals {
            judge_margin: 1.0,
            method_miss: false,
            plan_steps: 0,
            budget_used: 0.0,
        }
    }
}

/// The deliberation policy and its stop rule.
#[derive(Debug, Clone, Copy)]
pub struct Deliberation {
    pub max_steps: usize,
}

impl Default for Deliberation {
    fn default() -> Self {
        Deliberation { max_steps: 8 }
    }
}

impl Deliberation {
    pub fn choose(&self, signals: &Signals) -> Effort {
        if signals.budget_used >= 1.0 {
            return Effort::Ask;
        }
        if signals.method_miss && signals.judge_margin < 0.5 {
            return Effort::Search;
        }
        if signals.judge_margin < 0.3 {
            return Effort::Verify;
        }
        if signals.plan_steps > 1 {
            return Effort::Plan;
        }
        Effort::Reflex
    }

    /// Stop when the step budget is spent, the caller's budget is gone, or a
    /// step made no progress.
    pub fn should_stop(&self, steps: usize, budget_used: f64, last_gain: f64) -> bool {
        steps >= self.max_steps || budget_used >= 1.0 || (steps > 0 && last_gain <= 0.0)
    }
}

/// Which tier decided a verdict.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tier {
    /// Held-out exact match (the code tier).
    HeldOut,
    /// Executing the candidate (the code tier).
    Execution,
    /// Searching stored records for counter-evidence.
    Retrieval,
    /// A model's judgment, only when nothing cheaper decided.
    ModelJudge,
}

/// The judge's answer.
#[derive(Debug, Clone, PartialEq)]
pub enum Verdict {
    Accept { tier: Tier, reason: String },
    Reject { tier: Tier, reason: String },
    Inconclusive { tier: Tier, reason: String },
}

/// The model-backed judge tier. Implemented where a model is available (the
/// reranker or the generator); the core only knows the contract.
pub trait ModelJudge {
    fn available(&self) -> bool;
    /// 0..1: how plausible the candidate is for the expected answer.
    fn rank(&self, input: &str, expected: &str) -> f64;
}

/// ModelJudge rank at/above which a candidate is accepted (idea #22,
/// confidence gate). Below it the judge escalates to the user
/// (`Inconclusive`) instead of rejecting or executing.
pub const MODEL_ACCEPT_THRESHOLD: f64 = 0.5;

/// Tier 0: apply the candidate to the input.
pub type ApplyFn<'a> = &'a dyn Fn(&str) -> Option<String>;
/// Tier 1: run the candidate for real.
pub type ExecuteFn<'a> = &'a dyn Fn(&str) -> Result<String, String>;
/// Tier 2: retrieve records that contradict the expected answer.
pub type RetrieveFn<'a> = &'a dyn Fn(&str) -> Vec<String>;

/// The verifier ladder: cheapest decisive evidence first.
pub struct Judge<'a> {
    pub apply: ApplyFn<'a>,
    pub input: &'a str,
    pub expected: &'a str,
    pub execute: Option<ExecuteFn<'a>>,
    pub counter_evidence: Option<RetrieveFn<'a>>,
    /// Tiers 3-4: a model, last.
    pub model: Option<&'a dyn ModelJudge>,
}

impl Judge<'_> {
    pub fn run(&self) -> Verdict {
        if let Some(value) = (self.apply)(self.input)
            && value == self.expected
        {
            return Verdict::Accept {
                tier: Tier::HeldOut,
                reason: "held-out exact".into(),
            };
        }
        if let Some(execute) = self.execute {
            match execute(self.input) {
                Ok(value) if value == self.expected => {
                    return Verdict::Accept {
                        tier: Tier::Execution,
                        reason: "execution matches".into(),
                    };
                }
                Ok(value) => {
                    return Verdict::Reject {
                        tier: Tier::Execution,
                        reason: format!("ran to {value:?}"),
                    };
                }
                Err(_) => {}
            }
        }
        if let Some(retrieve) = self.counter_evidence {
            let found = retrieve(self.expected);
            if !found.is_empty() {
                return Verdict::Reject {
                    tier: Tier::Retrieval,
                    reason: format!("{} counter-evidence record(s)", found.len()),
                };
            }
        }
        if let Some(model) = self.model
            && model.available()
        {
            let rank = model.rank(self.input, self.expected);
            return if rank >= MODEL_ACCEPT_THRESHOLD {
                Verdict::Accept {
                    tier: Tier::ModelJudge,
                    reason: format!("model rank {rank:.2}"),
                }
            } else {
                // Confidence gate (idea #22): low rank escalates to the
                // user ("ask") instead of rejecting or executing.
                Verdict::Inconclusive {
                    tier: Tier::ModelJudge,
                    reason: format!(
                        "model rank {rank:.2} below threshold; ask the user"
                    ),
                }
            };
        }
        // Nothing decided: name the deepest tier that could have.
        let tier = if self.model.is_some_and(|m| !m.available()) {
            Tier::ModelJudge
        } else if self.counter_evidence.is_some() {
            Tier::Retrieval
        } else if self.execute.is_some() {
            Tier::Execution
        } else {
            Tier::HeldOut
        };
        Verdict::Inconclusive {
            tier,
            reason: "no available tier decided".into(),
        }
    }
}

/// The memory tier: answer from stored methods instead of deriving.
#[derive(Debug, Clone, Copy, Default)]
pub struct RuleRouter;

impl RuleRouter {
    pub fn route(&self, image: &MindImage, inputs: &[f64]) -> Option<Route> {
        routing::route(image, inputs)
    }
}

/// The only model-backed roles. One binding (the generator) may serve both.
pub trait LanguageModel {
    fn plan(&self, task: &str, tools: &[&str]) -> Option<Vec<PlanStep>>;
    fn explain(&self, result: &Json) -> Option<String>;
}

/// One recorded decision of the pipeline, written to the trace.
#[derive(Debug, Clone, PartialEq)]
pub struct TraceStep {
    pub component: &'static str,
    pub effort: Effort,
    pub outcome: String,
}

/// The pipeline over the components.
pub struct Pipeline<'a> {
    pub router: RuleRouter,
    pub image: Option<&'a MindImage>,
    pub model: Option<&'a dyn LanguageModel>,
    pub deliberation: Deliberation,
    pub trace: Vec<TraceStep>,
}

impl<'a> Pipeline<'a> {
    pub fn new(deliberation: Deliberation) -> Self {
        Pipeline {
            router: RuleRouter,
            image: None,
            model: None,
            deliberation,
            trace: Vec::new(),
        }
    }

    /// Decide the effort, run the matching components, record every decision.
    pub fn run(&mut self, request: GeneratorRequest, signals: &Signals) -> GeneratorResponse {
        let effort = self.deliberation.choose(signals);
        self.trace.push(TraceStep {
            component: "deliberation",
            effort,
            outcome: format!("{effort:?}"),
        });
        match request {
            GeneratorRequest::Plan { task } => {
                let tools = ["note", "purge", "read"];
                let steps = if effort == Effort::Ask {
                    Vec::new()
                } else {
                    self.model
                        .and_then(|model| model.plan(&task, &tools))
                        .unwrap_or_default()
                };
                self.trace.push(TraceStep {
                    component: "planner",
                    effort,
                    outcome: format!("{} step(s)", steps.len()),
                });
                GeneratorResponse::Plan(steps)
            }
            GeneratorRequest::Explain { result } => {
                let text = self
                    .model
                    .and_then(|model| model.explain(&result))
                    .unwrap_or_else(|| result.to_string());
                self.trace.push(TraceStep {
                    component: "explainer",
                    effort,
                    outcome: format!("{} chars", text.chars().count()),
                });
                GeneratorResponse::Text(text)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn signals(
        judge_margin: f64,
        method_miss: bool,
        plan_steps: usize,
        budget_used: f64,
    ) -> Signals {
        Signals {
            judge_margin,
            method_miss,
            plan_steps,
            budget_used,
        }
    }

    #[test]
    fn deliberation_routes_by_uncertainty_and_cost() {
        let d = Deliberation::default();
        assert_eq!(d.choose(&signals(1.0, false, 0, 1.0)), Effort::Ask);
        assert_eq!(d.choose(&signals(0.2, true, 0, 0.0)), Effort::Search);
        assert_eq!(d.choose(&signals(0.2, false, 0, 0.0)), Effort::Verify);
        assert_eq!(d.choose(&signals(0.9, false, 3, 0.0)), Effort::Plan);
        assert_eq!(d.choose(&signals(0.9, false, 1, 0.0)), Effort::Reflex);
    }

    #[test]
    fn deliberation_stops_when_spent_or_stalled() {
        let d = Deliberation { max_steps: 3 };
        assert!(d.should_stop(3, 0.0, 1.0), "step budget");
        assert!(d.should_stop(1, 1.0, 1.0), "caller budget");
        assert!(d.should_stop(2, 0.1, 0.0), "no gain");
        assert!(!d.should_stop(0, 0.0, 0.0), "first step always runs");
        assert!(!d.should_stop(1, 0.1, 0.5));
    }

    #[test]
    fn judge_accepts_on_held_out_without_a_model() {
        let apply = |s: &str| Some(s.to_uppercase());
        let judge = Judge {
            apply: &apply,
            input: "abc",
            expected: "ABC",
            execute: None,
            counter_evidence: None,
            model: None,
        };
        assert_eq!(judge.run().tier(), Tier::HeldOut);
    }

    #[test]
    fn judge_escalates_to_execution() {
        let apply = |_s: &str| None;
        let run_wrong = |_s: &str| Ok("nope".to_string());
        let judge = Judge {
            apply: &apply,
            input: "abc",
            expected: "ABC",
            execute: Some(&run_wrong),
            counter_evidence: None,
            model: None,
        };
        match judge.run() {
            Verdict::Reject { tier, reason } => {
                assert_eq!(tier, Tier::Execution);
                assert!(reason.contains("nope"));
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn judge_rejects_on_counter_evidence() {
        let apply = |_s: &str| None;
        let retrieve = |_s: &str| vec!["a contradicting record".to_string()];
        let judge = Judge {
            apply: &apply,
            input: "x",
            expected: "y",
            execute: None,
            counter_evidence: Some(&retrieve),
            model: None,
        };
        assert_eq!(judge.run().tier(), Tier::Retrieval);
        assert!(matches!(judge.run(), Verdict::Reject { .. }));
    }

    struct FakeModel {
        available: bool,
        rank: f64,
    }
    impl ModelJudge for FakeModel {
        fn available(&self) -> bool {
            self.available
        }
        fn rank(&self, _input: &str, _expected: &str) -> f64 {
            self.rank
        }
    }

    #[test]
    fn judge_uses_the_model_last_and_degrades_without_it() {
        let apply = |_s: &str| None;
        let down = FakeModel {
            available: false,
            rank: 0.9,
        };
        let judge = Judge {
            apply: &apply,
            input: "x",
            expected: "y",
            execute: None,
            counter_evidence: None,
            model: Some(&down),
        };
        assert!(matches!(judge.run(), Verdict::Inconclusive { .. }));

        let up = FakeModel {
            available: true,
            rank: 0.9,
        };
        let judge = Judge {
            apply: &apply,
            input: "x",
            expected: "y",
            execute: None,
            counter_evidence: None,
            model: Some(&up),
        };
        assert_eq!(judge.run().tier(), Tier::ModelJudge);
    }

    #[test]
    fn judge_low_rank_escalates_to_user() {
        let apply = |_s: &str| None;
        let unsure = FakeModel {
            available: true,
            rank: 0.2,
        };
        let judge = Judge {
            apply: &apply,
            input: "x",
            expected: "y",
            execute: None,
            counter_evidence: None,
            model: Some(&unsure),
        };
        match judge.run() {
            Verdict::Inconclusive { tier, reason } => {
                assert_eq!(tier, Tier::ModelJudge);
                assert!(reason.contains("ask the user"), "{reason}");
            }
            other => panic!("low rank must escalate, got {other:?}"),
        }
    }

    #[test]
    fn router_answers_from_the_image() {
        use crate::image::{Facet, FacetKind};
        let mut image = MindImage::new("compact-mosaic", 1);
        image.add_facet(
            "methods/arity2",
            Facet {
                id: 1,
                kind: FacetKind::Procedure,
                name: "sum".into(),
                content: "(add v0 v1)".into(),
                verified: true,
            },
        );
        let route = RuleRouter.route(&image, &[3.0, 4.0]).unwrap();
        assert_eq!(route.value, 7.0);
        assert_eq!(route.method, "sum");
        assert!(RuleRouter.route(&image, &[3.0]).is_none());
    }

    struct FakeLanguage {
        plan: Option<Vec<PlanStep>>,
        explain: Option<String>,
    }
    impl LanguageModel for FakeLanguage {
        fn plan(&self, _task: &str, _tools: &[&str]) -> Option<Vec<PlanStep>> {
            self.plan.clone()
        }
        fn explain(&self, _result: &Json) -> Option<String> {
            self.explain.clone()
        }
    }

    #[test]
    fn pipeline_traces_every_decision() {
        let model = FakeLanguage {
            plan: Some(vec![PlanStep {
                tool: "read".into(),
                input: "notes.txt".into(),
            }]),
            explain: Some("the answer is 7".into()),
        };
        let mut pipeline = Pipeline::new(Deliberation::default());
        pipeline.model = Some(&model);

        let response = pipeline.run(
            GeneratorRequest::Plan {
                task: "tidy notes".into(),
            },
            &signals(0.9, false, 2, 0.0),
        );
        assert!(matches!(response, GeneratorResponse::Plan(steps) if steps.len() == 1));

        let response = pipeline.run(
            GeneratorRequest::Explain {
                result: Json::Num(7.0),
            },
            &signals(0.9, false, 0, 0.0),
        );
        assert_eq!(response, GeneratorResponse::Text("the answer is 7".into()));

        let names: Vec<&str> = pipeline.trace.iter().map(|s| s.component).collect();
        assert_eq!(
            names,
            vec!["deliberation", "planner", "deliberation", "explainer"]
        );
        assert_eq!(pipeline.trace[0].effort, Effort::Plan);
        assert_eq!(pipeline.trace[2].effort, Effort::Reflex);
    }

    #[test]
    fn pipeline_asks_instead_of_planning_when_out_of_budget() {
        let model = FakeLanguage {
            plan: Some(vec![PlanStep {
                tool: "purge".into(),
                input: "x".into(),
            }]),
            explain: None,
        };
        let mut pipeline = Pipeline::new(Deliberation::default());
        pipeline.model = Some(&model);
        let response = pipeline.run(
            GeneratorRequest::Plan { task: "x".into() },
            &signals(0.1, true, 0, 1.0),
        );
        assert_eq!(response, GeneratorResponse::Plan(Vec::new()));
        assert_eq!(pipeline.trace[0].effort, Effort::Ask);
    }

    impl Verdict {
        fn tier(&self) -> Tier {
            match self {
                Verdict::Accept { tier, .. }
                | Verdict::Reject { tier, .. }
                | Verdict::Inconclusive { tier, .. } => *tier,
            }
        }
    }
}
