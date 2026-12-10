use bliss_playlist_guidance_spi::bindings::V3ControlBinding;
use serde_json::{json, Value};

#[test]
fn provider_owned_control_names_resolve_explicit_zero_and_signed_influence() {
    let binding: V3ControlBinding = serde_json::from_value(json!({"channel":"user_rating", "weight_control":"my_strength", "weight_divisor":100.0, "policy_source":{"kind":"fixed", "policy":"bounded_influence"}})).unwrap();
    let mut values = json!({"my_strength":0});
    let selected = binding.resolve(values.as_object().unwrap()).unwrap();
    assert_eq!(selected.weight, 0.0);
    values["my_strength"] = json!(-65);
    assert_eq!(
        binding.resolve(values.as_object().unwrap()).unwrap().weight,
        -0.65
    );
    values["my_strength"] = json!(101);
    assert!(binding.resolve(values.as_object().unwrap()).is_err());
    assert!(binding
        .resolve(Value::Object(Default::default()).as_object().unwrap())
        .is_err());
}

#[test]
fn dynamic_policy_mapping_requires_explicit_mode_and_target() {
    let binding: V3ControlBinding = serde_json::from_value(json!({"channel":"artists", "weight_control":"level", "weight_divisor":100.0, "target_control":"level", "policy_source":{"kind":"control", "control":"mode", "values":{"quota":"target_share", "per_item":"bounded_influence"}}})).unwrap();
    let mut values = json!({"level":75,"mode":"quota"});
    let selected = binding.resolve(values.as_object().unwrap()).unwrap();
    assert_eq!(selected.target_percent, Some(75));
    values["mode"] = json!("per_item");
    assert_eq!(
        binding
            .resolve(values.as_object().unwrap())
            .unwrap()
            .target_percent,
        None
    );
    values["mode"] = json!("unrecognized");
    assert!(binding.resolve(values.as_object().unwrap()).is_err());
}

#[test]
fn binding_schema_accepts_provider_owned_names_and_rejects_zero_divisor() {
    let schema: Value = serde_json::from_str(include_str!(
        "../schemas/guidance-control-binding-v3.schema.json"
    ))
    .unwrap();
    let validator = jsonschema::validator_for(&schema).unwrap();
    let mut binding = json!({"channel":"any_signal", "weight_control":"any_setting", "weight_divisor":100, "policy_source":{"kind":"fixed", "policy":"bounded_influence"}});
    assert!(validator.is_valid(&binding));
    binding["weight_divisor"] = json!(0);
    assert!(!validator.is_valid(&binding));
    let decoded: V3ControlBinding = serde_json::from_value(binding).unwrap();
    assert!(decoded
        .resolve(json!({"any_setting":10}).as_object().unwrap())
        .is_err());
}
