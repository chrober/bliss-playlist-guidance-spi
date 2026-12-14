//! Provider-neutral guidance SPI shared by native selection hosts and addons.
//!
//! The wire format is newline-delimited JSON (JSONL). A host starts an addon,
//! sends a `describe` request, then a job-scoped `prepare` request and
//! zero or more batched `score` requests.  Addons never decide hard
//! eligibility: they only return bounded guidance signals for candidates that
//! the host's selected similarity engine has admitted to a scoring batch.

use serde::{Deserialize, Serialize};
use serde_json::Value;

pub mod bindings;
pub mod negotiation;
pub mod policy;
pub mod presentation;
pub mod trace;

pub const SPI_VERSION: u16 = 2;
pub const PROTOCOL_NAME: &str = "bliss-guidance-jsonl-v2";
pub const V3_SPI_VERSION: u16 = 3;
pub const V3_PROTOCOL_NAME: &str = "bliss-guidance-jsonl-v3";
/// Maximum encoded manifest length. Transports must enforce this while reading.
pub const MAX_V3_MANIFEST_BYTES: usize = 1024 * 1024;
pub const GUIDANCE_LOG_EVENT_VERSION: &str = "guidance_log_event_v1";
pub const GUIDANCE_LOG_EVENTS_KEY: &str = "log_events_v1";
pub const MAX_GUIDANCE_LOG_EVENTS: usize = 64;
pub const MAX_GUIDANCE_LOG_EVENT_BYTES: usize = 16 * 1024;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum GuidanceRequest {
    Describe {
        spi_version: u16,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        protocol: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        supported_scopes: Option<Vec<String>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        supported_host_policies: Option<Vec<String>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        preparation_capabilities: Option<Vec<String>>,
    },
    Prepare {
        spi_version: u16,
        job_id: String,
        options: Value,
        artifacts: Vec<ArtifactDescriptor>,
        resources: Vec<ResourceDescriptor>,
        anchors: Vec<Anchor>,
    },
    Score {
        spi_version: u16,
        request_id: String,
        context: ScoreContext,
        candidates: Vec<Candidate>,
    },
    Close {
        spi_version: u16,
    },
}

/// A v3 policy choice belongs to the host; providers must not apply its weight themselves.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct V3ChannelSelection {
    pub channel: String,
    pub policy: policy::HostPolicyKind,
    pub weight: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_percent: Option<u8>,
}

/// Version-specific host requests. No v2 fallback is implied.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum V3GuidanceRequest {
    Describe {
        spi_version: u16,
        protocol: String,
        supported_scopes: Vec<String>,
        supported_host_policies: Vec<String>,
        preparation_capabilities: Vec<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        aggregation_capabilities: Vec<String>,
    },
    Prepare {
        spi_version: u16,
        job_id: String,
        options: Value,
        artifacts: Vec<ArtifactDescriptor>,
        resources: Vec<V3ResourceDescriptor>,
        anchors: Vec<V3Anchor>,
        selected_channels: Vec<V3ChannelSelection>,
    },
    Score {
        spi_version: u16,
        request_id: String,
        context: ScoreContext,
        candidates: Vec<V3Candidate>,
    },
    Close {
        spi_version: u16,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum GuidanceResponse {
    Manifest(Manifest),
    Prepared {
        provider_id: String,
        snapshot_id: Option<String>,
        diagnostics: Diagnostics,
    },
    Scores {
        provider_id: String,
        request_id: String,
        signals: Vec<GuidanceSignal>,
        diagnostics: Diagnostics,
    },
    Closed {
        provider_id: String,
    },
    Error {
        provider_id: Option<String>,
        code: String,
        message: String,
        retryable: bool,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Manifest {
    pub spi_version: u16,
    pub provider_id: String,
    pub provider_version: String,
    pub protocol: String,
    pub capabilities: Vec<Capability>,
    pub channels: Vec<ChannelDescriptor>,
    #[serde(default)]
    pub required_context: Vec<String>,
    #[serde(default)]
    pub configuration_schema: Option<Value>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Capability {
    GlobalCandidateGuidance,
    EdgeCandidateGuidance,
}

/// A provider-local, stable signal channel and the guidance scopes in which
/// the provider can emit it. Hosts identify a policy by the pair of provider
/// ID and this channel name, never by a globally reserved channel string.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct ChannelDescriptor {
    pub channel: String,
    pub scopes: Vec<GuidanceScope>,
    /// Host policies this provider channel can safely support. An empty list
    /// means that the provider made no capability claim.
    #[serde(default)]
    pub supported_host_policies: Vec<policy::HostPolicyKind>,
}

/// A v3 channel declares its preparation requirements independently of its policies.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct V3ChannelDescriptor {
    pub channel: String,
    pub scopes: Vec<String>,
    #[serde(default)]
    pub supported_host_policies: Vec<policy::HostPolicyKind>,
    #[serde(default)]
    pub required_capabilities: Vec<String>,
}

impl V3ChannelDescriptor {
    fn known_channel(&self) -> ChannelDescriptor {
        ChannelDescriptor {
            channel: self.channel.clone(),
            scopes: self
                .scopes
                .iter()
                .filter_map(|scope| match scope.as_str() {
                    "global" => Some(GuidanceScope::Global),
                    "edge" => Some(GuidanceScope::Edge),
                    _ => None,
                })
                .collect(),
            supported_host_policies: self.supported_host_policies.clone(),
        }
    }
}

/// Provider manifest for the v3 handshake; it does not change the v2 types.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename = "manifest")]
pub struct V3Manifest {
    pub spi_version: u16,
    pub provider_id: String,
    pub provider_version: String,
    pub protocol: String,
    /// Opaque capability identifiers; hosts must ignore unfamiliar optional ones.
    pub capabilities: Vec<String>,
    pub channels: Vec<V3ChannelDescriptor>,
    /// Optional per-score candidate limit, negotiated through channel requirements.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_candidates_per_score: Option<std::num::NonZeroU32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub signal_families: Vec<V3SignalFamily>,
    #[serde(default)]
    pub inseparable_groups: Vec<Vec<String>>,
    #[serde(default)]
    pub required_context: Vec<String>,
    #[serde(default)]
    pub configuration_schema: Option<Value>,
}

/// Explicit opt-in to a named, versioned family-combination rule.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct V3SignalFamily {
    pub family_id: String,
    pub channels: Vec<String>,
    pub scope: String,
    pub combination_rule: String,
    /// False keeps membership provider-local; true opts into a shared family ID.
    #[serde(default)]
    pub shared: bool,
}

/// Structured host-owned negotiation outcome, suitable for generic reporting.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct V3NegotiationReport {
    pub provider_id: String,
    pub scope: GuidanceScope,
    pub channels: std::collections::BTreeMap<String, negotiation::ChannelDiagnostic>,
    pub selected_channels: std::collections::BTreeMap<String, V3ChannelSelection>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Candidate {
    pub candidate_id: String,
    #[serde(default)]
    pub lms_urlmd5: Option<String>,
    #[serde(default)]
    pub database_file: Option<String>,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub artist: Option<String>,
    #[serde(default)]
    pub album: Option<String>,
    #[serde(default)]
    pub recording_mbid: Option<String>,
    #[serde(default)]
    pub artist_mbids: Vec<String>,
}

/// A namespaced identity assertion supplied by the host, not proof of a match.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
pub struct V3Identity {
    pub namespace: String,
    pub value: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct V3Candidate {
    #[serde(flatten)]
    pub candidate: Candidate,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub identities: Vec<V3Identity>,
}

impl std::ops::Deref for V3Candidate {
    type Target = Candidate;
    fn deref(&self) -> &Candidate {
        &self.candidate
    }
}

impl V3Candidate {
    fn valid_identities(&self) -> bool {
        let mut unique = std::collections::BTreeSet::new();
        self.identities.len() <= 64
            && self.identities.iter().all(|identity| {
                !identity.namespace.trim().is_empty()
                    && identity.namespace.len() <= 128
                    && !identity.value.trim().is_empty()
                    && identity.value.len() <= 1024
                    && unique.insert(identity)
            })
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct V3Anchor {
    pub anchor_id: String,
    #[serde(flatten)]
    pub track: V3Candidate,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct ArtifactDescriptor {
    pub kind: String,
    pub path: String,
    pub sha256: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct ResourceDescriptor {
    pub kind: String,
    pub path: String,
    pub access: ResourceAccess,
}

/// A v3 resource carries its explicit session-consistency contract.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct V3ResourceDescriptor {
    pub kind: String,
    pub path: String,
    pub access: ResourceAccess,
    pub consistency: V3ResourceConsistency,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum V3ResourceConsistency {
    Snapshot { generation: String },
    GenerationGuard { generation: String },
    Live,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ResourceAccess {
    ReadOnly,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Anchor {
    pub anchor_id: String,
    #[serde(flatten)]
    pub track: Candidate,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct ScoreContext {
    pub scope: GuidanceScope,
    #[serde(default)]
    pub left_anchor_id: Option<String>,
    #[serde(default)]
    pub right_anchor_id: Option<String>,
    #[serde(default)]
    pub context_track_ids: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum GuidanceScope {
    Global,
    Edge,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct GuidanceSignal {
    pub candidate_id: String,
    /// Stable provider-defined channel, for example `lastfm_track`,
    /// `lastfm_artist`, or `playcount`.
    pub channel: String,
    pub scope: GuidanceScope,
    /// Normalized contribution in [-1, 1]. Positive values support a
    /// candidate, negative values penalize it, and zero is neutral.
    pub score: f64,
    /// Confidence in the provider's guidance, also normalized to [0, 1].
    pub confidence: f64,
    #[serde(default)]
    pub rationale: Option<String>,
    #[serde(default)]
    pub observed_at: Option<String>,
    /// Optional structured raw observation.  Providers may expose bounded
    /// evidence such as a play count or timestamp so a host can retain an
    /// existing presentation without rereading the provider's data source.
    #[serde(default)]
    pub observation: Option<Value>,
}

/// A provider-owned localization key and scalar arguments, never rendered HTML.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct V3Explanation {
    pub message_key: String,
    #[serde(default)]
    pub parameters: std::collections::BTreeMap<String, Value>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct V3GuidanceSignal {
    #[serde(flatten)]
    pub signal: GuidanceSignal,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub explanations: Vec<V3Explanation>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename = "scores")]
pub struct V3ScoreResponse {
    pub provider_id: String,
    pub request_id: String,
    pub signals: Vec<V3GuidanceSignal>,
    pub diagnostics: Diagnostics,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Diagnostics {
    #[serde(default)]
    pub state: Option<String>,
    #[serde(default)]
    pub request_count: u64,
    #[serde(default)]
    pub failure_count: u64,
    #[serde(default)]
    pub details: Option<Value>,
}

/// Provider-owned, host-neutral diagnostic event.
///
/// Native providers emit these structures inside `Diagnostics.details` under
/// `log_events_v1`. Native hosts preserve them, while the Lyrion provider
/// plugin remains responsible for rendering localized log text. The event
/// intentionally has no free-form rendered-message field.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct GuidanceLogEventV1 {
    pub event_version: String,
    pub level: GuidanceLogLevel,
    pub phase: String,
    pub event: String,
    pub provider_id: String,
    #[serde(default)]
    pub operation: Option<String>,
    #[serde(default)]
    pub source: Option<Value>,
    #[serde(default)]
    pub cache_state: Option<String>,
    #[serde(default)]
    pub result_count: Option<u64>,
    #[serde(default)]
    pub details: Option<Value>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum GuidanceLogLevel {
    Error,
    Warning,
    Info,
    Debug,
}

/// Extract valid provider log events while enforcing protocol bounds.
/// Malformed or oversized events are ignored so observability can never break
/// scoring or playlist generation.
pub fn extract_guidance_log_events(diagnostics: &Diagnostics) -> Vec<GuidanceLogEventV1> {
    let Some(events) = diagnostics
        .details
        .as_ref()
        .and_then(Value::as_object)
        .and_then(|details| details.get(GUIDANCE_LOG_EVENTS_KEY))
        .and_then(Value::as_array)
    else {
        return Vec::new();
    };

    events
        .iter()
        .filter_map(|value| {
            let serialized = serde_json::to_vec(value).ok()?;
            if serialized.len() > MAX_GUIDANCE_LOG_EVENT_BYTES {
                return None;
            }
            let event: GuidanceLogEventV1 = serde_json::from_value(value.clone()).ok()?;
            if event.event_version != GUIDANCE_LOG_EVENT_VERSION
                || event.event.is_empty()
                || event.phase.is_empty()
                || event.provider_id.is_empty()
            {
                return None;
            }
            Some(event)
        })
        .take(MAX_GUIDANCE_LOG_EVENTS)
        .collect()
}

/// Merge bounded events into diagnostics without losing provider-specific
/// fields already present in the extensible `details` object.
pub fn merge_guidance_log_events(
    diagnostics: &mut Diagnostics,
    events: impl IntoIterator<Item = GuidanceLogEventV1>,
) {
    let mut merged = extract_guidance_log_events(diagnostics);
    merged.extend(events);
    let bounded: Vec<Value> = merged
        .into_iter()
        .filter_map(|event| {
            let value = serde_json::to_value(event).ok()?;
            (serde_json::to_vec(&value).ok()?.len() <= MAX_GUIDANCE_LOG_EVENT_BYTES)
                .then_some(value)
        })
        .take(MAX_GUIDANCE_LOG_EVENTS)
        .collect();

    let details = diagnostics
        .details
        .get_or_insert_with(|| Value::Object(serde_json::Map::new()));
    if !details.is_object() {
        *details = Value::Object(serde_json::Map::new());
    }
    details
        .as_object_mut()
        .expect("details was normalized to an object")
        .insert(GUIDANCE_LOG_EVENTS_KEY.into(), Value::Array(bounded));
}

/// Host-to-host description of one bounded native guidance request.
///
/// This envelope is deliberately separate from the provider JSONL messages.
/// A Lyrion host constructs it from trusted provider configuration and sends
/// it to a native Bliss host; the native host then owns the provider process
/// lifecycle.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct GuidanceHostRequestV1 {
    pub request_version: String,
    pub job_id: String,
    pub request_id: String,
    pub deadline_ms: u64,
    pub provider: GuidanceProviderConfig,
    /// Host-owned policy used solely to explain signed provider contributions.
    #[serde(default)]
    pub policy: Value,
    /// Frozen source or seed tracks that provide semantic context for the
    /// provider. This is separate from the candidates being scored.
    #[serde(default)]
    pub anchors: Vec<Anchor>,
    pub context: ScoreContext,
    pub candidates: Vec<Candidate>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct GuidanceProviderConfig {
    pub provider_id: String,
    pub program: String,
    #[serde(default)]
    pub argv: Vec<String>,
    #[serde(default)]
    pub options: Value,
    #[serde(default)]
    pub artifacts: Vec<ArtifactDescriptor>,
    #[serde(default, deserialize_with = "deserialize_legacy_host_resources")]
    pub resources: Vec<ResourceDescriptor>,
    /// Full v3 resources; absence retains the legacy v2 host envelope.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resources_v3: Option<Vec<V3ResourceDescriptor>>,
}

fn deserialize_legacy_host_resources<'de, D>(
    deserializer: D,
) -> Result<Vec<ResourceDescriptor>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    use serde::de::Error;
    let values = Vec::<Value>::deserialize(deserializer)?;
    values
        .into_iter()
        .map(|value| {
            if value.get("consistency").is_some() {
                return Err(D::Error::custom(
                    "v3 resource consistency requires resources_v3",
                ));
            }
            serde_json::from_value(value).map_err(D::Error::custom)
        })
        .collect()
}

/// Structured data behind one candidate's guidance explanation. It never
/// contains rendered LMS log text; the Perl host retains that responsibility.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct SelectionTraceV1 {
    pub trace_version: String,
    pub provider_id: String,
    pub host: String,
    #[serde(default)]
    pub policy: Value,
    pub candidates: Vec<SelectionTraceCandidate>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct SelectionTraceCandidate {
    pub candidate_id: String,
    #[serde(default)]
    pub bliss_similarity: Option<f64>,
    #[serde(default)]
    pub guidance: Vec<SelectionTraceContribution>,
    /// Reserved for a future native final-selection host. This first slice
    /// leaves it absent so Lab can retain its established selection formatter.
    #[serde(default)]
    pub final_score: Option<f64>,
    #[serde(default)]
    pub dominant_boost: Option<String>,
    #[serde(default)]
    pub stochastic_key: Option<f64>,
    #[serde(default)]
    pub cutoff: Option<f64>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct SelectionTraceContribution {
    pub channel: String,
    pub score: f64,
    pub confidence: f64,
    pub contribution: f64,
    #[serde(default)]
    pub observation: Option<Value>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum ReaderLifecycleV1 {
    NotStarted,
    Reaped,
    Unconfirmed,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct GuidanceHostResponseV1 {
    pub response_version: String,
    pub valid: bool,
    #[serde(default)]
    pub signals: Vec<GuidanceSignal>,
    /// Validated v3 signals, including provider-owned structured explanations.
    /// Empty for v2 sessions; ordinary signals remain available to v1 consumers.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub v3_signals: Vec<V3GuidanceSignal>,
    #[serde(default)]
    pub diagnostics: Diagnostics,
    #[serde(default)]
    pub selection_trace: Option<SelectionTraceV1>,
    #[serde(default)]
    pub diagnostic: String,
    /// Proof about the immediate provider process, never inferred from a transport timeout.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reader_lifecycle_v1: Option<ReaderLifecycleV1>,
}

impl GuidanceSignal {
    pub fn bounded(mut self) -> Self {
        self.score = self.score.clamp(-1.0, 1.0);
        self.confidence = self.confidence.clamp(0.0, 1.0);
        self
    }
}

pub fn encode<T: Serialize>(value: &T) -> Result<String, serde_json::Error> {
    serde_json::to_string(value)
}

pub fn decode_request(line: &str) -> Result<GuidanceRequest, serde_json::Error> {
    serde_json::from_str(line)
}

/// Decode a v3 request and reject incompatible protocol versions.
pub fn decode_v3_request(line: &str) -> Result<V3GuidanceRequest, serde_json::Error> {
    let request: V3GuidanceRequest = serde_json::from_str(line)?;
    let version = match &request {
        V3GuidanceRequest::Describe { spi_version, .. }
        | V3GuidanceRequest::Prepare { spi_version, .. }
        | V3GuidanceRequest::Score { spi_version, .. }
        | V3GuidanceRequest::Close { spi_version } => *spi_version,
    };
    if version != V3_SPI_VERSION {
        return Err(<serde_json::Error as serde::de::Error>::custom(
            "unsupported guidance request version",
        ));
    }
    if let V3GuidanceRequest::Describe {
        protocol,
        supported_scopes,
        supported_host_policies,
        preparation_capabilities,
        aggregation_capabilities,
        ..
    } = &request
    {
        if protocol != V3_PROTOCOL_NAME {
            return Err(<serde_json::Error as serde::de::Error>::custom(
                "unsupported guidance handshake version or protocol",
            ));
        }
        if supported_scopes
            .iter()
            .chain(supported_host_policies)
            .chain(preparation_capabilities)
            .chain(aggregation_capabilities)
            .any(|value| value.trim().is_empty())
        {
            return Err(<serde_json::Error as serde::de::Error>::custom(
                "invalid host capability identifier",
            ));
        }
    }
    if let V3GuidanceRequest::Prepare {
        job_id,
        selected_channels,
        artifacts,
        resources,
        anchors,
        ..
    } = &request
    {
        if job_id.trim().is_empty()
            || artifacts.iter().any(|a| {
                a.kind.trim().is_empty()
                    || a.path.trim().is_empty()
                    || a.sha256.len() != 64
                    || !a.sha256.bytes().all(|b| b.is_ascii_hexdigit())
            })
            || resources.iter().any(|r| {
                r.kind.trim().is_empty()
                    || r.path.trim().is_empty()
                    || match &r.consistency {
                        V3ResourceConsistency::Snapshot { generation }
                        | V3ResourceConsistency::GenerationGuard { generation } => {
                            generation.trim().is_empty()
                        }
                        V3ResourceConsistency::Live => false,
                    }
            })
        {
            return Err(<serde_json::Error as serde::de::Error>::custom(
                "invalid preparation identity or resource descriptor",
            ));
        }
        let mut anchor_ids = std::collections::BTreeSet::new();
        if anchors.iter().any(|a| {
            a.anchor_id.trim().is_empty()
                || a.track.candidate_id.trim().is_empty()
                || !a.track.valid_identities()
                || !anchor_ids.insert(&a.anchor_id)
        }) {
            return Err(<serde_json::Error as serde::de::Error>::custom(
                "invalid or duplicate anchor identity",
            ));
        }
        let mut seen = std::collections::BTreeSet::new();
        for selected in selected_channels {
            if selected.channel.trim().is_empty()
                || !seen.insert(&selected.channel)
                || !selected.weight.is_finite()
                || !(-1.0..=1.0).contains(&selected.weight)
                || selected.target_percent.is_some_and(|target| target > 100)
                || matches!(&selected.policy, policy::HostPolicyKind::Unknown(name) if name.trim().is_empty())
                || matches!(selected.policy, policy::HostPolicyKind::TargetShare)
                    && selected.target_percent.is_none()
                || matches!(selected.policy, policy::HostPolicyKind::BoundedInfluence)
                    && selected.target_percent.is_some()
            {
                return Err(<serde_json::Error as serde::de::Error>::custom(
                    "invalid or duplicate selected channel",
                ));
            }
        }
    }
    if let V3GuidanceRequest::Score {
        request_id,
        candidates,
        ..
    } = &request
    {
        let mut ids = std::collections::BTreeSet::new();
        if request_id.trim().is_empty()
            || candidates.iter().any(|c| {
                c.candidate_id.trim().is_empty()
                    || !c.valid_identities()
                    || !ids.insert(&c.candidate_id)
            })
        {
            return Err(<serde_json::Error as serde::de::Error>::custom(
                "invalid or duplicate score identity",
            ));
        }
    }
    Ok(request)
}

pub fn decode_response(line: &str) -> Result<GuidanceResponse, serde_json::Error> {
    serde_json::from_str(line)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum V3ControlPhase {
    Prepared,
    Closed,
}

/// A control acknowledgement must match both the launched provider and phase.
/// Provider error messages remain available to the caller but are not success.
pub fn validate_v3_control_response(
    response: &GuidanceResponse,
    expected_provider_id: &str,
    phase: V3ControlPhase,
) -> Result<(), &'static str> {
    if expected_provider_id.trim().is_empty() {
        return Err("invalid expected provider identity");
    }
    match (response, phase) {
        (GuidanceResponse::Prepared { provider_id, .. }, V3ControlPhase::Prepared)
        | (GuidanceResponse::Closed { provider_id }, V3ControlPhase::Closed)
            if provider_id == expected_provider_id =>
        {
            Ok(())
        }
        (GuidanceResponse::Error { provider_id, .. }, _)
            if provider_id
                .as_deref()
                .is_none_or(|id| id == expected_provider_id) =>
        {
            Err("provider reported an error")
        }
        _ => Err("unexpected control response or provider identity"),
    }
}

/// Decode v3 score explanations without losing their structured data.
pub fn decode_v3_scores(line: &str) -> Result<V3ScoreResponse, serde_json::Error> {
    let response: V3ScoreResponse = serde_json::from_str(line)?;
    validate_v3_explanations(&response).map_err(<serde_json::Error as serde::de::Error>::custom)?;
    Ok(response)
}

pub(crate) fn validate_v3_explanations(response: &V3ScoreResponse) -> Result<(), &'static str> {
    for signal in &response.signals {
        if signal.explanations.len() > 8 {
            return Err("too many guidance explanations");
        }
        for explanation in &signal.explanations {
            if explanation.message_key.trim().is_empty()
                || explanation.message_key.len() > 128
                || explanation.parameters.len() > 16
                || explanation.parameters.iter().any(|(key, value)| {
                    key.trim().is_empty()
                        || key.len() > 128
                        || matches!(value, Value::Array(_) | Value::Object(_))
                })
                || serde_json::to_vec(explanation).map_or(true, |encoded| encoded.len() > 4096)
            {
                return Err("invalid guidance explanation");
            }
        }
    }
    Ok(())
}

/// Apply batch validation without discarding v3 explanations from the caller's response.
pub fn validate_v3_score_response(
    request: &V3GuidanceRequest,
    response: &V3ScoreResponse,
    expected_provider_id: &str,
    active_channels: &std::collections::BTreeSet<String>,
) -> Result<(), &'static str> {
    validate_v3_explanations(response)?;
    let compatible = GuidanceResponse::Scores {
        provider_id: response.provider_id.clone(),
        request_id: response.request_id.clone(),
        signals: response
            .signals
            .iter()
            .map(|signal| signal.signal.clone())
            .collect(),
        diagnostics: response.diagnostics.clone(),
    };
    validate_v3_scores(request, &compatible, expected_provider_id, active_channels)
}

/// Validate a score exchange against its prepared channels and scope report.
/// Requests must first be decoded and validated by `decode_v3_request`.
pub fn validate_v3_score_exchange(
    prepare: &V3GuidanceRequest,
    score: &V3GuidanceRequest,
    response: &V3ScoreResponse,
    report: &V3NegotiationReport,
) -> Result<(), &'static str> {
    validate_v3_score_context(prepare, score)?;
    let V3GuidanceRequest::Prepare {
        selected_channels, ..
    } = prepare
    else {
        return Err("expected a prepare request");
    };
    let V3GuidanceRequest::Score { context, .. } = score else {
        return Err("expected a score request");
    };
    if report.scope != context.scope {
        return Err("negotiation scope mismatch");
    }
    if selected_channels
        .iter()
        .any(|entry| report.selected_channels.get(&entry.channel) != Some(entry))
    {
        return Err("prepared channel selection differs from negotiation");
    }
    let active: std::collections::BTreeSet<_> = selected_channels
        .iter()
        .filter(|selection| {
            report
                .channels
                .get(&selection.channel)
                .is_some_and(|decision| decision.status == negotiation::ChannelStatus::Active)
        })
        .map(|selection| selection.channel.clone())
        .collect();
    validate_v3_score_response(score, response, &report.provider_id, &active)
}

/// Verify that scoring context uses only host anchor tokens prepared in this session.
pub fn validate_v3_score_context(
    prepare: &V3GuidanceRequest,
    score: &V3GuidanceRequest,
) -> Result<(), &'static str> {
    let V3GuidanceRequest::Prepare {
        spi_version: prepare_version,
        anchors,
        ..
    } = prepare
    else {
        return Err("expected a prepare request");
    };
    let V3GuidanceRequest::Score {
        spi_version: score_version,
        context,
        ..
    } = score
    else {
        return Err("expected a score request");
    };
    if *prepare_version != V3_SPI_VERSION || *score_version != V3_SPI_VERSION {
        return Err("unsupported request version");
    }
    let known: std::collections::BTreeSet<_> = anchors
        .iter()
        .map(|anchor| anchor.anchor_id.as_str())
        .collect();
    if context
        .left_anchor_id
        .iter()
        .chain(context.right_anchor_id.iter())
        .chain(context.context_track_ids.iter())
        .any(|id| !known.contains(id.as_str()))
    {
        return Err("score context references an unprepared anchor");
    }
    Ok(())
}

/// Validate a score response against the exact admitted batch and active channels.
/// Missing observations are permitted; duplicate or invalid signals reject the batch.
pub fn validate_v3_scores(
    request: &V3GuidanceRequest,
    response: &GuidanceResponse,
    expected_provider_id: &str,
    active_channels: &std::collections::BTreeSet<String>,
) -> Result<(), &'static str> {
    let V3GuidanceRequest::Score {
        spi_version,
        request_id,
        context,
        candidates,
    } = request
    else {
        return Err("expected a score request");
    };
    if *spi_version != V3_SPI_VERSION || request_id.is_empty() || expected_provider_id.is_empty() {
        return Err("invalid score request identity");
    }
    let GuidanceResponse::Scores {
        provider_id,
        request_id: response_id,
        signals,
        ..
    } = response
    else {
        return Err("expected a scores response");
    };
    if provider_id != expected_provider_id || response_id != request_id {
        return Err("score response identity mismatch");
    }
    let mut admitted = std::collections::BTreeSet::new();
    for candidate in candidates {
        if candidate.candidate_id.is_empty() || !admitted.insert(candidate.candidate_id.as_str()) {
            return Err("empty or duplicate candidate identity");
        }
    }
    let mut seen = std::collections::BTreeSet::new();
    for signal in signals {
        if !admitted.contains(signal.candidate_id.as_str())
            || !active_channels.contains(&signal.channel)
            || signal.scope != context.scope
            || !signal.score.is_finite()
            || !(-1.0..=1.0).contains(&signal.score)
            || !signal.confidence.is_finite()
            || !(0.0..=1.0).contains(&signal.confidence)
            || !seen.insert((&signal.candidate_id, &signal.channel))
        {
            return Err("invalid or duplicate guidance signal");
        }
    }
    Ok(())
}

/// Accept only the v3 manifest belonging to the provider the host launched.
/// This checks handshake identity, not transport size or full channel policy.
pub fn decode_v3_manifest(
    line: &str,
    expected_provider_id: &str,
) -> Result<V3Manifest, serde_json::Error> {
    if line.len() > MAX_V3_MANIFEST_BYTES {
        return Err(<serde_json::Error as serde::de::Error>::custom(
            "guidance manifest exceeds size limit",
        ));
    }
    let response: Value = serde_json::from_str(line)?;
    if response.get("type").and_then(Value::as_str) != Some("manifest") {
        return Err(<serde_json::Error as serde::de::Error>::custom(
            "expected guidance manifest",
        ));
    }
    if response.get("max_candidates_per_score") == Some(&Value::Null) {
        return Err(<serde_json::Error as serde::de::Error>::custom(
            "max_candidates_per_score must be a positive integer when present",
        ));
    }
    let manifest: V3Manifest = serde_json::from_value(response)?;
    if manifest.max_candidates_per_score.is_some()
        && manifest.channels.iter().any(|channel| {
            !channel
                .required_capabilities
                .iter()
                .any(|capability| capability == "bounded_score_batches_v1")
        })
    {
        return Err(<serde_json::Error as serde::de::Error>::custom(
            "batch limit requires bounded_score_batches_v1 on every channel",
        ));
    }
    if expected_provider_id.trim().is_empty()
        || manifest.provider_id != expected_provider_id
        || manifest.provider_version.trim().is_empty()
        || manifest.spi_version != V3_SPI_VERSION
        || manifest.protocol != V3_PROTOCOL_NAME
    {
        return Err(<serde_json::Error as serde::de::Error>::custom(
            "invalid guidance manifest identity or protocol",
        ));
    }
    if manifest.channels.iter().any(|channel| {
        channel.scopes.is_empty()
            || channel.scopes.iter().any(|scope| scope.trim().is_empty())
            || channel.supported_host_policies.iter().any(
                |p| matches!(p, policy::HostPolicyKind::Unknown(name) if name.trim().is_empty()),
            )
    }) || manifest
        .capabilities
        .iter()
        .any(|value| value.trim().is_empty())
        || manifest
            .required_context
            .iter()
            .any(|value| value.trim().is_empty())
    {
        return Err(<serde_json::Error as serde::de::Error>::custom(
            "invalid guidance manifest channel or identifier",
        ));
    }
    let channels: Vec<_> = manifest
        .channels
        .iter()
        .map(V3ChannelDescriptor::known_channel)
        .collect();
    let mut families = std::collections::BTreeSet::new();
    let mut memberships = std::collections::BTreeSet::new();
    for family in &manifest.signal_families {
        if family.family_id.trim().is_empty()
            || family.scope.trim().is_empty()
            || family.combination_rule.trim().is_empty()
            || family.channels.is_empty()
            || !families.insert((&family.family_id, &family.scope))
        {
            return Err(<serde_json::Error as serde::de::Error>::custom(
                "invalid signal family declaration",
            ));
        }
        for id in &family.channels {
            if !memberships.insert((id, &family.scope))
                || !manifest
                    .channels
                    .iter()
                    .any(|channel| channel.channel == *id && channel.scopes.contains(&family.scope))
            {
                return Err(<serde_json::Error as serde::de::Error>::custom(
                    "invalid signal family membership",
                ));
            }
        }
    }
    let requirements = manifest
        .channels
        .iter()
        .map(|channel| {
            (
                channel.channel.clone(),
                channel.required_capabilities.clone(),
            )
        })
        .collect();
    negotiation::diagnose_channels_for_scope(
        &channels,
        &Default::default(),
        &[],
        &[],
        GuidanceScope::Global,
        &requirements,
        &[],
        &manifest.inseparable_groups,
    )
    .map_err(<serde_json::Error as serde::de::Error>::custom)?;
    Ok(manifest)
}

/// Negotiate one scoring scope using the declarations actually exchanged on v3.
pub fn negotiate_v3_manifest(
    describe: &V3GuidanceRequest,
    manifest: &V3Manifest,
    prepare: &V3GuidanceRequest,
    scope: GuidanceScope,
) -> Result<std::collections::BTreeMap<String, negotiation::ChannelDiagnostic>, String> {
    // Validate even manually constructed values, not just decoded messages.
    let describe = decode_v3_request(&encode(describe).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    let prepare = decode_v3_request(&encode(prepare).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    let manifest = decode_v3_manifest(
        &encode(manifest).map_err(|e| e.to_string())?,
        &manifest.provider_id,
    )
    .map_err(|e| e.to_string())?;
    let V3GuidanceRequest::Describe {
        supported_scopes,
        supported_host_policies,
        preparation_capabilities,
        aggregation_capabilities,
        ..
    } = describe
    else {
        return Err("expected describe request".into());
    };
    let V3GuidanceRequest::Prepare {
        selected_channels, ..
    } = prepare
    else {
        return Err("expected prepare request".into());
    };
    let scopes: Vec<_> = supported_scopes
        .iter()
        .filter_map(|s| match s.as_str() {
            "global" => Some(GuidanceScope::Global),
            "edge" => Some(GuidanceScope::Edge),
            _ => None,
        })
        .collect();
    let policies: Vec<_> = supported_host_policies
        .iter()
        .map(|p| match p.as_str() {
            "bounded_influence" => policy::HostPolicyKind::BoundedInfluence,
            "target_share" => policy::HostPolicyKind::TargetShare,
            _ => policy::HostPolicyKind::Unknown(p.clone()),
        })
        .collect();
    let selected = selected_channels
        .into_iter()
        .map(|entry| (entry.channel, entry.policy))
        .collect();
    let channels: Vec<_> = manifest
        .channels
        .iter()
        .map(V3ChannelDescriptor::known_channel)
        .collect();
    let requirements = manifest
        .channels
        .iter()
        .map(|entry| (entry.channel.clone(), entry.required_capabilities.clone()))
        .collect();
    let requested_scope = scope.clone();
    let mut result = negotiation::diagnose_channels_for_scope(
        &channels,
        &selected,
        &policies,
        &scopes,
        scope,
        &requirements,
        &preparation_capabilities,
        &manifest.inseparable_groups,
    )?;
    let scope_id = match requested_scope {
        GuidanceScope::Global => "global",
        GuidanceScope::Edge => "edge",
    };
    for family in &manifest.signal_families {
        if family.scope == scope_id && !aggregation_capabilities.contains(&family.combination_rule)
        {
            for id in &family.channels {
                let decision = result.get_mut(id).expect("validated family membership");
                if matches!(
                    decision.status,
                    negotiation::ChannelStatus::Active
                        | negotiation::ChannelStatus::GroupUnavailable
                ) {
                    *decision = negotiation::ChannelDiagnostic {
                        status: negotiation::ChannelStatus::Unsupported,
                        reason: Some(negotiation::ChannelReason::MissingAggregationCapability),
                        details: vec![family.combination_rule.clone()],
                    };
                }
            }
        }
    }
    for group in &manifest.inseparable_groups {
        let blockers: Vec<_> = group
            .iter()
            .filter(|id| result[*id].status != negotiation::ChannelStatus::Active)
            .cloned()
            .collect();
        if !blockers.is_empty() {
            for id in group {
                let decision = result.get_mut(id).expect("validated group membership");
                if decision.status == negotiation::ChannelStatus::Active {
                    *decision = negotiation::ChannelDiagnostic {
                        status: negotiation::ChannelStatus::GroupUnavailable,
                        reason: Some(negotiation::ChannelReason::GroupUnavailable),
                        details: blockers.clone(),
                    };
                }
            }
        }
    }
    Ok(result)
}

/// Produce a report bound to the identity of the provider the host launched.
pub fn negotiate_v3_report(
    expected_provider_id: &str,
    describe: &V3GuidanceRequest,
    manifest: &V3Manifest,
    prepare: &V3GuidanceRequest,
    scope: GuidanceScope,
) -> Result<V3NegotiationReport, String> {
    if expected_provider_id.trim().is_empty() || manifest.provider_id != expected_provider_id {
        return Err("guidance provider identity mismatch".into());
    }
    let V3GuidanceRequest::Prepare {
        selected_channels, ..
    } = prepare
    else {
        return Err("expected prepare request".into());
    };
    Ok(V3NegotiationReport {
        provider_id: expected_provider_id.to_owned(),
        channels: negotiate_v3_manifest(describe, manifest, prepare, scope.clone())?,
        scope,
        selected_channels: selected_channels
            .iter()
            .map(|selection| (selection.channel.clone(), selection.clone()))
            .collect(),
    })
}

/// Keep only channels negotiated active in at least one requested scope.
/// The host must supply every scope it will score in this session and still
/// enforce the corresponding scope-specific report for each score batch.
pub fn filter_v3_prepare(
    prepare: &V3GuidanceRequest,
    reports: &[&V3NegotiationReport],
) -> Result<V3GuidanceRequest, &'static str> {
    if reports.is_empty() || reports[0].provider_id.trim().is_empty() {
        return Err("missing provider negotiation report");
    }
    let mut scopes = std::collections::BTreeSet::new();
    for report in reports {
        let scope = match report.scope {
            GuidanceScope::Global => "global",
            GuidanceScope::Edge => "edge",
        };
        if report.provider_id != reports[0].provider_id || !scopes.insert(scope) {
            return Err("inconsistent provider negotiation reports");
        }
    }
    let mut filtered = prepare.clone();
    let V3GuidanceRequest::Prepare {
        spi_version,
        selected_channels,
        ..
    } = &mut filtered
    else {
        return Err("expected a prepare request");
    };
    if *spi_version != V3_SPI_VERSION {
        return Err("unsupported request version");
    }
    let distinct: std::collections::BTreeSet<_> = selected_channels
        .iter()
        .map(|entry| &entry.channel)
        .collect();
    if distinct.len() != selected_channels.len()
        || reports
            .iter()
            .any(|report| report.selected_channels.len() != selected_channels.len())
        || selected_channels.iter().any(|entry| {
            reports.iter().any(|report| {
                !report.channels.contains_key(&entry.channel)
                    || report.selected_channels.get(&entry.channel) != Some(entry)
            })
        })
    {
        return Err("selected channel differs from negotiation report");
    }
    selected_channels.retain(|entry| {
        reports.iter().any(|report| {
            report.channels[&entry.channel].status == negotiation::ChannelStatus::Active
        })
    });
    Ok(filtered)
}

/// Enforce the host's single active target-share rule across provider sessions.
/// A zero target is explicitly neutral and does not occupy that slot.
pub fn validate_v3_target_share(
    sessions: &[(&V3NegotiationReport, &V3GuidanceRequest)],
) -> Result<(), &'static str> {
    let mut provider_scopes = std::collections::BTreeSet::new();
    let mut provider_selections = std::collections::BTreeMap::new();
    let mut active_targets = std::collections::BTreeSet::new();
    for (report, prepare) in sessions {
        let scope = match report.scope {
            GuidanceScope::Global => "global",
            GuidanceScope::Edge => "edge",
        };
        if report.provider_id.trim().is_empty()
            || !provider_scopes.insert((&report.provider_id, scope))
        {
            return Err("empty or duplicate provider scope");
        }
        if let Some(previous) =
            provider_selections.insert(&report.provider_id, &report.selected_channels)
        {
            if previous != &report.selected_channels {
                return Err("inconsistent provider selections across scopes");
            }
        }
        let V3GuidanceRequest::Prepare {
            spi_version,
            selected_channels,
            ..
        } = prepare
        else {
            return Err("expected a prepare request");
        };
        if *spi_version != V3_SPI_VERSION {
            return Err("unsupported request version");
        }
        for selected in selected_channels {
            if report.selected_channels.get(&selected.channel) != Some(selected) {
                return Err("selected channel differs from negotiation report");
            }
            let Some(diagnostic) = report.channels.get(&selected.channel) else {
                return Err("selected channel missing from negotiation report");
            };
            if diagnostic.status == negotiation::ChannelStatus::Active
                && matches!(selected.policy, policy::HostPolicyKind::TargetShare)
                && selected.target_percent.unwrap_or(0) > 0
            {
                active_targets.insert((&report.provider_id, &selected.channel));
                if active_targets.len() > 1 {
                    return Err("multiple active target-share policies");
                }
            }
        }
    }
    Ok(())
}

/// A shared family ID and scope must have one declared combination rule.
/// Call this across active providers before combining their observations.
pub fn validate_v3_family_compatibility(
    sessions: &[(&V3Manifest, &V3NegotiationReport)],
    scope: GuidanceScope,
) -> Result<(), &'static str> {
    let scope_id = match scope {
        GuidanceScope::Global => "global",
        GuidanceScope::Edge => "edge",
    };
    let mut providers = std::collections::BTreeSet::new();
    let mut rules = std::collections::BTreeMap::new();
    for (manifest, report) in sessions {
        if manifest.provider_id != report.provider_id || !providers.insert(&manifest.provider_id) {
            return Err("invalid or duplicate provider identity");
        }
        for family in &manifest.signal_families {
            if !family.shared
                || family.scope != scope_id
                || !family.channels.iter().any(|id| {
                    report.channels.get(id).is_some_and(|decision| {
                        decision.status == negotiation::ChannelStatus::Active
                    })
                })
            {
                continue;
            }
            if let Some(previous) = rules.insert(&family.family_id, &family.combination_rule) {
                if previous != &family.combination_rule {
                    return Err("conflicting signal family combination rules");
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::policy::{
        bounded_multiplier, saturating_time_signal, target_share_multiplier,
        AppliedGuidanceContribution, GuidancePolicyEntry, HostPolicyKind,
    };

    #[test]
    fn guidance_log_event_round_trips_without_rendered_text() {
        let event = GuidanceLogEventV1 {
            event_version: GUIDANCE_LOG_EVENT_VERSION.into(),
            level: GuidanceLogLevel::Info,
            phase: "prepare".into(),
            event: "lastfm_lookup_completed".into(),
            provider_id: "lastfm-guidance".into(),
            operation: Some("artist.getSimilar".into()),
            source: Some(serde_json::json!({"label": "Rotor", "identity_kind": "artist_mbid"})),
            cache_state: Some("miss".into()),
            result_count: Some(25),
            details: Some(serde_json::json!({"request_count": 1})),
        };

        let encoded = serde_json::to_value(&event).unwrap();
        let decoded: GuidanceLogEventV1 = serde_json::from_value(encoded.clone()).unwrap();

        assert_eq!(decoded, event);
        assert!(encoded.get("message").is_none());
    }

    #[test]
    fn diagnostics_extract_only_valid_bounded_log_events() {
        let valid = serde_json::json!({
            "event_version": "guidance_log_event_v1",
            "level": "debug",
            "phase": "score",
            "event": "library_signals_scored",
            "provider_id": "library-signals-guidance",
            "result_count": 20,
            "details": {}
        });
        let mut events = vec![valid.clone(); MAX_GUIDANCE_LOG_EVENTS + 5];
        events.insert(0, serde_json::json!({"event_version": "unknown"}));
        events.insert(
            0,
            serde_json::json!({"event_version": "guidance_log_event_v1", "level": "verbose"}),
        );
        let diagnostics = Diagnostics {
            details: Some(serde_json::json!({"log_events_v1": events})),
            ..Diagnostics::default()
        };

        let extracted = extract_guidance_log_events(&diagnostics);

        assert_eq!(extracted.len(), MAX_GUIDANCE_LOG_EVENTS);
        assert!(extracted
            .iter()
            .all(|event| event.event == "library_signals_scored"));
    }

    #[test]
    fn merging_log_events_preserves_unrelated_diagnostics_and_drops_oversized_events() {
        let mut diagnostics = Diagnostics {
            details: Some(serde_json::json!({"coverage": {"known": 18}})),
            ..Diagnostics::default()
        };
        let small = GuidanceLogEventV1 {
            event_version: GUIDANCE_LOG_EVENT_VERSION.into(),
            level: GuidanceLogLevel::Info,
            phase: "prepare".into(),
            event: "library_signals_prepared".into(),
            provider_id: "library-signals-guidance".into(),
            operation: None,
            source: None,
            cache_state: None,
            result_count: Some(18),
            details: None,
        };
        let mut oversized = small.clone();
        oversized.details =
            Some(serde_json::json!({"payload": "x".repeat(MAX_GUIDANCE_LOG_EVENT_BYTES)}));

        merge_guidance_log_events(&mut diagnostics, [small.clone(), oversized]);

        assert_eq!(
            diagnostics.details.as_ref().unwrap()["coverage"]["known"],
            18
        );
        assert_eq!(extract_guidance_log_events(&diagnostics), vec![small]);
    }

    #[test]
    fn shared_policy_clamps_orders_and_reports_bounded_contributions() {
        let entries = vec![
            GuidancePolicyEntry {
                provider_id: "lastfm-guidance".into(),
                channel: "lastfm_artist".into(),
                weight: 4.0,
                target_percent: None,
            },
            GuidancePolicyEntry {
                provider_id: "library-signals".into(),
                channel: "playcount".into(),
                weight: -4.0,
                target_percent: None,
            },
        ];

        let contributions = AppliedGuidanceContribution::from_policy_entries(&entries, 0.5, 0.8);
        assert_eq!(contributions.len(), 2);
        assert_eq!(contributions[0].provider_id, "lastfm-guidance");
        assert_eq!(contributions[1].provider_id, "library-signals");
        assert!((contributions[0].multiplier - bounded_multiplier(1.0, 0.4)).abs() < 1e-12);
        assert!((contributions[1].multiplier - bounded_multiplier(-1.0, 0.4)).abs() < 1e-12);
    }

    #[test]
    fn shared_policy_uses_lab_exponential_time_signal() {
        let horizon = 10 * 86_400;
        assert_eq!(
            saturating_time_signal(None, 1_000_000, horizon, false),
            None
        );
        assert_eq!(
            saturating_time_signal(Some(0), 1_000_000, horizon, true),
            Some(-1.0)
        );
        assert_eq!(
            saturating_time_signal(Some(1_000_001), 1_000_000, horizon, false),
            Some(1.0)
        );

        let at_horizon =
            saturating_time_signal(Some(1_000_000 - horizon), 1_000_000, horizon, false).unwrap();
        assert!((at_horizon - ((2.0 * (-1.0_f64).exp()) - 1.0)).abs() < 1e-12);
    }

    #[test]
    fn shared_policy_calculates_sparse_target_share_multiplier() {
        let multiplier = target_share_multiplier(75, 0.2, 1.8);
        assert!(multiplier > 1.0);
        assert_eq!(target_share_multiplier(0, 0.2, 1.8), 1.0);
        assert_eq!(target_share_multiplier(75, 0.0, 1.8), 1.0);
    }

    #[test]
    fn manifest_declares_host_policy_capability_per_channel() {
        let channel = ChannelDescriptor {
            channel: "lastfm_artist".into(),
            scopes: vec![GuidanceScope::Global, GuidanceScope::Edge],
            supported_host_policies: vec![
                HostPolicyKind::BoundedInfluence,
                HostPolicyKind::TargetShare,
            ],
        };

        let decoded: ChannelDescriptor = serde_json::from_str(&encode(&channel).unwrap()).unwrap();
        assert_eq!(
            decoded.supported_host_policies,
            channel.supported_host_policies
        );
    }

    #[test]
    fn score_request_round_trips_as_jsonl() {
        let request = GuidanceRequest::Score {
            spi_version: SPI_VERSION,
            request_id: "batch-1".into(),
            context: ScoreContext {
                scope: GuidanceScope::Edge,
                left_anchor_id: Some("source-a".into()),
                right_anchor_id: Some("source-b".into()),
                context_track_ids: vec!["source-a".into()],
            },
            candidates: vec![Candidate {
                candidate_id: "bliss-row-42".into(),
                lms_urlmd5: None,
                database_file: Some("/music/a.mp3".into()),
                title: Some("A song".into()),
                artist: Some("An artist".into()),
                album: None,
                recording_mbid: None,
                artist_mbids: vec![],
            }],
        };
        let encoded = encode(&request).unwrap();
        assert!(!encoded.contains('\n'));
        assert_eq!(decode_request(&encoded).unwrap(), request);
    }

    #[test]
    fn signals_are_bounded() {
        let signal = GuidanceSignal {
            candidate_id: "c".into(),
            channel: "playcount".into(),
            scope: GuidanceScope::Global,
            score: 4.0,
            confidence: -2.0,
            rationale: None,
            observed_at: None,
            observation: None,
        }
        .bounded();
        assert_eq!(signal.score, 1.0);
        assert_eq!(signal.confidence, 0.0);
    }

    #[test]
    fn guidance_signal_round_trips_a_stable_channel() {
        let signal = GuidanceSignal {
            candidate_id: "bliss-row-42".into(),
            channel: "lastfm_track".into(),
            scope: GuidanceScope::Edge,
            score: 0.75,
            confidence: 0.9,
            rationale: Some("similar recording".into()),
            observed_at: None,
            observation: Some(serde_json::json!({"recording_mbid": "fixture"})),
        };

        let decoded: GuidanceSignal = serde_json::from_str(&encode(&signal).unwrap()).unwrap();
        assert_eq!(decoded.channel, "lastfm_track");
        assert_eq!(decoded.observation, signal.observation);
    }

    #[test]
    fn prepare_round_trips_artifacts_and_resources_without_candidate_inventory() {
        let request = GuidanceRequest::Prepare {
            spi_version: 2,
            job_id: "preview-42".into(),
            options: serde_json::json!({"preference_percent": -40}),
            artifacts: vec![ArtifactDescriptor {
                kind: "resolved-lastfm-evidence-v1".into(),
                path: "/private/job/semantic-evidence.json".into(),
                sha256: "a".repeat(64),
            }],
            resources: vec![ResourceDescriptor {
                kind: "lms-persist-sqlite-v1".into(),
                path: "/private/lms/persist.db".into(),
                access: ResourceAccess::ReadOnly,
            }],
            anchors: vec![],
        };

        let encoded = encode(&request).unwrap();
        assert!(!encoded.contains("candidates"));
        assert_eq!(decode_request(&encoded).unwrap(), request);
    }

    #[test]
    fn score_candidate_preserves_lms_urlmd5() {
        let request = GuidanceRequest::Score {
            spi_version: 2,
            request_id: "batch-1".into(),
            context: ScoreContext {
                scope: GuidanceScope::Global,
                left_anchor_id: None,
                right_anchor_id: None,
                context_track_ids: vec![],
            },
            candidates: vec![Candidate {
                candidate_id: "bliss-row-42".into(),
                lms_urlmd5: Some("aabbcc".into()),
                database_file: None,
                title: None,
                artist: None,
                album: None,
                recording_mbid: None,
                artist_mbids: vec![],
            }],
        };

        let decoded = decode_request(&encode(&request).unwrap()).unwrap();
        let GuidanceRequest::Score { candidates, .. } = decoded else {
            panic!("expected a score request");
        };
        assert_eq!(candidates[0].lms_urlmd5.as_deref(), Some("aabbcc"));
    }

    #[test]
    fn v2_schema_declares_candidate_free_prepare() {
        let schema: Value =
            serde_json::from_str(include_str!("../schemas/guidance-addon-spi-v2.schema.json"))
                .unwrap();
        let prepare = &schema["$defs"]["prepare"];
        assert!(prepare["required"]
            .as_array()
            .unwrap()
            .contains(&Value::String("artifacts".into())));
        assert!(prepare["required"]
            .as_array()
            .unwrap()
            .contains(&Value::String("resources".into())));
        assert!(prepare["properties"].get("candidates").is_none());
    }

    #[test]
    fn v2_protocol_name_is_host_neutral() {
        assert_eq!(PROTOCOL_NAME, "bliss-guidance-jsonl-v2");
        let schema: Value =
            serde_json::from_str(include_str!("../schemas/guidance-addon-spi-v2.schema.json"))
                .unwrap();
        assert_eq!(
            schema["$defs"]["manifest"]["properties"]["protocol"]["const"],
            Value::String(PROTOCOL_NAME.into()),
        );
    }

    #[test]
    fn manifest_round_trips_provider_local_channel_scopes() {
        let manifest = Manifest {
            spi_version: SPI_VERSION,
            provider_id: "fixture-guidance".into(),
            provider_version: "1.0.0".into(),
            protocol: PROTOCOL_NAME.into(),
            capabilities: vec![Capability::GlobalCandidateGuidance],
            channels: vec![ChannelDescriptor {
                channel: "preference".into(),
                scopes: vec![GuidanceScope::Global],
                supported_host_policies: vec![policy::HostPolicyKind::BoundedInfluence],
            }],
            required_context: vec![],
            configuration_schema: None,
        };

        let decoded: Manifest = serde_json::from_str(&encode(&manifest).unwrap()).unwrap();
        assert_eq!(decoded.channels, manifest.channels);
    }

    #[test]
    fn library_signals_selection_trace_fixture_round_trips_without_rendered_log_text() {
        let fixture: SelectionTraceV1 = serde_json::from_str(include_str!(
            "../fixtures/selection-trace-v1-library-signals.json"
        ))
        .expect("Library Signals selection trace fixture must be valid");

        assert_eq!(fixture.trace_version, "selection_trace_v1");
        assert_eq!(fixture.provider_id, "library-signals-guidance");
        assert_eq!(fixture.candidates.len(), 1);
        assert_eq!(
            fixture.candidates[0].candidate_id,
            "file:///music/example.flac"
        );
        assert_eq!(fixture.candidates[0].guidance.len(), 3);
        assert!(!encode(&fixture)
            .expect("trace encodes")
            .contains("Candidate selection:"));
    }

    #[test]
    fn library_signals_host_request_fixture_round_trips() {
        let fixture: GuidanceHostRequestV1 = serde_json::from_str(include_str!(
            "../fixtures/guidance-host-request-v1-library-signals.json"
        ))
        .expect("Library Signals host request fixture must be valid");
        assert_eq!(fixture.request_version, "guidance_host_request_v1");
        assert_eq!(fixture.provider.provider_id, "library-signals-guidance");
        assert_eq!(fixture.anchors.len(), 1);
        assert_eq!(fixture.anchors[0].anchor_id, "seed-1");
        assert_eq!(fixture.candidates[0].lms_urlmd5.as_deref(), Some("aabbcc"));
    }
}
