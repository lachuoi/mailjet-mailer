// Copyright 2026 Seungjin Kim
//
// Licensed under the Apache License, Version 2.0 <LICENSE-APACHE or
// http://www.apache.org/licenses/LICENSE-2.0> or the MIT license
// <LICENSE-MIT or http://opensource.org/licenses/MIT>, at your
// option. This file may not be copied, modified, or distributed
// except according to those terms.

use serde_json::Value;

use crate::mailjet::{
    self, Error, MailjetConfig, Message, MessageResult, SendOptions,
};
use crate::wasi_http;

pub async fn payload(payload: &Value) -> Result<Vec<MessageResult>, Error> {
    let config = MailjetConfig::from_env()?;
    let mut payload = payload.clone();
    if config.sandbox
        && let Some(object) = payload.as_object_mut()
    {
        object.insert("SandboxMode".to_string(), Value::Bool(true));
    }
    payload_with_config(&payload, &config).await
}

pub async fn messages(
    messages: &[Message],
    options: &SendOptions,
) -> Result<Vec<MessageResult>, Error> {
    let request = mailjet::build_send_request(messages, options)?;
    let mut payload = serde_json::to_value(&request).map_err(|err| {
        Error::Response(format!("failed to encode Mailjet request: {err}"))
    })?;
    let config = MailjetConfig::from_env()?;
    if config.sandbox
        && let Some(object) = payload.as_object_mut()
    {
        object.insert("SandboxMode".to_string(), Value::Bool(true));
    }
    payload_with_config(&payload, &config).await
}

async fn payload_with_config(
    payload: &Value,
    config: &MailjetConfig,
) -> Result<Vec<MessageResult>, Error> {
    let body = serde_json::to_vec(payload).map_err(|err| {
        Error::Response(format!("failed to encode Mailjet request: {err}"))
    })?;
    let headers = vec![
        (
            "Authorization".to_string(),
            config.authorization_header().into_bytes(),
        ),
        ("Content-Type".to_string(), b"application/json".to_vec()),
        ("Accept".to_string(), b"application/json".to_vec()),
        (
            "User-Agent".to_string(),
            format!("mailjet-mailer/{}", env!("CARGO_PKG_VERSION"))
                .into_bytes(),
        ),
    ];
    let (status, response_body) =
        wasi_http::post_json(&config.api_url, headers, body).await?;
    mailjet::parse_http_response(status, &response_body)
}
