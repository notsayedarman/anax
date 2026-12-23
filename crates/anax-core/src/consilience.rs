//! Consilience scoring: how far a set of sources supports, clashes with, or is
//! independent of a claim.
//!
//! A source carries a few observable attributes (an age estimate, a mechanism
//! tag, whether it echoes another source, whether it is on topic). Every
//! same-topic pair is scored into support / clash / independence
//! probabilities, the pairs are pooled, and a small readout produces one
//! score. The default weights are a hand-set heuristic prior, kept as data
//! ([`Weights`]) so a fitted model can replace them without touching the math.
//!
//! The score is a ranking hint for the epistemic ledger. It is not a verifier
//! and must never gate adoption on its own.

/// One source of evidence about a claim.
#[derive(Debug, Clone, PartialEq)]
pub struct Source {
    pub id: String,
    /// Estimated age in years, if the source states one.
    pub age_yr: Option<f64>,
    /// Mechanism tag in [0, 1]: how close the method is to the claim's.
    pub mechanism: f64,
    /// 1.0 when the source echoes or paraphrases another rather than measuring.
    pub echo: f64,
    /// 1.0 when the source is on the claim's topic, 0.0 when it is not.
    pub topic: f64,
}

impl Source {
    pub fn new(
        id: impl Into<String>,
        age_yr: Option<f64>,
        mechanism: f64,
        echo: f64,
        topic: f64,
    ) -> Self {
        Source {
            id: id.into(),
            age_yr,
            mechanism,
            echo,
            topic,
        }
    }
}

/// The model's parameters. `Default` is the heuristic prior; a fitted model is
/// the same struct with other numbers.
#[derive(Debug, Clone, PartialEq)]
pub struct Weights {
    /// Edge rows [support, contradiction, independence] x
    /// columns [age gap, mechanism gap, echo overlap, same topic].
    pub pair: [[f64; 4]; 3],
    /// Readout over [independence, support, -clash].
    pub hidden: [[f64; 2]; 3],
    pub bias: [f64; 2],
}

impl Default for Weights {
    fn default() -> Self {
        Weights {
            pair: [
                [-2.5, 1.2, -2.0, 0.5],
                [3.5, -0.5, -1.0, 0.2],
                [-0.5, 2.0, -3.0, 0.4],
            ],
            hidden: [[1.4, -0.4], [0.8, 0.3], [2.2, -1.8]],
            bias: [-0.5, 0.2],
        }
    }
}

/// One scored pair, in input order.
#[derive(Debug, Clone, PartialEq)]
pub struct Pair {
    pub i: usize,
    pub j: usize,
    pub support: f64,
    pub clash: f64,
    pub independence: f64,
}

/// The pooled result for a set of sources.
#[derive(Debug, Clone, PartialEq)]
pub struct Consilience {
    pub support: f64,
    pub clash: f64,
    pub independence: f64,
    pub score: f64,
    /// Every same-topic ordered pair, including a source with itself.
    pub pairs: Vec<Pair>,
}

impl Consilience {
    /// The trivial comparator: support minus clash. If the readout cannot beat
    /// this on held-out claims, it is decoration.
    pub fn baseline(&self) -> f64 {
        self.support - self.clash
    }
}

fn sigmoid(x: f64) -> f64 {
    let x = x.clamp(-20.0, 20.0);
    1.0 / (1.0 + (-x).exp())
}

fn relu(x: f64) -> f64 {
    if x > 0.0 { x } else { 0.0 }
}

#[derive(Debug, Clone, Copy)]
struct Encoded {
    log_age: f64,
    mechanism: f64,
    echo: f64,
    has_age: f64,
    topic: f64,
}

fn encode(source: &Source) -> Encoded {
    let (has_age, log_age) = match source.age_yr {
        Some(age) if age > 0.0 => (1.0, age.log10() / 10.0),
        _ => (0.0, 0.0),
    };
    Encoded {
        log_age,
        mechanism: source.mechanism,
        echo: source.echo,
        has_age,
        topic: source.topic,
    }
}

/// Score with the default heuristic weights.
pub fn score(sources: &[Source]) -> Consilience {
    score_with(sources, &Weights::default())
}

/// Score with explicit weights.
pub fn score_with(sources: &[Source], weights: &Weights) -> Consilience {
    let encoded: Vec<Encoded> = sources.iter().map(encode).collect();
    let n = encoded.len();
    let (mut sum_support, mut sum_clash, mut sum_independence, mut mask_total) =
        (0.0, 0.0, 0.0, 0.0);
    let mut pairs = Vec::with_capacity(n * n);

    for i in 0..n {
        for j in 0..n {
            let a = encoded[i];
            let b = encoded[j];
            let both_ages = a.has_age * b.has_age;
            let same_topic = a.topic * b.topic;
            let age_gap = (a.log_age - b.log_age).abs() * both_ages;
            let mechanism_gap = (a.mechanism - b.mechanism).abs() * same_topic;
            let max_echo = a.echo.max(b.echo);
            let echo_overlap = max_echo * (1.0 - (a.mechanism - b.mechanism).abs());
            let features = [age_gap, mechanism_gap, echo_overlap, same_topic];

            let mut probs = [0.0f64; 3];
            for (edge, prob) in probs.iter_mut().enumerate() {
                let logit: f64 = (0..4).map(|f| features[f] * weights.pair[edge][f]).sum();
                *prob = sigmoid(logit);
            }
            pairs.push(Pair {
                i,
                j,
                support: probs[0],
                clash: probs[1],
                independence: probs[2],
            });

            if i != j && same_topic > 0.0 {
                sum_support += probs[0] * same_topic;
                sum_clash += probs[1] * same_topic;
                sum_independence += probs[2] * same_topic;
                mask_total += same_topic;
            }
        }
    }

    let denominator = if mask_total > 0.0 { mask_total } else { 1.0 };
    let (support, clash, independence) = (
        sum_support / denominator,
        sum_clash / denominator,
        sum_independence / denominator,
    );
    let pooled = [independence, support, -clash];
    let mut hidden = [0.0f64; 2];
    for (k, h) in hidden.iter_mut().enumerate() {
        let mut acc = weights.bias[k];
        for f in 0..3 {
            acc += pooled[f] * weights.hidden[f][k];
        }
        *h = relu(acc);
    }
    Consilience {
        support,
        clash,
        independence,
        score: sigmoid(hidden[0] - hidden[1]),
        pairs,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The five sources of the reference program; its printed output is the
    /// expectation (support 0.524, clash 0.491, independence 0.544, score 0.265,
    /// and the pair clashes below).
    fn demo() -> Vec<Source> {
        vec![
            Source::new("kelvin_cooling", Some(2.0e7), 0.2, 0.0, 1.0),
            Source::new("kelvin_echo_blog", Some(2.0e7), 0.2, 1.0, 1.0),
            Source::new("radiometric_dating", Some(4.54e9), 0.8, 0.0, 1.0),
            Source::new("plate_tectonics_gps", None, 0.6, 0.0, 1.0),
            Source::new("sieve_cache_paper", None, 0.9, 0.0, 0.0),
        ]
    }

    fn pair(result: &Consilience, i: usize, j: usize) -> &Pair {
        result.pairs.iter().find(|p| p.i == i && p.j == j).unwrap()
    }

    #[test]
    fn matches_the_reference_implementation() {
        let r = score(&demo());
        assert!((r.support - 0.524).abs() < 5e-4, "{}", r.support);
        assert!((r.clash - 0.491).abs() < 5e-4, "{}", r.clash);
        assert!((r.independence - 0.544).abs() < 5e-4, "{}", r.independence);
        assert!((r.score - 0.265).abs() < 5e-4, "{}", r.score);
        for (i, j, expected) in [
            (0, 1, 0.310026),
            (0, 2, 0.673621),
            (0, 3, 0.500000),
            (1, 2, 0.580447),
            (1, 3, 0.354344),
            (2, 3, 0.524979),
        ] {
            let p = pair(&r, i, j);
            assert!(
                (p.clash - expected).abs() < 1e-6,
                "pair {i},{j}: {}",
                p.clash
            );
        }
    }

    #[test]
    fn off_topic_sources_do_not_move_the_pools() {
        let mut sources = demo();
        let before = score(&sources);
        sources.push(Source::new("unrelated", None, 0.5, 0.0, 0.0));
        let after = score(&sources);
        assert!((before.support - after.support).abs() < 1e-12);
        assert!((before.clash - after.clash).abs() < 1e-12);
        assert!((before.independence - after.independence).abs() < 1e-12);
    }

    #[test]
    fn an_echo_reduces_apparent_support() {
        // The heuristic treats an echo as non-independent evidence: it must
        // not count as another confirming source.
        let plain = vec![
            Source::new("a", Some(1.0e6), 0.3, 0.0, 1.0),
            Source::new("b", Some(1.0e6), 0.3, 0.0, 1.0),
        ];
        let echoed = vec![
            Source::new("a", Some(1.0e6), 0.3, 1.0, 1.0),
            Source::new("b", Some(1.0e6), 0.3, 0.0, 1.0),
        ];
        assert!(score(&echoed).support < score(&plain).support);
    }

    #[test]
    fn pairs_are_symmetric() {
        let r = score(&demo());
        for i in 0..5 {
            for j in 0..5 {
                let a = pair(&r, i, j);
                let b = pair(&r, j, i);
                assert_eq!(
                    (a.support, a.clash, a.independence),
                    (b.support, b.clash, b.independence)
                );
            }
        }
    }

    #[test]
    fn empty_and_single_inputs_are_finite() {
        let empty = score(&[]);
        assert!(empty.score.is_finite());
        assert!(empty.pairs.is_empty());
        let one = score(&[Source::new("only", None, 0.5, 0.0, 1.0)]);
        assert!(one.score.is_finite());
        assert_eq!(one.support, 0.0, "no pair contributes");
    }

    #[test]
    fn the_baseline_is_support_minus_clash() {
        let r = score(&demo());
        assert!((r.baseline() - (r.support - r.clash)).abs() < 1e-12);
    }
}
