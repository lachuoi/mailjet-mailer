// Copyright 2026 Seungjin Kim
//
// Licensed under the Apache License, Version 2.0 <LICENSE-APACHE or
// http://www.apache.org/licenses/LICENSE-2.0> or the MIT license
// <LICENSE-MIT or http://opensource.org/licenses/MIT>, at your
// option. This file may not be copied, modified, or distributed
// except according to those terms.

#![cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]

pub mod cli;
pub mod mailjet;

#[cfg(target_arch = "wasm32")]
mod send;
#[cfg(target_arch = "wasm32")]
mod wasi_http;
#[cfg(target_arch = "wasm32")]
mod wasm_guest;

use serde_json::Value;

use cli::{CliInput, CliInvocation};

#[derive(Debug, Clone)]
pub struct PreparedRequest {
    pub payload: Value,
}

pub fn resolve_invocation(
    invocation: &CliInvocation,
    default_sandbox: bool,
) -> Result<PreparedRequest, String> {
    let sandbox = invocation.sandbox || default_sandbox;
    match &invocation.input {
        CliInput::Json(source) => {
            let raw = cli::read_source(source)?;
            let parsed: Value = serde_json::from_str(&raw)
                .map_err(|err| format!("invalid JSON input: {err}"))?;
            let mut payload = normalize_json_payload(parsed)?;
            if sandbox && let Some(object) = payload.as_object_mut() {
                object.insert("SandboxMode".to_string(), Value::Bool(true));
            }
            validate_raw_payload(&payload)?;
            Ok(PreparedRequest { payload })
        }
        CliInput::Flags(flags) => {
            let message = cli::resolve_flags_message(flags)?;
            let options = mailjet::SendOptions { sandbox };
            let request = mailjet::build_send_request(&[message], &options)
                .map_err(|err| err.to_string())?;
            let payload = serde_json::to_value(&request).map_err(|err| {
                format!("failed to encode Mailjet request: {err}")
            })?;
            Ok(PreparedRequest { payload })
        }
    }
}

fn normalize_json_payload(value: Value) -> Result<Value, String> {
    match value {
        Value::Object(map) if map.contains_key("Messages") => {
            Ok(Value::Object(map))
        }
        Value::Object(map) if map.contains_key("From") => {
            Ok(serde_json::json!({ "Messages": [Value::Object(map)] }))
        }
        Value::Array(messages) => {
            Ok(serde_json::json!({ "Messages": messages }))
        }
        _ => Err(
            "JSON input must be a Mailjet message object (with From), an array of messages, or a payload object with a Messages array"
                .to_string(),
        ),
    }
}

fn validate_raw_payload(payload: &Value) -> Result<(), String> {
    let messages = payload
        .get("Messages")
        .and_then(Value::as_array)
        .ok_or_else(|| {
            "JSON payload must contain a Messages array".to_string()
        })?;
    if messages.is_empty() {
        return Err("Messages must not be empty".to_string());
    }
    if messages.len() > mailjet::MAX_MESSAGES {
        return Err(format!(
            "too many messages: {} (Mailjet allows at most {})",
            messages.len(),
            mailjet::MAX_MESSAGES
        ));
    }
    for (index, message) in messages.iter().enumerate() {
        if !message.is_object() {
            return Err(format!("Messages[{index}] must be a JSON object"));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use cli::{CliInput, CliInvocation, FlagsMessage, Source};
    use serde_json::json;

    fn flags_invocation(flags: FlagsMessage) -> CliInvocation {
        CliInvocation {
            input: CliInput::Flags(Box::new(flags)),
            sandbox: false,
            dry_run: false,
            pretty: false,
        }
    }

    #[test]
    fn resolves_flags_to_mailjet_payload() {
        let invocation = flags_invocation(FlagsMessage {
            from: Some("Bot <bot@example.com>".to_string()),
            to: vec!["user@example.com".to_string()],
            subject: Some("Hello".to_string()),
            text: Some(Source::Inline("Hi there".to_string())),
            ..FlagsMessage::default()
        });
        let prepared = resolve_invocation(&invocation, false).unwrap();
        assert_eq!(
            prepared.payload["Messages"][0]["From"]["Email"],
            json!("bot@example.com")
        );
        assert_eq!(prepared.payload["Messages"][0]["Subject"], json!("Hello"));
        assert_eq!(
            prepared.payload["Messages"][0]["TextPart"],
            json!("Hi there")
        );
        assert!(prepared.payload.get("SandboxMode").is_none());
    }

    #[test]
    fn applies_default_sandbox() {
        let invocation = flags_invocation(FlagsMessage {
            from: Some("bot@example.com".to_string()),
            to: vec!["user@example.com".to_string()],
            subject: Some("Hello".to_string()),
            text: Some(Source::Inline("Hi".to_string())),
            ..FlagsMessage::default()
        });
        let prepared = resolve_invocation(&invocation, true).unwrap();
        assert_eq!(prepared.payload["SandboxMode"], json!(true));
    }

    #[test]
    fn normalizes_json_payload_shapes() {
        let invocation = CliInvocation {
            input: CliInput::Json(Source::Inline(
                r#"{"From":{"Email":"a@example.com"},"To":[{"Email":"b@example.com"}]}"#
                    .to_string(),
            )),
            sandbox: false,
            dry_run: false,
            pretty: false,
        };
        let prepared = resolve_invocation(&invocation, false).unwrap();
        assert_eq!(
            prepared.payload["Messages"][0]["From"]["Email"],
            json!("a@example.com")
        );

        let invocation = CliInvocation {
            input: CliInput::Json(Source::Inline(
                r#"[{"From":{"Email":"a@example.com"}}]"#.to_string(),
            )),
            sandbox: true,
            dry_run: false,
            pretty: false,
        };
        let prepared = resolve_invocation(&invocation, false).unwrap();
        assert_eq!(prepared.payload["SandboxMode"], json!(true));
        assert_eq!(
            prepared.payload["Messages"][0]["From"]["Email"],
            json!("a@example.com")
        );
    }

    #[test]
    fn rejects_invalid_json_payloads() {
        for raw in [
            "not json",
            r#"{"Messages":[]}"#,
            r#"{"Messages":[1]}"#,
            r#"{"unexpected":true}"#,
        ] {
            let invocation = CliInvocation {
                input: CliInput::Json(Source::Inline(raw.to_string())),
                sandbox: false,
                dry_run: false,
                pretty: false,
            };
            assert!(
                resolve_invocation(&invocation, false).is_err(),
                "should reject {raw}"
            );
        }
    }
}
