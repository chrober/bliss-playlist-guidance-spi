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
