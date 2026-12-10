//! Provider-neutral negotiation of configured v3 guidance channels.

use crate::{policy::HostPolicyKind, ChannelDescriptor, GuidanceScope};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChannelStatus {
    Active,
    Disabled,
    Unsupported,
    GroupUnavailable,
}

/// A machine-readable explanation, without provider-specific or rendered text.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChannelReason {
    NotConfigured,
    UnknownPolicy,
    PolicyNotSupported,
    ScopeNotSupported,
    MissingCapabilities,
    MissingAggregationCapability,
    GroupUnavailable,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChannelDiagnostic {
    pub status: ChannelStatus,
    pub reason: Option<ChannelReason>,
    pub details: Vec<String>,
}

// The individual inputs correspond to distinct host and provider declarations.
#[allow(clippy::too_many_arguments)]
pub fn diagnose_channels_for_scope(
    channels: &[ChannelDescriptor],
    selected: &BTreeMap<String, HostPolicyKind>,
    host_policies: &[HostPolicyKind],
    host_scopes: &[GuidanceScope],
    requested_scope: GuidanceScope,
    required_capabilities: &BTreeMap<String, Vec<String>>,
    host_capabilities: &[String],
    inseparable_groups: &[Vec<String>],
) -> Result<BTreeMap<String, ChannelDiagnostic>, String> {
    // Validate identifiers and group structure before producing any decisions.
    negotiate_channels(
        channels,
        selected,
        host_policies,
        host_scopes,
        inseparable_groups,
    )?;
    for (id, required) in required_capabilities {
        if !channels.iter().any(|channel| &channel.channel == id) {
            return Err("capability requirement references an undeclared channel".into());
        }
        if required
            .iter()
            .any(|capability| capability.trim().is_empty())
        {
            return Err("empty capability identifier".into());
        }
    }
    let mut result = BTreeMap::new();
    for channel in channels {
        let (status, reason, details) = match selected.get(&channel.channel) {
            None => (
                ChannelStatus::Disabled,
                Some(ChannelReason::NotConfigured),
                vec![],
            ),
            Some(HostPolicyKind::Unknown(name)) => (
                ChannelStatus::Unsupported,
                Some(ChannelReason::UnknownPolicy),
                vec![name.clone()],
            ),
            Some(policy)
                if !host_policies.contains(policy)
                    || !channel.supported_host_policies.contains(policy) =>
            {
                (
                    ChannelStatus::Unsupported,
                    Some(ChannelReason::PolicyNotSupported),
                    vec![serde_json::to_value(policy)
                        .expect("policy serializes")
                        .as_str()
                        .expect("policy is a string")
                        .to_owned()],
                )
            }
            Some(_)
                if !host_scopes.contains(&requested_scope)
                    || !channel.scopes.contains(&requested_scope) =>
            {
                (
                    ChannelStatus::Unsupported,
                    Some(ChannelReason::ScopeNotSupported),
                    vec![],
                )
            }
            Some(_) => {
                let missing: Vec<String> = required_capabilities
                    .get(&channel.channel)
                    .into_iter()
                    .flatten()
                    .filter(|capability| !host_capabilities.contains(capability))
                    .cloned()
                    .collect();
                if missing.is_empty() {
                    (ChannelStatus::Active, None, vec![])
                } else {
                    (
                        ChannelStatus::Unsupported,
                        Some(ChannelReason::MissingCapabilities),
                        missing,
                    )
                }
            }
        };
        result.insert(
            channel.channel.clone(),
            ChannelDiagnostic {
                status,
                reason,
                details,
            },
        );
    }
    for group in inseparable_groups {
        let blockers: Vec<String> = group
            .iter()
            .filter(|id| result[*id].status != ChannelStatus::Active)
            .cloned()
            .collect();
        if !blockers.is_empty() {
            for id in group {
                let decision = result.get_mut(id).expect("validated group member");
                if decision.status == ChannelStatus::Active {
                    *decision = ChannelDiagnostic {
                        status: ChannelStatus::GroupUnavailable,
                        reason: Some(ChannelReason::GroupUnavailable),
                        details: blockers.clone(),
                    };
                }
            }
        }
    }
    Ok(result)
}

/// Negotiate for one actual scoring scope and its required capabilities.
#[allow(clippy::too_many_arguments)]
pub fn negotiate_channels_for_scope(
    channels: &[ChannelDescriptor],
    selected: &BTreeMap<String, HostPolicyKind>,
    host_policies: &[HostPolicyKind],
    host_scopes: &[GuidanceScope],
    requested_scope: GuidanceScope,
    required_capabilities: &BTreeMap<String, Vec<String>>,
    host_capabilities: &[String],
    inseparable_groups: &[Vec<String>],
) -> Result<BTreeMap<String, ChannelStatus>, String> {
    Ok(diagnose_channels_for_scope(
        channels,
        selected,
        host_policies,
        host_scopes,
        requested_scope,
        required_capabilities,
        host_capabilities,
        inseparable_groups,
    )?
    .into_iter()
    .map(|(id, diagnostic)| (id, diagnostic.status))
    .collect())
}

pub fn negotiate_channels(
    channels: &[ChannelDescriptor],
    selected: &BTreeMap<String, HostPolicyKind>,
    host_policies: &[HostPolicyKind],
    host_scopes: &[GuidanceScope],
    inseparable_groups: &[Vec<String>],
) -> Result<BTreeMap<String, ChannelStatus>, String> {
    let mut result = BTreeMap::new();
    for channel in channels {
        if channel.channel.trim().is_empty() || result.contains_key(&channel.channel) {
            return Err("empty or duplicate channel identifier".into());
        }
        let status = match selected.get(&channel.channel) {
            None => ChannelStatus::Disabled,
            Some(HostPolicyKind::Unknown(_)) => ChannelStatus::Unsupported,
            Some(policy)
                if host_policies.contains(policy)
                    && channel.supported_host_policies.contains(policy)
                    && channel
                        .scopes
                        .iter()
                        .any(|scope| host_scopes.contains(scope)) =>
            {
                ChannelStatus::Active
            }
            Some(_) => ChannelStatus::Unsupported,
        };
        result.insert(channel.channel.clone(), status);
    }
    if selected.keys().any(|id| !result.contains_key(id)) {
        return Err("selected channel is not declared".into());
    }
    let mut grouped = BTreeSet::new();
    for group in inseparable_groups {
        if group.is_empty() {
            return Err("empty inseparable group".into());
        }
        for id in group {
            if !result.contains_key(id) || !grouped.insert(id) {
                return Err("invalid or duplicate inseparable group member".into());
            }
        }
    }
    for group in inseparable_groups {
        if group.iter().any(|id| result[id] != ChannelStatus::Active) {
            for id in group {
                if result[id] == ChannelStatus::Active {
                    result.insert(id.clone(), ChannelStatus::GroupUnavailable);
                }
            }
        }
    }
    Ok(result)
}
