use bliss_playlist_guidance_spi::GuidanceHostRequestV1;
use serde_json::json;

fn request() -> serde_json::Value {
    json!({"request_version":"guidance_host_request_v1", "job_id":"job", "request_id":"r",
        "deadline_ms":1000, "provider":{"provider_id":"fixture", "program":"provider", "argv":[], "options":{}, "artifacts":[], "resources":[]},
        "policy":{}, "anchors":[], "context":{"scope":"global"}, "candidates":[]})
}

#[test]
fn full_v3_resources_survive_host_envelope_round_trip() {
    let mut value = request();
    value["provider"]["resources_v3"] = json!([
        {"kind":"features", "path":"/trusted/features.sqlite", "access":"read_only",
            "consistency":{"kind":"snapshot", "generation":"sha256:012345"}},
        {"kind":"catalog", "path":"/trusted/catalog", "access":"read_only",
            "consistency":{"kind":"generation_guard", "generation":"revision-42"}},
        {"kind":"history", "path":"/trusted/history", "access":"read_only", "consistency":{"kind":"live"}}
    ]);
    let decoded: GuidanceHostRequestV1 = serde_json::from_value(value.clone()).unwrap();
    let encoded = serde_json::to_value(decoded).unwrap();
    assert_eq!(
        encoded["provider"]["resources_v3"],
        value["provider"]["resources_v3"]
    );
}

#[test]
fn legacy_resources_remain_compatible_but_cannot_silently_discard_consistency() {
    let mut value = request();
    value["provider"]["resources"] =
        json!([{"kind":"history", "path":"/trusted/history", "access":"read_only"}]);
    let decoded: GuidanceHostRequestV1 = serde_json::from_value(value.clone()).unwrap();
    assert!(serde_json::to_value(decoded).unwrap()["provider"]
        .get("resources_v3")
        .is_none());
    value["provider"]["resources"][0]["consistency"] =
        json!({"kind":"snapshot", "generation":"sha256:123"});
    assert!(serde_json::from_value::<GuidanceHostRequestV1>(value).is_err());
}

#[test]
fn host_schema_checks_v3_resource_consistency() {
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
    let mut value = request();
    value["provider"]["resources_v3"] = json!([{"kind":"features","path":"/trusted/features", "access":"read_only", "consistency":{"kind":"snapshot","generation":"sha256:abc"}}]);
    assert!(validator.is_valid(&value));
    value["provider"]["resources_v3"][0]["consistency"] = json!({"kind":"snapshot"});
    assert!(!validator.is_valid(&value));
}
