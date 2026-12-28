# Mailjet Mailer

A WASI Preview 3 (`wasm32-wasip3`) component and standalone CLI for sending
email through the [Mailjet Send API v3.1](https://dev.mailjet.com/docs/email-api).
It is built for the La Chuoi runtime and any WASI p3 host, and can be used in
two ways:

- **Reusable component**: exports
  `lachuoi:mailjet-mailer/mailer@0.1.0` (`send` and `send-one`) so other p3
  components can import it and be linked with `wac plug`.
- **Standalone CLI**: exports `wasi:cli/run` so it can be run directly with
  Wasmtime (`wasmtime run ... mailjet-mailer.wasm -- ...`).

## Features

- Mailjet Send API v3.1: `From`, `To`, `Cc`, `Bcc`, `ReplyTo`, `Subject`,
  `TextPart`, `HTMLPart`, attachments, inline attachments, custom headers and
  templates (`TemplateID`, `TemplateLanguage`, `TemplateErrorDeliver`,
  `Variables`).
- `SandboxMode` support for validation without delivery, via `--sandbox`,
  `MAILJET_SANDBOX`, or the component's `send-options`.
- Credentials are read from the environment at runtime and are never logged.
- `--dry-run` prints the exact Mailjet request JSON without requiring
  credentials or network access.
- `--json` accepts a single Mailjet message object, an array of messages, or a
  full payload object with a `Messages` array (from an argument, a file, or
  stdin), preserving any additional Mailjet fields.
- Dual-licensed under MIT and Apache-2.0.

## Prerequisites

- [Rust](https://www.rust-lang.org/tools/install) with the `wasm32-wasip3`
  target. `rust-toolchain.toml` pins the nightly toolchain and targets, so
  `rustup` installs them automatically on the first Cargo command.
- [Wasmtime](https://wasmtime.dev/) 52 or newer (`-S p3` required).
- [just](https://github.com/casey/just) (optional, for the task recipes).
- `wac` (`cargo install wac-cli`) only when composing this component into
  another p3 component.

## Configuration

Configuration comes from environment variables. Copy `sample.env` to `.env`
for local runs, or export the variables from the host/runtime.

| Variable | Required | Description |
| --- | --- | --- |
| `MAILJET_API_KEY` | **Yes** (unless `--dry-run`) | Mailjet API key. Falls back to `MJ_APIKEY_PUBLIC`. |
| `MAILJET_SECRET_KEY` | **Yes** (unless `--dry-run`) | Mailjet API secret. Falls back to `MJ_APIKEY_PRIVATE`. |
| `MAILJET_API_URL` | No | Override the Send API endpoint. Default: `https://api.mailjet.com/v3.1/send`. |
| `MAILJET_SANDBOX` | No | Set to `1`, `true`, `yes`, or `on` to enable Mailjet `SandboxMode` by default. |

The API key and secret are sent as HTTP Basic auth to Mailjet and are never
written to stdout, stderr, or logs.

## Standalone CLI

Build and run the component with `wasmtime`:

```bash
just build
wasmtime run \
  -S p3 -S http \
  -S cli-exit-with-code=y \
  -S inherit-network=y -S allow-ip-name-lookup=y \
  -S inherit-env=y --dir=. \
  target/wasm32-wasip3/debug/mailjet_mailer.wasm \
  --from "Bot <bot@example.com>" \
  --to "User <user@example.com>" \
  --subject "Hello" \
  --text "Hello from Mailjet!"
```

Or let `just` build and source `.env`:

```bash
just run -- --from "Bot <bot@example.com>" --to user@example.com \
  --subject "Hello" --text "Hello from Mailjet!"
```

`--dir=.` grants the component access to the current directory so `--attach`,
`--inline`, `--text-file`, `--html-file`, and `--json` can read local files.
To read files from another directory, add another `--dir <path>` to the
Wasmtime command. Passing arguments without `--dir` is fine when no local
files are needed.

### Examples

Send HTML with a plain-text fallback and attachments:

```bash
just run -- \
  --from "Reports <reports@example.com>" \
  --to user@example.com \
  --cc audit@example.com \
  --reply-to support@example.com \
  --subject "Monthly report" \
  --text "See the attached report." \
  --html-file report.html \
  --attach report.pdf \
  --header "X-Campaign: monthly-report"
```

Validate without delivering mail:

```bash
just run -- --from bot@example.com --to user@example.com \
  --subject "Test" --text "Body" --sandbox
```

Inspect the request payload without credentials or network access:

```bash
just run -- --from bot@example.com --to user@example.com \
  --subject "Test" --text "Body" --dry-run
```

Send a Mailjet JSON payload from a file, an array of messages, or stdin:

```bash
just run -- --json payload.json --pretty
cat message.json | just run -- --json - --sandbox --pretty
```

Use a Mailjet template with variables:

```bash
just run -- --from bot@example.com --to user@example.com \
  --template-id 123456 \
  --template-language \
  --template-error-deliver \
  --template-variables '{"day":"Monday"}'
```

Inline attachments use the file's basename as `ContentID`, so reference it as
`cid:<basename>` in the HTML body:

```bash
just run -- --from bot@example.com --to user@example.com \
  --subject "Logo" --html '<img src="cid:logo.png">' \
  --inline logo.png
```

### CLI behavior

- `--help` prints the full option list; `--version` prints the version.
- Successful sends print a JSON object to stdout:

  ```json
  {
    "messages": [
      {
        "status": "success",
        "to": [
          {
            "email": "user@example.com",
            "message_uuid": "...",
            "message_id": 456,
            "message_href": "https://api.mailjet.com/v3/message/456"
          }
        ],
        "cc": [],
        "bcc": [],
        "errors": []
      }
    ]
  }
  ```

  Add `--pretty` to pretty-print it.
- Mailjet can return HTTP 200 with per-message validation errors. Those are
  included in the output as `"status": "error"` plus `errors`; the CLI then
  exits with status 1. Non-2xx HTTP responses and configuration/network errors
  are printed to stderr and also exit with status 1.
- MIME types for `--attach` and `--inline` are inferred from the file
  extension (`.txt`, `.html`, `.csv`, `.json`, `.xml`, `.pdf`, `.zip`, `.png`,
  `.jpg`, `.jpeg`, `.gif`, `.webp`, `.svg`, etc.); unknown extensions use
  `application/octet-stream`.
- `"Name <email>"` is accepted anywhere an address is expected. Addresses like
  `--to user@example.com` work too.

## Reusable component

The component exports `lachuoi:mailjet-mailer/mailer@0.1.0`. The reusable
interface lives in [`wit/mailer.wit`](wit/mailer.wit), and this component's
full world lives in [`wit/world.wit`](wit/world.wit). Another component can
import it like this:

```wit
package example:my-bot@0.1.0;

world my-bot {
    include wasi:cli/command@0.3.2;
    import lachuoi:mailjet-mailer/mailer@0.1.0;
    export wasi:cli/run@0.3.2;
}
```

Copy `wit/mailer.wit` into the consumer's `wit/deps/mailjet-mailer.wit`, then
compose the WASM artifacts with `wac`:

```bash
wac plug target/wasm32-wasip3/debug/my_bot.wasm \
  --plug /path/to/mailjet_mailer.wasm \
  -o dist/my-bot.wasm
```

At runtime the composed component reads the Mailjet credentials from the
host environment (so `-S inherit-env=y` is required). Calling `send`/`send-one`
is a direct in-process call—no subprocess or extra HTTP hop. Mailjet's
bulk-send semantics are preserved: `send` returns one `message-result` per
message, and a message can have `status: "error"` with `errors` even when the
HTTP request itself succeeded.

### WIT interface summary

- `send(messages: list<message>, options: option<send-options>) -> result<list<message-result>, error>`
- `send-one(message: message, options: option<send-options>) -> result<message-result, error>`
- Each `message` supports `from`, `to`, `cc`, `bcc`, `reply-to`, `subject`,
  `text-part`, `html-part`, `attachments`, `inlined-attachments`, `headers`,
  `template-id`, `template-language`, `template-error-deliver`, and
  `template-variables-json`.
- `error` reports `config`, `invalid-input`, `network`, `api(api-failure)`, and
  `response` failures.

## Development

```bash
just check        # cargo check for wasm32-wasip3 and the host
just test         # Host-side unit tests (no wasm runtime needed)
just lint         # cargo fmt --check + clippy for wasm and host
just build        # Debug component
just build-release
just package      # Release component copied to dist/mailjet-mailer.wasm
just run -- ...   # Build and run the debug component with wasmtime
just run-release -- ...
just release 0.1.0  # Tag and push; GitHub Actions publishes the release
just clean
```

The GitHub Actions build workflow runs `just test`, `just lint`, and
`just build-release`. Pushing a `v*` tag triggers the release workflow, which
builds `dist/mailjet-mailer.wasm` and publishes it with a checksum file.

## Links

- [GitHub repository](https://github.com/lachuoi/mailjet-mailer)
- [Mailjet Email API documentation](https://dev.mailjet.com/docs/email-api)

## License

This project is dual-licensed under the MIT License and the Apache License
(Version 2.0).

- See [LICENSE-MIT](LICENSE-MIT) for details.
- See [LICENSE-APACHE](LICENSE-APACHE) for details.
