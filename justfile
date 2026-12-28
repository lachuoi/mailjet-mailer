set positional-arguments

# Default task
default: help

# Show available tasks
help:
    @just --list

# Check the project for errors (wasm + host)
check:
    cargo check --lib
    cargo check --lib --target x86_64-unknown-linux-gnu

# Build the WebAssembly component (debug)
build:
    cargo build --lib

# Build the WebAssembly component (release)
build-release:
    cargo build --lib --release

# Build the release component and copy it to dist/
package: build-release
    @mkdir -p dist
    @cp target/wasm32-wasip3/release/mailjet_mailer.wasm dist/mailjet-mailer.wasm

# Run host-side unit tests (no wasm runtime needed)
test:
    cargo test --lib --target x86_64-unknown-linux-gnu

# Lint and format check
lint:
    cargo fmt -- --check
    cargo clippy --target wasm32-wasip3 -- -D warnings
    cargo clippy --target x86_64-unknown-linux-gnu --all-targets -- -D warnings

# Run all checks and build the release component
ci: check lint test build-release

# Clean build artifacts
clean:
    cargo clean

# wasmtime flags for WASI p3 + outbound HTTPS + env + current-directory file access
wt := "-S p3 -S http -S cli-exit-with-code=y -S inherit-network=y -S allow-ip-name-lookup=y -S inherit-env=y --dir=."

# Run the debug component as a CLI. Pass tool arguments after `--`:
#   just run -- --from bot@example.com --to user@example.com --subject Hi --text Hello
run *args: build
    @set -a; \
      [ -f .env ] && . ./.env; \
      set +a; \
      wasmtime run {{wt}} target/wasm32-wasip3/debug/mailjet_mailer.wasm "$@"

# Run the release component as a CLI
run-release *args: build-release
    @set -a; \
      [ -f .env ] && . ./.env; \
      set +a; \
      wasmtime run {{wt}} target/wasm32-wasip3/release/mailjet_mailer.wasm "$@"

# Tag and push a release; GitHub Actions builds and uploads the wasm files.
# Usage: just release 0.1.0
release version:
    #!/usr/bin/env bash
    set -euo pipefail

    raw={{ quote(version) }}
    version="${raw#v}"
    if [[ ! "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+([.-][0-9A-Za-z.-]+)?$ ]]; then
      echo "error: expected a version like 0.1.0, got: ${raw}" >&2
      exit 1
    fi
    tag="v${version}"

    if [[ -n "$(git status --porcelain)" ]]; then
      echo "error: working tree is dirty; commit changes first" >&2
      exit 1
    fi

    if git rev-parse -q --verify "refs/tags/${tag}" >/dev/null; then
      echo "error: tag ${tag} already exists" >&2
      exit 1
    fi

    git tag -a "$tag" -m "$tag"
    git push origin "$tag"
    echo "Pushed ${tag}. GitHub Actions will publish the release:"
    echo "  https://github.com/lachuoi/mailjet-mailer/releases/tag/${tag}"
