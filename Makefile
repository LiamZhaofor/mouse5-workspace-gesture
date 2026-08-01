UUID := mouse5-workspace-gesture@codex.local
VERSION := 0.1.11
EXTENSION_DIR := $(UUID)
SCHEMA_FILE := org.gnome.shell.extensions.mouse5-workspace-gesture.gschema.xml
SCHEMA_DIR := $(EXTENSION_DIR)/schemas
PACK_SCHEMA := schemas/$(SCHEMA_FILE)
PACK_EXTRA_SOURCES := --extra-source=lib
DIST := dist
RELEASE_BASENAME := mouse5-workspace-gesture-$(VERSION)
EXTENSION_ZIP := $(DIST)/$(UUID).shell-extension.zip
VERSIONED_EXTENSION_ZIP := $(DIST)/$(RELEASE_BASENAME).shell-extension.zip
RELEASE_TARBALL := $(DIST)/$(RELEASE_BASENAME).tar.gz
TYPELIB_PATH := /usr/lib/x86_64-linux-gnu/mutter-18:/usr/lib/gnome-shell
LIB_PATH := /usr/lib/x86_64-linux-gnu/mutter-18:/usr/lib/gnome-shell
MOUSE_DEVICE ?=
EVDEV_CODE ?= 276
MOTION_SCALE ?= 0.45
SERVICE_VERBOSE ?= 0
SERVICE_NAME := mouse5-workspace-gesture.service
SERVICE_TEMPLATE := systemd/user/$(SERVICE_NAME).in
SERVICE_DEST := $(HOME)/.config/systemd/user/$(SERVICE_NAME)
DEVICE_ARGS := $(if $(strip $(MOUSE_DEVICE)),--device $(MOUSE_DEVICE),)
SERVICE_VERBOSE_ARGS := $(if $(filter 1 true yes on,$(SERVICE_VERBOSE)), --verbose,)
UDEV_RULE_NAME := 70-mouse5-workspace-gesture.rules
UDEV_RULE_SOURCE := udev/$(UDEV_RULE_NAME)
UDEV_RULE_DEST := /etc/udev/rules.d/$(UDEV_RULE_NAME)
ENABLE_HELPER := $(CURDIR)/bin/mouse5-workspace-gesture-enable

.PHONY: test check-schema check-gjs check-daemon check-game-mode pack release install-local enable grant-device-access install-udev-rule uninstall-udev-rule run-daemon pause-daemon resume-daemon run-game install-daemon-service uninstall-daemon-service daemon-status clean

test: check-schema check-gjs check-daemon
	npm test

check-schema:
	glib-compile-schemas --strict $(SCHEMA_DIR)

check-gjs:
	GI_TYPELIB_PATH=$(TYPELIB_PATH) LD_LIBRARY_PATH=$(LIB_PATH) gjs -m $(EXTENSION_DIR)/lib/gestureMath.js

check-daemon: check-game-mode
	python3 -m py_compile bin/mouse5-workspace-gesture-daemon
	python3 -m unittest discover -s tests -p '*_test.py'

check-game-mode:
	bash -n bin/mouse5-workspace-gesture-game-mode

pack: check-schema
	mkdir -p $(DIST)
	gnome-extensions pack -f -o $(DIST) --schema=$(PACK_SCHEMA) $(PACK_EXTRA_SOURCES) $(EXTENSION_DIR)
	cp "$(EXTENSION_ZIP)" "$(VERSIONED_EXTENSION_ZIP)"

release: test pack
	rm -rf "$(DIST)/$(RELEASE_BASENAME)"
	mkdir -p "$(DIST)/$(RELEASE_BASENAME)"
	cp -a VERSION README.md Makefile package.json bin mouse5-workspace-gesture@codex.local systemd tests udev "$(DIST)/$(RELEASE_BASENAME)/"
	rm -f "$(DIST)/$(RELEASE_BASENAME)/mouse5-workspace-gesture@codex.local/schemas/gschemas.compiled"
	find "$(DIST)/$(RELEASE_BASENAME)" -type d -name __pycache__ -prune -exec rm -rf {} +
	find "$(DIST)/$(RELEASE_BASENAME)" -type f -name '*.pyc' -delete
	tar -C "$(DIST)" -czf "$(RELEASE_TARBALL)" "$(RELEASE_BASENAME)"
	ls -lh "$(VERSIONED_EXTENSION_ZIP)" "$(RELEASE_TARBALL)"

install-local: check-schema
	mkdir -p "$(HOME)/.local/share/gnome-shell/extensions/$(UUID)"
	cp -a "$(EXTENSION_DIR)/." "$(HOME)/.local/share/gnome-shell/extensions/$(UUID)/"
	glib-compile-schemas "$(HOME)/.local/share/gnome-shell/extensions/$(UUID)/schemas"
	python3 "$(ENABLE_HELPER)" $(UUID)

grant-device-access:
	devices="$$(./bin/mouse5-workspace-gesture-daemon $(DEVICE_ARGS) --list-devices)"; \
	if [ -z "$$devices" ]; then echo "No mouse-like evdev devices found."; exit 1; fi; \
	pkexec sh -c 'for path in "$$@"; do [ -e "$$path" ] || continue; setfacl -m u:'"$(USER)"':rw "$$(readlink -f "$$path")"; done' sh $$devices

install-udev-rule:
	pkexec sh -c 'install -Dm644 "$$1" "$$2"; udevadm control --reload-rules; udevadm trigger --action=change --subsystem-match=input' sh "$(CURDIR)/$(UDEV_RULE_SOURCE)" "$(UDEV_RULE_DEST)"

uninstall-udev-rule:
	pkexec sh -c 'rm -f "$$1"; udevadm control --reload-rules; udevadm trigger --action=change --subsystem-match=input' sh "$(UDEV_RULE_DEST)"

run-daemon:
	./bin/mouse5-workspace-gesture-daemon $(DEVICE_ARGS) --evdev-code $(EVDEV_CODE) --motion-scale $(MOTION_SCALE) --verbose

pause-daemon:
	systemctl --user stop $(SERVICE_NAME)

resume-daemon:
	systemctl --user start $(SERVICE_NAME)

run-game:
	@if [ -z "$(strip $(GAME))" ]; then \
		echo "Usage: make run-game GAME='steam -applaunch 123456'"; \
		exit 2; \
	fi
	./bin/mouse5-workspace-gesture-game-mode -- $(GAME)

enable:
	python3 "$(ENABLE_HELPER)" $(UUID)

install-daemon-service:
	mkdir -p "$(dir $(SERVICE_DEST))"
	sed \
		-e 's|@WORKDIR@|$(CURDIR)|g' \
		-e 's|@DEVICE_ARGS@|$(DEVICE_ARGS)|g' \
		-e 's|@EVDEV_CODE@|$(EVDEV_CODE)|g' \
		-e 's|@MOTION_SCALE@|$(MOTION_SCALE)|g' \
		-e 's|@SERVICE_VERBOSE_ARGS@|$(SERVICE_VERBOSE_ARGS)|g' \
		"$(SERVICE_TEMPLATE)" > "$(SERVICE_DEST)"
	systemctl --user daemon-reload
	systemctl --user reenable $(SERVICE_NAME)
	systemctl --user restart $(SERVICE_NAME)

uninstall-daemon-service:
	systemctl --user disable --now $(SERVICE_NAME) || true
	rm -f "$(SERVICE_DEST)"
	systemctl --user daemon-reload

daemon-status:
	systemctl --user status $(SERVICE_NAME) --no-pager

clean:
	rm -rf $(DIST) "$(EXTENSION_DIR)/schemas/gschemas.compiled"
