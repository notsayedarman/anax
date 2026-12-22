//! Metacognitive controller (M11, L6): choose what to learn next from measured
//! learning progress per task. A task that has never run is explored first;
//! after that the task with the largest recent improvement is chosen.

use crate::LearningProgress;

#[derive(Debug, Clone)]
struct Task {
    name: String,
    progress: LearningProgress,
    last_chosen: usize,
}

/// Scheduler over tasks with windowed return tracking.
#[derive(Debug, Clone, Default)]
pub struct Controller {
    tasks: Vec<Task>,
    window: usize,
    clock: usize,
    stale_after: usize,
}

impl Controller {
    pub fn new(window: usize) -> Self {
        Controller {
            tasks: Vec::new(),
            window: window.max(1),
            clock: 0,
            stale_after: 50,
        }
    }

    /// Override how many episodes a task may be ignored before it is revisited.
    pub fn with_stale_after(mut self, episodes: usize) -> Self {
        self.stale_after = episodes.max(1);
        self
    }

    /// Register a task. Returns false if the name already exists.
    pub fn register(&mut self, name: &str) -> bool {
        if self.tasks.iter().any(|t| t.name == name) {
            return false;
        }
        self.tasks.push(Task {
            name: name.into(),
            progress: LearningProgress::new(self.window),
            last_chosen: 0,
        });
        true
    }

    /// Record an episode return. Returns false for an unknown task.
    pub fn record(&mut self, name: &str, episode_return: f32) -> bool {
        match self.tasks.iter_mut().find(|t| t.name == name) {
            Some(t) => {
                t.progress.push(episode_return);
                true
            }
            None => false,
        }
    }

    /// Recent improvement: last window mean minus the previous one.
    pub fn improvement(&self, name: &str) -> Option<f32> {
        let t = self.tasks.iter().find(|t| t.name == name)?;
        let w = t.progress.windows();
        if w.len() < 2 {
            return None;
        }
        Some(w[w.len() - 1] - w[w.len() - 2])
    }

    /// Choose and mark the next task. A task ignored for `stale_after` episodes
    /// is revisited first, so an improving easy task cannot starve a hard one.
    pub fn choose(&mut self) -> Option<String> {
        self.clock += 1;
        let stale = self
            .tasks
            .iter()
            .enumerate()
            .filter(|(_, t)| {
                !t.progress.is_empty() && self.clock - t.last_chosen > self.stale_after
            })
            .max_by_key(|(_, t)| self.clock - t.last_chosen)
            .map(|(i, _)| i);
        let idx = stale.or_else(|| {
            let next = self.next_task()?;
            self.tasks.iter().position(|t| t.name == next)
        })?;
        self.tasks[idx].last_chosen = self.clock;
        Some(self.tasks[idx].name.clone())
    }

    /// Next learning objective without marking it: an unstarted task first
    /// (registration order), else the largest measured improvement; ties keep
    /// registration order.
    pub fn next_task(&self) -> Option<&str> {
        if let Some(t) = self.tasks.iter().find(|t| t.progress.is_empty()) {
            return Some(&t.name);
        }
        let mut best: Option<(&str, f32)> = None;
        for t in &self.tasks {
            if let Some(imp) = self.improvement(&t.name)
                && best.map(|(_, b)| imp > b).unwrap_or(true)
            {
                best = Some((&t.name, imp));
            }
        }
        best.map(|(n, _)| n)
            .or_else(|| self.tasks.first().map(|t| t.name.as_str()))
    }

    /// (name, first window mean, last window mean) per task.
    pub fn report(&self) -> Vec<(String, Option<f32>, Option<f32>)> {
        self.tasks
            .iter()
            .map(|t| (t.name.clone(), t.progress.first(), t.progress.last()))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explores_unstarted_tasks_first() {
        let mut c = Controller::new(2);
        assert_eq!(c.next_task(), None);
        c.register("a");
        c.register("b");
        assert_eq!(c.next_task(), Some("a"));
        c.record("a", 0.0);
        assert_eq!(c.next_task(), Some("b"), "b is still unstarted");
    }

    #[test]
    fn chooses_largest_improvement() {
        let mut c = Controller::new(1);
        c.register("a");
        c.register("b");
        for r in [1.0, 1.0] {
            c.record("a", r);
        }
        for r in [0.0, 5.0] {
            c.record("b", r);
        }
        assert_eq!(c.improvement("a"), Some(0.0));
        assert_eq!(c.improvement("b"), Some(5.0));
        assert_eq!(c.next_task(), Some("b"));
    }

    #[test]
    fn unknown_task_is_rejected() {
        let mut c = Controller::new(2);
        assert!(!c.record("nope", 1.0));
        assert!(c.register("a"));
        assert!(!c.register("a"), "duplicate registration must fail");
    }

    #[test]
    fn report_has_bounds_per_task() {
        let mut c = Controller::new(2);
        c.register("a");
        for r in [0.0, 0.0, 2.0, 2.0] {
            c.record("a", r);
        }
        assert_eq!(c.report(), vec![("a".to_string(), Some(0.0), Some(2.0))]);
    }
}

#[cfg(test)]
mod revisit_tests {
    use super::*;

    #[test]
    fn starved_task_is_revisited() {
        let mut c = Controller::new(1).with_stale_after(3);
        c.register("easy");
        c.register("hard");
        assert_eq!(c.choose().as_deref(), Some("easy"));
        c.record("easy", 1.0);
        assert_eq!(c.choose().as_deref(), Some("hard"), "unstarted tasks first");
        c.record("hard", 0.0);
        let mut revisited = false;
        for i in 0..4 {
            c.record("easy", 1.0 + i as f32);
            if c.choose().as_deref() == Some("hard") {
                revisited = true;
            }
        }
        assert!(
            revisited,
            "a task ignored past the stale window must be revisited"
        );
    }
}
