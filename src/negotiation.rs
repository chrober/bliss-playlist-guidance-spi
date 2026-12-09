//! Provider-neutral negotiation of configured v3 guidance channels.

use crate::{policy::HostPolicyKind, ChannelDescriptor, GuidanceScope};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChannelStatus {
    Active,
    Disabled,
    Unsupported,
    GroupUnavailable,
}

/// Negotiate for one actual scoring scope and its required capabilities.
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
    let active_scopes = if host_scopes.contains(&requested_scope) {
        vec![requested_scope]
    } else {
        vec![]
    };
    let mut result = negotiate_channels(
        channels,
        selected,
        host_policies,
        &active_scopes,
        inseparable_groups,
    )?;
    for (channel, required) in required_capabilities {
        let Some(status) = result.get_mut(channel) else {
            return Err("capability requirement references an undeclared channel".into());
        };
        if required.iter().any(|capability| capability.is_empty()) {
            return Err("empty capability identifier".into());
        }
        if *status == ChannelStatus::Active
            && required
                .iter()
                .any(|capability| !host_capabilities.contains(capability))
        {
            *status = ChannelStatus::Unsupported;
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

pub fn negotiate_channels(
    channels: &[ChannelDescriptor],
    selected: &BTreeMap<String, HostPolicyKind>,
    host_policies: &[HostPolicyKind],
    host_scopes: &[GuidanceScope],
    inseparable_groups: &[Vec<String>],
) -> Result<BTreeMap<String, ChannelStatus>, String> {
    let mut result = BTreeMap::new();
    for channel in channels {
        if channel.channel.is_empty() || result.contains_key(&channel.channel) {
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
