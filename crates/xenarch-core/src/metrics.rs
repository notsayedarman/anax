//! Six-clock measurement record (GOAL.md 9.5): observation, transport,
//! inference, dispatch, response, feedback.

use std::time::Duration;

/// The six clocks recorded for every action.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SixClocks {
    pub observation: Duration,
    pub transport: Duration,
    pub inference: Duration,
    pub dispatch: Duration,
    pub response: Duration,
    pub feedback: Duration,
}

impl SixClocks {
    pub fn total(&self) -> Duration {
        self.observation
            + self.transport
            + self.inference
            + self.dispatch
            + self.response
            + self.feedback
    }
}

/// One measured run: clocks, resident memory and VRAM.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BenchRecord {
    pub name: String,
    pub clocks: SixClocks,
    pub rss_kib: u64,
    pub vram_mib: u32,
}

impl BenchRecord {
    pub fn to_json(&self) -> String {
        format!(
            "{{\"name\":\"{}\",\"clocks_ms\":{{\"observation\":{},\"transport\":{},\"inference\":{},\"dispatch\":{},\"response\":{},\"feedback\":{}}},\"total_ms\":{},\"rss_kib\":{},\"vram_mib\":{}}}",
            escape_json(&self.name),
            self.clocks.observation.as_millis(),
            self.clocks.transport.as_millis(),
            self.clocks.inference.as_millis(),
            self.clocks.dispatch.as_millis(),
            self.clocks.response.as_millis(),
            self.clocks.feedback.as_millis(),
            self.clocks.total().as_millis(),
            self.rss_kib,
            self.vram_mib
        )
    }
}

fn escape_json(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push(' '),
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn total_sums_six_clocks() {
        let clocks = SixClocks {
            observation: Duration::from_millis(1),
            inference: Duration::from_millis(10),
            ..Default::default()
        };
        assert_eq!(clocks.total(), Duration::from_millis(11));
    }

    #[test]
    fn json_has_every_clock_and_escapes_name() {
        let rec = BenchRecord {
            name: "smoke \"1\"".into(),
            clocks: SixClocks {
                inference: Duration::from_millis(7),
                ..Default::default()
            },
            rss_kib: 42,
            vram_mib: 1024,
        };
        let json = rec.to_json();
        for key in [
            "observation",
            "transport",
            "inference",
            "dispatch",
            "response",
            "feedback",
            "rss_kib",
            "vram_mib",
        ] {
            assert!(json.contains(key), "missing {key} in {json}");
        }
        assert!(json.contains("smoke \\\"1\\\""));
        assert!(json.contains("\"inference\":7"));
    }
}
