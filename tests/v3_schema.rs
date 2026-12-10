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
