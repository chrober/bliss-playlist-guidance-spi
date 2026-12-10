//! Minimal synthetic JSONL provider for contract testing; it reads no music data.
use bliss_playlist_guidance_spi::{
    decode_v3_request, validate_v3_score_context, V3GuidanceRequest,
};
use serde_json::{json, Value};
use std::io::{self, BufRead, Write};

#[derive(Default)]
struct MockProvider {
    described: bool,
    prepared: Option<V3GuidanceRequest>,
    closed: bool,
}

impl MockProvider {
    fn handle(&mut self, line: &str) -> Result<Value, &'static str> {
        let request = decode_v3_request(line).map_err(|_| "invalid request")?;
        match &request {
            V3GuidanceRequest::Describe { .. } if !self.described && !self.closed => {
                self.described = true;
                Ok(
                    json!({"type":"manifest", "spi_version":3, "protocol":"bliss-guidance-jsonl-v3", "provider_id":"example-guidance", "provider_version":"1.0", "capabilities":["edge_candidate_guidance"], "channels":[{"channel":"rating", "scopes":["global","edge"], "supported_host_policies":["bounded_influence"]}]}),
                )
            }
            V3GuidanceRequest::Prepare {
                selected_channels, ..
            } if self.described && self.prepared.is_none() && !self.closed => {
                if selected_channels.iter().any(|entry| {
                    entry.channel != "rating"
                        || entry.policy
                            != bliss_playlist_guidance_spi::policy::HostPolicyKind::BoundedInfluence
                }) {
                    return Err("unsupported example selection");
                }
                self.prepared = Some(request);
                Ok(
                    json!({"type":"prepared", "provider_id":"example-guidance", "snapshot_id":null, "diagnostics":{"state":"ready"}}),
                )
            }
            V3GuidanceRequest::Score {
                request_id,
                context,
                candidates,
                ..
            } if self.prepared.is_some() && !self.closed => {
                let prepared = self.prepared.as_ref().expect("guarded by match");
                validate_v3_score_context(prepared, &request)?;
                let V3GuidanceRequest::Prepare {
                    selected_channels, ..
                } = prepared
                else {
                    return Err("invalid session");
                };
                let signals: Vec<Value> = if selected_channels.is_empty() {
                    vec![]
                } else {
                    candidates.iter().map(|candidate| json!({"candidate_id":candidate.candidate_id, "channel":"rating", "scope":context.scope, "score":0.0, "confidence":1.0, "explanations":[{"message_key":"example.neutral", "parameters":{}}]})).collect()
                };
                Ok(
                    json!({"type":"scores", "provider_id":"example-guidance", "request_id":request_id, "signals":signals, "diagnostics":{"state":"ok"}}),
                )
            }
            V3GuidanceRequest::Close { .. } if self.prepared.is_some() && !self.closed => {
                self.closed = true;
                Ok(json!({"type":"closed", "provider_id":"example-guidance"}))
            }
            _ => Err("unexpected lifecycle phase"),
        }
    }
}

fn main() -> io::Result<()> {
    let mut provider = MockProvider::default();
    let mut stdout = io::stdout().lock();
    for line in io::stdin().lock().lines() {
        let line = line?;
        let result = provider.handle(&line);
        let failed = result.is_err();
        let response = result.unwrap_or_else(|message| json!({"type":"error", "provider_id":"example-guidance", "code":"invalid_request", "message":message, "retryable":false}));
        writeln!(stdout, "{response}")?;
        stdout.flush()?;
        if failed || provider.closed {
            break;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refuses_score_before_preparation() {
        let mut provider = MockProvider::default();
        let request = r#"{"type":"score","spi_version":3,"request_id":"r","context":{"scope":"global"},"candidates":[]}"#;
        assert!(provider.handle(request).is_err());
    }

    #[test]
    fn example_requests_complete_a_neutral_session() {
        let mut provider = MockProvider::default();
        let mut types = Vec::new();
        for line in include_str!("../fixtures/guidance-v3-session.jsonl").lines() {
            let value: Value = serde_json::from_str(line).unwrap();
            if matches!(
                value["type"].as_str(),
                Some("describe" | "prepare" | "score" | "close")
            ) {
                let response = provider.handle(line).unwrap();
                types.push(response["type"].as_str().unwrap().to_owned());
                if response["type"] == "scores" {
                    assert_eq!(response["signals"][0]["score"], 0.0);
                }
            }
        }
        assert_eq!(types, ["manifest", "prepared", "scores", "closed"]);
    }
}
