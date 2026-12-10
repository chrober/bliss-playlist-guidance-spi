//! Provider-neutral mapping from resolved control values to host policy selections.

use crate::{policy::HostPolicyKind, V3ChannelSelection};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct V3ControlBinding {
    pub channel: String,
    pub weight_control: String,
    pub weight_divisor: f64,
    pub policy_source: V3PolicySource,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_control: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum V3PolicySource {
    Fixed {
        policy: HostPolicyKind,
    },
    Control {
        control: String,
        values: BTreeMap<String, HostPolicyKind>,
    },
}

impl V3ControlBinding {
    /// Resolve already-validated effective host settings. Missing values never
    /// become zero and unknown control choices never select a fallback policy.
    pub fn resolve(
        &self,
        effective: &Map<String, Value>,
    ) -> Result<V3ChannelSelection, &'static str> {
        if self.channel.trim().is_empty()
            || self.weight_control.trim().is_empty()
            || !self.weight_divisor.is_finite()
            || self.weight_divisor <= 0.0
        {
            return Err("invalid guidance control binding");
        }
        let value = effective
            .get(&self.weight_control)
            .and_then(Value::as_f64)
            .ok_or("missing or invalid weight control")?;
        let weight = value / self.weight_divisor;
        if !weight.is_finite() || !(-1.0..=1.0).contains(&weight) {
            return Err("weight control is out of range");
        }
        let policy = match &self.policy_source {
            V3PolicySource::Fixed { policy } => policy.clone(),
            V3PolicySource::Control { control, values } => {
                let selected = effective
                    .get(control)
                    .and_then(Value::as_str)
                    .ok_or("missing or invalid policy control")?;
                values
                    .get(selected)
                    .cloned()
                    .ok_or("unknown policy control value")?
            }
        };
        if matches!(&policy, HostPolicyKind::Unknown(value) if value.trim().is_empty()) {
            return Err("empty policy identifier");
        }
        let target_percent = if policy == HostPolicyKind::TargetShare {
            let control = self
                .target_control
                .as_ref()
                .filter(|c| !c.trim().is_empty())
                .ok_or("missing target control binding")?;
            let value = effective
                .get(control)
                .and_then(Value::as_u64)
                .filter(|v| *v <= 100)
                .ok_or("missing or invalid target control")?;
            Some(value as u8)
        } else {
            None
        };
        Ok(V3ChannelSelection {
            channel: self.channel.clone(),
            policy,
            weight,
            target_percent,
        })
    }
}
