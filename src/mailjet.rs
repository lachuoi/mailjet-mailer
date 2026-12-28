// Copyright 2026 Seungjin Kim
//
// Licensed under the Apache License, Version 2.0 <LICENSE-APACHE or
// http://www.apache.org/licenses/LICENSE-2.0> or the MIT license
// <LICENSE-MIT or http://opensource.org/licenses/MIT>, at your
// option. This file may not be copied, modified, or distributed
// except according to those terms.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use base64::Engine as _;
use serde::{Deserialize, Serialize};

pub const DEFAULT_API_URL: &str = "https://api.mailjet.com/v3.1/send";
pub const MAX_MESSAGES: usize = 50;
pub const MAX_RECIPIENTS: usize = 50;
pub const MAX_ATTACHMENTS: usize = 50;
pub const MAX_HEADERS: usize = 50;
pub const MAX_SUBJECT_CHARS: usize = 255;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Address {
    pub email: String,
    pub name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attachment {
    pub filename: String,
    pub content_type: String,
    pub base64_content: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InlinedAttachment {
    pub filename: String,
    pub content_type: String,
    pub content_id: String,
    pub base64_content: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
    pub from: Address,
    pub to: Vec<Address>,
    pub cc: Vec<Address>,
    pub bcc: Vec<Address>,
    pub reply_to: Option<Address>,
    pub subject: Option<String>,
    pub text_part: Option<String>,
    pub html_part: Option<String>,
    pub attachments: Vec<Attachment>,
    pub inlined_attachments: Vec<InlinedAttachment>,
    pub headers: Vec<(String, String)>,
    pub template_id: Option<i64>,
    pub template_language: bool,
    pub template_error_deliver: bool,
    pub template_variables_json: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SendOptions {
    pub sandbox: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RecipientResult {
    pub email: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message_uuid: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message_id: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message_href: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ApiError {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error_identifier: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error_code: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status_code: Option<u16>,
    pub error_message: String,
    pub error_related_to: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MessageResult {
    pub status: String,
    pub to: Vec<RecipientResult>,
    pub cc: Vec<RecipientResult>,
    pub bcc: Vec<RecipientResult>,
    pub errors: Vec<ApiError>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    Config(String),
    InvalidInput(String),
    Network(String),
    Api { status: u16, body: String },
    Response(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Config(message) => {
                write!(f, "configuration error: {message}")
            }
            Error::InvalidInput(message) => {
                write!(f, "invalid input: {message}")
            }
            Error::Network(message) => write!(f, "network error: {message}"),
            Error::Api { status, body } => {
                write!(f, "Mailjet API returned HTTP {status}: {body}")
            }
            Error::Response(message) => {
                write!(f, "invalid Mailjet response: {message}")
            }
        }
    }
}

impl std::error::Error for Error {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MailjetConfig {
    pub api_key: String,
    pub secret_key: String,
    pub api_url: String,
    pub sandbox: bool,
}

impl MailjetConfig {
    pub fn from_env() -> Result<Self, Error> {
        let api_key = env_non_empty(&["MAILJET_API_KEY", "MJ_APIKEY_PUBLIC"])
            .ok_or_else(|| {
            Error::Config(
                "MAILJET_API_KEY (or MJ_APIKEY_PUBLIC) is not set".to_string(),
            )
        })?;
        let secret_key =
            env_non_empty(&["MAILJET_SECRET_KEY", "MJ_APIKEY_PRIVATE"])
                .ok_or_else(|| {
                    Error::Config(
                        "MAILJET_SECRET_KEY (or MJ_APIKEY_PRIVATE) is not set"
                            .to_string(),
                    )
                })?;
        let api_url = env_non_empty(&["MAILJET_API_URL"])
            .unwrap_or_else(|| DEFAULT_API_URL.to_string());
        Ok(Self {
            api_key,
            secret_key,
            api_url,
            sandbox: sandbox_from_env(),
        })
    }

    pub fn authorization_header(&self) -> String {
        let credentials = format!("{}:{}", self.api_key, self.secret_key);
        let encoded =
            base64::engine::general_purpose::STANDARD.encode(credentials);
        format!("Basic {encoded}")
    }
}

fn env_non_empty(names: &[&str]) -> Option<String> {
    for name in names {
        if let Ok(value) = std::env::var(name) {
            let value = value.trim();
            if !value.is_empty() {
                return Some(value.to_string());
            }
        }
    }
    None
}

pub fn sandbox_from_env() -> bool {
    std::env::var("MAILJET_SANDBOX")
        .map(|value| parse_env_bool(&value))
        .unwrap_or(false)
}

pub fn parse_env_bool(value: &str) -> bool {
    matches!(
        value.trim().to_ascii_lowercase().as_str(),
        "1" | "true" | "yes" | "on"
    )
}

pub fn validate_messages(messages: &[Message]) -> Result<(), Error> {
    if messages.is_empty() {
        return Err(Error::InvalidInput(
            "at least one message is required".to_string(),
        ));
    }
    if messages.len() > MAX_MESSAGES {
        return Err(Error::InvalidInput(format!(
            "too many messages: {} (Mailjet allows at most {MAX_MESSAGES} per request)",
            messages.len()
        )));
    }
    for (index, message) in messages.iter().enumerate() {
        validate_message(message, index + 1)?;
    }
    Ok(())
}

fn validate_message(message: &Message, number: usize) -> Result<(), Error> {
    let label = format!("message {number}");
    validate_address(&message.from, &format!("{label}: from"))?;
    if message.to.is_empty() {
        return Err(Error::InvalidInput(format!(
            "{label}: at least one recipient is required in to"
        )));
    }
    if message.to.len() + message.cc.len() + message.bcc.len() > MAX_RECIPIENTS
    {
        return Err(Error::InvalidInput(format!(
            "{label}: too many recipients (Mailjet allows at most {MAX_RECIPIENTS} across to, cc, and bcc)"
        )));
    }
    for (index, address) in message.to.iter().enumerate() {
        validate_address(address, &format!("{label}: to[{index}]"))?;
    }
    for (index, address) in message.cc.iter().enumerate() {
        validate_address(address, &format!("{label}: cc[{index}]"))?;
    }
    for (index, address) in message.bcc.iter().enumerate() {
        validate_address(address, &format!("{label}: bcc[{index}]"))?;
    }
    if let Some(reply_to) = &message.reply_to {
        validate_address(reply_to, &format!("{label}: reply-to"))?;
    }

    validate_limits(message, &label)?;

    if message.text_part.as_deref() == Some("") {
        return Err(Error::InvalidInput(format!(
            "{label}: text-part must not be empty when provided"
        )));
    }
    if message.html_part.as_deref() == Some("") {
        return Err(Error::InvalidInput(format!(
            "{label}: html-part must not be empty when provided"
        )));
    }
    let has_text = message.text_part.is_some();
    let has_html = message.html_part.is_some();
    if message.template_id.is_none() && !has_text && !has_html {
        return Err(Error::InvalidInput(format!(
            "{label}: one of text-part, html-part, or template-id is required"
        )));
    }
    if let Some(template_id) = message.template_id
        && template_id <= 0
    {
        return Err(Error::InvalidInput(format!(
            "{label}: template-id must be a positive integer"
        )));
    }

    if let Some(subject) = &message.subject {
        let length = subject.chars().count();
        if length > MAX_SUBJECT_CHARS {
            return Err(Error::InvalidInput(format!(
                "{label}: subject is {length} characters (Mailjet allows at most {MAX_SUBJECT_CHARS})"
            )));
        }
        if message.template_id.is_none() && subject.trim().is_empty() {
            return Err(Error::InvalidInput(format!(
                "{label}: subject must not be empty"
            )));
        }
    } else if message.template_id.is_none() {
        return Err(Error::InvalidInput(format!(
            "{label}: subject is required when template-id is not set"
        )));
    }

    if let Some(raw) = &message.template_variables_json {
        let value: serde_json::Value =
            serde_json::from_str(raw).map_err(|err| {
                Error::InvalidInput(format!(
                    "{label}: template-variables-json is not valid JSON: {err}"
                ))
            })?;
        let object = value.as_object().ok_or_else(|| {
            Error::InvalidInput(format!(
                "{label}: template-variables-json must be a JSON object"
            ))
        })?;
        if object.len() > MAX_HEADERS {
            return Err(Error::InvalidInput(format!(
                "{label}: too many template variables (Mailjet allows at most {MAX_HEADERS})"
            )));
        }
    }

    validate_attachment_fields(
        &message.attachments,
        &format!("{label}: attachment"),
    )?;
    validate_inlined_attachment_fields(
        &message.inlined_attachments,
        &format!("{label}: inlined attachment"),
    )?;

    let mut header_names = BTreeSet::new();
    for (name, _) in &message.headers {
        if name.trim().is_empty() {
            return Err(Error::InvalidInput(format!(
                "{label}: header name must not be empty"
            )));
        }
        if !header_names.insert(name.to_ascii_lowercase()) {
            return Err(Error::InvalidInput(format!(
                "{label}: duplicate header: {name}"
            )));
        }
    }
    Ok(())
}

fn validate_limits(message: &Message, label: &str) -> Result<(), Error> {
    if message.attachments.len() > MAX_ATTACHMENTS {
        return Err(Error::InvalidInput(format!(
            "{label}: too many attachments (Mailjet allows at most {MAX_ATTACHMENTS})"
        )));
    }
    if message.inlined_attachments.len() > MAX_ATTACHMENTS {
        return Err(Error::InvalidInput(format!(
            "{label}: too many inlined attachments (Mailjet allows at most {MAX_ATTACHMENTS})"
        )));
    }
    if message.headers.len() > MAX_HEADERS {
        return Err(Error::InvalidInput(format!(
            "{label}: too many headers (Mailjet allows at most {MAX_HEADERS})"
        )));
    }
    Ok(())
}

fn validate_attachment_fields(
    attachments: &[Attachment],
    label: &str,
) -> Result<(), Error> {
    for attachment in attachments {
        if attachment.filename.is_empty() {
            return Err(Error::InvalidInput(format!(
                "{label}: filename must not be empty"
            )));
        }
        if attachment.content_type.is_empty() {
            return Err(Error::InvalidInput(format!(
                "{label}: content-type must not be empty"
            )));
        }
        if attachment.base64_content.is_empty() {
            return Err(Error::InvalidInput(format!(
                "{label}: base64-content must not be empty"
            )));
        }
    }
    Ok(())
}

fn validate_inlined_attachment_fields(
    attachments: &[InlinedAttachment],
    label: &str,
) -> Result<(), Error> {
    for attachment in attachments {
        if attachment.filename.is_empty() {
            return Err(Error::InvalidInput(format!(
                "{label}: filename must not be empty"
            )));
        }
        if attachment.content_type.is_empty() {
            return Err(Error::InvalidInput(format!(
                "{label}: content-type must not be empty"
            )));
        }
        if attachment.content_id.is_empty() {
            return Err(Error::InvalidInput(format!(
                "{label}: content-id must not be empty"
            )));
        }
        if attachment.base64_content.is_empty() {
            return Err(Error::InvalidInput(format!(
                "{label}: base64-content must not be empty"
            )));
        }
    }
    Ok(())
}

fn validate_address(address: &Address, label: &str) -> Result<(), Error> {
    let email = address.email.trim();
    if email.is_empty() {
        return Err(Error::InvalidInput(format!(
            "{label}: email address must not be empty"
        )));
    }
    if email.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(Error::InvalidInput(format!(
            "{label}: invalid email address '{email}'"
        )));
    }
    let Some((local, domain)) = email.rsplit_once('@') else {
        return Err(Error::InvalidInput(format!(
            "{label}: invalid email address '{email}'"
        )));
    };
    if local.is_empty() || domain.is_empty() || domain.contains('@') {
        return Err(Error::InvalidInput(format!(
            "{label}: invalid email address '{email}'"
        )));
    }
    Ok(())
}

#[derive(Debug, Clone, Serialize)]
pub struct WireAddress {
    #[serde(rename = "Email")]
    pub email: String,
    #[serde(rename = "Name", skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct WireAttachment {
    #[serde(rename = "ContentType")]
    pub content_type: String,
    #[serde(rename = "Filename")]
    pub filename: String,
    #[serde(rename = "Base64Content")]
    pub base64_content: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct WireInlinedAttachment {
    #[serde(rename = "ContentType")]
    pub content_type: String,
    #[serde(rename = "Filename")]
    pub filename: String,
    #[serde(rename = "ContentID")]
    pub content_id: String,
    #[serde(rename = "Base64Content")]
    pub base64_content: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct WireMessage {
    #[serde(rename = "From")]
    pub from: WireAddress,
    #[serde(rename = "To")]
    pub to: Vec<WireAddress>,
    #[serde(rename = "Cc", skip_serializing_if = "Vec::is_empty")]
    pub cc: Vec<WireAddress>,
    #[serde(rename = "Bcc", skip_serializing_if = "Vec::is_empty")]
    pub bcc: Vec<WireAddress>,
    #[serde(rename = "ReplyTo", skip_serializing_if = "Option::is_none")]
    pub reply_to: Option<WireAddress>,
    #[serde(rename = "Subject", skip_serializing_if = "Option::is_none")]
    pub subject: Option<String>,
    #[serde(rename = "TextPart", skip_serializing_if = "Option::is_none")]
    pub text_part: Option<String>,
    #[serde(rename = "HTMLPart", skip_serializing_if = "Option::is_none")]
    pub html_part: Option<String>,
    #[serde(rename = "Attachments", skip_serializing_if = "Vec::is_empty")]
    pub attachments: Vec<WireAttachment>,
    #[serde(
        rename = "InlinedAttachments",
        skip_serializing_if = "Vec::is_empty"
    )]
    pub inlined_attachments: Vec<WireInlinedAttachment>,
    #[serde(rename = "Headers", skip_serializing_if = "BTreeMap::is_empty")]
    pub headers: BTreeMap<String, String>,
    #[serde(rename = "TemplateID", skip_serializing_if = "Option::is_none")]
    pub template_id: Option<i64>,
    #[serde(rename = "TemplateLanguage", skip_serializing_if = "is_false")]
    pub template_language: bool,
    #[serde(rename = "TemplateErrorDeliver", skip_serializing_if = "is_false")]
    pub template_error_deliver: bool,
    #[serde(rename = "Variables", skip_serializing_if = "Option::is_none")]
    pub variables: Option<serde_json::Value>,
}

#[derive(Debug, Clone, Serialize)]
pub struct WireSendRequest {
    #[serde(rename = "Messages")]
    pub messages: Vec<WireMessage>,
    #[serde(rename = "SandboxMode", skip_serializing_if = "Option::is_none")]
    pub sandbox_mode: Option<bool>,
}

fn is_false(value: &bool) -> bool {
    !*value
}

fn address_to_wire(address: &Address) -> WireAddress {
    WireAddress {
        email: address.email.trim().to_string(),
        name: address
            .name
            .as_deref()
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .map(str::to_string),
    }
}

fn message_to_wire(message: &Message) -> Result<WireMessage, Error> {
    let mut headers = BTreeMap::new();
    for (name, value) in &message.headers {
        if headers.insert(name.clone(), value.clone()).is_some() {
            return Err(Error::InvalidInput(format!(
                "duplicate header: {name}"
            )));
        }
    }
    let variables = match &message.template_variables_json {
        Some(raw) => Some(
            serde_json::from_str::<serde_json::Value>(raw).map_err(|err| {
                Error::InvalidInput(format!(
                    "template-variables-json is not valid JSON: {err}"
                ))
            })?,
        ),
        None => None,
    };
    Ok(WireMessage {
        from: address_to_wire(&message.from),
        to: message.to.iter().map(address_to_wire).collect(),
        cc: message.cc.iter().map(address_to_wire).collect(),
        bcc: message.bcc.iter().map(address_to_wire).collect(),
        reply_to: message.reply_to.as_ref().map(address_to_wire),
        subject: message.subject.clone(),
        text_part: message.text_part.clone(),
        html_part: message.html_part.clone(),
        attachments: message
            .attachments
            .iter()
            .map(|attachment| WireAttachment {
                content_type: attachment.content_type.clone(),
                filename: attachment.filename.clone(),
                base64_content: attachment.base64_content.clone(),
            })
            .collect(),
        inlined_attachments: message
            .inlined_attachments
            .iter()
            .map(|attachment| WireInlinedAttachment {
                content_type: attachment.content_type.clone(),
                filename: attachment.filename.clone(),
                content_id: attachment.content_id.clone(),
                base64_content: attachment.base64_content.clone(),
            })
            .collect(),
        headers,
        template_id: message.template_id,
        template_language: message.template_language,
        template_error_deliver: message.template_error_deliver,
        variables,
    })
}

pub fn build_send_request(
    messages: &[Message],
    options: &SendOptions,
) -> Result<WireSendRequest, Error> {
    validate_messages(messages)?;
    let mut wire_messages = Vec::with_capacity(messages.len());
    for message in messages {
        wire_messages.push(message_to_wire(message)?);
    }
    Ok(WireSendRequest {
        messages: wire_messages,
        sandbox_mode: options.sandbox.then_some(true),
    })
}

#[derive(Debug, Clone, Deserialize)]
struct WireSendResponse {
    #[serde(rename = "Messages")]
    messages: Vec<WireMessageResult>,
}

#[derive(Debug, Clone, Deserialize)]
struct WireMessageResult {
    #[serde(rename = "Status", default)]
    status: String,
    #[serde(rename = "To", default)]
    to: Vec<WireRecipientResult>,
    #[serde(rename = "Cc", default)]
    cc: Vec<WireRecipientResult>,
    #[serde(rename = "Bcc", default)]
    bcc: Vec<WireRecipientResult>,
    #[serde(rename = "Errors", default)]
    errors: Vec<WireApiError>,
}

#[derive(Debug, Clone, Deserialize)]
struct WireRecipientResult {
    #[serde(rename = "Email", default)]
    email: String,
    #[serde(rename = "MessageUUID")]
    message_uuid: Option<String>,
    #[serde(rename = "MessageID")]
    message_id: Option<i64>,
    #[serde(rename = "MessageHref")]
    message_href: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
struct WireApiError {
    #[serde(rename = "ErrorIdentifier")]
    error_identifier: Option<String>,
    #[serde(rename = "ErrorCode")]
    error_code: Option<String>,
    #[serde(rename = "StatusCode")]
    status_code: Option<u16>,
    #[serde(rename = "ErrorMessage", default)]
    error_message: String,
    #[serde(rename = "ErrorRelatedTo", default)]
    error_related_to: Vec<String>,
}

impl From<WireRecipientResult> for RecipientResult {
    fn from(result: WireRecipientResult) -> Self {
        Self {
            email: result.email,
            message_uuid: result.message_uuid,
            message_id: result.message_id,
            message_href: result.message_href,
        }
    }
}

impl From<WireApiError> for ApiError {
    fn from(error: WireApiError) -> Self {
        Self {
            error_identifier: error.error_identifier,
            error_code: error.error_code,
            status_code: error.status_code,
            error_message: error.error_message,
            error_related_to: error.error_related_to,
        }
    }
}

impl From<WireMessageResult> for MessageResult {
    fn from(result: WireMessageResult) -> Self {
        Self {
            status: result.status,
            to: result.to.into_iter().map(Into::into).collect(),
            cc: result.cc.into_iter().map(Into::into).collect(),
            bcc: result.bcc.into_iter().map(Into::into).collect(),
            errors: result.errors.into_iter().map(Into::into).collect(),
        }
    }
}

pub fn parse_http_response(
    status: u16,
    body: &[u8],
) -> Result<Vec<MessageResult>, Error> {
    if !(200..300).contains(&status) {
        return Err(Error::Api {
            status,
            body: String::from_utf8_lossy(body).into_owned(),
        });
    }
    parse_send_response(body)
}

pub fn parse_send_response(body: &[u8]) -> Result<Vec<MessageResult>, Error> {
    let parsed: WireSendResponse =
        serde_json::from_slice(body).map_err(|err| {
            let text = String::from_utf8_lossy(body);
            Error::Response(format!(
                "failed to parse Mailjet response: {err}; body: {}",
                truncate(&text, 512)
            ))
        })?;
    Ok(parsed.messages.into_iter().map(Into::into).collect())
}

fn truncate(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        text.to_string()
    } else {
        let mut truncated: String = text.chars().take(max_chars).collect();
        truncated.push('…');
        truncated
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn address(email: &str) -> Address {
        Address {
            email: email.to_string(),
            name: None,
        }
    }

    fn message() -> Message {
        Message {
            from: Address {
                email: "pilot@mailjet.com".to_string(),
                name: Some("Mailjet Pilot".to_string()),
            },
            to: vec![Address {
                email: "passenger@mailjet.com".to_string(),
                name: Some("Passenger 1".to_string()),
            }],
            cc: Vec::new(),
            bcc: Vec::new(),
            reply_to: None,
            subject: Some("Your email flight plan!".to_string()),
            text_part: Some("Hello!".to_string()),
            html_part: None,
            attachments: Vec::new(),
            inlined_attachments: Vec::new(),
            headers: Vec::new(),
            template_id: None,
            template_language: false,
            template_error_deliver: false,
            template_variables_json: None,
        }
    }

    #[test]
    fn serializes_mailjet_request_fields() {
        let mut message = message();
        message.cc = vec![address("copilot@mailjet.com")];
        message.bcc = vec![address("atc@mailjet.com")];
        message.reply_to = Some(address("pilot@mailjet.com"));
        message.html_part = Some("<p>Hello!</p>".to_string());
        message.attachments = vec![Attachment {
            filename: "test.txt".to_string(),
            content_type: "text/plain".to_string(),
            base64_content: "SGVsbG8h".to_string(),
        }];
        message.inlined_attachments = vec![InlinedAttachment {
            filename: "logo.png".to_string(),
            content_type: "image/png".to_string(),
            content_id: "logo".to_string(),
            base64_content: "iVBORw0KGgo=".to_string(),
        }];
        message.headers = vec![("X-Test".to_string(), "yes".to_string())];
        message.template_id = Some(123);
        message.template_language = true;
        message.template_error_deliver = true;
        message.template_variables_json =
            Some(r#"{"day":"Monday"}"#.to_string());

        let request =
            build_send_request(&[message], &SendOptions { sandbox: true })
                .unwrap();
        let value = serde_json::to_value(&request).unwrap();

        assert_eq!(value["SandboxMode"], json!(true));
        let msg = &value["Messages"][0];
        assert_eq!(msg["From"]["Email"], json!("pilot@mailjet.com"));
        assert_eq!(msg["From"]["Name"], json!("Mailjet Pilot"));
        assert_eq!(msg["To"][0]["Email"], json!("passenger@mailjet.com"));
        assert_eq!(msg["Cc"][0]["Email"], json!("copilot@mailjet.com"));
        assert_eq!(msg["Bcc"][0]["Email"], json!("atc@mailjet.com"));
        assert_eq!(msg["ReplyTo"]["Email"], json!("pilot@mailjet.com"));
        assert_eq!(msg["Subject"], json!("Your email flight plan!"));
        assert_eq!(msg["TextPart"], json!("Hello!"));
        assert_eq!(msg["HTMLPart"], json!("<p>Hello!</p>"));
        assert_eq!(msg["Attachments"][0]["Filename"], json!("test.txt"));
        assert_eq!(msg["Attachments"][0]["ContentType"], json!("text/plain"));
        assert_eq!(msg["Attachments"][0]["Base64Content"], json!("SGVsbG8h"));
        assert_eq!(msg["InlinedAttachments"][0]["ContentID"], json!("logo"));
        assert_eq!(msg["Headers"]["X-Test"], json!("yes"));
        assert_eq!(msg["TemplateID"], json!(123));
        assert_eq!(msg["TemplateLanguage"], json!(true));
        assert_eq!(msg["TemplateErrorDeliver"], json!(true));
        assert_eq!(msg["Variables"]["day"], json!("Monday"));
    }

    #[test]
    fn omits_empty_optional_fields() {
        let request =
            build_send_request(&[message()], &SendOptions::default()).unwrap();
        let value = serde_json::to_value(&request).unwrap();
        assert!(value.get("SandboxMode").is_none());
        let msg = &value["Messages"][0];
        assert!(msg.get("Cc").is_none());
        assert!(msg.get("Bcc").is_none());
        assert!(msg.get("ReplyTo").is_none());
        assert!(msg.get("HTMLPart").is_none());
        assert!(msg.get("Attachments").is_none());
        assert!(msg.get("InlinedAttachments").is_none());
        assert!(msg.get("Headers").is_none());
        assert!(msg.get("TemplateID").is_none());
        assert!(msg.get("TemplateLanguage").is_none());
        assert!(msg.get("TemplateErrorDeliver").is_none());
        assert!(msg.get("Variables").is_none());
    }

    #[test]
    fn rejects_empty_messages() {
        assert!(matches!(
            build_send_request(&[], &SendOptions::default()),
            Err(Error::InvalidInput(_))
        ));
    }

    #[test]
    fn validates_message_fields() {
        let mut bad = message();
        bad.to.clear();
        assert!(matches!(
            validate_messages(&[bad]),
            Err(Error::InvalidInput(_))
        ));

        let mut bad = message();
        bad.from = address("not-an-email");
        assert!(validate_messages(&[bad]).is_err());

        let mut bad = message();
        bad.subject = None;
        assert!(validate_messages(&[bad]).is_err());

        let mut bad = message();
        bad.text_part = None;
        assert!(validate_messages(&[bad]).is_err());

        let mut bad = message();
        bad.subject = None;
        bad.text_part = None;
        bad.html_part = Some("<p>hi</p>".to_string());
        bad.template_id = Some(42);
        assert!(validate_messages(&[bad]).is_ok());
    }

    #[test]
    fn validates_template_variables_are_an_object() {
        let mut bad = message();
        bad.template_variables_json = Some("[1, 2]".to_string());
        assert!(matches!(
            validate_messages(&[bad]),
            Err(Error::InvalidInput(_))
        ));
    }

    #[test]
    fn validates_recipient_and_message_limits() {
        let mut bad = message();
        bad.to = (0..51)
            .map(|i| address(&format!("user{i}@example.com")))
            .collect();
        assert!(validate_messages(&[bad]).is_err());

        let one = message();
        let messages: Vec<Message> = (0..51).map(|_| one.clone()).collect();
        assert!(validate_messages(&messages).is_err());
    }

    #[test]
    fn parses_success_response() {
        let body = json!({
            "Messages": [{
                "Status": "success",
                "To": [{
                    "Email": "passenger@mailjet.com",
                    "MessageUUID": "123",
                    "MessageID": 456,
                    "MessageHref": "https://api.mailjet.com/v3/message/456"
                }],
                "Cc": [],
                "Bcc": []
            }]
        });
        let results = parse_send_response(body.to_string().as_bytes()).unwrap();
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].status, "success");
        assert_eq!(results[0].to.len(), 1);
        assert_eq!(results[0].to[0].message_uuid.as_deref(), Some("123"));
        assert_eq!(results[0].to[0].message_id, Some(456));
    }

    #[test]
    fn parses_per_message_errors() {
        let body = json!({
            "Messages": [{
                "Status": "error",
                "Errors": [{
                    "ErrorIdentifier": "abc",
                    "ErrorCode": "mj-0005",
                    "StatusCode": 400,
                    "ErrorMessage": "The To is mandatory but missing from the input",
                    "ErrorRelatedTo": ["To"]
                }]
            }]
        });
        let results = parse_send_response(body.to_string().as_bytes()).unwrap();
        assert_eq!(results[0].status, "error");
        assert_eq!(results[0].errors.len(), 1);
        assert_eq!(results[0].errors[0].error_code.as_deref(), Some("mj-0005"));
        assert_eq!(results[0].errors[0].status_code, Some(400));
        assert_eq!(results[0].errors[0].error_related_to, vec!["To"]);
    }

    #[test]
    fn maps_http_status_errors() {
        match parse_http_response(400, b"{\"ErrorCode\":\"mj-0002\"}") {
            Err(Error::Api { status, body }) => {
                assert_eq!(status, 400);
                assert_eq!(body, "{\"ErrorCode\":\"mj-0002\"}");
            }
            other => panic!("unexpected result: {other:?}"),
        }
        assert!(matches!(
            parse_http_response(200, b"not json"),
            Err(Error::Response(_))
        ));
        assert!(matches!(
            parse_http_response(200, b"{\"unexpected\":true}"),
            Err(Error::Response(_))
        ));
    }

    #[test]
    fn parses_env_booleans() {
        for value in ["1", "true", "TRUE", "yes", "on", " true "] {
            assert!(parse_env_bool(value), "{value} should be true");
        }
        for value in ["0", "false", "no", "off", "", "maybe"] {
            assert!(!parse_env_bool(value), "{value} should be false");
        }
    }

    #[test]
    fn builds_basic_auth_header() {
        let config = MailjetConfig {
            api_key: "public".to_string(),
            secret_key: "private".to_string(),
            api_url: DEFAULT_API_URL.to_string(),
            sandbox: false,
        };
        assert_eq!(
            config.authorization_header(),
            format!(
                "Basic {}",
                base64::engine::general_purpose::STANDARD
                    .encode("public:private")
            )
        );
        assert_eq!(config.authorization_header(), "Basic cHVibGljOnByaXZhdGU=");
    }
}
