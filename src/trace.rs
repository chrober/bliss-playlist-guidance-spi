//! Host-owned structured explanations of applied guidance, independent of rendering.

use crate::{
    policy::HostPolicyKind, validate_v3_explanations, Diagnostics, ScoreContext,
    V3ChannelSelection, V3GuidanceSignal, V3ScoreResponse,
};
use serde::{Deserialize, Serialize};

pub const V3_TRACE_VERSION: &str = "guidance_selection_trace_v3";

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct V3SelectionTrace {
    pub trace_version: String,
    pub candidate_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub final_score: Option<f64>,
    pub contributions: Vec<V3TraceContribution>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct V3TraceContribution {
    pub provider_id: String,
    pub signal: V3GuidanceSignal,
    pub context: ScoreContext,
    pub policy: V3ChannelSelection,
    /// Host-defined calculation kind and value; not a provider instruction.
    pub adjustment: V3TraceAdjustment,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct V3TraceAdjustment {
    /// Known kinds include additive_score, multiplicative_factor and target_share_multiplier.
    /// Unknown kinds remain opaque, and must not be reinterpreted.
    pub kind: String,
    pub value: f64,
}

impl V3SelectionTrace {
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.trace_version != V3_TRACE_VERSION
            || self.candidate_id.trim().is_empty()
            || self.final_score.is_some_and(|score| !score.is_finite())
        {
            return Err("invalid selection trace identity or final score");
        }
        for entry in &self.contributions {
            let signal = &entry.signal.signal;
            if entry.provider_id.trim().is_empty()
                || signal.candidate_id != self.candidate_id
                || signal.channel.trim().is_empty()
                || signal.channel != entry.policy.channel
                || signal.scope != entry.context.scope
                || !signal.score.is_finite()
                || !(-1.0..=1.0).contains(&signal.score)
                || !signal.confidence.is_finite()
                || !(0.0..=1.0).contains(&signal.confidence)
                || !entry.policy.weight.is_finite()
                || !(-1.0..=1.0).contains(&entry.policy.weight)
                || matches!(entry.policy.policy, HostPolicyKind::Unknown(_))
                || (entry.policy.policy == HostPolicyKind::TargetShare
                    && !entry
                        .policy
                        .target_percent
                        .is_some_and(|value| value <= 100))
                || (entry.policy.policy == HostPolicyKind::BoundedInfluence
                    && entry.policy.target_percent.is_some())
                || entry.adjustment.kind.trim().is_empty()
                || !entry.adjustment.value.is_finite()
                || (matches!(
                    entry.adjustment.kind.as_str(),
                    "multiplicative_factor" | "target_share_multiplier"
                ) && entry.adjustment.value <= 0.0)
            {
                return Err("invalid selection trace contribution");
            }
            let response = V3ScoreResponse {
                provider_id: entry.provider_id.clone(),
                request_id: "trace".into(),
                signals: vec![entry.signal.clone()],
                diagnostics: Diagnostics::default(),
            };
            validate_v3_explanations(&response)?;
        }
        Ok(())
    }
}
