use std::collections::BTreeSet;

use bliss_playlist_guidance_spi::{
    bindings::{validate_v3_bindings, V3ControlBinding},
    decode_response, decode_v3_manifest, decode_v3_request, decode_v3_scores, filter_v3_prepare,
    negotiate_v3_manifest, negotiate_v3_report,
    presentation::V3PresentationMetadata,
    validate_v3_control_response, validate_v3_family_compatibility, validate_v3_score_context,
    validate_v3_score_exchange, validate_v3_score_response, validate_v3_target_share,
    GuidanceScope, V3ControlPhase,
};
use serde_json::{json, Value};

#[test]
fn synthetic_provider_lifecycle_keeps_independent_supported_guidance() {
    let schema: Value =
        serde_json::from_str(include_str!("../schemas/guidance-addon-spi-v3.schema.json")).unwrap();
    let validator = jsonschema::validator_for(&schema).unwrap();
    let describe = json!({"type":"describe", "spi_version":3, "protocol":"bliss-guidance-jsonl-v3", "supported_scopes":["edge"], "supported_host_policies":["bounded_influence"], "preparation_capabilities":["read_only_resources"]});
    let manifest = json!({"type":"manifest", "spi_version":3, "provider_id":"independent-example", "provider_version":"1.0", "protocol":"bliss-guidance-jsonl-v3", "capabilities":["future_capability"], "channels":[
      {"channel":"personal_rating", "scopes":["edge"], "supported_host_policies":["bounded_influence"], "required_capabilities":["read_only_resources"]},
      {"channel":"future_signal", "scopes":["edge"], "supported_host_policies":["future_policy"]}
    ]});
    let binding: V3ControlBinding = serde_json::from_value(json!({"channel":"personal_rating", "weight_control":"unfamiliar_rating_strength", "weight_divisor":100.0, "policy_source":{"kind":"fixed", "policy":"bounded_influence"}})).unwrap();
    let selected = binding
        .resolve(json!({"unfamiliar_rating_strength":0}).as_object().unwrap())
        .unwrap();
    let prepare = json!({"type":"prepare", "spi_version":3, "job_id":"job", "options":{}, "artifacts":[], "resources":[], "anchors":[{"anchor_id":"left", "candidate_id":"source"}], "selected_channels":[
      selected,
      {"channel":"future_signal", "policy":"future_policy", "weight":0.5}
    ]});
    let prepared = json!({"type":"prepared", "provider_id":"independent-example", "snapshot_id":null, "diagnostics":{}});
    let score = json!({"type":"score", "spi_version":3, "request_id":"batch1", "context":{"scope":"edge", "left_anchor_id":"left"}, "candidates":[{"candidate_id":"a"}, {"candidate_id":"b"}]});
    let scores = json!({"type":"scores", "provider_id":"independent-example", "request_id":"batch1", "signals":[{"candidate_id":"a", "channel":"personal_rating", "scope":"edge", "score":-0.7, "confidence":0.8, "explanations":[{"message_key":"rating.observed", "parameters":{"rating":2}}]}], "diagnostics":{}});
    let close = json!({"type":"close", "spi_version":3});
    let closed = json!({"type":"closed", "provider_id":"independent-example"});
    for message in [
        &describe, &manifest, &prepare, &prepared, &score, &scores, &close, &closed,
    ] {
        assert!(validator.is_valid(message), "schema rejected {message}");
    }
    let describe = decode_v3_request(&describe.to_string()).unwrap();
    let manifest = decode_v3_manifest(&manifest.to_string(), "independent-example").unwrap();
    assert!(validate_v3_bindings(
        &[binding],
        &manifest.channels,
        &BTreeSet::from(["unfamiliar_rating_strength".to_owned()])
    )
    .is_ok());
    let metadata: V3PresentationMetadata = serde_json::from_value(json!({"channel_labels":{"personal_rating":"EXAMPLE_RATING"}, "explanations":{"rating.observed":"EXAMPLE_RATING_OBSERVED"}})).unwrap();
    assert!(metadata.validate(&manifest.channels).is_ok());
    let prepare = decode_v3_request(&prepare.to_string()).unwrap();
    let decisions =
        negotiate_v3_manifest(&describe, &manifest, &prepare, GuidanceScope::Edge).unwrap();
    let report = negotiate_v3_report(
        "independent-example",
        &describe,
        &manifest,
        &prepare,
        GuidanceScope::Edge,
    )
    .unwrap();
    let filtered = filter_v3_prepare(&prepare, &[&report]).unwrap();
    let mut changed = prepare.clone();
    if let bliss_playlist_guidance_spi::V3GuidanceRequest::Prepare {
        selected_channels, ..
    } = &mut changed
    {
        selected_channels[0].weight = 0.9;
    }
    assert!(filter_v3_prepare(&changed, &[&report]).is_err());
    let mut removed = prepare.clone();
    if let bliss_playlist_guidance_spi::V3GuidanceRequest::Prepare {
        selected_channels, ..
    } = &mut removed
    {
        selected_channels.pop();
    }
    assert!(filter_v3_prepare(&removed, &[&report]).is_err());
    let filtered_json = serde_json::to_value(&filtered).unwrap();
    assert_eq!(
        filtered_json["selected_channels"].as_array().unwrap().len(),
        1
    );
    assert_eq!(
        filtered_json["selected_channels"][0]["channel"],
        "personal_rating"
    );
    assert_eq!(filtered_json["selected_channels"][0]["weight"], 0.0);
    let report_json = serde_json::to_value(&report).unwrap();
    let report_schema: Value = serde_json::from_str(include_str!(
        "../schemas/guidance-negotiation-report-v3.schema.json"
    ))
    .unwrap();
    let report_validator = jsonschema::validator_for(&report_schema).unwrap();
    assert!(report_validator.is_valid(&report_json));
    let mut invalid_report = report_json.clone();
    invalid_report["scope"] = json!("unsupported_scope");
    assert!(!report_validator.is_valid(&invalid_report));
    assert_eq!(report_json["provider_id"], "independent-example");
    assert_eq!(
        report_json["channels"]["future_signal"]["reason"],
        "unknown_policy"
    );
    assert!(negotiate_v3_report(
        "wrong-provider",
        &describe,
        &manifest,
        &prepare,
        GuidanceScope::Edge
    )
    .is_err());
    assert_eq!(
        serde_json::to_value(&decisions["personal_rating"]).unwrap()["status"],
        "active"
    );
    assert_eq!(
        serde_json::to_value(&decisions["future_signal"]).unwrap()["reason"],
        "unknown_policy"
    );
    let score = decode_v3_request(&score.to_string()).unwrap();
    assert!(validate_v3_score_context(&prepare, &score).is_ok());
    let scores = decode_v3_scores(&scores.to_string()).unwrap();
    assert_eq!(
        scores.signals[0].explanations[0].message_key,
        "rating.observed"
    );
    assert_eq!(
        metadata.explanation_label(&scores.signals[0].explanations[0].message_key),
        Some("EXAMPLE_RATING_OBSERVED")
    );
    assert!(validate_v3_score_response(
        &score,
        &scores,
        "independent-example",
        &BTreeSet::from(["personal_rating".to_owned()])
    )
    .is_ok());
    assert!(validate_v3_score_exchange(&filtered, &score, &scores, &report).is_ok());
    let mut changed_filtered = filtered.clone();
    if let bliss_playlist_guidance_spi::V3GuidanceRequest::Prepare {
        selected_channels, ..
    } = &mut changed_filtered
    {
        selected_channels[0].weight = 0.9;
    }
    assert!(validate_v3_score_exchange(&changed_filtered, &score, &scores, &report).is_err());
    let mut wrong_scope = report.clone();
    wrong_scope.scope = GuidanceScope::Global;
    assert!(validate_v3_score_exchange(&filtered, &score, &scores, &wrong_scope).is_err());
    assert!(decode_v3_request(&close.to_string()).is_ok());
    let prepared = decode_response(&prepared.to_string()).unwrap();
    let closed = decode_response(&closed.to_string()).unwrap();
    assert!(validate_v3_control_response(
        &prepared,
        "independent-example",
        V3ControlPhase::Prepared
    )
    .is_ok());
    assert!(
        validate_v3_control_response(&closed, "independent-example", V3ControlPhase::Closed)
            .is_ok()
    );
    assert!(
        validate_v3_control_response(&closed, "independent-example", V3ControlPhase::Prepared)
            .is_err()
    );
    assert!(
        validate_v3_control_response(&closed, "another-provider", V3ControlPhase::Closed).is_err()
    );
}

#[test]
fn cross_provider_target_share_conflicts_are_detected_but_zero_is_neutral() {
    use bliss_playlist_guidance_spi::negotiation::{ChannelDiagnostic, ChannelStatus};
    use bliss_playlist_guidance_spi::V3NegotiationReport;
    let report = |provider: &str, target: u8| {
        V3NegotiationReport {
        provider_id: provider.into(),
        scope: GuidanceScope::Global,
        selected_channels: std::collections::BTreeMap::from([("artist".into(), serde_json::from_value(json!({"channel":"artist", "policy":"target_share", "weight":0.0, "target_percent":target})).unwrap())]),
        channels: std::collections::BTreeMap::from([(
            "artist".into(),
            ChannelDiagnostic {
                status: ChannelStatus::Active,
                reason: None,
                details: vec![],
            },
        )]),
    }
    };
    let prepare = |target: u8| {
        decode_v3_request(&json!({"type":"prepare", "spi_version":3, "job_id":"j", "options":{}, "artifacts":[], "resources":[], "anchors":[], "selected_channels":[{"channel":"artist", "policy":"target_share", "weight":0.0, "target_percent":target}]}).to_string()).unwrap()
    };
    let one = report("one", 50);
    let two = report("two", 25);
    let two_zero = report("two", 0);
    let p1 = prepare(50);
    let p2 = prepare(25);
    let zero = prepare(0);
    assert!(validate_v3_target_share(&[(&one, &p1)]).is_ok());
    let mut one_edge = one.clone();
    one_edge.scope = GuidanceScope::Edge;
    assert!(validate_v3_target_share(&[(&one, &p1), (&one_edge, &p1)]).is_ok());
    assert!(validate_v3_target_share(&[(&one, &p1), (&two, &p2)]).is_err());
    assert!(validate_v3_target_share(&[(&one, &p1), (&two_zero, &zero)]).is_ok());
}

#[test]
fn prepare_filter_preserves_channels_active_in_either_requested_scope() {
    use bliss_playlist_guidance_spi::negotiation::{ChannelDiagnostic, ChannelStatus};
    use bliss_playlist_guidance_spi::V3NegotiationReport;
    let decision = |status| ChannelDiagnostic {
        status,
        reason: None,
        details: vec![],
    };
    let global = V3NegotiationReport {
        provider_id: "provider".into(),
        scope: GuidanceScope::Global,
        selected_channels: std::collections::BTreeMap::from([
            (
                "a".into(),
                serde_json::from_value(
                    json!({"channel":"a", "policy":"bounded_influence", "weight":0.0}),
                )
                .unwrap(),
            ),
            (
                "b".into(),
                serde_json::from_value(
                    json!({"channel":"b", "policy":"bounded_influence", "weight":0.5}),
                )
                .unwrap(),
            ),
        ]),
        channels: std::collections::BTreeMap::from([
            ("a".into(), decision(ChannelStatus::Active)),
            ("b".into(), decision(ChannelStatus::Unsupported)),
        ]),
    };
    let edge = V3NegotiationReport {
        provider_id: "provider".into(),
        scope: GuidanceScope::Edge,
        selected_channels: global.selected_channels.clone(),
        channels: std::collections::BTreeMap::from([
            ("a".into(), decision(ChannelStatus::Unsupported)),
            ("b".into(), decision(ChannelStatus::Active)),
        ]),
    };
    let prepare = decode_v3_request(&json!({"type":"prepare", "spi_version":3, "job_id":"j", "options":{}, "artifacts":[], "resources":[], "anchors":[], "selected_channels":[{"channel":"a", "policy":"bounded_influence", "weight":0.0},{"channel":"b", "policy":"bounded_influence", "weight":0.5}]}).to_string()).unwrap();
    let filtered = filter_v3_prepare(&prepare, &[&global, &edge]).unwrap();
    assert_eq!(
        serde_json::to_value(filtered).unwrap()["selected_channels"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert!(filter_v3_prepare(&prepare, &[&global, &global]).is_err());
    assert!(filter_v3_prepare(&prepare, &[]).is_err());
}

#[test]
fn family_rule_must_be_supported_without_disabling_independent_channels() {
    let mut describe = json!({"type":"describe", "spi_version":3, "protocol":"bliss-guidance-jsonl-v3", "supported_scopes":["global"], "supported_host_policies":["bounded_influence"], "preparation_capabilities":[], "aggregation_capabilities":[]});
    let manifest = json!({"type":"manifest", "spi_version":3, "provider_id":"example", "provider_version":"1", "protocol":"bliss-guidance-jsonl-v3", "capabilities":[], "channels":[
      {"channel":"history", "scopes":["global"], "supported_host_policies":["bounded_influence"]},
      {"channel":"independent", "scopes":["global"], "supported_host_policies":["bounded_influence"]}
    ], "signal_families":[{"family_id":"listening-history-v1", "channels":["history"], "scope":"global", "combination_rule":"bounded_signal_families_v1"}]});
    let prepare = json!({"type":"prepare", "spi_version":3, "job_id":"j", "options":{}, "artifacts":[], "resources":[], "anchors":[], "selected_channels":[
      {"channel":"history", "policy":"bounded_influence", "weight":0.5}, {"channel":"independent", "policy":"bounded_influence", "weight":0.5}
    ]});
    let schema: Value =
        serde_json::from_str(include_str!("../schemas/guidance-addon-spi-v3.schema.json")).unwrap();
    let validator = jsonschema::validator_for(&schema).unwrap();
    assert!(validator.is_valid(&manifest));
    assert!(validator.is_valid(&describe));
    let manifest = decode_v3_manifest(&manifest.to_string(), "example").unwrap();
    assert!(!manifest.signal_families[0].shared);
    let prepare = decode_v3_request(&prepare.to_string()).unwrap();
    let result = negotiate_v3_report(
        "example",
        &decode_v3_request(&describe.to_string()).unwrap(),
        &manifest,
        &prepare,
        GuidanceScope::Global,
    )
    .unwrap();
    assert_eq!(
        serde_json::to_value(&result.channels["history"]).unwrap()["reason"],
        "missing_aggregation_capability"
    );
    assert_eq!(
        serde_json::to_value(&result.channels["independent"]).unwrap()["status"],
        "active"
    );
    let mut grouped = manifest.clone();
    grouped
        .inseparable_groups
        .push(vec!["history".into(), "independent".into()]);
    let grouped_report = negotiate_v3_report(
        "example",
        &decode_v3_request(&describe.to_string()).unwrap(),
        &grouped,
        &prepare,
        GuidanceScope::Global,
    )
    .unwrap();
    assert_eq!(
        serde_json::to_value(&grouped_report.channels["independent"]).unwrap()["status"],
        "group_unavailable"
    );
    describe["aggregation_capabilities"] = json!(["bounded_signal_families_v1"]);
    let result = negotiate_v3_report(
        "example",
        &decode_v3_request(&describe.to_string()).unwrap(),
        &manifest,
        &prepare,
        GuidanceScope::Global,
    )
    .unwrap();
    assert_eq!(
        serde_json::to_value(&result.channels["history"]).unwrap()["status"],
        "active"
    );
}

#[test]
fn shared_family_cannot_use_contradictory_rules_across_providers() {
    let describe = json!({"type":"describe", "spi_version":3, "protocol":"bliss-guidance-jsonl-v3", "supported_scopes":["global"], "supported_host_policies":["bounded_influence"], "preparation_capabilities":[], "aggregation_capabilities":["rule_v1", "other_rule"]});
    let mut manifest = json!({"type":"manifest", "spi_version":3, "provider_id":"one", "provider_version":"1", "protocol":"bliss-guidance-jsonl-v3", "capabilities":[], "channels":[{"channel":"rating", "scopes":["global"], "supported_host_policies":["bounded_influence"]}], "signal_families":[{"family_id":"shared", "scope":"global", "shared":true, "combination_rule":"rule_v1", "channels":["rating"]}]});
    let prepare = decode_v3_request(&json!({"type":"prepare", "spi_version":3, "job_id":"j", "options":{}, "artifacts":[], "resources":[], "anchors":[], "selected_channels":[{"channel":"rating", "policy":"bounded_influence", "weight":0.5}]}).to_string()).unwrap();
    let describe = decode_v3_request(&describe.to_string()).unwrap();
    let one = decode_v3_manifest(&manifest.to_string(), "one").unwrap();
    let report_one =
        negotiate_v3_report("one", &describe, &one, &prepare, GuidanceScope::Global).unwrap();
    manifest["provider_id"] = json!("two");
    manifest["signal_families"][0]["combination_rule"] = json!("other_rule");
    let two = decode_v3_manifest(&manifest.to_string(), "two").unwrap();
    let report_two =
        negotiate_v3_report("two", &describe, &two, &prepare, GuidanceScope::Global).unwrap();
    assert!(validate_v3_family_compatibility(
        &[(&one, &report_one), (&two, &report_two)],
        GuidanceScope::Global
    )
    .is_err());
    manifest["signal_families"][0]["combination_rule"] = json!("rule_v1");
    let matching = decode_v3_manifest(&manifest.to_string(), "two").unwrap();
    let matching_report =
        negotiate_v3_report("two", &describe, &matching, &prepare, GuidanceScope::Global).unwrap();
    assert!(validate_v3_family_compatibility(
        &[(&one, &report_one), (&matching, &matching_report)],
        GuidanceScope::Global
    )
    .is_ok());
    let mut local_one = one.clone();
    local_one.signal_families[0].shared = false;
    let mut local_two = two.clone();
    local_two.signal_families[0].shared = false;
    assert!(validate_v3_family_compatibility(
        &[(&local_one, &report_one), (&local_two, &report_two)],
        GuidanceScope::Global
    )
    .is_ok());
}
