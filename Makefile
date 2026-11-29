.PHONY: fmt test test-install vet build package package-binary clean install

CLI_MANIFEST := cli/Cargo.toml
CLI_BINARY := cli/target/release/sok
SKILL_SOURCE := structure-of-knowledge
OUTPUT ?= dist/sok-native.tar.gz
REPOSITORY ?= perhyper/SoK
INSTALL_FLAGS ?=

fmt:
	cargo fmt --manifest-path $(CLI_MANIFEST) --all

test:
	cargo test --manifest-path $(CLI_MANIFEST) --locked

test-install: build
	sh tests/install.sh

vet:
	cargo clippy --manifest-path $(CLI_MANIFEST) --locked --all-targets -- -D warnings

build:
	cargo build --manifest-path $(CLI_MANIFEST) --locked --release --bin sok

package:
	mkdir -p dist
	git ls-files -z -- LICENSE README.md docs/assets/sok-quantum-sensing-report.png $(SKILL_SOURCE) | \
		COPYFILE_DISABLE=1 tar --null -czf dist/structure-of-knowledge-skill.tar.gz -T -

clean:
	rm -rf cli/target dist

install: build
	sh scripts/install-local.sh $(INSTALL_FLAGS)

# Run on the target platform; release CI supplies versioned filenames.
package-binary: build
	$(CLI_BINARY) distribution package --root . --binary $(CLI_BINARY) \
		--commit "$$(git rev-parse HEAD)" --output "$(OUTPUT)" --repository "$(REPOSITORY)"
