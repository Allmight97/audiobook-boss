#!/usr/bin/env bash
set -euo pipefail
source "$(dirname "$0")/../lib.sh"

[[ "$(uname -s)" == Darwin ]] || fail "gui-smoke requires macOS"
command -v cua-driver >/dev/null 2>&1 || fail "cua-driver is not on PATH"

perms_json="$(cua-driver permissions status --json)"
printf '%s\n' "${perms_json}" >"${EVIDENCE}/gui-smoke-permissions.json"
bun -e '
const perms = JSON.parse(process.argv[1]);
if (!perms.daemon_running) { console.error("cua-driver daemon is not running"); process.exit(1); }
if (!perms.accessibility) { console.error("cua-driver lacks macOS Accessibility permission"); process.exit(1); }
' "${perms_json}" || fail "cua-driver preflight failed (see gui-smoke-permissions.json)"

bundle_path="${ABB_TEST_BUNDLE:-}"
bundle_id="${ABB_TEST_BUNDLE_ID:-}"
if [[ -z "${bundle_path}" || -z "${bundle_id}" ]]; then
	build_out="${EVIDENCE}/gui-smoke-build.log"
	bun run app:build:test >"${build_out}" 2>&1 ||
		fail "app:build:test failed (see gui-smoke-build.log)"
	parsed="$(bun -e '
const text = require("node:fs").readFileSync(process.argv[1], "utf8");
const line = text.split("\n").find((row) => row.startsWith("test_bundle "));
if (!line) process.exit(1);
const match = line.match(/^test_bundle path=(".*") bundle_id=(\S+)$/);
if (!match) process.exit(1);
console.log(JSON.parse(match[1]));
console.log(match[2]);
' "${build_out}")" || fail "could not parse test_bundle output (see gui-smoke-build.log)"
	bundle_path="$(printf '%s\n' "${parsed}" | sed -n '1p')"
	bundle_id="$(printf '%s\n' "${parsed}" | sed -n '2p')"
fi

app_bin="${bundle_path}/Contents/MacOS/audiobook-boss"
[[ -x "${app_bin}" ]] || fail "test bundle binary not executable: ${app_bin}"
case "${bundle_id}" in
	com.audiobook-boss.dev.*) ;;
	*) fail "refusing to touch settings for non-dev bundle id: ${bundle_id}" ;;
esac

config_dir="${HOME}/Library/Application Support/${bundle_id}"
settings_file="${config_dir}/settings.toml"
settings_backup=""
app_pid=""
cua_session="abb-gui-smoke-$$"

cleanup_gui() {
	cua-driver call end_session "{\"session\":\"${cua_session}\"}" >/dev/null 2>&1 || true
	if [[ -n "${app_pid}" ]] && kill -0 "${app_pid}" 2>/dev/null; then
		kill -TERM "${app_pid}" 2>/dev/null || true
		for _ in 1 2 3 4 5 6 7 8 9 10; do
			kill -0 "${app_pid}" 2>/dev/null || break
			sleep 0.5
		done
		if kill -0 "${app_pid}" 2>/dev/null; then
			kill -KILL "${app_pid}" 2>/dev/null || true
		fi
		wait "${app_pid}" 2>/dev/null || true
	fi
	if [[ -n "${settings_backup}" && -f "${settings_backup}" ]]; then
		mkdir -p "${config_dir}"
		mv "${settings_backup}" "${settings_file}"
	elif [[ -f "${settings_file}" ]]; then
		rm -f "${settings_file}"
	fi
}
trap cleanup_gui EXIT

if [[ -f "${settings_file}" ]]; then
	settings_backup="${STATE}/settings.toml.bak"
	cp "${settings_file}" "${settings_backup}"
fi
rm -f "${settings_file}"

app_log="${EVIDENCE}/gui-smoke-app.log"
RUST_LOG="audiobook_boss=info,abb_engine=info,abb_media_pipeline=info,tauri=warn,wry=warn" \
	"${app_bin}" >"${app_log}" 2>&1 &
app_pid="$!"

window_id=""
list_error=""
for _ in $(seq 1 30); do
	kill -0 "${app_pid}" 2>/dev/null || fail "test app exited early (see gui-smoke-app.log)"
	if ! windows_json="$(cua-driver call list_windows "{\"pid\":${app_pid}}" 2>&1)"; then
		list_error="${windows_json}"
		sleep 0.5
		continue
	fi
	window_id="$(bun -e '
try {
  const data = JSON.parse(process.argv[1]);
  const list = data.windows ?? [];
  const win = list.find((item) => item.window_id != null && item.kind !== "window_sharing_indicator" && (item.bounds?.width ?? 0) > 100 && (item.bounds?.height ?? 0) > 100);
  if (win) console.log(win.window_id);
} catch {}
' "${windows_json}")"
	[[ -n "${window_id}" ]] && break
	sleep 0.5
done
[[ -n "${window_id}" ]] || fail "timed out waiting for ABB window (pid=${app_pid}); last list_windows error: ${list_error:-none}"

launch_state="${EVIDENCE}/gui-smoke-launch.json"
cua-driver call get_window_state \
	"{\"session\":\"${cua_session}\",\"pid\":${app_pid},\"window_id\":${window_id},\"tree_format\":\"elements\",\"max_elements\":40}" \
	>/dev/null 2>&1 || true

find_metadata_token=""
for _ in $(seq 1 10); do
	sleep 0.5
	cua-driver call get_window_state \
		"{\"session\":\"${cua_session}\",\"pid\":${app_pid},\"window_id\":${window_id},\"tree_format\":\"elements\",\"max_elements\":200}" \
		--screenshot-out-file "${EVIDENCE}/gui-smoke-launch.png" >"${launch_state}"
	find_metadata_token="$(bun -e '
const fs = require("node:fs");
const data = JSON.parse(fs.readFileSync(process.argv[1], "utf8"));
const elements = data.elements ?? [];
const btn = elements.find((el) => {
  const label = `${el.title ?? ""} ${el.name ?? ""} ${el.label ?? ""} ${el.description ?? ""}`;
  return /find metadata/i.test(label) && /button/i.test(String(el.role ?? ""));
});
if (btn?.element_token) console.log(btn.element_token);
' "${launch_state}")"
	[[ -n "${find_metadata_token}" ]] && break
done
[[ -n "${find_metadata_token}" ]] ||
	fail "WKWebView accessibility tree did not expose Find Metadata button (see gui-smoke-launch.json)"

bun -e '
const fs = require("node:fs");
const text = fs.readFileSync(process.argv[1], "utf8");
for (const expected of ["Import", "Save All Changes", "Start Processing", "Work Center"]) {
  if (!text.includes(expected)) {
    console.error(`missing expected UI landmark: ${expected}`);
    process.exit(1);
  }
}
' "${launch_state}" || fail "launch UI landmarks check failed (see gui-smoke-launch.json)"

cua-driver call click \
	"{\"session\":\"${cua_session}\",\"pid\":${app_pid},\"window_id\":${window_id},\"element_token\":\"${find_metadata_token}\"}" \
	>"${EVIDENCE}/gui-smoke-click-lookup.json"
sleep 0.5

lookup_state="${EVIDENCE}/gui-smoke-lookup.json"
cua-driver call get_window_state \
	"{\"session\":\"${cua_session}\",\"pid\":${app_pid},\"window_id\":${window_id},\"tree_format\":\"elements\",\"max_elements\":200}" \
	--screenshot-out-file "${EVIDENCE}/gui-smoke-lookup.png" >"${lookup_state}"

close_token="$(bun -e '
const fs = require("node:fs");
const data = JSON.parse(fs.readFileSync(process.argv[1], "utf8"));
const elements = data.elements ?? [];
const text = JSON.stringify(data);
if (!/search|lookup|audible|open library/i.test(text)) {
  console.error("Metadata lookup dialog did not open after clicking Find Metadata");
  process.exit(1);
}
const closeBtn = elements.find((el) => {
  const label = `${el.title ?? ""} ${el.name ?? ""} ${el.label ?? ""} ${el.description ?? ""}`;
  return /close|cancel/i.test(label) && /button/i.test(String(el.role ?? ""));
});
if (closeBtn?.element_token) console.log(closeBtn.element_token);
' "${lookup_state}")" || fail "lookup dialog check failed (see gui-smoke-lookup.json)"

if [[ -n "${close_token}" ]]; then
	cua-driver call click \
		"{\"session\":\"${cua_session}\",\"pid\":${app_pid},\"window_id\":${window_id},\"element_token\":\"${close_token}\"}" \
		>"${EVIDENCE}/gui-smoke-close-lookup.json"
	sleep 0.3
fi

cleanup_gui
app_pid=""

if grep -E 'panicked at| ERROR ' "${app_log}" >/dev/null 2>&1; then
	fail "unexpected panic or ERROR in gui-smoke-app.log"
fi
