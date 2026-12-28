// Copyright 2026 Seungjin Kim
//
// Licensed under the Apache License, Version 2.0 <LICENSE-APACHE or
// http://www.apache.org/licenses/LICENSE-2.0> or the MIT license
// <LICENSE-MIT or http://opensource.org/licenses/MIT>, at your
// option. This file may not be copied, modified, or distributed
// except according to those terms.

use crate::cli::{CliAction, parse_args};
use crate::mailjet;

wit_bindgen::generate!({
    world: "mailjet-mailer",
    path: "wit",
    generate_all,
});

use exports::lachuoi::mailjet_mailer::mailer;

struct Component;

fn from_wit_address(address: mailer::Address) -> mailjet::Address {
    mailjet::Address {
        email: address.email,
        name: address.name,
    }
}

fn from_wit_attachment(attachment: mailer::Attachment) -> mailjet::Attachment {
    mailjet::Attachment {
        filename: attachment.filename,
        content_type: attachment.content_type,
        base64_content: attachment.base64_content,
    }
}

fn from_wit_inlined_attachment(
    attachment: mailer::InlinedAttachment,
) -> mailjet::InlinedAttachment {
    mailjet::InlinedAttachment {
        filename: attachment.filename,
        content_type: attachment.content_type,
        content_id: attachment.content_id,
        base64_content: attachment.base64_content,
    }
}

fn from_wit_message(message: mailer::Message) -> mailjet::Message {
    mailjet::Message {
        from: from_wit_address(message.from),
        to: message.to.into_iter().map(from_wit_address).collect(),
        cc: message.cc.into_iter().map(from_wit_address).collect(),
        bcc: message.bcc.into_iter().map(from_wit_address).collect(),
        reply_to: message.reply_to.map(from_wit_address),
        subject: message.subject,
        text_part: message.text_part,
        html_part: message.html_part,
        attachments: message
            .attachments
            .into_iter()
            .map(from_wit_attachment)
            .collect(),
        inlined_attachments: message
            .inlined_attachments
            .into_iter()
            .map(from_wit_inlined_attachment)
            .collect(),
        headers: message.headers,
        template_id: message.template_id,
        template_language: message.template_language,
        template_error_deliver: message.template_error_deliver,
        template_variables_json: message.template_variables_json,
    }
}

fn to_wit_recipient(
    result: mailjet::RecipientResult,
) -> mailer::RecipientResult {
    mailer::RecipientResult {
        email: result.email,
        message_uuid: result.message_uuid,
        message_id: result.message_id,
        message_href: result.message_href,
    }
}

fn to_wit_api_error(error: mailjet::ApiError) -> mailer::ApiError {
    mailer::ApiError {
        error_identifier: error.error_identifier,
        error_code: error.error_code,
        status_code: error.status_code,
        error_message: error.error_message,
        error_related_to: error.error_related_to,
    }
}

fn to_wit_message_result(
    result: mailjet::MessageResult,
) -> mailer::MessageResult {
    mailer::MessageResult {
        status: result.status,
        to: result.to.into_iter().map(to_wit_recipient).collect(),
        cc: result.cc.into_iter().map(to_wit_recipient).collect(),
        bcc: result.bcc.into_iter().map(to_wit_recipient).collect(),
        errors: result.errors.into_iter().map(to_wit_api_error).collect(),
    }
}

fn to_wit_error(error: mailjet::Error) -> mailer::Error {
    match error {
        mailjet::Error::Config(message) => mailer::Error::Config(message),
        mailjet::Error::InvalidInput(message) => {
            mailer::Error::InvalidInput(message)
        }
        mailjet::Error::Network(message) => mailer::Error::Network(message),
        mailjet::Error::Api { status, body } => {
            mailer::Error::Api(mailer::ApiFailure { status, body })
        }
        mailjet::Error::Response(message) => mailer::Error::Response(message),
    }
}

async fn send_impl(
    messages: Vec<mailer::Message>,
    options: Option<mailer::SendOptions>,
) -> Result<Vec<mailer::MessageResult>, mailer::Error> {
    let messages: Vec<mailjet::Message> =
        messages.into_iter().map(from_wit_message).collect();
    let options = options
        .map(|options| mailjet::SendOptions {
            sandbox: options.sandbox,
        })
        .unwrap_or_default();
    let results = crate::send::messages(&messages, &options)
        .await
        .map_err(to_wit_error)?;
    Ok(results.into_iter().map(to_wit_message_result).collect())
}

impl mailer::Guest for Component {
    async fn send(
        messages: Vec<mailer::Message>,
        options: Option<mailer::SendOptions>,
    ) -> Result<Vec<mailer::MessageResult>, mailer::Error> {
        send_impl(messages, options).await
    }

    async fn send_one(
        message: mailer::Message,
        options: Option<mailer::SendOptions>,
    ) -> Result<mailer::MessageResult, mailer::Error> {
        let mut results = send_impl(vec![message], options).await?;
        results.pop().ok_or_else(|| {
            mailer::Error::Response(
                "Mailjet returned no message result".to_string(),
            )
        })
    }
}

impl exports::wasi::cli::run::Guest for Component {
    async fn run() -> Result<(), ()> {
        run_cli().await
    }
}

export!(Component);

async fn run_cli() -> Result<(), ()> {
    let mut args: Vec<String> = std::env::args().collect();
    if !args.is_empty() {
        args.remove(0);
    }
    if args.first().map(String::as_str) == Some("--") {
        args.remove(0);
    }
    if args.is_empty() {
        eprint!("{}", crate::cli::HELP);
        return Err(());
    }

    let action = match parse_args(&args) {
        Ok(action) => action,
        Err(message) => {
            eprintln!("mailjet-mailer: {message}");
            return Err(());
        }
    };

    match action {
        CliAction::Help => {
            print!("{}", crate::cli::HELP);
            Ok(())
        }
        CliAction::Version => {
            println!("mailjet-mailer {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        CliAction::Send(invocation) => {
            let pretty = invocation.pretty;
            let dry_run = invocation.dry_run;
            let prepared = match crate::resolve_invocation(
                &invocation,
                mailjet::sandbox_from_env(),
            ) {
                Ok(prepared) => prepared,
                Err(message) => {
                    eprintln!("mailjet-mailer: {message}");
                    return Err(());
                }
            };

            if dry_run {
                match serde_json::to_string_pretty(&prepared.payload) {
                    Ok(text) => {
                        println!("{text}");
                        Ok(())
                    }
                    Err(err) => {
                        eprintln!(
                            "mailjet-mailer: failed to encode JSON: {err}"
                        );
                        Err(())
                    }
                }
            } else {
                match crate::send::payload(&prepared.payload).await {
                    Ok(results) => {
                        let failed = results.iter().any(|result| {
                            !result.status.eq_ignore_ascii_case("success")
                        });
                        let output =
                            serde_json::json!({ "messages": &results });
                        let encoded = if pretty {
                            serde_json::to_string_pretty(&output)
                        } else {
                            serde_json::to_string(&output)
                        };
                        match encoded {
                            Ok(text) => println!("{text}"),
                            Err(err) => {
                                eprintln!(
                                    "mailjet-mailer: failed to encode JSON: {err}"
                                );
                                return Err(());
                            }
                        }
                        if failed {
                            eprintln!(
                                "mailjet-mailer: one or more messages failed"
                            );
                            Err(())
                        } else {
                            Ok(())
                        }
                    }
                    Err(err) => {
                        eprintln!("mailjet-mailer: {err}");
                        Err(())
                    }
                }
            }
        }
    }
}
