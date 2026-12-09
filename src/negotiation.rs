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
