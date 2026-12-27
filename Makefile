SHELL := /bin/bash
ROOT := $(CURDIR)
COYOTE ?= $(HOME)/coyote-apple/target/release/coyote-apple

.PHONY: all build run prove test verify clean

all: prove

build:
	mkdir -p build artifacts/logs
	rustc -O --edition 2021 tools/fisher_experiment.rs -o build/fisher_experiment

run: build
	COYOTE="$(COYOTE)" ./build/fisher_experiment \
		--out artifacts/fisher_bijection_vs_degeneracy \
		--coyote "$(COYOTE)" \
		--c11-checker "$(ROOT)/tools/verify_proof_c11"

prove: build
	COYOTE="$(COYOTE)" bash tests/prove_fisher_bijection.sh

test: prove

verify: build
	./build/fisher_experiment --verify-artifacts artifacts/fisher_bijection_vs_degeneracy

clean:
	rm -rf build artifacts/fisher_bijection_vs_degeneracy artifacts/logs
