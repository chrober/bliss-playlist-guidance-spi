use bliss_playlist_guidance_spi::GuidanceHostResponseV1;
use serde_json::json;

#[test]
fn host_response_preserves_v3_explanations_without_changing_legacy_signals() {
    let response = json!({
        "response_version":"guidance_host_response_v1", "valid":true,
        "signals":[{"candidate_id":"a","channel":"rating","scope":"global","score":0.5,"confidence":1.0}],
        "v3_signals":[{"candidate_id":"a","channel":"rating","scope":"global","score":0.5,"confidence":1.0,
            "explanations":[{"message_key":"rating.observed","parameters":{"stars":4}}]}],
        "diagnostics":{}, "selection_trace":null, "diagnostic":""
    });
    let decoded: GuidanceHostResponseV1 = serde_json::from_value(response).unwrap();
    let encoded = serde_json::to_value(decoded).unwrap();
    assert_eq!(encoded["signals"][0]["score"], 0.5);
    assert_eq!(
        encoded["v3_signals"][0]["explanations"][0]["message_key"],
        "rating.observed"
    );
    assert_eq!(
        encoded["v3_signals"][0]["explanations"][0]["parameters"]["stars"],
        4
    );
}

#[test]
fn host_response_does_not_add_v3_signals_to_a_legacy_response() {
    let response = json!({"response_version":"guidance_host_response_v1", "valid":true,
        "signals":[], "diagnostics":{}, "selection_trace":null, "diagnostic":""});
    let decoded: GuidanceHostResponseV1 = serde_json::from_value(response).unwrap();
    assert!(decoded.v3_signals.is_empty());
    assert!(serde_json::to_value(decoded)
        .unwrap()
        .get("v3_signals")
        .is_none());
}

#[test]
fn host_response_schema_resolves_v3_explanations_and_rejects_invalid_values() {
    let host: serde_json::Value =
        serde_json::from_str(include_str!("../schemas/guidance-host-v1.schema.json")).unwrap();
    let v2: serde_json::Value =
        serde_json::from_str(include_str!("../schemas/guidance-addon-spi-v2.schema.json")).unwrap();
    let v3: serde_json::Value =
        serde_json::from_str(include_str!("../schemas/guidance-addon-spi-v3.schema.json")).unwrap();
    let validator = jsonschema::options()
        .with_resource(
            v2["$id"].as_str().unwrap(),
            jsonschema::Resource::from_contents(v2.clone()).unwrap(),
        )
        .with_resource(
            v3["$id"].as_str().unwrap(),
            jsonschema::Resource::from_contents(v3.clone()).unwrap(),
        )
        .build(&host)
        .unwrap();
    let mut response = json!({"response_version":"guidance_host_response_v1", "valid":true,
        "signals":[], "v3_signals":[{"candidate_id":"a", "channel":"rating", "scope":"global",
            "score":0.5, "confidence":1.0, "explanations":[{"message_key":"rating.observed", "parameters":{"stars":4}}]}],
        "diagnostics":{}, "selection_trace":null, "diagnostic":""});
    assert!(validator.is_valid(&response));
    response["reader_lifecycle_v1"] = json!("reaped");
    assert!(validator.is_valid(&response));
    response["reader_lifecycle_v1"] = json!("unknown-state");
    assert!(!validator.is_valid(&response));
    response["reader_lifecycle_v1"] = json!("reaped");
    response["v3_signals"][0]["explanations"][0]["parameters"]["stars"] =
        json!({"unsafe":"nested"});
    assert!(!validator.is_valid(&response));
}

#[test]
fn host_response_preserves_confirmed_reader_lifecycle_without_changing_legacy_responses() {
    let response = json!({"response_version":"guidance_host_response_v1", "valid":false,
        "signals":[], "diagnostics":{}, "selection_trace":null, "diagnostic":"timeout",
        "reader_lifecycle_v1":"reaped"});
    let decoded: GuidanceHostResponseV1 = serde_json::from_value(response).unwrap();
    assert_eq!(
        serde_json::to_value(decoded).unwrap()["reader_lifecycle_v1"],
        "reaped"
    );
    let invalid = json!({"response_version":"guidance_host_response_v1", "valid":false,
        "reader_lifecycle_v1":"probably_stopped"});
    assert!(serde_json::from_value::<GuidanceHostResponseV1>(invalid).is_err());
}
