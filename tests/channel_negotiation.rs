use std::collections::BTreeMap;

use bliss_playlist_guidance_spi::{
    negotiation::{
        diagnose_channels_for_scope, negotiate_channels, negotiate_channels_for_scope,
        ChannelReason, ChannelStatus,
    },
    policy::HostPolicyKind,
    ChannelDescriptor, GuidanceScope,
};

fn channel(name: &str, policies: Vec<HostPolicyKind>) -> ChannelDescriptor {
    ChannelDescriptor {
        channel: name.into(),
        scopes: vec![GuidanceScope::Global],
        supported_host_policies: policies,
    }
}

#[test]
fn diagnostics_explain_independent_and_grouped_failures() {
    let channels = vec![
        channel("grouped", vec![HostPolicyKind::BoundedInfluence]),
        channel("missing", vec![HostPolicyKind::BoundedInfluence]),
        channel("future", vec![HostPolicyKind::Unknown("new_policy".into())]),
        channel("active", vec![HostPolicyKind::BoundedInfluence]),
        channel("disabled", vec![HostPolicyKind::BoundedInfluence]),
    ];
    let selected = BTreeMap::from([
        ("grouped".into(), HostPolicyKind::BoundedInfluence),
        ("missing".into(), HostPolicyKind::BoundedInfluence),
        (
            "future".into(),
            HostPolicyKind::Unknown("new_policy".into()),
        ),
        ("active".into(), HostPolicyKind::BoundedInfluence),
    ]);
    let required = BTreeMap::from([("missing".into(), vec!["trusted_snapshot".into()])]);
    let result = diagnose_channels_for_scope(
        &channels,
        &selected,
        &[HostPolicyKind::BoundedInfluence],
        &[GuidanceScope::Global],
        GuidanceScope::Global,
        &required,
        &[],
        &[vec!["grouped".into(), "missing".into()]],
    )
    .unwrap();
    assert_eq!(
        result["grouped"].reason,
        Some(ChannelReason::GroupUnavailable)
    );
    assert_eq!(result["grouped"].details, vec!["missing"]);
    assert_eq!(
        result["missing"].reason,
        Some(ChannelReason::MissingCapabilities)
    );
    assert_eq!(result["missing"].details, vec!["trusted_snapshot"]);
    assert_eq!(result["future"].reason, Some(ChannelReason::UnknownPolicy));
    assert_eq!(result["future"].details, vec!["new_policy"]);
    assert_eq!(result["active"].status, ChannelStatus::Active);
    assert_eq!(result["active"].reason, None);
    assert_eq!(
        result["disabled"].reason,
        Some(ChannelReason::NotConfigured)
    );
    let json = serde_json::to_value(&result["missing"]).unwrap();
    assert_eq!(json["status"], "unsupported");
    assert_eq!(json["reason"], "missing_capabilities");
}

#[test]
fn diagnostics_distinguish_unsupported_policy_and_scope() {
    let channels = vec![
        channel("policy", vec![HostPolicyKind::TargetShare]),
        channel("scope", vec![HostPolicyKind::BoundedInfluence]),
    ];
    let selected = BTreeMap::from([
        ("policy".into(), HostPolicyKind::TargetShare),
        ("scope".into(), HostPolicyKind::BoundedInfluence),
    ]);
    let result = diagnose_channels_for_scope(
        &channels,
        &selected,
        &[HostPolicyKind::BoundedInfluence],
        &[GuidanceScope::Global, GuidanceScope::Edge],
        GuidanceScope::Edge,
        &BTreeMap::new(),
        &[],
        &[],
    )
    .unwrap();
    assert_eq!(
        result["policy"].reason,
        Some(ChannelReason::PolicyNotSupported)
    );
    assert_eq!(result["policy"].details, vec!["target_share"]);
    assert_eq!(
        result["scope"].reason,
        Some(ChannelReason::ScopeNotSupported)
    );
}

#[test]
fn unknown_policy_does_not_disable_an_independent_supported_channel() {
    let channels = vec![
        channel("rating", vec![HostPolicyKind::BoundedInfluence]),
        channel(
            "future",
            vec![HostPolicyKind::Unknown("future_policy".into())],
        ),
    ];
    let selected = BTreeMap::from([
        ("rating".into(), HostPolicyKind::BoundedInfluence),
        (
            "future".into(),
            HostPolicyKind::Unknown("future_policy".into()),
        ),
    ]);
    let result = negotiate_channels(
        &channels,
        &selected,
        &[HostPolicyKind::BoundedInfluence],
        &[GuidanceScope::Global],
        &[],
    )
    .unwrap();
    assert_eq!(result["rating"], ChannelStatus::Active);
    assert_eq!(result["future"], ChannelStatus::Unsupported);
}

#[test]
fn unknown_selected_policy_never_falls_back_to_known_policy() {
    let channels = vec![channel(
        "rating",
        vec![
            HostPolicyKind::BoundedInfluence,
            HostPolicyKind::Unknown("future_policy".into()),
        ],
    )];
    let selected = BTreeMap::from([(
        "rating".into(),
        HostPolicyKind::Unknown("future_policy".into()),
    )]);
    let result = negotiate_channels(
        &channels,
        &selected,
        &[HostPolicyKind::BoundedInfluence],
        &[GuidanceScope::Global],
        &[],
    )
    .unwrap();
    assert_eq!(result["rating"], ChannelStatus::Unsupported);
}

#[test]
fn unsupported_member_disables_the_inseparable_group_only() {
    let channels = vec![
        channel("a", vec![HostPolicyKind::BoundedInfluence]),
        channel("b", vec![HostPolicyKind::Unknown("future_policy".into())]),
        channel("c", vec![HostPolicyKind::BoundedInfluence]),
    ];
    let selected = BTreeMap::from([
        ("a".into(), HostPolicyKind::BoundedInfluence),
        ("b".into(), HostPolicyKind::Unknown("future_policy".into())),
        ("c".into(), HostPolicyKind::BoundedInfluence),
    ]);
    let result = negotiate_channels(
        &channels,
        &selected,
        &[HostPolicyKind::BoundedInfluence],
        &[GuidanceScope::Global],
        &[vec!["a".into(), "b".into()]],
    )
    .unwrap();
    assert_eq!(result["a"], ChannelStatus::GroupUnavailable);
    assert_eq!(result["b"], ChannelStatus::Unsupported);
    assert_eq!(result["c"], ChannelStatus::Active);
}

#[test]
fn disabled_and_wrong_scope_channels_cannot_be_activated() {
    let channels = vec![
        channel("disabled", vec![HostPolicyKind::BoundedInfluence]),
        channel("wrong_scope", vec![HostPolicyKind::BoundedInfluence]),
    ];
    let selected = BTreeMap::from([("wrong_scope".into(), HostPolicyKind::BoundedInfluence)]);
    let result = negotiate_channels(
        &channels,
        &selected,
        &[HostPolicyKind::BoundedInfluence],
        &[GuidanceScope::Edge],
        &[],
    )
    .unwrap();
    assert_eq!(result["disabled"], ChannelStatus::Disabled);
    assert_eq!(result["wrong_scope"], ChannelStatus::Unsupported);
}

#[test]
fn rejects_unknown_or_duplicate_group_members_and_undeclared_selection() {
    let channels = vec![channel("a", vec![HostPolicyKind::BoundedInfluence])];
    let selected = BTreeMap::from([("a".into(), HostPolicyKind::BoundedInfluence)]);
    let host = &[HostPolicyKind::BoundedInfluence];
    let scopes = &[GuidanceScope::Global];
    assert!(negotiate_channels(
        &channels,
        &selected,
        host,
        scopes,
        &[vec!["a".into(), "missing".into()]]
    )
    .is_err());
    assert!(negotiate_channels(
        &channels,
        &selected,
        host,
        scopes,
        &[vec!["a".into()], vec!["a".into()]]
    )
    .is_err());
    assert!(negotiate_channels(
        &channels,
        &BTreeMap::from([("missing".into(), HostPolicyKind::BoundedInfluence)]),
        host,
        scopes,
        &[]
    )
    .is_err());
}

#[test]
fn host_cannot_activate_an_unknown_policy_merely_by_listing_it() {
    let future = HostPolicyKind::Unknown("future_policy".into());
    let channels = vec![channel("future", vec![future.clone()])];
    let selected = BTreeMap::from([("future".into(), future.clone())]);
    let result = negotiate_channels(
        &channels,
        &selected,
        &[future],
        &[GuidanceScope::Global],
        &[],
    )
    .unwrap();
    assert_eq!(result["future"], ChannelStatus::Unsupported);
}

#[test]
fn requested_scope_is_checked_even_when_host_supports_other_scopes() {
    let channels = vec![channel("rating", vec![HostPolicyKind::BoundedInfluence])];
    let selected = BTreeMap::from([("rating".into(), HostPolicyKind::BoundedInfluence)]);
    let result = negotiate_channels_for_scope(
        &channels,
        &selected,
        &[HostPolicyKind::BoundedInfluence],
        &[GuidanceScope::Global, GuidanceScope::Edge],
        GuidanceScope::Edge,
        &BTreeMap::new(),
        &[],
        &[],
    )
    .unwrap();
    assert_eq!(result["rating"], ChannelStatus::Unsupported);
}

#[test]
fn missing_capability_disables_its_group_but_not_independent_channels() {
    let channels = vec![
        channel("a", vec![HostPolicyKind::BoundedInfluence]),
        channel("b", vec![HostPolicyKind::BoundedInfluence]),
        channel("c", vec![HostPolicyKind::BoundedInfluence]),
    ];
    let selected = BTreeMap::from([
        ("a".into(), HostPolicyKind::BoundedInfluence),
        ("b".into(), HostPolicyKind::BoundedInfluence),
        ("c".into(), HostPolicyKind::BoundedInfluence),
    ]);
    let required = BTreeMap::from([("b".into(), vec!["trusted_snapshot".into()])]);
    let result = negotiate_channels_for_scope(
        &channels,
        &selected,
        &[HostPolicyKind::BoundedInfluence],
        &[GuidanceScope::Global],
        GuidanceScope::Global,
        &required,
        &[],
        &[vec!["a".into(), "b".into()]],
    )
    .unwrap();
    assert_eq!(result["a"], ChannelStatus::GroupUnavailable);
    assert_eq!(result["b"], ChannelStatus::Unsupported);
    assert_eq!(result["c"], ChannelStatus::Active);
}

#[test]
fn declared_capability_enables_matching_channel_and_invalid_requirements_fail() {
    let channels = vec![channel("a", vec![HostPolicyKind::BoundedInfluence])];
    let selected = BTreeMap::from([("a".into(), HostPolicyKind::BoundedInfluence)]);
    let required = BTreeMap::from([("a".into(), vec!["trusted_snapshot".into()])]);
    let result = negotiate_channels_for_scope(
        &channels,
        &selected,
        &[HostPolicyKind::BoundedInfluence],
        &[GuidanceScope::Global],
        GuidanceScope::Global,
        &required,
        &["trusted_snapshot".into()],
        &[],
    )
    .unwrap();
    assert_eq!(result["a"], ChannelStatus::Active);
    let invalid = BTreeMap::from([("missing".into(), vec!["trusted_snapshot".into()])]);
    assert!(negotiate_channels_for_scope(
        &channels,
        &selected,
        &[HostPolicyKind::BoundedInfluence],
        &[GuidanceScope::Global],
        GuidanceScope::Global,
        &invalid,
        &[],
        &[]
    )
    .is_err());
}
