// Copyright 2026 Seungjin Kim
//
// Licensed under the Apache License, Version 2.0 <LICENSE-APACHE or
// http://www.apache.org/licenses/LICENSE-2.0> or the MIT license
// <LICENSE-MIT or http://opensource.org/licenses/MIT>, at your
// option. This file may not be copied, modified, or distributed
// except according to those terms.

use std::io::Read;
use std::path::Path;

use base64::Engine as _;

use crate::mailjet::{Address, Attachment, InlinedAttachment, Message};

pub const HELP: &str = r#"mailjet-mailer — send email via the Mailjet Send API v3.1

USAGE:
    mailjet-mailer [OPTIONS]
    mailjet-mailer --json <JSON|FILE|-> [--sandbox] [--dry-run] [--pretty]

MESSAGE OPTIONS:
    --from <ADDR>                Sender address; "Name <email>" accepted (required)
    --from-name <NAME>           Sender display name
    --to <ADDR>                  Recipient address (repeatable, required)
    --cc <ADDR>                  Carbon-copy recipient (repeatable)
    --bcc <ADDR>                 Blind carbon-copy recipient (repeatable)
    --reply-to <ADDR>            Reply-To address
    --reply-to-name <NAME>       Reply-To display name
    --subject <TEXT>             Subject line (required unless --template-id)
    --text <TEXT>                Plain-text body
    --text-file <PATH|->         Read plain-text body from a file or stdin
    --html <TEXT>                HTML body
    --html-file <PATH|->         Read HTML body from a file or stdin
    --attach <PATH>              Attach a file (repeatable; MIME inferred)
    --inline <PATH>              Embed a file inline (repeatable; ContentID is basename)
    --header <NAME:VALUE>        Add a custom email header (repeatable)
    --template-id <ID>           Mailjet template ID
    --template-language          Enable Mailjet template language processing
    --template-error-deliver     Deliver even if template rendering fails
    --template-variables <JSON|FILE|->  Template variables as a JSON object

INPUT / REQUEST OPTIONS:
    --json <JSON|FILE|->         Send a Mailjet message, an array of messages, or a
                                 full payload object with a Messages array
    --sandbox                    Validate with Mailjet SandboxMode (no delivery)
    --dry-run                    Print the JSON payload without sending
    --pretty                     Pretty-print JSON output
    -h, --help                   Show this help
    -V, --version                Show the version

ENVIRONMENT:
    MAILJET_API_KEY              Mailjet API key (fallback: MJ_APIKEY_PUBLIC)
    MAILJET_SECRET_KEY           Mailjet API secret (fallback: MJ_APIKEY_PRIVATE)
    MAILJET_API_URL              API endpoint (default: https://api.mailjet.com/v3.1/send)
    MAILJET_SANDBOX              Set to 1/true to enable SandboxMode by default

EXAMPLES:
    mailjet-mailer --from "Bot <bot@example.com>" --to user@example.com \
        --subject "Hello" --text "Hello from Mailjet!"

    mailjet-mailer --json payload.json --sandbox --pretty

    mailjet-mailer --from bot@example.com --to user@example.com \
        --subject "Report" --html-file report.html --attach report.pdf
"#;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CliAction {
    Help,
    Version,
    Send(CliInvocation),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CliInvocation {
    pub input: CliInput,
    pub sandbox: bool,
    pub dry_run: bool,
    pub pretty: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CliInput {
    Flags(Box<FlagsMessage>),
    Json(Source),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    Inline(String),
    File(String),
    Stdin,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FlagsMessage {
    pub from: Option<String>,
    pub from_name: Option<String>,
    pub to: Vec<String>,
    pub cc: Vec<String>,
    pub bcc: Vec<String>,
    pub reply_to: Option<String>,
    pub reply_to_name: Option<String>,
    pub subject: Option<String>,
    pub text: Option<Source>,
    pub html: Option<Source>,
    pub attachments: Vec<String>,
    pub inline_attachments: Vec<String>,
    pub headers: Vec<(String, String)>,
    pub template_id: Option<i64>,
    pub template_language: bool,
    pub template_error_deliver: bool,
    pub template_variables: Option<Source>,
}

pub fn parse_args(args: &[String]) -> Result<CliAction, String> {
    let mut flags = FlagsMessage::default();
    let mut json_input: Option<Source> = None;
    let mut positional: Option<Source> = None;
    let mut sandbox = false;
    let mut dry_run = false;
    let mut pretty = false;
    let mut saw_message_option = false;

    let mut index = 0;
    while index < args.len() {
        let raw = &args[index];
        let (flag, inline) = match raw.split_once('=') {
            Some((name, value)) if name.starts_with("--") => {
                (name.to_string(), Some(value.to_string()))
            }
            _ => (raw.clone(), None),
        };

        match flag.as_str() {
            "-h" | "--help" => return Ok(CliAction::Help),
            "-V" | "--version" => return Ok(CliAction::Version),
            "--sandbox" => {
                reject_value(&flag, &inline)?;
                sandbox = true;
            }
            "--dry-run" => {
                reject_value(&flag, &inline)?;
                dry_run = true;
            }
            "--pretty" => {
                reject_value(&flag, &inline)?;
                pretty = true;
            }
            "--from" => {
                saw_message_option = true;
                let value = take_value(args, &mut index, &flag, inline)?;
                set_once(&mut flags.from, value, &flag)?;
            }
            "--from-name" => {
                saw_message_option = true;
                let value = take_value(args, &mut index, &flag, inline)?;
                set_once(&mut flags.from_name, value, &flag)?;
            }
            "--to" => {
                saw_message_option = true;
                flags.to.push(take_value(args, &mut index, &flag, inline)?);
            }
            "--cc" => {
                saw_message_option = true;
                flags.cc.push(take_value(args, &mut index, &flag, inline)?);
            }
            "--bcc" => {
                saw_message_option = true;
                flags.bcc.push(take_value(args, &mut index, &flag, inline)?);
            }
            "--reply-to" => {
                saw_message_option = true;
                let value = take_value(args, &mut index, &flag, inline)?;
                set_once(&mut flags.reply_to, value, &flag)?;
            }
            "--reply-to-name" => {
                saw_message_option = true;
                let value = take_value(args, &mut index, &flag, inline)?;
                set_once(&mut flags.reply_to_name, value, &flag)?;
            }
            "--subject" => {
                saw_message_option = true;
                let value = take_value(args, &mut index, &flag, inline)?;
                set_once(&mut flags.subject, value, &flag)?;
            }
            "--text" => {
                saw_message_option = true;
                let value = take_value(args, &mut index, &flag, inline)?;
                set_body(
                    &mut flags.text,
                    Source::Inline(value),
                    "--text and --text-file",
                )?;
            }
            "--text-file" => {
                saw_message_option = true;
                let value = take_value(args, &mut index, &flag, inline)?;
                set_body(
                    &mut flags.text,
                    file_or_stdin(value),
                    "--text and --text-file",
                )?;
            }
            "--html" => {
                saw_message_option = true;
                let value = take_value(args, &mut index, &flag, inline)?;
                set_body(
                    &mut flags.html,
                    Source::Inline(value),
                    "--html and --html-file",
                )?;
            }
            "--html-file" => {
                saw_message_option = true;
                let value = take_value(args, &mut index, &flag, inline)?;
                set_body(
                    &mut flags.html,
                    file_or_stdin(value),
                    "--html and --html-file",
                )?;
            }
            "--attach" => {
                saw_message_option = true;
                flags
                    .attachments
                    .push(take_value(args, &mut index, &flag, inline)?);
            }
            "--inline" => {
                saw_message_option = true;
                flags
                    .inline_attachments
                    .push(take_value(args, &mut index, &flag, inline)?);
            }
            "--header" => {
                saw_message_option = true;
                let value = take_value(args, &mut index, &flag, inline)?;
                flags.headers.push(parse_header(&value)?);
            }
            "--template-id" => {
                saw_message_option = true;
                let value = take_value(args, &mut index, &flag, inline)?;
                let id: i64 = value.parse().map_err(|_| {
                    format!("--template-id must be an integer, got: {value}")
                })?;
                if id <= 0 {
                    return Err(format!(
                        "--template-id must be positive, got: {id}"
                    ));
                }
                set_once(&mut flags.template_id, id, &flag)?;
            }
            "--template-language" => {
                reject_value(&flag, &inline)?;
                saw_message_option = true;
                flags.template_language = true;
            }
            "--template-error-deliver" => {
                reject_value(&flag, &inline)?;
                saw_message_option = true;
                flags.template_error_deliver = true;
            }
            "--template-variables" => {
                saw_message_option = true;
                let value = take_value(args, &mut index, &flag, inline)?;
                set_once(
                    &mut flags.template_variables,
                    json_or_file(value),
                    &flag,
                )?;
            }
            "--json" => {
                let value = take_value(args, &mut index, &flag, inline)?;
                set_once(&mut json_input, json_or_file(value), &flag)?;
            }
            other => {
                if other.starts_with('-') {
                    return Err(format!(
                        "unknown option: {raw}\n\nFor more information, try --help."
                    ));
                }
                if positional.is_some() {
                    return Err(format!(
                        "unexpected positional argument: {raw}"
                    ));
                }
                positional = Some(json_or_file(raw.clone()));
            }
        }
        index += 1;
    }

    if positional.is_some() && json_input.is_some() {
        return Err("specify JSON input only once".to_string());
    }
    if let Some(input) = positional {
        json_input = Some(input);
    }

    if let Some(source) = json_input {
        if saw_message_option {
            return Err("--json input cannot be combined with message options"
                .to_string());
        }
        return Ok(CliAction::Send(CliInvocation {
            input: CliInput::Json(source),
            sandbox,
            dry_run,
            pretty,
        }));
    }

    if flags.from.is_none() {
        return Err("missing required option: --from".to_string());
    }
    if flags.to.is_empty() {
        return Err("missing required option: --to".to_string());
    }
    if flags.text.is_none()
        && flags.html.is_none()
        && flags.template_id.is_none()
    {
        return Err(
            "one of --text/--text-file, --html/--html-file, or --template-id is required"
                .to_string(),
        );
    }
    if flags.subject.is_none() && flags.template_id.is_none() {
        return Err(
            "missing required option: --subject (required unless --template-id is used)"
                .to_string(),
        );
    }

    Ok(CliAction::Send(CliInvocation {
        input: CliInput::Flags(Box::new(flags)),
        sandbox,
        dry_run,
        pretty,
    }))
}

fn take_value(
    args: &[String],
    index: &mut usize,
    flag: &str,
    inline: Option<String>,
) -> Result<String, String> {
    if let Some(value) = inline {
        return Ok(value);
    }
    *index += 1;
    args.get(*index)
        .cloned()
        .ok_or_else(|| format!("{flag} requires a value"))
}

fn reject_value(flag: &str, value: &Option<String>) -> Result<(), String> {
    if value.is_some() {
        return Err(format!("{flag} does not take a value"));
    }
    Ok(())
}

fn set_once<T>(
    slot: &mut Option<T>,
    value: T,
    flag: &str,
) -> Result<(), String> {
    if slot.is_some() {
        return Err(format!("{flag} may only be specified once"));
    }
    *slot = Some(value);
    Ok(())
}

fn set_body(
    slot: &mut Option<Source>,
    value: Source,
    pair: &str,
) -> Result<(), String> {
    if slot.is_some() {
        return Err(format!("only one of {pair} may be specified"));
    }
    *slot = Some(value);
    Ok(())
}

fn file_or_stdin(value: String) -> Source {
    if value == "-" {
        Source::Stdin
    } else {
        Source::File(value)
    }
}

fn json_or_file(value: String) -> Source {
    if value == "-" {
        Source::Stdin
    } else if value.trim_start().starts_with('{')
        || value.trim_start().starts_with('[')
    {
        Source::Inline(value)
    } else {
        Source::File(value)
    }
}

fn parse_header(raw: &str) -> Result<(String, String), String> {
    let (name, value) = raw
        .split_once(':')
        .ok_or_else(|| format!("--header expects NAME:VALUE, got: {raw}"))?;
    let name = name.trim();
    if name.is_empty() {
        return Err(format!("--header name must not be empty: {raw}"));
    }
    Ok((name.to_string(), value.trim().to_string()))
}

pub fn read_source(source: &Source) -> Result<String, String> {
    match source {
        Source::Inline(text) => Ok(text.clone()),
        Source::File(path) => std::fs::read_to_string(path)
            .map_err(|err| format!("failed to read {path}: {err}")),
        Source::Stdin => {
            let mut text = String::new();
            std::io::stdin()
                .read_to_string(&mut text)
                .map_err(|err| format!("failed to read stdin: {err}"))?;
            Ok(text)
        }
    }
}

pub fn parse_address(raw: &str, explicit_name: Option<String>) -> Address {
    let raw = raw.trim();
    let (email, inline_name) = match (raw.rfind('<'), raw.rfind('>')) {
        (Some(open), Some(close)) if close > open && close + 1 == raw.len() => {
            let email = raw[open + 1..close].trim().to_string();
            let name = raw[..open].trim().trim_matches('"').trim();
            let name = (!name.is_empty()).then(|| name.to_string());
            (email, name)
        }
        _ => (raw.to_string(), None),
    };
    let name = explicit_name
        .map(|name| name.trim().to_string())
        .filter(|name| !name.is_empty())
        .or(inline_name);
    Address { email, name }
}

pub fn guess_content_type(path: &str) -> &'static str {
    let extension = Path::new(path)
        .extension()
        .and_then(|extension| extension.to_str())
        .map(str::to_ascii_lowercase);
    match extension.as_deref() {
        Some("txt") => "text/plain",
        Some("html") | Some("htm") => "text/html",
        Some("css") => "text/css",
        Some("csv") => "text/csv",
        Some("md") => "text/markdown",
        Some("ics") => "text/calendar",
        Some("json") => "application/json",
        Some("xml") => "application/xml",
        Some("pdf") => "application/pdf",
        Some("zip") => "application/zip",
        Some("gz") => "application/gzip",
        Some("tar") => "application/x-tar",
        Some("png") => "image/png",
        Some("jpg") | Some("jpeg") => "image/jpeg",
        Some("gif") => "image/gif",
        Some("webp") => "image/webp",
        Some("svg") => "image/svg+xml",
        Some("ico") => "image/x-icon",
        _ => "application/octet-stream",
    }
}

fn file_basename(path: &str) -> String {
    Path::new(path)
        .file_name()
        .and_then(|name| name.to_str())
        .map(str::to_string)
        .unwrap_or_else(|| path.to_string())
}

pub fn attachment_from_bytes(path: &str, bytes: &[u8]) -> Attachment {
    Attachment {
        filename: file_basename(path),
        content_type: guess_content_type(path).to_string(),
        base64_content: base64::engine::general_purpose::STANDARD.encode(bytes),
    }
}

pub fn inlined_attachment_from_bytes(
    path: &str,
    bytes: &[u8],
) -> InlinedAttachment {
    let filename = file_basename(path);
    InlinedAttachment {
        content_id: filename.clone(),
        filename,
        content_type: guess_content_type(path).to_string(),
        base64_content: base64::engine::general_purpose::STANDARD.encode(bytes),
    }
}

fn attachment_from_file(path: &str) -> Result<Attachment, String> {
    let bytes = std::fs::read(path)
        .map_err(|err| format!("failed to read attachment {path}: {err}"))?;
    if bytes.is_empty() {
        return Err(format!("attachment {path} is empty"));
    }
    Ok(attachment_from_bytes(path, &bytes))
}

fn inlined_attachment_from_file(
    path: &str,
) -> Result<InlinedAttachment, String> {
    let bytes = std::fs::read(path).map_err(|err| {
        format!("failed to read inline attachment {path}: {err}")
    })?;
    if bytes.is_empty() {
        return Err(format!("inline attachment {path} is empty"));
    }
    Ok(inlined_attachment_from_bytes(path, &bytes))
}

pub fn resolve_flags_message(flags: &FlagsMessage) -> Result<Message, String> {
    let from_raw = flags
        .from
        .as_deref()
        .ok_or_else(|| "missing required option: --from".to_string())?;
    let from = parse_address(from_raw, flags.from_name.clone());

    let to: Vec<Address> = flags
        .to
        .iter()
        .map(|raw| parse_address(raw, None))
        .collect();
    if to.is_empty() {
        return Err("missing required option: --to".to_string());
    }
    let cc = flags
        .cc
        .iter()
        .map(|raw| parse_address(raw, None))
        .collect();
    let bcc = flags
        .bcc
        .iter()
        .map(|raw| parse_address(raw, None))
        .collect();
    let reply_to = match (&flags.reply_to, &flags.reply_to_name) {
        (Some(raw), name) => Some(parse_address(raw, name.clone())),
        (None, Some(_)) => {
            return Err("--reply-to-name requires --reply-to".to_string());
        }
        (None, None) => None,
    };

    let text_part = flags.text.as_ref().map(read_source).transpose()?;
    let html_part = flags.html.as_ref().map(read_source).transpose()?;
    let template_variables_json = flags
        .template_variables
        .as_ref()
        .map(read_source)
        .transpose()?;

    let attachments = flags
        .attachments
        .iter()
        .map(|path| attachment_from_file(path))
        .collect::<Result<Vec<_>, _>>()?;
    let inlined_attachments = flags
        .inline_attachments
        .iter()
        .map(|path| inlined_attachment_from_file(path))
        .collect::<Result<Vec<_>, _>>()?;

    Ok(Message {
        from,
        to,
        cc,
        bcc,
        reply_to,
        subject: flags.subject.clone(),
        text_part,
        html_part,
        attachments,
        inlined_attachments,
        headers: flags.headers.clone(),
        template_id: flags.template_id,
        template_language: flags.template_language,
        template_error_deliver: flags.template_error_deliver,
        template_variables_json,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| item.to_string()).collect()
    }

    #[test]
    fn parses_basic_flags() {
        let action = parse_args(&args(&[
            "--from",
            "Bot <bot@example.com>",
            "--to",
            "user@example.com",
            "--to",
            "other@example.com",
            "--subject",
            "Hello",
            "--text",
            "Hi there",
            "--html",
            "<p>Hi</p>",
            "--sandbox",
            "--pretty",
        ]))
        .unwrap();
        let CliAction::Send(invocation) = action else {
            panic!("expected send action");
        };
        assert!(invocation.sandbox);
        assert!(invocation.pretty);
        assert!(!invocation.dry_run);
        let CliInput::Flags(flags) = invocation.input else {
            panic!("expected flags input");
        };
        assert_eq!(flags.from.as_deref(), Some("Bot <bot@example.com>"));
        assert_eq!(flags.to, vec!["user@example.com", "other@example.com"]);
        assert_eq!(flags.subject.as_deref(), Some("Hello"));
        assert_eq!(flags.text, Some(Source::Inline("Hi there".to_string())));
        assert_eq!(flags.html, Some(Source::Inline("<p>Hi</p>".to_string())));
    }

    #[test]
    fn parses_json_and_positional_inputs() {
        let action =
            parse_args(&args(&["--json", r#"{"Messages":[]}"#])).unwrap();
        let CliAction::Send(invocation) = action else {
            panic!("expected send action");
        };
        assert_eq!(
            invocation.input,
            CliInput::Json(Source::Inline(r#"{"Messages":[]}"#.to_string()))
        );

        let action = parse_args(&args(&["payload.json"])).unwrap();
        let CliAction::Send(invocation) = action else {
            panic!("expected send action");
        };
        assert_eq!(
            invocation.input,
            CliInput::Json(Source::File("payload.json".to_string()))
        );

        let action = parse_args(&args(&["--json", "-"])).unwrap();
        let CliAction::Send(invocation) = action else {
            panic!("expected send action");
        };
        assert_eq!(invocation.input, CliInput::Json(Source::Stdin));
    }

    #[test]
    fn accepts_equals_values_and_template_options() {
        let action = parse_args(&args(&[
            "--from=bot@example.com",
            "--to=user@example.com",
            "--template-id=42",
            "--template-language",
            "--template-error-deliver",
            r#"--template-variables={"day":"Monday"}"#,
        ]))
        .unwrap();
        let CliAction::Send(invocation) = action else {
            panic!("expected send action");
        };
        let CliInput::Flags(flags) = invocation.input else {
            panic!("expected flags input");
        };
        assert_eq!(flags.template_id, Some(42));
        assert!(flags.template_language);
        assert!(flags.template_error_deliver);
        assert_eq!(
            flags.template_variables,
            Some(Source::Inline(r#"{"day":"Monday"}"#.to_string()))
        );
    }

    #[test]
    fn rejects_conflicting_and_missing_options() {
        assert!(
            parse_args(&args(&["--json", "{}", "--to", "user@example.com"]))
                .is_err()
        );
        assert!(
            parse_args(&args(&[
                "--from",
                "a@example.com",
                "--to",
                "b@example.com",
                "--subject",
                "Hi",
                "--text",
                "a",
                "--text-file",
                "a.txt"
            ]))
            .is_err()
        );
        assert!(
            parse_args(&args(&[
                "--from",
                "a@example.com",
                "--subject",
                "Hi",
                "--text",
                "a"
            ]))
            .is_err()
        );
        assert!(
            parse_args(&args(&[
                "--from",
                "a@example.com",
                "--to",
                "b@example.com",
                "--text",
                "a"
            ]))
            .is_err()
        );
        assert!(
            parse_args(&args(&[
                "--from",
                "a@example.com",
                "--to",
                "b@example.com",
                "--subject",
                "Hi"
            ]))
            .is_err()
        );
        assert!(
            parse_args(&args(&[
                "--from",
                "a@example.com",
                "--from",
                "c@example.com",
                "--to",
                "b@example.com",
                "--subject",
                "Hi",
                "--text",
                "a"
            ]))
            .is_err()
        );
        assert!(parse_args(&args(&["--unknown"])).is_err());
    }

    #[test]
    fn parses_help_and_version() {
        assert_eq!(parse_args(&args(&["--help"])).unwrap(), CliAction::Help);
        assert_eq!(parse_args(&args(&["-V"])).unwrap(), CliAction::Version);
    }

    #[test]
    fn parses_addresses() {
        assert_eq!(
            parse_address("user@example.com", None),
            Address {
                email: "user@example.com".to_string(),
                name: None,
            }
        );
        assert_eq!(
            parse_address("Alice <alice@example.com>", None),
            Address {
                email: "alice@example.com".to_string(),
                name: Some("Alice".to_string()),
            }
        );
        assert_eq!(
            parse_address("\"Alice B\" <alice@example.com>", None),
            Address {
                email: "alice@example.com".to_string(),
                name: Some("Alice B".to_string()),
            }
        );
        assert_eq!(
            parse_address(
                "Alice <alice@example.com>",
                Some("Override".to_string())
            ),
            Address {
                email: "alice@example.com".to_string(),
                name: Some("Override".to_string()),
            }
        );
    }

    #[test]
    fn parses_headers() {
        assert_eq!(
            parse_header("X-Test: a:b").unwrap(),
            ("X-Test".to_string(), "a:b".to_string())
        );
        assert!(parse_header("missing-colon").is_err());
        assert!(parse_header(":value").is_err());
    }

    #[test]
    fn guesses_content_types() {
        assert_eq!(guess_content_type("report.pdf"), "application/pdf");
        assert_eq!(guess_content_type("LOGO.PNG"), "image/png");
        assert_eq!(guess_content_type("notes.txt"), "text/plain");
        assert_eq!(
            guess_content_type("archive.bin"),
            "application/octet-stream"
        );
    }

    #[test]
    fn builds_attachments_from_bytes() {
        let attachment = attachment_from_bytes("dir/logo.png", b"abc");
        assert_eq!(attachment.filename, "logo.png");
        assert_eq!(attachment.content_type, "image/png");
        assert_eq!(attachment.base64_content, "YWJj");

        let inline = inlined_attachment_from_bytes("dir/logo.png", b"abc");
        assert_eq!(inline.filename, "logo.png");
        assert_eq!(inline.content_id, "logo.png");
        assert_eq!(inline.content_type, "image/png");
        assert_eq!(inline.base64_content, "YWJj");
    }

    #[test]
    fn resolves_flags_into_message() {
        let flags = FlagsMessage {
            from: Some("Bot <bot@example.com>".to_string()),
            from_name: None,
            to: vec!["User <user@example.com>".to_string()],
            cc: vec!["cc@example.com".to_string()],
            bcc: vec![],
            reply_to: Some("reply@example.com".to_string()),
            reply_to_name: Some("Reply".to_string()),
            subject: Some("Hi".to_string()),
            text: Some(Source::Inline("Hello".to_string())),
            html: Some(Source::Inline("<p>Hello</p>".to_string())),
            attachments: vec![],
            inline_attachments: vec![],
            headers: vec![("X-Test".to_string(), "yes".to_string())],
            template_id: None,
            template_language: false,
            template_error_deliver: false,
            template_variables: None,
        };
        let message = resolve_flags_message(&flags).unwrap();
        assert_eq!(message.from.email, "bot@example.com");
        assert_eq!(message.from.name.as_deref(), Some("Bot"));
        assert_eq!(message.to[0].email, "user@example.com");
        assert_eq!(message.to[0].name.as_deref(), Some("User"));
        assert_eq!(message.reply_to.unwrap().name.as_deref(), Some("Reply"));
        assert_eq!(message.text_part.as_deref(), Some("Hello"));
        assert_eq!(message.html_part.as_deref(), Some("<p>Hello</p>"));
        assert_eq!(
            message.headers,
            vec![("X-Test".to_string(), "yes".to_string())]
        );
    }
}
