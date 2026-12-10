//! Provider-owned translation-key mappings; rendering remains host-owned.

use crate::V3ChannelDescriptor;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct V3PresentationMetadata {
    #[serde(default)]
    pub channel_labels: BTreeMap<String, String>,
    #[serde(default)]
    pub explanations: BTreeMap<String, String>,
}

impl V3PresentationMetadata {
    /// Validate metadata against the provider's native channel declarations.
    /// Translation lookup and output escaping are the consuming host's duties.
    pub fn validate(&self, channels: &[V3ChannelDescriptor]) -> Result<(), &'static str> {
        if self.channel_labels.iter().any(|(channel, key)| {
            channel.trim().is_empty()
                || channel.len() > 128
                || key.trim().is_empty()
                || !channels
                    .iter()
                    .any(|candidate| candidate.channel == *channel)
        }) || self.explanations.iter().any(|(message, key)| {
            message.trim().is_empty() || key.trim().is_empty() || message.len() > 128
        }) {
            return Err("invalid guidance presentation metadata");
        }
        Ok(())
    }

    pub fn channel_label(&self, channel: &str) -> Option<&str> {
        self.channel_labels.get(channel).map(String::as_str)
    }

    pub fn explanation_label(&self, message_key: &str) -> Option<&str> {
        self.explanations.get(message_key).map(String::as_str)
    }
}
