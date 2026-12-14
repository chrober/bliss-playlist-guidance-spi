use bliss_playlist_guidance_spi::{
    decode_v3_manifest, decode_v3_request, negotiate_v3_manifest, GuidanceRequest, GuidanceScope,
};
use serde_json::json;

#[test]
fn provider_batch_limit_requires_explicit_host_capability_and_positive_bound() {
    let mut message = json!({
        "type":"manifest", "spi_version":3, "provider_id":"provider", "provider_version":"1",
        "protocol":"bliss-guidance-jsonl-v3", "capabilities":[],
        "channels":[{"channel":"rating", "scopes":["global"],
            "supported_host_policies":["bounded_influence"],
            "required_capabilities":["bounded_score_batches_v1"]}],
        "max_candidates_per_score":200
    });
    let manifest = decode_v3_manifest(&message.to_string(), "provider").unwrap();
    assert_eq!(
        serde_json::to_value(manifest).unwrap()["max_candidates_per_score"],
        200
    );
    let manifest = decode_v3_manifest(&message.to_string(), "provider").unwrap();
    let mut describe = json!({"type":"describe", "spi_version":3, "protocol":"bliss-guidance-jsonl-v3", "supported_scopes":["global"], "supported_host_policies":["bounded_influence"], "preparation_capabilities":[]});
    let prepare = decode_v3_request(&json!({"type":"prepare", "spi_version":3, "job_id":"j", "options":{}, "artifacts":[], "resources":[], "anchors":[], "selected_channels":[{"channel":"rating", "policy":"bounded_influence", "weight":0.5}]}).to_string()).unwrap();
    let old_host = decode_v3_request(&describe.to_string()).unwrap();
    let report =
        negotiate_v3_manifest(&old_host, &manifest, &prepare, GuidanceScope::Global).unwrap();
    assert_ne!(
        serde_json::to_value(&report["rating"]).unwrap()["status"],
        "active"
    );
    describe["preparation_capabilities"] = json!(["bounded_score_batches_v1"]);
    let bounded_host = decode_v3_request(&describe.to_string()).unwrap();
    let report =
        negotiate_v3_manifest(&bounded_host, &manifest, &prepare, GuidanceScope::Global).unwrap();
    assert_eq!(
        serde_json::to_value(&report["rating"]).unwrap()["status"],
        "active"
    );
    for path in [
        "guidance-manifest-v3.schema.json",
        "guidance-addon-spi-v3.schema.json",
    ] {
        let schema_text = match path {
            "guidance-manifest-v3.schema.json" => {
                include_str!("../schemas/guidance-manifest-v3.schema.json")
            }
            _ => include_str!("../schemas/guidance-addon-spi-v3.schema.json"),
        };
        let schema: serde_json::Value = serde_json::from_str(schema_text).unwrap();
        let validator = jsonschema::validator_for(&schema).unwrap();
        assert!(validator.is_valid(&message));
        let mut zero = message.clone();
        zero["max_candidates_per_score"] = json!(0);
        assert!(!validator.is_valid(&zero));
    }
    message["max_candidates_per_score"] = json!(0);
    assert!(decode_v3_manifest(&message.to_string(), "provider").is_err());
    message["max_candidates_per_score"] = serde_json::Value::Null;
    assert!(decode_v3_manifest(&message.to_string(), "provider").is_err());
    message["max_candidates_per_score"] = json!(200);
    message["channels"][0]["required_capabilities"] = json!([]);
    assert!(decode_v3_manifest(&message.to_string(), "provider").is_err());
    message
        .as_object_mut()
        .unwrap()
        .remove("max_candidates_per_score");
    assert!(decode_v3_manifest(&message.to_string(), "provider").is_ok());
}

#[test]
fn describe_preserves_host_capability_declarations() {
    let message = json!({
        "type": "describe", "spi_version": 3,
        "protocol": "bliss-guidance-jsonl-v3",
        "supported_scopes": ["global", "edge"],
        "supported_host_policies": ["bounded_influence", "target_share"],
        "preparation_capabilities": ["read_only_resources"]
    });
    let request: GuidanceRequest = serde_json::from_value(message.clone()).unwrap();
    assert_eq!(serde_json::to_value(request).unwrap(), message);
}

#[test]
fn describe_rejects_old_versions_wrong_protocol_and_missing_declarations() {
    let valid = json!({
        "type": "describe", "spi_version": 3,
        "protocol": "bliss-guidance-jsonl-v3",
        "supported_scopes": ["global"],
        "supported_host_policies": ["bounded_influence"],
        "preparation_capabilities": []
    });
    let parsed = decode_v3_request(&valid.to_string()).unwrap();
    assert_eq!(serde_json::to_value(parsed).unwrap(), valid);
    let mut old = valid.clone();
    old["spi_version"] = json!(2);
    assert!(decode_v3_request(&old.to_string()).is_err());
    let mut wrong = valid.clone();
    wrong["protocol"] = json!("bliss-guidance-jsonl-v2");
    assert!(decode_v3_request(&wrong.to_string()).is_err());
    let mut missing = valid;
    missing.as_object_mut().unwrap().remove("supported_scopes");
    assert!(decode_v3_request(&missing.to_string()).is_err());
    assert!(decode_v3_request(&json!({"type":"close","spi_version":2}).to_string()).is_err());
}

#[test]
fn describe_rejects_blank_capability_identifiers_in_schema_and_decoder() {
    let message = json!({"type":"describe", "spi_version":3, "protocol":"bliss-guidance-jsonl-v3", "supported_scopes":["global"], "supported_host_policies":["bounded_influence"], "preparation_capabilities":[" "]});
    let schema: serde_json::Value =
        serde_json::from_str(include_str!("../schemas/guidance-describe-v3.schema.json")).unwrap();
    assert!(!jsonschema::validator_for(&schema)
        .unwrap()
        .is_valid(&message));
    assert!(decode_v3_request(&message.to_string()).is_err());
}

#[test]
fn provider_manifest_must_match_handshake_and_expected_identity() {
    let valid = json!({
        "type": "manifest", "spi_version": 3,
        "provider_id": "example-provider", "provider_version": "1.0",
        "protocol": "bliss-guidance-jsonl-v3", "capabilities": [],
        "channels": [{"channel":"rating", "scopes":["global"], "supported_host_policies":["bounded_influence"]}]
    });
    assert!(decode_v3_manifest(&valid.to_string(), "example-provider").is_ok());
    let mut invalid = valid.clone();
    invalid["spi_version"] = json!(2);
    assert!(decode_v3_manifest(&invalid.to_string(), "example-provider").is_err());
    invalid = valid.clone();
    invalid["protocol"] = json!("bliss-guidance-jsonl-v2");
    assert!(decode_v3_manifest(&invalid.to_string(), "example-provider").is_err());
    assert!(decode_v3_manifest(&valid.to_string(), "other-provider").is_err());
    invalid = valid.clone();
    invalid["provider_version"] = json!("");
    assert!(decode_v3_manifest(&invalid.to_string(), "example-provider").is_err());
    assert!(decode_v3_manifest(
        &json!({"type":"closed","provider_id":"example-provider"}).to_string(),
        "example-provider"
    )
    .is_err());
}

#[test]
fn manifest_retains_channel_requirements_and_atomic_groups() {
    let message = json!({
        "type": "manifest", "spi_version": 3,
        "provider_id": "example-provider", "provider_version": "1.0",
        "protocol": "bliss-guidance-jsonl-v3", "capabilities": [],
        "channels": [
            {"channel":"rating", "scopes":["global"], "supported_host_policies":["bounded_influence"], "required_capabilities":["read_only_resources"]},
            {"channel":"confidence", "scopes":["global"], "supported_host_policies":["bounded_influence"], "required_capabilities":[]}
        ],
        "inseparable_groups": [["rating", "confidence"]]
    });
    let manifest = decode_v3_manifest(&message.to_string(), "example-provider").unwrap();
    let encoded = serde_json::to_value(manifest).unwrap();
    assert_eq!(encoded["type"], "manifest");
    assert!(decode_v3_manifest(&encoded.to_string(), "example-provider").is_ok());
    assert_eq!(
        encoded["channels"][0]["required_capabilities"],
        json!(["read_only_resources"])
    );
    assert_eq!(
        encoded["inseparable_groups"],
        json!([["rating", "confidence"]])
    );
    let mut invalid = message.clone();
    invalid["inseparable_groups"] = json!([["rating", "missing"]]);
    assert!(decode_v3_manifest(&invalid.to_string(), "example-provider").is_err());
    invalid["inseparable_groups"] = json!([["rating"], ["rating"]]);
    assert!(decode_v3_manifest(&invalid.to_string(), "example-provider").is_err());
}

#[test]
fn manifest_preserves_unknown_capabilities_without_disabling_known_channels() {
    let message = json!({
        "type": "manifest", "spi_version": 3,
        "provider_id": "example-provider", "provider_version": "1.0",
        "protocol": "bliss-guidance-jsonl-v3",
        "capabilities": ["global_candidate_guidance", "future_capability"],
        "channels": [{"channel":"rating", "scopes":["global"], "supported_host_policies":["bounded_influence"], "required_capabilities":[]}]
    });
    let manifest = decode_v3_manifest(&message.to_string(), "example-provider").unwrap();
    assert_eq!(
        serde_json::to_value(manifest).unwrap()["capabilities"],
        json!(["global_candidate_guidance", "future_capability"])
    );
}

#[test]
fn manifest_retains_unknown_channel_scopes_without_rejecting_other_channels() {
    let message = json!({"type":"manifest", "spi_version":3, "provider_id":"example", "provider_version":"1", "protocol":"bliss-guidance-jsonl-v3", "capabilities":[], "channels":[
        {"channel":"current", "scopes":["global"], "supported_host_policies":["bounded_influence"]},
        {"channel":"future", "scopes":["future_scope"], "supported_host_policies":["bounded_influence"]}
    ]});
    let manifest = decode_v3_manifest(&message.to_string(), "example").unwrap();
    assert_eq!(
        serde_json::to_value(&manifest).unwrap()["channels"][1]["scopes"],
        json!(["future_scope"])
    );
    let describe = decode_v3_request(&json!({"type":"describe", "spi_version":3, "protocol":"bliss-guidance-jsonl-v3", "supported_scopes":["global"], "supported_host_policies":["bounded_influence"], "preparation_capabilities":[]}).to_string()).unwrap();
    let prepare = decode_v3_request(&json!({"type":"prepare", "spi_version":3, "job_id":"j", "options":{}, "artifacts":[], "resources":[], "anchors":[], "selected_channels":[{"channel":"current", "policy":"bounded_influence", "weight":0.5}, {"channel":"future", "policy":"bounded_influence", "weight":0.5}]}).to_string()).unwrap();
    let decisions =
        negotiate_v3_manifest(&describe, &manifest, &prepare, GuidanceScope::Global).unwrap();
    assert_eq!(
        serde_json::to_value(&decisions["current"]).unwrap()["status"],
        "active"
    );
    assert_eq!(
        serde_json::to_value(&decisions["future"]).unwrap()["reason"],
        "scope_not_supported"
    );
    let schema: serde_json::Value =
        serde_json::from_str(include_str!("../schemas/guidance-manifest-v3.schema.json")).unwrap();
    assert!(jsonschema::validator_for(&schema)
        .unwrap()
        .is_valid(&message));
}

#[test]
fn manifest_schema_and_decoder_reject_channels_without_a_scope() {
    let schema: serde_json::Value =
        serde_json::from_str(include_str!("../schemas/guidance-manifest-v3.schema.json")).unwrap();
    let message = json!({
        "type":"manifest", "spi_version":3, "provider_id":"example", "provider_version":"1",
        "protocol":"bliss-guidance-jsonl-v3", "capabilities":[],
        "channels":[{"channel":"rating", "scopes":[]}]
    });
    let validator = jsonschema::validator_for(&schema).unwrap();
    assert!(!validator.is_valid(&message));
    assert!(decode_v3_manifest(&message.to_string(), "example").is_err());
    let mut valid = message;
    valid["channels"][0]["scopes"] = json!(["global"]);
    assert!(validator.is_valid(&valid));
    assert!(decode_v3_manifest(&valid.to_string(), "example").is_ok());
}

#[test]
fn prepare_preserves_explicit_zero_channel_selection_and_requires_declaration() {
    let message = json!({
        "type":"prepare", "spi_version":3, "job_id":"j", "options":{},
        "artifacts":[], "resources":[], "anchors":[],
        "selected_channels":[{"channel":"rating", "policy":"bounded_influence", "weight":0.0}]
    });
    let decoded = decode_v3_request(&message.to_string()).unwrap();
    let serialized = serde_json::to_value(decoded).unwrap();
    assert_eq!(serialized["selected_channels"][0]["weight"], 0.0);
    assert_eq!(
        serialized["selected_channels"][0]["policy"],
        "bounded_influence"
    );
    let mut invalid = message.clone();
    invalid.as_object_mut().unwrap().remove("selected_channels");
    assert!(decode_v3_request(&invalid.to_string()).is_err());
    invalid = message.clone();
    invalid["selected_channels"][0]["weight"] = json!(1.1);
    assert!(decode_v3_request(&invalid.to_string()).is_err());
    invalid = message.clone();
    invalid["selected_channels"] = json!([
        message["selected_channels"][0],
        message["selected_channels"][0]
    ]);
    assert!(decode_v3_request(&invalid.to_string()).is_err());
}

#[test]
fn manifest_negotiation_uses_wire_declarations_and_preserves_independent_channels() {
    let describe = json!({"type":"describe", "spi_version":3, "protocol":"bliss-guidance-jsonl-v3", "supported_scopes":["global"], "supported_host_policies":["bounded_influence"], "preparation_capabilities":[]});
    let manifest = json!({"type":"manifest", "spi_version":3, "provider_id":"example", "provider_version":"1", "protocol":"bliss-guidance-jsonl-v3", "capabilities":[], "channels":[
      {"channel":"rating", "scopes":["global"], "supported_host_policies":["bounded_influence"]},
      {"channel":"future", "scopes":["global"], "supported_host_policies":["future_policy"]}
    ]});
    let prepare = json!({"type":"prepare", "spi_version":3, "job_id":"j", "options":{}, "artifacts":[], "resources":[], "anchors":[], "selected_channels":[
      {"channel":"rating", "policy":"bounded_influence", "weight":0.0},
      {"channel":"future", "policy":"future_policy", "weight":0.5}
    ]});
    let result = negotiate_v3_manifest(
        &decode_v3_request(&describe.to_string()).unwrap(),
        &decode_v3_manifest(&manifest.to_string(), "example").unwrap(),
        &decode_v3_request(&prepare.to_string()).unwrap(),
        GuidanceScope::Global,
    )
    .unwrap();
    assert_eq!(
        serde_json::to_value(&result["rating"]).unwrap()["status"],
        "active"
    );
    assert_eq!(
        serde_json::to_value(&result["future"]).unwrap()["reason"],
        "unknown_policy"
    );
    let mut invalid = prepare;
    invalid["selected_channels"][0]["channel"] = json!("missing");
    assert!(negotiate_v3_manifest(
        &decode_v3_request(&describe.to_string()).unwrap(),
        &decode_v3_manifest(&manifest.to_string(), "example").unwrap(),
        &decode_v3_request(&invalid.to_string()).unwrap(),
        GuidanceScope::Global
    )
    .is_err());
}

#[test]
fn v3_request_rejects_malformed_identities_and_resource_descriptors() {
    let score = json!({"type":"score", "spi_version":3, "request_id":"r", "context":{"scope":"global"}, "candidates":[{"candidate_id":"a"}]});
    assert!(decode_v3_request(&score.to_string()).is_ok());
    let mut invalid = score.clone();
    invalid["request_id"] = json!("");
    assert!(decode_v3_request(&invalid.to_string()).is_err());
    invalid = score;
    invalid["candidates"] = json!([{"candidate_id":"a"},{"candidate_id":"a"}]);
    assert!(decode_v3_request(&invalid.to_string()).is_err());
    let prepare = json!({"type":"prepare", "spi_version":3, "job_id":"j", "options":{}, "artifacts":[], "resources":[], "anchors":[], "selected_channels":[]});
    let mut invalid = prepare.clone();
    invalid["job_id"] = json!("");
    assert!(decode_v3_request(&invalid.to_string()).is_err());
    invalid = prepare.clone();
    invalid["artifacts"] = json!([{"kind":"identity", "path":"/tmp/a", "sha256":"bad"}]);
    assert!(decode_v3_request(&invalid.to_string()).is_err());
    invalid = prepare;
    invalid["anchors"] =
        json!([{"anchor_id":"x", "candidate_id":"a"}, {"anchor_id":"x", "candidate_id":"b"}]);
    assert!(decode_v3_request(&invalid.to_string()).is_err());
}

#[test]
fn score_preserves_namespaced_external_identities_without_provider_specific_fields() {
    let message = json!({"type":"score", "spi_version":3, "request_id":"r", "context":{"scope":"global"}, "candidates":[{"candidate_id":"a", "identities":[{"namespace":"example.catalog.track", "value":"abc-123"}]}]});
    let decoded = decode_v3_request(&message.to_string()).unwrap();
    let schema: serde_json::Value =
        serde_json::from_str(include_str!("../schemas/guidance-addon-spi-v3.schema.json")).unwrap();
    let validator = jsonschema::validator_for(&schema).unwrap();
    assert!(validator.is_valid(&message));
    assert_eq!(
        serde_json::to_value(decoded).unwrap()["candidates"][0]["identities"],
        message["candidates"][0]["identities"]
    );
    let mut invalid = message.clone();
    invalid["candidates"][0]["identities"][0]["value"] = json!("");
    assert!(!validator.is_valid(&invalid));
    assert!(decode_v3_request(&invalid.to_string()).is_err());
    invalid = message;
    invalid["candidates"][0]["identities"] = json!([{"namespace":"example.catalog.track", "value":"x"},{"namespace":"example.catalog.track", "value":"x"}]);
    assert!(!validator.is_valid(&invalid));
    assert!(decode_v3_request(&invalid.to_string()).is_err());
}

#[test]
fn manifest_rejects_oversized_input_before_parsing() {
    let oversized = format!("{{\"padding\":\"{}\"}}", "x".repeat(1_048_576));
    let error = decode_v3_manifest(&oversized, "example")
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("size limit"),
        "unexpected diagnostic: {error}"
    );
}

#[test]
fn manifest_rejects_whitespace_only_identifiers() {
    let mut message = json!({"type":"manifest", "spi_version":3, "provider_id":"example", "provider_version":"1", "protocol":"bliss-guidance-jsonl-v3", "capabilities":[], "channels":[{"channel":" ", "scopes":["global"], "supported_host_policies":["bounded_influence"]}]});
    let schema: serde_json::Value =
        serde_json::from_str(include_str!("../schemas/guidance-manifest-v3.schema.json")).unwrap();
    let validator = jsonschema::validator_for(&schema).unwrap();
    assert!(!validator.is_valid(&message));
    assert!(decode_v3_manifest(&message.to_string(), "example").is_err());
    message["channels"][0]["channel"] = json!("rating");
    message["channels"][0]["required_capabilities"] = json!(["  "]);
    assert!(!validator.is_valid(&message));
    assert!(decode_v3_manifest(&message.to_string(), "example").is_err());
}

#[test]
fn signal_family_rejects_unknown_duplicate_or_wrong_scope_members() {
    let mut manifest = json!({"type":"manifest", "spi_version":3, "provider_id":"example", "provider_version":"1", "protocol":"bliss-guidance-jsonl-v3", "capabilities":[], "channels":[{"channel":"rating", "scopes":["global"]}], "signal_families":[{"family_id":"family", "scope":"global", "combination_rule":"rule_v1", "channels":["rating"]}]});
    assert!(decode_v3_manifest(&manifest.to_string(), "example").is_ok());
    manifest["signal_families"][0]["channels"] = json!(["missing"]);
    assert!(decode_v3_manifest(&manifest.to_string(), "example").is_err());
    manifest["signal_families"][0]["channels"] = json!(["rating", "rating"]);
    assert!(decode_v3_manifest(&manifest.to_string(), "example").is_err());
    manifest["signal_families"][0]["channels"] = json!(["rating"]);
    manifest["signal_families"][0]["scope"] = json!("edge");
    assert!(decode_v3_manifest(&manifest.to_string(), "example").is_err());
}

#[test]
fn prepare_rejects_contradictory_known_policy_parameters() {
    let mut message = json!({"type":"prepare", "spi_version":3, "job_id":"j", "options":{}, "artifacts":[], "resources":[], "anchors":[], "selected_channels":[{"channel":"a", "policy":"target_share", "weight":0.0}]});
    assert!(decode_v3_request(&message.to_string()).is_err());
    message["selected_channels"][0]["target_percent"] = json!(0);
    assert!(decode_v3_request(&message.to_string()).is_ok());
    message["selected_channels"][0]["policy"] = json!("bounded_influence");
    assert!(decode_v3_request(&message.to_string()).is_err());
    message["selected_channels"][0]
        .as_object_mut()
        .unwrap()
        .remove("target_percent");
    assert!(decode_v3_request(&message.to_string()).is_ok());
}

#[test]
fn prepare_preserves_explicit_read_only_resource_consistency() {
    let message = json!({"type":"prepare", "spi_version":3, "job_id":"j", "options":{}, "artifacts":[], "resources":[{"kind":"library", "path":"/trusted/database", "access":"read_only", "consistency":{"kind":"snapshot", "generation":"g1"}}], "anchors":[], "selected_channels":[]});
    let decoded = decode_v3_request(&message.to_string()).unwrap();
    assert_eq!(
        serde_json::to_value(decoded).unwrap()["resources"][0]["consistency"],
        message["resources"][0]["consistency"]
    );
    let schema: serde_json::Value =
        serde_json::from_str(include_str!("../schemas/guidance-addon-spi-v3.schema.json")).unwrap();
    let validator = jsonschema::validator_for(&schema).unwrap();
    assert!(validator.is_valid(&message));
    let mut invalid = message.clone();
    invalid["resources"][0]
        .as_object_mut()
        .unwrap()
        .remove("consistency");
    assert!(!validator.is_valid(&invalid));
    assert!(decode_v3_request(&invalid.to_string()).is_err());
    invalid = message;
    invalid["resources"][0]["consistency"]["generation"] = json!("");
    assert!(decode_v3_request(&invalid.to_string()).is_err());
}
