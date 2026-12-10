//! Provider-neutral mapping from resolved control values to host policy selections.

use crate::{policy::HostPolicyKind, V3ChannelDescriptor, V3ChannelSelection};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet};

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

/// Cross-check descriptor mappings against provider controls and the native manifest.
/// Unknown policy names are valid only when explicitly declared by the channel;
/// negotiation will still leave policies unknown to the host inactive.
pub fn validate_v3_bindings(
    bindings: &[V3ControlBinding],
    channels: &[V3ChannelDescriptor],
    controls: &BTreeSet<String>,
) -> Result<(), &'static str> {
    let mut seen = BTreeSet::new();
    for binding in bindings {
        if binding.channel.trim().is_empty()
            || !seen.insert(&binding.channel)
            || !controls.contains(&binding.weight_control)
            || !binding.weight_divisor.is_finite()
            || binding.weight_divisor <= 0.0
        {
            return Err("invalid or duplicate channel binding");
        }
        let channel = channels
            .iter()
            .find(|channel| channel.channel == binding.channel)
            .ok_or("binding references an undeclared channel")?;
        let policies: Vec<&HostPolicyKind> = match &binding.policy_source {
            V3PolicySource::Fixed { policy } => vec![policy],
            V3PolicySource::Control { control, values } => {
                if !controls.contains(control)
                    || values.is_empty()
                    || values.keys().any(|key| key.trim().is_empty())
                {
                    return Err("invalid policy control mapping");
                }
                values.values().collect()
            }
        };
        if policies.iter().any(|policy| {
            !channel.supported_host_policies.contains(policy)
                || matches!(policy, HostPolicyKind::Unknown(name) if name.trim().is_empty())
        }) {
            return Err("binding declares a policy not supported by its channel");
        }
        if policies.contains(&&HostPolicyKind::TargetShare)
            && !binding
                .target_control
                .as_ref()
                .is_some_and(|control| controls.contains(control))
        {
            return Err("target-share binding has no declared target control");
        }
        if binding
            .target_control
            .as_ref()
            .is_some_and(|control| !controls.contains(control))
        {
            return Err("undeclared target control");
        }
    }
    Ok(())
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
