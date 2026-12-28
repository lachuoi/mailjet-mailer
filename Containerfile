# Stage 1: build the WASI p3 component.
FROM rust:latest AS builder

# WASI preview 3 is nightly-only; `rust-toolchain.toml` pins the channel and
# targets, and rustup installs them on first use.
RUN rustup toolchain install nightly-2026-12-06 \
    --profile minimal \
    --component rustfmt \
    --target wasm32-wasip3 --target x86_64-unknown-linux-gnu

RUN cargo install just --locked

WORKDIR /usr/src/app
COPY . .

RUN just package

# Stage 2: run the component on wasmtime.
FROM alpine:edge

RUN apk add --no-cache wasmtime ca-certificates

COPY --from=builder /usr/src/app/dist/mailjet-mailer.wasm /mailjet-mailer.wasm

ENTRYPOINT ["wasmtime", "run", \
    "-S", "p3", "-S", "http", \
    "-S", "cli-exit-with-code=y", \
    "-S", "inherit-network=y", "-S", "allow-ip-name-lookup=y", \
    "-S", "inherit-env=y", \
    "/mailjet-mailer.wasm"]
