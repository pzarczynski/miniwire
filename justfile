set shell := ["bash", "-euo", "pipefail", "-c"]

default:
    @just --list

fmt:
    cargo +nightly fmt --all

fmt-check:
    cargo +nightly fmt --all -- --check

clippy:
    cargo clippy --all-targets --no-default-features -- -D warnings
    cargo clippy --all-targets --all-features -- -D warnings

test *args:
    cargo test --no-default-features {{ args }}
    cargo test --all-features {{ args }}

test-matrix *args:
    for f in "" "crc" "postcard" "zerocopy" "crc,postcard" "crc,zerocopy" "postcard,zerocopy" "crc,postcard,zerocopy"; do \
        cargo test --no-default-features --features "$f" {{ args }}; \
    done

examples:
    cargo run --example basic
    cargo run --example custom_stages
    cargo run --example telemetry --features crc,postcard
    cargo run --example routing_and_relay --all-features

doc *args:
    RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --no-default-features
    RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --all-features {{ args }}

docsrs *args:
    RUSTDOCFLAGS="--cfg docsrs -D warnings" cargo +nightly doc --no-deps --all-features {{ args }}

no-std:
    cargo check --target thumbv7em-none-eabihf --lib --no-default-features
    cargo check --target thumbv7em-none-eabihf --lib --all-features

package *args:
    cargo package {{ args }}
    cargo package --all-features {{ args }}

check: clippy test examples doc

ci: fmt-check clippy test-matrix examples doc docsrs no-std package
