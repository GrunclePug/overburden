include config.mk

.PHONY: all build run play test golden fmt fmt-check lint ci sweep clean install uninstall

WITH = $(if $(FEATURES),--features $(FEATURES))
LOCKED = --locked

# `make play OXEL=../oxel` builds against a local Oxel instead of the pinned
# one, and so do the other targets. Cargo then works on a copy of the lockfile
# without the pin, so Cargo.toml and Cargo.lock stay as they are.
ifneq ($(OXEL),)
OXEL_URL = https://github.com/GrunclePug/oxel
OXEL_CRATES = $(shell sed -n 's/^\(oxel-[a-z0-9]*\) = .*/\1/p' Cargo.toml)
OXEL_LOCK = $(CURDIR)/target/local-oxel/Cargo.lock
LOCKED = --config 'resolver.lockfile-path="$(OXEL_LOCK)"' $(foreach crate,$(OXEL_CRATES),\
	--config 'patch."$(OXEL_URL)".$(crate).path="$(abspath $(OXEL))/crates/$(crate)"')

build run play test golden lint: local-oxel
.PHONY: local-oxel
local-oxel:
	@mkdir -p $(dir $(OXEL_LOCK))
	@sed '\|^source = "git+$(OXEL_URL)|d' Cargo.lock > $(OXEL_LOCK)
endif

all: build

build: sweep
	$(CARGO) build --release $(LOCKED) $(WITH)

# A debug build.
run: sweep
	$(CARGO) run $(LOCKED) $(WITH) -- $(ARGS)

# An optimized build that is quick to rebuild.
play: sweep
	$(CARGO) run --profile play $(LOCKED) $(WITH) -- $(ARGS)

test: sweep
	$(CARGO) test --workspace --all-targets $(LOCKED)
	$(CARGO) test --workspace --all-targets $(LOCKED) --no-default-features
	$(CARGO) test --workspace --doc $(LOCKED)

# Accept how the tour ends and looks now as what the tests expect.
golden: export OVERBURDEN_BLESS = 1
golden: sweep
	$(CARGO) test $(LOCKED) --test tour
	$(CARGO) test $(LOCKED) --test render

fmt:
	$(CARGO) fmt --all

fmt-check:
	$(CARGO) fmt --all --check

lint: sweep
	$(CARGO) clippy --workspace --all-targets $(LOCKED) -- -D warnings
	$(CARGO) clippy --workspace --all-targets $(LOCKED) --no-default-features -- -D warnings

ci: fmt-check lint test

sweep:
	@if test -d target && test "$$(du -s -B1G target | cut -f1)" -gt $(TARGET_MAX); then \
		$(CARGO) clean --workspace && \
		if test "$$(du -s -B1G target | cut -f1)" -gt $(TARGET_MAX); then $(CARGO) clean; fi; \
	fi

clean:
	$(CARGO) clean

install: build
	$(INSTALL) -Dm755 target/release/$(APP) $(DESTDIR)$(PREFIX)/bin/$(APP)

uninstall:
	rm -f $(DESTDIR)$(PREFIX)/bin/$(APP)
