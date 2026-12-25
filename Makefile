.PHONY: build check lint fix test coverage guest-coverage wasm web web-dev run stop tail dev certs clean

PORT = 8080
HTTPS_PORT = 8443
CERT = var/certs/dev.pem
CERT_KEY = var/certs/dev-key.pem
COVERAGE_DIR = coverage
COVERAGE_SITE = $(COVERAGE_DIR)/site
COVERAGE_JSON = $(COVERAGE_DIR)/coverage-summary.json
GUEST_JSON = $(COVERAGE_DIR)/guest-coverage.json

# Checks, not fixes. Formatting, clippy with warnings denied, and both
# guest-program source coverage (execution_tape TraceSink + SourceMap) and
# Rust implementation coverage (cargo-llvm-cov).
check: lint test

build:
	cargo build --workspace --all-targets

lint:
	cargo fmt --all -- --check
	cargo clippy --workspace --all-targets -- -D warnings

# Everything `check` will complain about that a machine can put right.
fix:
	cargo fmt --all
	cargo clippy --workspace --all-targets --fix --allow-dirty --allow-staged

test: coverage

guest-coverage:
	@mkdir -p $(COVERAGE_DIR)
	cargo run -q -p guest_cov -- $(GUEST_JSON)

coverage: guest-coverage
	@command -v cargo-llvm-cov > /dev/null || { echo "No cargo-llvm-cov: cargo install cargo-llvm-cov"; exit 1; }
	@mkdir -p $(COVERAGE_DIR)
	cargo llvm-cov --workspace --exclude guest_cov --no-report
	cargo llvm-cov report --html --output-dir $(COVERAGE_DIR)
	cargo llvm-cov report --json --output-path $(COVERAGE_JSON)
	@python3 scripts/coverage_report.py

# Build all five languages into a single WebAssembly bundle for the browser REPL.
wasm:
	@command -v wasm-pack > /dev/null || { echo "No wasm-pack: cargo install wasm-pack"; exit 1; }
	wasm-pack build tiny_wasm --release --target web --out-dir ../web/src/pkg --no-opt

# Build the static mumulib + Vite browser REPL into web/dist/.
web: wasm
	cd web && npm install --no-audit --no-fund && npm run typecheck && npm run build

# Run the Vite dev server with HMR for the browser REPL (http://127.0.0.1:5173/).
web-dev: wasm
	cd web && npm install --no-audit --no-fund && npm run dev

# The certificate for HTTPS/HTTP2, made by mkcert -- whose root this machine
# trusts once `mkcert -install` has run. Without one, `make run` serves plain
# HTTP on $(PORT); with one, miniserve negotiates HTTP/2 over TLS on $(HTTPS_PORT).
certs:
	@command -v mkcert > /dev/null || { echo "No mkcert: brew install mkcert, then mkcert -install"; exit 1; }
	@mkdir -p var/certs
	mkcert -cert-file $(CERT) -key-file $(CERT_KEY) \
		localhost 127.0.0.1 ::1 $$(hostname -s) $$(hostname -s).local

# Whatever is listening on a port, and only that (never connected clients).
STOP_LISTENER = sh -c 'for pid in $$(lsof -ti tcp:$$0 -sTCP:LISTEN); do kill $$pid; done 2>/dev/null || true'

SERVE_PORT = $(if $(wildcard $(CERT)),$(HTTPS_PORT),$(PORT))
SERVE_TLS = $(if $(wildcard $(CERT)),--tls-cert $(CERT) --tls-key $(CERT_KEY),)
SERVE_PROTO = $(if $(wildcard $(CERT)),https,http)

# Static-file server via miniserve (Actix-Web: thread-per-core async multiplexing,
# ETag + 304 + Range, and HTTP/2 over TLS when `make certs` has been run).
run:
	@command -v miniserve > /dev/null || { echo "No miniserve: brew install miniserve"; exit 1; }
	@test -f $(COVERAGE_SITE)/index.html || $(MAKE) coverage
	@mkdir -p var/log
	@$(STOP_LISTENER) $(PORT)
	@$(STOP_LISTENER) $(HTTPS_PORT)
	@sleep 1
	@miniserve --verbose --port $(SERVE_PORT) --index index.html $(SERVE_TLS) $(COVERAGE_SITE) \
		> $(CURDIR)/var/log/server.log 2>&1 &
	@sleep 1
	@echo ""
	@echo "Started miniserve (static files only):"
	@echo "  Coverage: $(SERVE_PROTO)://localhost:$(SERVE_PORT)/"
	@$(if $(wildcard $(CERT)),echo "  Protocol: HTTP/2 + TLS (via $(CERT))",echo "  Protocol: HTTP/1.1 (run 'make certs' for HTTP/2 + TLS on https://localhost:$(HTTPS_PORT)/)")
	@echo ""
	@echo "Logs:"
	@echo "  make tail"
	@echo ""
	@echo "Stop:"
	@echo "  make stop"

stop:
	@echo "Stopping miniserve..."
	@$(STOP_LISTENER) $(PORT)
	@$(STOP_LISTENER) $(HTTPS_PORT)
	@echo "Stopped."

tail:
	@tail -f $(CURDIR)/var/log/server.log

dev: run tail

clean:
	rm -rf target $(COVERAGE_DIR) var
