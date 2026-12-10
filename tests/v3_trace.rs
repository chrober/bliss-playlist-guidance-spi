use bliss_playlist_guidance_spi::trace::V3SelectionTrace;
use serde_json::json;

#[test]
fn selection_trace_preserves_provider_context_policy_and_calculation() {
    let value = json!({"trace_version":"guidance_selection_trace_v3", "candidate_id":"a", "final_score":1.2, "contributions":[{
      "provider_id":"third-party", "signal":{"candidate_id":"a", "channel":"rating", "scope":"edge", "score":0.6, "confidence":0.8, "explanations":[{"message_key":"rating.observed", "parameters":{"stars":4}}]},
      "context":{"scope":"edge", "left_anchor_id":"left"}, "policy":{"channel":"rating", "policy":"bounded_influence", "weight":-0.4},
      "adjustment":{"kind":"multiplicative_factor", "value":0.8}
    }]});
    let trace: V3SelectionTrace = serde_json::from_value(value.clone()).unwrap();
    let schema = serde_json::from_str(include_str!(
        "../schemas/guidance-selection-trace-v3.schema.json"
    ))
    .unwrap();
    let validator = jsonschema::validator_for(&schema).unwrap();
    assert!(validator.is_valid(&value));
    assert!(trace.validate().is_ok());
    assert_eq!(
        serde_json::to_value(&trace).unwrap()["contributions"][0]["signal"]["explanations"][0]
            ["message_key"],
        "rating.observed"
    );
    let mut invalid = value.clone();
    invalid["contributions"][0]["signal"]["candidate_id"] = json!("different");
    assert!(serde_json::from_value::<V3SelectionTrace>(invalid)
        .unwrap()
        .validate()
        .is_err());
    invalid = value.clone();
    invalid["contributions"][0]["context"]["scope"] = json!("global");
    assert!(serde_json::from_value::<V3SelectionTrace>(invalid)
        .unwrap()
        .validate()
        .is_err());
    invalid = value;
    invalid["contributions"][0]["adjustment"]["value"] = json!(-1);
    assert!(!validator.is_valid(&invalid));
    assert!(serde_json::from_value::<V3SelectionTrace>(invalid)
        .unwrap()
        .validate()
        .is_err());
}
