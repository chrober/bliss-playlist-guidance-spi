use serde_json::{json, Value};

#[test]
fn lifecycle_schema_accepts_v3_and_rejects_mismatched_or_invalid_messages() {
    let schema: Value =
        serde_json::from_str(include_str!("../schemas/guidance-addon-spi-v3.schema.json")).unwrap();
    let validator = jsonschema::validator_for(&schema).unwrap();
    let describe = json!({"type":"describe", "spi_version":3, "protocol":"bliss-guidance-jsonl-v3", "supported_scopes":["global"], "supported_host_policies":["bounded_influence"], "preparation_capabilities":[]});
    let score = json!({"type":"score", "spi_version":3, "request_id":"r", "context":{"scope":"global"}, "candidates":[{"candidate_id":"a"}]});
    let scores = json!({"type":"scores", "provider_id":"p", "request_id":"r", "signals":[{"candidate_id":"a", "channel":"rating", "scope":"global", "score":0.0, "confidence":1.0, "observation":{"rating":4}}], "diagnostics":{}});
    let prepare = json!({"type":"prepare", "spi_version":3, "job_id":"j", "options":{}, "artifacts":[], "resources":[], "anchors":[], "selected_channels":[{"channel":"rating", "policy":"bounded_influence", "weight":0.0}]});
    assert!(validator.is_valid(&describe));
    assert!(validator.is_valid(&score));
    assert!(validator.is_valid(&scores));
    assert!(validator.is_valid(&prepare));
    let mut invalid_policy = prepare.clone();
    invalid_policy["selected_channels"][0]["policy"] = json!("target_share");
    assert!(!validator.is_valid(&invalid_policy));
    let mut invalid_prepare = prepare;
    invalid_prepare
        .as_object_mut()
        .unwrap()
        .remove("selected_channels");
    assert!(!validator.is_valid(&invalid_prepare));
    let mut invalid = score.clone();
    invalid["spi_version"] = json!(2);
    assert!(!validator.is_valid(&invalid));
    invalid = scores.clone();
    invalid["signals"][0]["score"] = json!(1.1);
    assert!(!validator.is_valid(&invalid));
    invalid = score;
    invalid["candidates"][0]["candidate_id"] = json!("");
    assert!(!validator.is_valid(&invalid));
}

#[test]
fn published_example_messages_validate_and_decode() {
    use bliss_playlist_guidance_spi::{
        decode_response, decode_v3_manifest, decode_v3_request, decode_v3_scores,
    };
    let schema: Value =
        serde_json::from_str(include_str!("../schemas/guidance-addon-spi-v3.schema.json")).unwrap();
    let validator = jsonschema::validator_for(&schema).unwrap();
    let lines: Vec<_> = include_str!("../fixtures/guidance-v3-session.jsonl")
        .lines()
        .collect();
    assert_eq!(lines.len(), 8);
    for line in lines {
        let value: Value = serde_json::from_str(line).unwrap();
        assert!(validator.is_valid(&value), "schema rejected {value}");
        match value["type"].as_str().unwrap() {
            "describe" | "prepare" | "score" | "close" => {
                decode_v3_request(line).unwrap();
            }
            "manifest" => {
                decode_v3_manifest(line, "example-guidance").unwrap();
            }
            "scores" => {
                decode_v3_scores(line).unwrap();
            }
            "prepared" | "closed" => {
                decode_response(line).unwrap();
            }
            other => panic!("unexpected example type {other}"),
        }
    }
}

#[test]
fn focused_and_full_manifest_schemas_agree_on_blank_identifiers() {
    let full: Value =
        serde_json::from_str(include_str!("../schemas/guidance-addon-spi-v3.schema.json")).unwrap();
    let focused: Value =
        serde_json::from_str(include_str!("../schemas/guidance-manifest-v3.schema.json")).unwrap();
    let full = jsonschema::validator_for(&full).unwrap();
    let focused = jsonschema::validator_for(&focused).unwrap();
    let valid = json!({"type":"manifest", "spi_version":3, "provider_id":"p", "provider_version":"1", "protocol":"bliss-guidance-jsonl-v3", "capabilities":["optional"], "channels":[{"channel":"rating", "scopes":["global"], "supported_host_policies":["bounded_influence"]}]});
    assert!(full.is_valid(&valid) && focused.is_valid(&valid));
    let mut invalid = valid.clone();
    invalid["capabilities"][0] = json!(" ");
    assert!(!full.is_valid(&invalid) && !focused.is_valid(&invalid));
    invalid = valid;
    invalid["channels"][0]["supported_host_policies"][0] = json!("");
    assert!(!full.is_valid(&invalid) && !focused.is_valid(&invalid));
}

#[test]
fn describe_schemas_accept_unknown_optional_metadata_consistently() {
    let full: Value =
        serde_json::from_str(include_str!("../schemas/guidance-addon-spi-v3.schema.json")).unwrap();
    let focused: Value =
        serde_json::from_str(include_str!("../schemas/guidance-describe-v3.schema.json")).unwrap();
    let message = json!({"type":"describe", "spi_version":3, "protocol":"bliss-guidance-jsonl-v3", "supported_scopes":["global"], "supported_host_policies":[], "preparation_capabilities":[], "optional_future_metadata":"ignored"});
    assert!(jsonschema::validator_for(&full).unwrap().is_valid(&message));
    assert!(jsonschema::validator_for(&focused)
        .unwrap()
        .is_valid(&message));
    assert!(bliss_playlist_guidance_spi::decode_v3_request(&message.to_string()).is_ok());
}
