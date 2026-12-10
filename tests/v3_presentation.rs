use bliss_playlist_guidance_spi::{decode_v3_manifest, presentation::V3PresentationMetadata};
use serde_json::{json, Value};

#[test]
fn provider_owned_explanation_keys_resolve_without_host_specific_names() {
    let manifest = json!({"type":"manifest", "spi_version":3, "provider_id":"third-party", "provider_version":"1", "protocol":"bliss-guidance-jsonl-v3", "capabilities":[], "channels":[{"channel":"rating", "scopes":["global"]}]});
    let manifest = decode_v3_manifest(&manifest.to_string(), "third-party").unwrap();
    let metadata: V3PresentationMetadata = serde_json::from_value(json!({"channel_labels":{"rating":"THIRD_PARTY_RATING"}, "explanations":{"rating.observed":"THIRD_PARTY_RATING_OBSERVED"}})).unwrap();
    let schema: Value = serde_json::from_str(include_str!(
        "../schemas/guidance-presentation-v3.schema.json"
    ))
    .unwrap();
    let validator = jsonschema::validator_for(&schema).unwrap();
    assert!(validator.is_valid(&serde_json::to_value(&metadata).unwrap()));
    assert!(metadata.validate(&manifest.channels).is_ok());
    assert_eq!(metadata.channel_label("rating"), Some("THIRD_PARTY_RATING"));
    assert_eq!(
        metadata.explanation_label("rating.observed"),
        Some("THIRD_PARTY_RATING_OBSERVED")
    );
    assert_eq!(metadata.explanation_label("unknown"), None);
    let mut invalid = metadata.clone();
    invalid
        .channel_labels
        .insert("not_declared".into(), "TOKEN".into());
    assert!(invalid.validate(&manifest.channels).is_err());
    let mut invalid = metadata;
    invalid
        .explanations
        .insert("rating.observed".into(), " ".into());
    assert!(!validator.is_valid(&serde_json::to_value(&invalid).unwrap()));
    assert!(invalid.validate(&manifest.channels).is_err());
}
