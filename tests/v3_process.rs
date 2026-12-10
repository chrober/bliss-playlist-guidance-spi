use std::io::Write;
use std::process::{Command, Stdio};

use bliss_playlist_guidance_spi::{
    decode_v3_manifest, decode_v3_request, decode_v3_scores, filter_v3_prepare,
    negotiate_v3_report, validate_v3_score_exchange, GuidanceScope,
};
use serde_json::Value;

/// Build the example first and set GUIDANCE_V3_MOCK_BIN to its executable.
/// Kept explicit so ordinary cargo tests never assume a prebuilt executable.
#[test]
#[ignore = "requires the separately built v3_mock_provider example"]
fn real_jsonl_process_exercises_v3_contract() {
    let executable = std::env::var("GUIDANCE_V3_MOCK_BIN")
        .expect("set GUIDANCE_V3_MOCK_BIN to the built example");
    let requests: Vec<_> = include_str!("../fixtures/guidance-v3-session.jsonl")
        .lines()
        .filter(|line| {
            let value: Value = serde_json::from_str(line).unwrap();
            matches!(
                value["type"].as_str(),
                Some("describe" | "prepare" | "score" | "close")
            )
        })
        .collect();
    let mut child = Command::new(executable)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    {
        let mut stdin = child.stdin.take().unwrap();
        for line in &requests {
            writeln!(stdin, "{line}").unwrap();
        }
    }
    let output = child.wait_with_output().unwrap();
    assert!(
        output.status.success(),
        "example failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8(output.stdout).unwrap();
    let responses: Vec<_> = stdout
        .lines()
        .map(|line| serde_json::from_str::<Value>(line).unwrap())
        .collect();
    assert_eq!(responses.len(), 4);
    assert_eq!(
        responses
            .iter()
            .map(|v| v["type"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["manifest", "prepared", "scores", "closed"]
    );
    let schema: Value =
        serde_json::from_str(include_str!("../schemas/guidance-addon-spi-v3.schema.json")).unwrap();
    let validator = jsonschema::validator_for(&schema).unwrap();
    for response in &responses {
        assert!(validator.is_valid(response), "schema rejected {response}");
    }
    let describe = decode_v3_request(requests[0]).unwrap();
    let prepare = decode_v3_request(requests[1]).unwrap();
    let score = decode_v3_request(requests[2]).unwrap();
    let manifest = decode_v3_manifest(&responses[0].to_string(), "example-guidance").unwrap();
    let report = negotiate_v3_report(
        "example-guidance",
        &describe,
        &manifest,
        &prepare,
        GuidanceScope::Edge,
    )
    .unwrap();
    let prepare = filter_v3_prepare(&prepare, &[&report]).unwrap();
    let scores = decode_v3_scores(&responses[2].to_string()).unwrap();
    assert_eq!(scores.signals[0].signal.score, 0.0);
    assert_eq!(
        scores.signals[0].explanations[0].message_key,
        "example.neutral"
    );
    assert!(validate_v3_score_exchange(&prepare, &score, &scores, &report).is_ok());
}
