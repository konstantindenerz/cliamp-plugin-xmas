.PHONY: build test check install

build:
	cliamp plugins build .

test:
	cargo fmt --check
	cargo clippy --locked --all-targets -- -D warnings
	cargo test --locked

check: test build
	cliamp plugins check xmas.wasm
	cliamp plugins test xmas.wasm

install: check
	cliamp plugins install ./xmas.wasm
