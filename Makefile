SHELL := /bin/bash
ROOT := $(CURDIR)
COYOTE ?= $(HOME)/coyote-apple/target/release/coyote-apple

.PHONY: all build run run-toggle run-deep run-rust-deep prove prove-toggle prove-deep prove-rust-deep test verify verify-toggle verify-deep verify-rust-deep export-blind-review clean

all: prove

build:
	mkdir -p build artifacts/logs
	rustc -O --edition 2021 tools/fisher_experiment.rs -o build/fisher_experiment

run: build
	COYOTE="$(COYOTE)" ./build/fisher_experiment \
		--out artifacts/fisher_bijection_vs_degeneracy \
		--toggle-out artifacts/per_layer_toggle_check \
		--deep-out artifacts/deep_extension_check \
		--coyote "$(COYOTE)" \
		--c11-checker "$(ROOT)/tools/verify_proof_c11"

run-toggle: build
	COYOTE="$(COYOTE)" ./build/fisher_experiment --toggle-only \
		--toggle-out artifacts/per_layer_toggle_check \
		--coyote "$(COYOTE)" \
		--c11-checker "$(ROOT)/tools/verify_proof_c11"

run-deep: build
	COYOTE="$(COYOTE)" ./build/fisher_experiment --deep-extension-only \
		--deep-out artifacts/deep_extension_check \
		--coyote "$(COYOTE)" \
		--c11-checker "$(ROOT)/tools/verify_proof_c11"

run-rust-deep: build
	./build/fisher_experiment --rust-deep-extension-only \
		--rust-deep-out artifacts/deep_extension_check_rust

prove: build
	COYOTE="$(COYOTE)" bash tests/prove_fisher_bijection.sh
	COYOTE="$(COYOTE)" bash tests/prove_per_layer_toggle_check.sh
	COYOTE="$(COYOTE)" bash tests/prove_deep_extension_check.sh
	bash tests/prove_rust_deep_extension_check.sh

prove-toggle: build
	COYOTE="$(COYOTE)" bash tests/prove_per_layer_toggle_check.sh

prove-deep: build
	COYOTE="$(COYOTE)" bash tests/prove_deep_extension_check.sh

prove-rust-deep: build
	bash tests/prove_rust_deep_extension_check.sh

test: prove

verify: build
	./build/fisher_experiment --verify-artifacts artifacts/fisher_bijection_vs_degeneracy
	./build/fisher_experiment --verify-toggle-artifacts artifacts/per_layer_toggle_check
	./build/fisher_experiment --verify-deep-extension-artifacts artifacts/deep_extension_check --c11-checker "$(ROOT)/tools/verify_proof_c11"
	./build/fisher_experiment --verify-rust-deep-extension-artifacts artifacts/deep_extension_check_rust

verify-toggle: build
	./build/fisher_experiment --verify-toggle-artifacts artifacts/per_layer_toggle_check

verify-deep: build
	./build/fisher_experiment --verify-deep-extension-artifacts artifacts/deep_extension_check --c11-checker "$(ROOT)/tools/verify_proof_c11"

verify-rust-deep: build
	./build/fisher_experiment --verify-rust-deep-extension-artifacts artifacts/deep_extension_check_rust

export-blind-review: build
	./build/fisher_experiment --export-blind-review artifacts/blind_review

clean:
	rm -rf build artifacts/fisher_bijection_vs_degeneracy artifacts/per_layer_toggle_check artifacts/deep_extension_check artifacts/deep_extension_check_rust artifacts/logs
