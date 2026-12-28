SHELL := /bin/bash
ROOT := $(CURDIR)
COYOTE ?= $(HOME)/coyote-apple/target/release/coyote-apple

.PHONY: all build run run-toggle prove prove-toggle test verify verify-toggle clean

all: prove

build:
	mkdir -p build artifacts/logs
	rustc -O --edition 2021 tools/fisher_experiment.rs -o build/fisher_experiment

run: build
	COYOTE="$(COYOTE)" ./build/fisher_experiment \
		--out artifacts/fisher_bijection_vs_degeneracy \
		--toggle-out artifacts/per_layer_toggle_check \
		--coyote "$(COYOTE)" \
		--c11-checker "$(ROOT)/tools/verify_proof_c11"

run-toggle: build
	COYOTE="$(COYOTE)" ./build/fisher_experiment --toggle-only \
		--toggle-out artifacts/per_layer_toggle_check \
		--coyote "$(COYOTE)" \
		--c11-checker "$(ROOT)/tools/verify_proof_c11"

prove: build
	COYOTE="$(COYOTE)" bash tests/prove_fisher_bijection.sh
	COYOTE="$(COYOTE)" bash tests/prove_per_layer_toggle_check.sh

prove-toggle: build
	COYOTE="$(COYOTE)" bash tests/prove_per_layer_toggle_check.sh

test: prove

verify: build
	./build/fisher_experiment --verify-artifacts artifacts/fisher_bijection_vs_degeneracy
	./build/fisher_experiment --verify-toggle-artifacts artifacts/per_layer_toggle_check

verify-toggle: build
	./build/fisher_experiment --verify-toggle-artifacts artifacts/per_layer_toggle_check

clean:
	rm -rf build artifacts/fisher_bijection_vs_degeneracy artifacts/per_layer_toggle_check artifacts/logs
