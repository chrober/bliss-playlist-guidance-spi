use bliss_playlist_guidance_spi::{
    decode_response, decode_v3_request, decode_v3_scores, validate_v3_score_context,
    validate_v3_score_response, validate_v3_scores, V3GuidanceRequest,
};
use serde_json::{json, Value};
use std::collections::BTreeSet;

fn score_request() -> V3GuidanceRequest {
    decode_v3_request(&json!({"type":"score", "spi_version":3, "request_id":"r1", "context":{"scope":"global"}, "candidates":[{"candidate_id":"a"}, {"candidate_id":"b"}]}).to_string()).unwrap()
}

#[test]
fn score_response_preserves_bounded_structured_explanations() {
    let response = scores(
        json!([{"candidate_id":"a", "channel":"rating", "scope":"global", "score":0.7, "confidence":1.0, "explanations":[{"message_key":"rating.observed", "parameters":{"stars":4, "label":"liked"}}]}]),
    );
    let decoded = decode_v3_scores(&response.to_string()).unwrap();
    assert!(validate_v3_score_response(
        &score_request(),
        &decoded,
        "example",
        &BTreeSet::from(["rating".to_owned()])
    )
    .is_ok());
    let mut forged = decoded.clone();
    forged.signals[0].explanations[0]
        .parameters
        .insert("nested".into(), json!({"bad":true}));
    assert!(validate_v3_score_response(
        &score_request(),
        &forged,
        "example",
        &BTreeSet::from(["rating".to_owned()])
    )
    .is_err());
    let encoded = serde_json::to_value(decoded).unwrap();
    assert_eq!(
        encoded["signals"][0]["explanations"][0]["message_key"],
        "rating.observed"
    );
    assert_eq!(
        encoded["signals"][0]["explanations"][0]["parameters"]["stars"],
        4
    );
    let mut invalid = response.clone();
    invalid["signals"][0]["explanations"][0]["parameters"]["stars"] =
        json!({"nested":"unsupported"});
    assert!(decode_v3_scores(&invalid.to_string()).is_err());
    let schema: Value =
        serde_json::from_str(include_str!("../schemas/guidance-addon-spi-v3.schema.json")).unwrap();
    let validator = jsonschema::validator_for(&schema).unwrap();
    assert!(validator.is_valid(&response));
    assert!(!validator.is_valid(&invalid));
    invalid = response;
    invalid["signals"][0]["explanations"][0]["message_key"] = json!("");
    assert!(decode_v3_scores(&invalid.to_string()).is_err());
}

#[test]
fn score_context_can_reference_only_prepared_anchors() {
    let prepare = decode_v3_request(&json!({"type":"prepare", "spi_version":3, "job_id":"j", "options":{}, "artifacts":[], "resources":[], "anchors":[{"anchor_id":"left", "candidate_id":"a"}], "selected_channels":[]}).to_string()).unwrap();
    let mut score = json!({"type":"score", "spi_version":3, "request_id":"r", "context":{"scope":"edge", "left_anchor_id":"left", "context_track_ids":["left"]}, "candidates":[{"candidate_id":"b"}]});
    assert!(
        validate_v3_score_context(&prepare, &decode_v3_request(&score.to_string()).unwrap())
            .is_ok()
    );
    score["context"]["right_anchor_id"] = json!("missing");
    assert!(
        validate_v3_score_context(&prepare, &decode_v3_request(&score.to_string()).unwrap())
            .is_err()
    );
    score["context"]["right_anchor_id"] = Value::Null;
    score["context"]["context_track_ids"] = json!(["missing"]);
    assert!(
        validate_v3_score_context(&prepare, &decode_v3_request(&score.to_string()).unwrap())
            .is_err()
    );
}

fn scores(signals: Value) -> Value {
    json!({"type":"scores", "provider_id":"example", "request_id":"r1", "signals":signals, "diagnostics":{}})
}

#[test]
fn accepts_partial_scores_and_explicit_zero_but_rejects_bad_batch_identity() {
    let allowed = BTreeSet::from(["rating".to_owned()]);
    let good = scores(
        json!([{"candidate_id":"a", "channel":"rating", "scope":"global", "score":0.0, "confidence":1.0}]),
    );
    let response = decode_response(&good.to_string()).unwrap();
    assert!(validate_v3_scores(&score_request(), &response, "example", &allowed).is_ok());
    for (field, bad) in [
        ("candidate_id", json!("outside")),
        ("channel", json!("unknown")),
        ("scope", json!("edge")),
        ("score", json!(1.1)),
        ("confidence", json!(-0.1)),
    ] {
        let mut invalid = good.clone();
        invalid["signals"][0][field] = bad;
        let response = decode_response(&invalid.to_string()).unwrap();
        assert!(
            validate_v3_scores(&score_request(), &response, "example", &allowed).is_err(),
            "accepted invalid {field}"
        );
    }
    let mut invalid = good.clone();
    invalid["provider_id"] = json!("other");
    assert!(validate_v3_scores(
        &score_request(),
        &decode_response(&invalid.to_string()).unwrap(),
        "example",
        &allowed
    )
    .is_err());
    invalid = good.clone();
    invalid["request_id"] = json!("other");
    assert!(validate_v3_scores(
        &score_request(),
        &decode_response(&invalid.to_string()).unwrap(),
        "example",
        &allowed
    )
    .is_err());
    invalid = good.clone();
    invalid["signals"] = json!([good["signals"][0], good["signals"][0]]);
    assert!(validate_v3_scores(
        &score_request(),
        &decode_response(&invalid.to_string()).unwrap(),
        "example",
        &allowed
    )
    .is_err());
}
