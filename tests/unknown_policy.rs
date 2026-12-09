use bliss_playlist_guidance_spi::{policy::HostPolicyKind, GuidanceResponse};
use serde_json::json;

#[test]
fn manifest_preserves_unknown_policy_without_losing_known_channel() {
    let message = json!({
        "type": "manifest", "spi_version": 3,
        "provider_id": "independent", "provider_version": "1.0",
        "protocol": "bliss-guidance-jsonl-v3",
        "capabilities": ["global_candidate_guidance"],
        "channels": [
            {"channel": "rating", "scopes": ["global"], "supported_host_policies": ["bounded_influence"]},
            {"channel": "future", "scopes": ["global"], "supported_host_policies": ["future_policy"]}
        ]
    });
    let response: GuidanceResponse = serde_json::from_value(message)
        .expect("an unfamiliar policy must not prevent decoding other channels");
    let GuidanceResponse::Manifest(manifest) = &response else {
        panic!("expected a manifest");
    };
    assert_eq!(
        manifest.channels[0].supported_host_policies,
        vec![HostPolicyKind::BoundedInfluence]
    );
    assert_eq!(
        manifest.channels[1].supported_host_policies,
        vec![HostPolicyKind::Unknown("future_policy".into())]
    );
    let encoded = serde_json::to_value(response).unwrap();
    assert_eq!(
        encoded["channels"][0]["supported_host_policies"][0],
        "bounded_influence"
    );
    assert_eq!(
        encoded["channels"][1]["supported_host_policies"][0],
        "future_policy"
    );
}
