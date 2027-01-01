PREFIX ?= /usr/local
LIBDIR ?= $(PREFIX)/lib
INCLUDEDIR ?= $(PREFIX)/include/sophia-desktop
BUILD ?= $(if $(filter 1,$(TARGET_POINTER)),build/target-pointer,$(if $(filter 1,$(OUTPUT_BAR)),build/output-bar,build))
VERSION = 0.10.0-dev
CC ?= cc
AR ?= ar
CFLAGS ?= -O2 -g
override CFLAGS += -std=c99 -Wall -Wextra -Werror -pedantic
CPPFLAGS += -Isrc

NINE_P = $(sort $(wildcard src/nine_p/*.c))
ADMIN_FILES = $(sort $(wildcard src/admin_files/*.c))
BROKER_FILES = $(sort $(wildcard src/broker_files/*.c))
SERVICE_FILES = $(sort $(wildcard src/service_files/*.c))
PORTAL_FILES = $(sort $(wildcard src/portal_files/*.c))
FILES = $(sort $(wildcard src/shell_files/*.c src/shell_session/*.c src/native_session/*.c src/wm_files/*.c src/wm_session/*.c src/output_files/*.c src/output_session/*.c src/lock_files/*.c src/launch_auth/*.c src/namespace/*.c src/image_channel/*.c src/image_producer/*.c src/text_files/*.c src/application_files/*.c)) src/desktop_connection.c src/shared_memory/pixel.c
ifeq ($(TARGET_POINTER),1)
ifneq ($(filter install,$(MAKECMDGOALS)),)
$(error The private pointer trial cannot be installed as the ordinary SDK)
endif
CPPFLAGS += -DSOPHIA_TARGET_POINTER
FILES += src/r20/panel.c
endif
ifeq ($(OUTPUT_BAR),1)
ifeq ($(TARGET_POINTER),1)
$(error The private output bar trial cannot be joined with the pointer trial)
endif
ifneq ($(filter install,$(MAKECMDGOALS)),)
ifeq ($(DESTDIR)$(filter-out file default,$(origin PREFIX)),)
$(error Give the experimental output bar SDK a PREFIX or DESTDIR of its own)
endif
endif
CPPFLAGS += -Isrc/output_bar -DSOPHIA_OUTPUT_BAR
FILES += $(sort $(wildcard src/r22/*.c src/output_bar/*.c))
endif
objects = $(patsubst %.c,$(BUILD)/%.o,$(1))
LIBRARIES = $(BUILD)/libsophia-9p.a $(BUILD)/libsophia-desktop.a
PACKAGES = sophia-9p sophia-desktop
PUBLIC_HEADERS = $(filter-out src/sophia_shared_memory.h,$(wildcard src/*.h))

.PHONY: all check check-files check-spec check-generator install clean
all: $(LIBRARIES) $(addprefix $(BUILD)/,$(addsuffix .pc,$(PACKAGES)))

.PHONY: check-binding
check-binding: $(LIBRARIES)
	nim c --hints:off --warnings:on --nimcache:$(BUILD)/nim-binding --out:$(BUILD)/requester_binding_smoke --passC:-I$(CURDIR)/src --passL:$(CURDIR)/$(BUILD)/libsophia-desktop.a --passL:$(CURDIR)/$(BUILD)/libsophia-9p.a src/tests/requester_binding_smoke.nim
	$(BUILD)/requester_binding_smoke

$(BUILD)/src/%.o: src/%.c
	@mkdir -p $(@D)
	$(CC) $(CPPFLAGS) $(CFLAGS) -MMD -MP -c $< -o $@

$(BUILD)/libsophia-9p.a: $(call objects,$(NINE_P)) GNUmakefile
	archive_dir=$$(mktemp -d "$(@D)/archive.XXXXXX") && $(AR) rcs "$$archive_dir/library.a" $(filter %.o,$^) && mv "$$archive_dir/library.a" "$@" && rmdir "$$archive_dir"
$(BUILD)/libsophia-desktop.a: $(call objects,$(FILES) $(ADMIN_FILES) $(PORTAL_FILES) $(BROKER_FILES) $(SERVICE_FILES)) GNUmakefile
	archive_dir=$$(mktemp -d "$(@D)/archive.XXXXXX") && $(AR) rcs "$$archive_dir/library.a" $(filter %.o,$^) && mv "$$archive_dir/library.a" "$@" && rmdir "$$archive_dir"
$(BUILD)/%.pc: pkgconfig/%.pc.in GNUmakefile
	@mkdir -p $(@D)
	sed -e 's|@PREFIX@|$(PREFIX)|g' -e 's|@LIBDIR@|$(LIBDIR)|g' -e 's|@INCLUDEDIR@|$(INCLUDEDIR)|g' -e 's|@VERSION@|$(VERSION)|g' $< > $@

FILE_TESTS = shell_session_attached_test shell_session_status_test sophia_9p_client_test launch_auth_test sophia_shell_files_test sophia_shell_files_roles_test sophia_shell_files_descriptors_test sophia_shell_files_descriptor_candidates_test sophia_shell_files_descriptor_objects_test sophia_shell_files_staging_test desktop_connection_test shell_session_custody_test shell_session_events_test shell_session_descriptors_test shell_session_staging_test native_session_test wm_files_test wm_session_test output_files_test output_session_test lock_files_test lock_client_test lock_image_test
FILE_TESTS += shell_focused_labels_test
FILE_TESTS += shell_request_stream_test shell_panel_session_test
FILE_TESTS += shell_r20_test shell_r20_pointer_test shell_r20_commit_test
# Draft codecs. Each test includes its source, so no ordinary library contains it.
# LINKED sources go before the libraries: GNU ld does not search an archive again.
FILE_TESTS += shell_r22_bindings_test shell_r22_selection_test shell_r22_allocation_test shell_r22_discovery_test shell_r22_matching_test shell_r22_frame_test shell_r22_loans_test shell_r22_record_test shell_r22_client_test shell_r22_requests_test shell_r22_streams_test
$(BUILD)/shell_r22_bindings_test: src/r22/bindings.c src/r22/bindings.h
$(BUILD)/shell_r22_selection_test: src/r22/selection.c src/r22/selection.h
$(BUILD)/shell_r22_allocation_test: src/r22/allocation.c src/r22/allocation.h src/r22/bindings.h
$(BUILD)/shell_r22_discovery_test: src/r22/discovery.c src/r22/discovery.h
$(BUILD)/shell_r22_frame_test: src/r22/frame.c src/r22/frame.h src/r22/bindings.h src/tests/shell_r22_frames.tsv
$(BUILD)/shell_r22_matching_test: LINKED = src/r22/bindings.c src/r22/discovery.c
$(BUILD)/shell_r22_matching_test: src/r22/matching.c src/r22/matching.h src/r22/bindings.c src/r22/bindings.h src/r22/discovery.c src/r22/discovery.h src/tests/shell_r22_matching.tsv
$(BUILD)/shell_r22_loans_test: src/r22/loans.c src/r22/loans.h src/r22/record.h src/r22/matching.h src/r22/selection.h src/tests/shell_r22_loan_records.tsv src/tests/shell_r22_loans.tsv src/tests/shell_r22_names.tsv
$(BUILD)/shell_r22_record_test: LINKED = src/r22/bindings.c src/r22/discovery.c src/r22/matching.c src/r22/loans.c
$(BUILD)/shell_r22_record_test: $(wildcard src/r22/*.c src/r22/*.h) src/tests/shell_r22_records.tsv
$(BUILD)/shell_r22_client_test: LINKED = src/r22/allocation.c src/r22/bindings.c src/r22/discovery.c src/r22/matching.c src/r22/record.c src/r22/loans.c
$(BUILD)/shell_r22_client_test: $(wildcard src/r22/*.c src/r22/*.h) src/tests/shell_r22_joined.tsv src/tests/shell_r22_client.tsv src/tests/shell_r22_identity.tsv src/tests/shell_r22_identity_more.tsv src/tests/shell_r22_held.tsv
$(BUILD)/shell_r22_requests_test: LINKED = src/r22/allocation.c src/r22/bindings.c src/r22/client.c src/r22/discovery.c src/r22/matching.c src/r22/record.c
$(BUILD)/shell_r22_requests_test: $(wildcard src/r22/*.c src/r22/*.h) src/tests/shell_r22_requests.tsv
$(BUILD)/shell_r22_streams_test: LINKED = src/r22/allocation.c src/r22/bindings.c src/r22/client.c src/r22/discovery.c src/r22/frame.c src/r22/loans.c src/r22/matching.c src/r22/record.c src/r22/requests.c
$(BUILD)/shell_r22_streams_test: $(wildcard src/r22/*.c src/r22/*.h) src/tests/shell_r22_streams.tsv src/tests/shell_r22_input.tsv
FILE_TESTS += panel_client_test shell_launcher_session_test
$(BUILD)/panel_client_test: examples/panel/main.c
FILE_TESTS += shell_workspace_wheel_test
FILE_TESTS += namespace_test provision_result_test wire_refusal_test
FILE_TESTS += image_channel_codec_test owned_ring_codec_test
FILE_TESTS += image_receipt_test
FILE_TESTS += frame_transactions_test
FILE_TESTS += shell_session_frames_test frame_stream_test shell_frame_submit_test
FILE_TESTS += image_producer_test
FILE_TESTS += isb_mapped_test
FILE_TESTS += shell_image_test shell_edge_profile_test
FILE_TESTS += shell_byte_refusal_test
FILE_TESTS += text_files_test application_files_test application_client_test
FILE_TESTS += portal_policy_test
FILE_TESTS += portal_handoff_test
FILE_TESTS += portal_notification_test
FILE_TESTS += descriptor_draft_codec_test
FILE_TESTS += broker_discovery_test
FILE_TESTS += broker_events_test
FILE_TESTS += broker_responses_test
FILE_TESTS += broker_controls_test
FILE_TESTS += broker_submission_test
FILE_TESTS += broker_journal_test broker_startup_test broker_transaction_test broker_phase_test broker_session_test
FILE_TESTS += service_files_test service_session_test
FILE_TESTS += admin_files_test
FILE_TESTS += admin_invocation_test
FILE_TESTS += admin_status_test
FILE_TESTS += admin_catalog_test
FILE_TESTS += admin_snapshot_test
FILE_TESTS += admin_startup_test
FILE_TESTS += admin_command_test
FILE_TESTS += admin_session_test
FILE_TESTS += admin_connecting_test
FILE_TESTS += portal_frame_test
FILE_TESTS += portal_capture_test
FILE_TESTS += portal_discovery_test
FILE_TESTS += portal_snapshot_test
FILE_TESTS += portal_startup_test
FILE_TESTS += portal_read_window_test
FILE_TESTS += portal_frame_client_test
FILE_TESTS += portal_capture_client_test
FILE_TESTS += portal_request_test
FILE_TESTS += portal_transfer_test portal_clipboard_test
FILE_TESTS += portal_watch_test
FILE_TESTS += portal_session_test
FILE_TESTS += portal_session_capture_test
FILE_TESTS += portal_session_frame_test
FILE_TESTS += portal_requester_records_test
FILE_TESTS += portal_requester_state_test
FILE_TESTS += portal_requester_startup_test
FILE_TESTS += portal_requester_transaction_test
FILE_TESTS += portal_requester_session_test
FILE_TESTS += portal_requester_transfer_test
FILE_TESTS += portal_requester_upload_test
HOST_OS := $(shell uname -s)
ifneq ($(filter Darwin FreeBSD NetBSD OpenBSD,$(HOST_OS)),)
# The positive descriptor fixtures require Linux memfd seals and SEQPACKET.
# Other hosts still exercise bounds and refusal in isb_mapped_test.
LINUX_DESCRIPTOR_TESTS = lock_image_test image_producer_test shell_image_test portal_handoff_test
FILE_TESTS := $(filter-out $(LINUX_DESCRIPTOR_TESTS),$(FILE_TESTS))
check-files: | report-linux-fixtures
.PHONY: report-linux-fixtures
report-linux-fixtures:
	@echo "Linux-only descriptor fixtures on $(HOST_OS) (excluded) $(LINUX_DESCRIPTOR_TESTS)"
endif
ifeq ($(HOST_OS),Linux)
FILE_TESTS += descriptor_kernel_test descriptor_lifecycle_test descriptor_custody_test
FILE_TESTS += local_transport_test inspection_open_test
$(BUILD)/desktop_connection_test: WRAPS = -Wl,--wrap=getsockopt
endif
$(BUILD)/shell_image_test: LDLIBS += -pthread
$(addprefix $(BUILD)/,$(FILE_TESTS)): $(BUILD)/%: src/tests/%.c $(wildcard src/tests/*.h) $(BUILD)/libsophia-desktop.a $(BUILD)/libsophia-9p.a
	$(CC) $(CPPFLAGS) $(CFLAGS) -UNDEBUG $< $(LINKED) -L$(BUILD) -lsophia-desktop -lsophia-9p $(WRAPS) $(LDFLAGS) $(LDLIBS) -o $@
check-files: $(addprefix $(BUILD)/,$(FILE_TESTS))
	@set -e; for test in $^; do "$$test"; done

# Explicit conformance peer: run only under Sophia's protected launch fixture.
$(BUILD)/shell_startup_peer: src/tests/shell_startup_peer.c $(LIBRARIES)
	$(CC) $(CPPFLAGS) $(CFLAGS) -UNDEBUG $< -L$(BUILD) -lsophia-desktop -lsophia-9p $(LDFLAGS) $(LDLIBS) -o $@
# A test owner supplies an admitted socket. Software readback only.
# Linux supplied 9P and image socket test only. Never installed.
$(BUILD)/application_rings_peer: src/tests/application_rings_peer.c $(LIBRARIES) $(BUILD)/libsophia-shared-memory.a
	$(CC) $(CPPFLAGS) $(CFLAGS) $< -L$(BUILD) -lsophia-desktop -lsophia-9p -lsophia-shared-memory $(LDFLAGS) $(LDLIBS) -o $@

$(BUILD)/application_colour_peer: src/tests/application_colour_peer.c $(LIBRARIES)
	$(CC) $(CPPFLAGS) $(CFLAGS) -UNDEBUG $< -L$(BUILD) -lsophia-desktop -lsophia-9p $(LDFLAGS) $(LDLIBS) -o $@
# Run only inside the native application launch fixture.
$(BUILD)/application_peer: src/tests/application_peer.c $(LIBRARIES)
	$(CC) $(CPPFLAGS) $(CFLAGS) -UNDEBUG $< -L$(BUILD) -lsophia-desktop -lsophia-9p $(LDFLAGS) $(LDLIBS) -o $@
# Independent native text peer (t111) for a joined host run: stdin is the
# connected 9P stream, argv[1] is editor or method.
$(BUILD)/text_peer: src/tests/text_peer.c $(LIBRARIES)
	$(CC) $(CPPFLAGS) $(CFLAGS) -UNDEBUG $< -L$(BUILD) -lsophia-desktop -lsophia-9p $(LDFLAGS) $(LDLIBS) -o $@

# Explicit conformance peer for Sophia's shell_files_c_roles host test
# (launcher, dock, dock-small and edge fixtures); run only under that host.
$(BUILD)/sophia_shell_files_role_peer: src/tests/sophia_shell_files_role_peer.c $(LIBRARIES)
	$(CC) $(CPPFLAGS) $(CFLAGS) -UNDEBUG $< -L$(BUILD) -lsophia-desktop -lsophia-9p $(LDFLAGS) $(LDLIBS) -o $@

$(BUILD)/metadata_peer: src/tests/metadata_peer.c $(LIBRARIES)
	$(CC) $(CPPFLAGS) $(CFLAGS) -UNDEBUG $< -L$(BUILD) -lsophia-desktop -lsophia-9p $(LDFLAGS) $(LDLIBS) -o $@

$(BUILD)/broker_peer: src/tests/broker_peer.c $(LIBRARIES)
	$(CC) $(CPPFLAGS) $(CFLAGS) -UNDEBUG $< -L$(BUILD) -lsophia-desktop -lsophia-9p $(LDFLAGS) $(LDLIBS) -o $@

# Launched only by Sophia's joined services test.
$(BUILD)/service_peer: src/tests/service_peer.c $(LIBRARIES)
	$(CC) $(CPPFLAGS) $(CFLAGS) -UNDEBUG $< -L$(BUILD) -lsophia-desktop -lsophia-9p $(LDFLAGS) $(LDLIBS) -o $@

$(BUILD)/requester_peer: src/tests/requester_peer.c $(LIBRARIES)
	$(CC) $(CPPFLAGS) $(CFLAGS) -UNDEBUG $< -L$(BUILD) -lsophia-desktop -lsophia-9p $(LDFLAGS) $(LDLIBS) -o $@

$(BUILD)/portal_authenticated_peer: src/tests/portal_authenticated_peer.c $(LIBRARIES)
	$(CC) $(CPPFLAGS) $(CFLAGS) -UNDEBUG $< -L$(BUILD) -lsophia-desktop -lsophia-9p $(LDFLAGS) $(LDLIBS) -o $@

$(BUILD)/admin_conformance_peer: src/tests/admin_conformance_peer.c $(LIBRARIES)
	$(CC) $(CPPFLAGS) $(CFLAGS) -UNDEBUG $< -L$(BUILD) -lsophia-desktop -lsophia-9p $(LDFLAGS) $(LDLIBS) -o $@

$(BUILD)/wm_authenticated_peer: src/tests/wm_authenticated_peer.c $(LIBRARIES)
	$(CC) $(CPPFLAGS) $(CFLAGS) -UNDEBUG $< -L$(BUILD) -lsophia-desktop -lsophia-9p $(LDFLAGS) $(LDLIBS) -o $@

$(BUILD)/output_authenticated_peer: src/tests/output_authenticated_peer.c $(LIBRARIES)
	$(CC) $(CPPFLAGS) $(CFLAGS) -UNDEBUG $< -L$(BUILD) -lsophia-desktop -lsophia-9p $(LDFLAGS) $(LDLIBS) -o $@

$(BUILD)/lock_authenticated_peer: src/tests/lock_authenticated_peer.c $(LIBRARIES)
	$(CC) $(CPPFLAGS) $(CFLAGS) -UNDEBUG $< -L$(BUILD) -lsophia-desktop -lsophia-9p $(LDFLAGS) $(LDLIBS) -o $@

check-spec:
	sha256sum --check spec/SHA256SUMS
# Needs python3; not part of check because Python is not a build dependency.
check-generator:
	python3 -B tools/generate_wm_rows.py --check
	cd tools && python3 -B test_generate_wm_rows.py
check: check-spec check-files check-panel-pair

$(BUILD)/local_peer: src/tests/local_peer.c $(BUILD)/libsophia-9p.a
	$(CC) $(CPPFLAGS) $(CFLAGS) -UNDEBUG $^ -o $@

install: install-files
.PHONY: install-files
install-files: all
	install -d $(DESTDIR)$(LIBDIR) $(DESTDIR)$(LIBDIR)/pkgconfig $(DESTDIR)$(INCLUDEDIR)
	install -m 644 $(LIBRARIES) $(DESTDIR)$(LIBDIR)/
	install -m 644 $(PUBLIC_HEADERS) $(DESTDIR)$(INCLUDEDIR)/
	install -m 644 $(addprefix $(BUILD)/,$(addsuffix .pc,$(PACKAGES))) $(DESTDIR)$(LIBDIR)/pkgconfig/
ifeq ($(OUTPUT_BAR),1)
# The session struct has another size here. So the staged header carries the setting, with the
# private headers that its layout needs, and the ordinary SDK is never overwritten.
.PHONY: own-stage install-output-bar
own-stage:
	@test ! -e "$(DESTDIR)$(INCLUDEDIR)/sophia_shell_session.h" || test -e "$(DESTDIR)$(INCLUDEDIR)/sophia_shell_output_bar.h" || { echo "$(DESTDIR)$(INCLUDEDIR) holds the ordinary SDK" >&2; exit 1; }
install-files: own-stage
install: install-output-bar
install-output-bar: install-files
	sed 's|^#ifdef SOPHIA_OUTPUT_BAR$$|#if 1 /* built with OUTPUT_BAR=1 */|' src/sophia_shell_files_client.h > "$(DESTDIR)$(INCLUDEDIR)/sophia_shell_files_client.h"
	install -d "$(DESTDIR)$(INCLUDEDIR)/r22" "$(DESTDIR)$(INCLUDEDIR)/shell_files"
	$(foreach h,$(PAIR_PRIVATE),install -m 644 src/$(h) "$(DESTDIR)$(INCLUDEDIR)/$(h)" &&) true
	install -m 644 src/output_bar/sophia_shell_output_bar.h "$(DESTDIR)$(INCLUDEDIR)/"
endif
clean:
	rm -rf $(BUILD)

-include $(patsubst %.o,%.d,$(call objects,$(NINE_P) $(FILES) $(ADMIN_FILES) $(PORTAL_FILES) $(BROKER_FILES) $(SERVICE_FILES)))

# Independent notification sender or presenter (t363) for a joined host run.
# It starts like handoff_peer and takes one argv mode: sender or presenter.
$(BUILD)/notification_peer: src/tests/notification_peer.c $(LIBRARIES)
	$(CC) $(CPPFLAGS) $(CFLAGS) -UNDEBUG $< -L$(BUILD) -lsophia-desktop -lsophia-9p $(LDFLAGS) $(LDLIBS) -o $@

# Independent file and URI handoff client (t362) for a joined host run. It
# starts like policy_peer and takes one argv mode: open, save, http, https,
# mailto or tel.
$(BUILD)/handoff_peer: src/tests/handoff_peer.c $(LIBRARIES)
	$(CC) $(CPPFLAGS) $(CFLAGS) -UNDEBUG $< -L$(BUILD) -lsophia-desktop -lsophia-9p $(LDFLAGS) $(LDLIBS) -o $@

# Independent portal policy provider (t360) for a joined host run. It starts
# like provision_peer (issuer fd 0, inspect grant) and authenticates portal-client.
$(BUILD)/policy_peer: src/tests/policy_peer.c $(LIBRARIES)
	$(CC) $(CPPFLAGS) $(CFLAGS) -UNDEBUG $< -L$(BUILD) -lsophia-desktop -lsophia-9p $(LDFLAGS) $(LDLIBS) -o $@

# Real launch and authenticated status require the protected Session harness.
$(BUILD)/provision_peer: src/tests/provision_peer.c $(LIBRARIES)
	$(CC) $(CPPFLAGS) $(CFLAGS) -UNDEBUG $< -L$(BUILD) -lsophia-desktop -lsophia-9p $(LDFLAGS) $(LDLIBS) -o $@

# Independent experimental archive. No installed ABI or production link.
SM_OBJECTS = $(call objects,$(sort $(wildcard src/shared_memory/*.c)))
-include $(SM_OBJECTS:.o=.d)
$(BUILD)/libsophia-shared-memory.a: $(SM_OBJECTS) GNUmakefile
	archive_dir=$$(mktemp -d "$(@D)/archive.XXXXXX") && $(AR) rcs "$$archive_dir/library.a" $(filter %.o,$^) && mv "$$archive_dir/library.a" "$@" && rmdir "$$archive_dir"

$(BUILD)/shared_memory_test: src/tests/shared_memory_test.c $(BUILD)/libsophia-shared-memory.a
	$(CC) $(CPPFLAGS) $(CFLAGS) -UNDEBUG $^ $(LDFLAGS) $(LDLIBS) -o $@

ifeq ($(HOST_OS),Linux)
$(BUILD)/source_reader_test: WRAPS = -Wl,--wrap=pread -pthread
endif
$(BUILD)/source_reader_test: src/tests/source_reader_test.c $(BUILD)/libsophia-shared-memory.a
	$(CC) $(CPPFLAGS) $(CFLAGS) -UNDEBUG $^ $(WRAPS) $(LDFLAGS) $(LDLIBS) -o $@

$(BUILD)/pixel_handoff_test: src/tests/pixel_handoff_test.c $(BUILD)/libsophia-shared-memory.a
	$(CC) $(CPPFLAGS) $(CFLAGS) -UNDEBUG $^ $(LDFLAGS) $(LDLIBS) -o $@

$(BUILD)/pixel_producer_test: src/tests/pixel_producer_test.c $(BUILD)/libsophia-shared-memory.a
	$(CC) $(CPPFLAGS) $(CFLAGS) -UNDEBUG $^ $(LDFLAGS) $(LDLIBS) -o $@

.PHONY: check-shared-memory
check-shared-memory: $(BUILD)/shared_memory_test $(BUILD)/source_reader_test $(BUILD)/pixel_producer_test $(BUILD)/pixel_handoff_test
	$< src/tests/shared_memory_layout.tsv
	$(BUILD)/source_reader_test
	$(BUILD)/pixel_producer_test src/tests/pixel/first-frame.tsv
	$(BUILD)/pixel_handoff_test src/tests/pixel/handoff.tsv
check: check-shared-memory

# The desktop client uses the version 1 byte codec. Storage stays in the experimental archive.
$(BUILD)/pixel_codec_test: src/tests/pixel_codec_test.c $(BUILD)/libsophia-shared-memory.a
	$(CC) $(CPPFLAGS) $(CFLAGS) -UNDEBUG $^ $(LDFLAGS) $(LDLIBS) -o $@

.PHONY: check-pixel-codec
check-pixel-codec: $(BUILD)/pixel_codec_test
	$< src/tests/pixel/pixel-records.tsv src/tests/pixel/pixel-layout.tsv src/tests/pixel/pixel-admission.tsv
	$< spec/golden/sophia-shared-pixel-memory-v1.tsv \
	   spec/golden/sophia-shared-pixel-memory-layout-v1.tsv \
	   spec/golden/sophia-shared-pixel-memory-admission-v1.tsv shared
	$< spec/golden/sophia-application-pixels-v2.tsv v2
check-shared-memory: check-pixel-codec

# Explicit launch only. This executable is never installed by the SDK.
COLOUR_SRC = examples/colour/main.c examples/colour/colour.c examples/colour/window.c examples/colour/growth.c
$(BUILD)/sophia-colour-c: $(COLOUR_SRC) examples/colour/colour.h $(LIBRARIES) $(BUILD)/libsophia-shared-memory.a
	$(CC) $(CPPFLAGS) $(CFLAGS) $(COLOUR_SRC) -L$(BUILD) -lsophia-desktop -lsophia-9p -lsophia-shared-memory $(LDFLAGS) $(LDLIBS) -o $@

# Built by `check`, and launched by Sophia's joined recipe test.
$(BUILD)/sophia-system-c: examples/system/main.c $(LIBRARIES)
	$(CC) $(CPPFLAGS) $(CFLAGS) $< -L$(BUILD) -lsophia-desktop -lsophia-9p $(LDFLAGS) $(LDLIBS) -o $@
check: $(BUILD)/sophia-system-c

# A bar with one popout. Launched by Session as a shell component.
$(BUILD)/sophia-panel-c: examples/panel/main.c $(LIBRARIES)
	$(CC) $(CPPFLAGS) $(CFLAGS) $< -L$(BUILD) -lsophia-desktop -lsophia-9p $(LDFLAGS) $(LDLIBS) -o $@
check: $(BUILD)/sophia-panel-c

$(BUILD)/colour_controls_test: src/tests/colour_controls_test.c examples/colour/colour.c examples/colour/colour.h
	@mkdir -p $(@D)
	$(CC) $(CPPFLAGS) $(CFLAGS) -UNDEBUG $(filter %.c,$^) $(LDFLAGS) $(LDLIBS) -o $@
.PHONY: check-colour
check-colour: $(BUILD)/colour_controls_test $(BUILD)/sophia-colour-c
	$(BUILD)/colour_controls_test
check: check-colour

# Opt-in revision 18 conformance only. Never linked into installed libraries.
.PHONY: st1-peer check-st1
st1-peer: $(BUILD)/st1-peer
check-st1: st1-peer $(BUILD)/st1-test $(BUILD)/st1-frames-test
	$(BUILD)/st1-test
	$(BUILD)/st1-frames-test
$(BUILD)/st1-peer: src/tests/st1_peer.c
$(BUILD)/st1-test: src/tests/st1_test.c src/tests/panel_vector.h
$(BUILD)/st1-frames-test: src/tests/st1_frames_test.c
$(BUILD)/st1-peer $(BUILD)/st1-test $(BUILD)/st1-frames-test: $(BUILD)/src/st1/producer.o $(BUILD)/src/st1/frames.o $(LIBRARIES)
	$(CC) $(CPPFLAGS) $(CFLAGS) -UNDEBUG $(filter %.c %.o,$^) -L$(BUILD) -lsophia-desktop -lsophia-9p $(LDFLAGS) $(LDLIBS) -o $@
-include $(BUILD)/src/st1/producer.d $(BUILD)/src/st1/frames.d

# Disposable Linux pull experiment. No shared producer object with revision 18.
.PHONY: pull-peer check-pull
pull-peer: $(BUILD)/pull-peer
check-pull: pull-peer $(BUILD)/pull-test
	$(BUILD)/pull-test
$(BUILD)/pull-peer: src/tests/st1_peer.c
$(BUILD)/pull-test: src/tests/pull_test.c src/tests/panel_vector.h
$(BUILD)/pull-peer $(BUILD)/pull-test: src/st1/producer.c src/st1/frames.c src/st1/producer.h src/shell_files/transfer_records.h src/tests/pull_source.h src/st1/source.h $(LIBRARIES)
	$(CC) $(CPPFLAGS) $(CFLAGS) -UNDEBUG -DSOPHIA_TEST_PULL $(filter %.c,$^) -L$(BUILD) -lsophia-desktop -lsophia-9p $(LDFLAGS) $(LDLIBS) -o $@

# Opt-in Linux application archive. Build all consumers with the same profile.
APP_PULL_SRC = src/application_files/client.c src/application_files/results.c src/application_pull/pull.c src/st1/producer.c
APP_PULL_OBJ = $(patsubst src/%.c,$(BUILD)/pull/%.o,$(APP_PULL_SRC))
APP_PULL_LIBS = $(BUILD)/libsophia-desktop-pull.a $(BUILD)/libsophia-9p.a
$(BUILD)/pull/%.o: src/%.c
	@mkdir -p $(@D)
	$(CC) $(CPPFLAGS) $(CFLAGS) -DSOPHIA_APPLICATION_PULL -MMD -MP -c $< -o $@
-include $(APP_PULL_OBJ:.o=.d)
$(BUILD)/libsophia-desktop-pull.a: $(APP_PULL_OBJ) $(call objects,$(filter-out $(APP_PULL_SRC),$(FILES)) $(ADMIN_FILES) $(PORTAL_FILES) $(BROKER_FILES)) GNUmakefile
	archive_dir=$$(mktemp -d "$(@D)/archive.XXXXXX") && $(AR) rcs "$$archive_dir/library.a" $(filter %.o,$^) && mv "$$archive_dir/library.a" "$@" && rmdir "$$archive_dir"
.PHONY: colour-pull
colour-pull: $(BUILD)/sophia-colour-c-pull
$(BUILD)/sophia-colour-c-pull: $(filter-out %/growth.c,$(COLOUR_SRC)) examples/colour/colour.h $(APP_PULL_LIBS)
	$(CC) $(CPPFLAGS) $(CFLAGS) -DSOPHIA_APPLICATION_PULL $(filter %.c,$^) $(APP_PULL_LIBS) $(LDFLAGS) $(LDLIBS) -o $@

.PHONY: check-app-pull
check-app-pull: colour-pull $(BUILD)/application_pull_test
	$(BUILD)/application_pull_test
$(BUILD)/application_pull_test: src/tests/application_client_test.c src/tests/application_pull_cases.h $(APP_PULL_LIBS)
	$(CC) $(CPPFLAGS) $(CFLAGS) -D_GNU_SOURCE -DSOPHIA_APPLICATION_PULL -UNDEBUG $< $(APP_PULL_LIBS) $(LDFLAGS) $(LDLIBS) -o $@

ifeq ($(OUTPUT_BAR),1)
.PHONY: check-output-bar
check-output-bar: $(BUILD)/r22_session_test $(BUILD)/r22_sources_test $(BUILD)/r22_bars_test $(BUILD)/r22_change_test bars check-output-bar-install
	$(BUILD)/r22_session_test
	$(BUILD)/r22_bars_test
	$(BUILD)/r22_change_test
	$(BUILD)/r22_sources_test
# Programs outside this tree, in C and C++: only the staged headers and libraries, and no
# define. The second C++ one is built in the tree, and both must see the same sizes.
CXX ?= c++
STAGE = $(CURDIR)/$(BUILD)/stage
OUTSIDE = -Wall -Wextra -Werror -I"$(STAGE)/include/sophia-desktop"
OUTSIDE_LIBS = -L"$(STAGE)/lib" -lsophia-desktop -lsophia-9p $(LDFLAGS) $(LDLIBS)
.PHONY: check-output-bar-install
check-output-bar-install: all
	$(MAKE) --no-print-directory OUTPUT_BAR=1 BUILD=$(BUILD) PREFIX="$(STAGE)" DESTDIR= install >/dev/null
	install -m 644 examples/bars/main.c examples/bars/bars.c examples/bars/bars.h src/tests/output_bar_outside_test.cc "$(STAGE)/"
	cd "$(STAGE)" && $(CC) -std=c99 -pedantic $(OUTSIDE) main.c bars.c $(OUTSIDE_LIBS) -o bars
	cd "$(STAGE)" && $(CC) -std=c99 -pedantic $(OUTSIDE) -DBARS_POINTER main.c bars.c $(OUTSIDE_LIBS) -o bars-pointer
	cd "$(STAGE)" && $(CXX) -std=c++17 $(OUTSIDE) output_bar_outside_test.cc $(OUTSIDE_LIBS) -o outside
	cd "$(STAGE)" && $(CXX) -std=c++17 -Wall -Wextra -Werror -I"$(CURDIR)/src" -I"$(CURDIR)/src/output_bar" -DSOPHIA_OUTPUT_BAR output_bar_outside_test.cc $(OUTSIDE_LIBS) -o inside
	cd "$(STAGE)" && ./outside > outside.txt && ./inside > inside.txt && cmp outside.txt inside.txt && cat outside.txt
# The fixed trial, at each mask.
BARS = examples/bars/main.c examples/bars/bars.c
.PHONY: bars
bars: $(BUILD)/sophia-bars-c $(BUILD)/sophia-bars-pointer-c
$(BUILD)/sophia-bars-c: $(BARS) examples/bars/bars.h $(LIBRARIES)
	$(CC) $(CPPFLAGS) $(CFLAGS) $(BARS) -L$(BUILD) -lsophia-desktop -lsophia-9p $(LDFLAGS) $(LDLIBS) -o $@
$(BUILD)/sophia-bars-pointer-c: $(BARS) examples/bars/bars.h $(LIBRARIES)
	$(CC) $(CPPFLAGS) $(CFLAGS) -DBARS_POINTER $(BARS) -L$(BUILD) -lsophia-desktop -lsophia-9p $(LDFLAGS) $(LDLIBS) -o $@
$(BUILD)/r22_bars_test: src/tests/r22_bars_test.c src/tests/r22_session_test.c src/tests/shell_session_peer.h src/tests/shell_r22_bars.tsv examples/bars/bars.c examples/bars/bars.h $(LIBRARIES)
	$(CC) $(CPPFLAGS) $(CFLAGS) -UNDEBUG $< examples/bars/bars.c -L$(BUILD) -lsophia-desktop -lsophia-9p -o $@
$(BUILD)/r22_change_test: src/tests/r22_change_test.c src/tests/r22_bars_test.c src/tests/r22_session_test.c src/tests/shell_session_peer.h src/tests/shell_r22_bars.tsv examples/bars/bars.c examples/bars/bars.h $(LIBRARIES)
	$(CC) $(CPPFLAGS) $(CFLAGS) -UNDEBUG $< examples/bars/bars.c -L$(BUILD) -lsophia-desktop -lsophia-9p -o $@
$(BUILD)/r22_sources_test: src/tests/r22_sources_test.c src/r22/sources.h $(LIBRARIES)
	$(CC) $(CPPFLAGS) $(CFLAGS) -UNDEBUG $< -L$(BUILD) -lsophia-desktop -lsophia-9p -o $@
$(BUILD)/r22_session_test: src/tests/r22_session_test.c src/tests/shell_session_peer.h src/tests/shell_r22_objects.tsv $(LIBRARIES)
	$(CC) $(CPPFLAGS) $(CFLAGS) -UNDEBUG $< -L$(BUILD) -lsophia-desktop -lsophia-9p -o $@
endif

ifeq ($(TARGET_POINTER),1)
.PHONY: check-target-pointer
check-target-pointer: $(BUILD)/r20_panel_test $(BUILD)/r20_trial_test $(BUILD)/sophia-slider-c
	$(BUILD)/r20_panel_test
	$(BUILD)/r20_trial_test
$(BUILD)/r20_trial_test: src/tests/r20_trial_test.c src/r20/trial_panel.c examples/panel/main.c $(LIBRARIES)
	$(CC) $(CPPFLAGS) $(CFLAGS) -UNDEBUG $< -L$(BUILD) -lsophia-desktop -lsophia-9p -o $@
$(BUILD)/sophia-slider-c: src/r20/trial_panel.c examples/panel/main.c $(LIBRARIES)
	$(CC) $(CPPFLAGS) $(CFLAGS) $< -L$(BUILD) -lsophia-desktop -lsophia-9p -o $@
$(BUILD)/r20_panel_test: src/tests/r20_panel_test.c src/tests/shell_panel_session_test.c src/tests/shell_session_peer.h $(LIBRARIES)
	$(CC) $(CPPFLAGS) $(CFLAGS) -UNDEBUG $< -L$(BUILD) -lsophia-desktop -lsophia-9p -o $@
endif

# Compile against the installable headers and ordinary libraries.
PAIR_VECTOR ?= spec/golden/sophia-shell-pull-popout-v1.tsv
# A trial's client also needs its private headers.
PAIR_PRIVATE = $(if $(filter 1,$(TARGET_POINTER) $(OUTPUT_BAR)),shell_files/r20.h) $(if $(filter 1,$(OUTPUT_BAR)),$(addprefix r22/,allocation.h bindings.h client.h discovery.h matching.h record.h requests.h selection.h))
PAIR_TRIAL = $(foreach h,$(PAIR_PRIVATE),install -d "$$headers/$(dir $(h))" && install -m 644 src/$(h) "$$headers/$(h)" &&)
.PHONY: check-panel-pair
check-panel-pair: $(BUILD)/panel-pair-test
	$< $(PAIR_VECTOR)
$(BUILD)/panel-pair-test: src/tests/panel_pair_test.c src/tests/panel_vector.h $(PUBLIC_HEADERS) $(LIBRARIES)
	headers=$$(mktemp -d "$(@D)/panel.XXXXXX") || exit 1; \
	trap 'rm -rf "$$headers"' EXIT; \
	install -m 644 $(PUBLIC_HEADERS) "$$headers/" && \
	$(PAIR_TRIAL) \
	$(CC) -I"$$headers" $(filter-out -Isrc,$(CPPFLAGS)) $(CFLAGS) -UNDEBUG $< -L$(BUILD) -lsophia-desktop -lsophia-9p $(LDFLAGS) $(LDLIBS) -o $@
