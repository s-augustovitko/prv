/// How sure the check must be that a hunk is a no-op: at `noop` or above it moves to the No-ops
/// tab, at `warning` or above it stays in its own tab, flagged as probably a no-op.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Thresholds {
    pub noop: f64,
    pub warning: f64,
}

impl Default for Thresholds {
    fn default() -> Thresholds {
        Thresholds {
            noop: 0.95,
            warning: 0.90,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Verdict {
    Checking,
    NoOp,
    /// Probably a no-op, but not sure enough to move it out of its own tab.
    NoOpWithWarning,
    Real,
    Unchecked(String),
}

impl Verdict {
    /// Whether the hunk goes to the No-ops tab instead of its file's tab.
    pub fn is_noop(&self) -> bool {
        matches!(self, Verdict::NoOp)
    }

    /// Whether the diff shows a marker line under the hunk.
    pub fn has_marker(&self) -> bool {
        matches!(
            self,
            Verdict::NoOpWithWarning | Verdict::Unchecked(_) | Verdict::Checking
        )
    }
}

pub fn verdict_from_probability(p: f64, thresholds: Thresholds) -> Verdict {
    if !(0.0..=1.0).contains(&p) {
        return Verdict::Unchecked(format!("invalid no-op probability: {p}"));
    }
    if p >= thresholds.noop {
        Verdict::NoOp
    } else if p >= thresholds.warning {
        Verdict::NoOpWithWarning
    } else {
        Verdict::Real
    }
}

#[cfg(test)]
mod tests;
