# Temporary files of the tools go under .build/, like the build output
# (.cargo/config.toml).
export TMPDIR := $(CURDIR)/.build/tmp

.PHONY: check
check:
	mkdir -p $(TMPDIR)
	cargo fmt --check
	cargo clippy --all-targets -- -D warnings
	cargo test
