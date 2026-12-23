#!/usr/bin/env bash
set -euo pipefail

repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
tools_bin="${ABB_TOOLS_BIN:-$HOME/.local/share/audiobook-boss/bin}"
cargo_bin="${CARGO_HOME:-$HOME/.cargo}/bin"
export PATH="${tools_bin}:${HOME}/.cargo/bin:${cargo_bin}:${PATH}"

check_only=0
print_env_only=0
mode="all"

usage() {
	cat <<'USAGE'
Agent and CI setup for ABB. Idempotent. Never edits shell profiles; sets
this repo's core.hooksPath so commits and pushes run .githooks, unless a
Cursor wrapper already points .cursor-original-hooks-path at those hooks.
  bash scripts/setup.sh                 # tooling, rust, and supply-chain
  bash scripts/setup.sh tooling         # actionlint, shellcheck, zizmor, git hooks and Linux linkers
  bash scripts/setup.sh rust            # bundled FFmpeg build deps and source, pinned FFmpeg readback CLI, cargo fetch
  bash scripts/setup.sh supply-chain    # pinned cargo-deny
  bash scripts/setup.sh --check [mode]  # install nothing; exit nonzero if something is missing
                                        # (no mode checks tooling and rust, not supply-chain)
  bash scripts/setup.sh --print-env     # eval-able PATH and toolchain exports

rust installs nasm and builds static libopus for the engine's bundled FFmpeg
(cargo compiles the vendored revision on first use and caches it in target/),
GPUI's X11, Wayland, and Vulkan packages on Linux, and the pinned FFmpeg command-line build
for media-lane fixture readback.
USAGE
}

while [[ $# -gt 0 ]]; do
	case "$1" in
		--check) check_only=1 ;;
		--print-env) print_env_only=1 ;;
		tooling | rust | supply-chain)
			if [[ "${mode}" != all ]]; then
				printf 'error: pass one mode (tooling, rust, or supply-chain), or none for all\n' >&2
				exit 1
			fi
			mode="$1"
			;;
		-h | --help)
			usage
			exit 0
			;;
		*)
			printf 'error: unknown argument %s (expected tooling, rust, supply-chain, --check, or --print-env)\n' "$1" >&2
			exit 1
			;;
	esac
	shift
done

log() {
	printf '\n==> %s\n' "$*"
}

have() {
	command -v "$1" >/dev/null 2>&1
}

os_name() {
	uname -s
}

is_linux() {
	[[ "$(os_name)" == Linux ]]
}

is_darwin() {
	[[ "$(os_name)" == Darwin ]]
}

can_run_as_root() {
	[[ "$(id -u)" -eq 0 ]] || have sudo
}

run_as_root() {
	if [[ "$(id -u)" -eq 0 ]]; then
		"$@"
	elif have sudo; then
		sudo "$@"
	else
		printf 'error: %s requires root or sudo\n' "$1" >&2
		return 1
	fi
}

sha256_of() {
	if have sha256sum; then
		sha256sum "$1" | awk '{print $1}'
	else
		shasum -a 256 "$1" | awk '{print $1}'
	fi
}

hash_from_sums() {
	local sums="$1" asset="$2"
	awk -v asset="${asset}" '
		{
			name = $2
			sub(/^\*/, "", name)
			if (name == asset) {
				print $1
				exit
			}
		}
	' "${sums}"
}

fetch_verified() {
	local base="$1" asset="$2" sums="$3" dest="$4"
	local expected actual
	local curl_opts=(-fsSL --connect-timeout 20 --max-time 600 --retry 3 --retry-all-errors)
	curl "${curl_opts[@]}" -o "${dest}/${asset}" "${base}/${asset}"
	curl "${curl_opts[@]}" -o "${dest}/${sums}" "${base}/${sums}"
	expected="$(hash_from_sums "${dest}/${sums}" "${asset}")"
	actual="$(sha256_of "${dest}/${asset}")"
	if [[ -z "${expected}" || "${expected}" != "${actual}" ]]; then
		printf 'error: checksum mismatch for %s\n' "${asset}" >&2
		exit 1
	fi
}

pinned_rust_channel() {
	local file="${repo_root}/rust-toolchain.toml" channel
	if [[ ! -f "${file}" ]]; then
		printf 'error: missing %s\n' "${file}" >&2
		exit 1
	fi
	channel="$(sed -n 's/^channel[[:space:]]*=[[:space:]]*"\([^"]*\)".*/\1/p' "${file}" | head -n1)"
	if [[ -z "${channel}" ]]; then
		printf 'error: %s has no channel\n' "${file}" >&2
		exit 1
	fi
	printf '%s\n' "${channel}"
}

ffmpeg_major() {
	local bin="$1"
	"${bin}" -version 2>&1 | awk '
		$2 == "version" {
			v = $3
			sub(/^n/, "", v)
			split(v, parts, ".")
			if (parts[1] ~ /^[0-9]+$/) print parts[1]
			exit
		}
	' || true
}

brew_ffmpeg_cli() {
	local name="$1" prefix
	is_darwin || return 1
	have brew || return 1
	prefix="$(brew --prefix ffmpeg 2>/dev/null)" || return 1
	[[ -x "${prefix}/bin/${name}" ]] || return 1
	printf '%s\n' "${prefix}/bin/${name}"
}

ffmpeg_version_token() {
	local bin="$1"
	"${bin}" -version 2>&1 | awk '$2 == "version" { print $3; exit }' || true
}

ffmpeg_cli_matches_pin() {
	local token="$1"
	[[ "${token}" == "${ffmpeg_cli_build}" || "${token}" == "${ffmpeg_cli_build}-"* ]]
}

tools_readback_ok() {
	local bin="$1"
	[[ -x "${bin}" && "$(ffmpeg_major "${bin}")" == 9 ]]
}

ffmpeg_bin() {
	local candidate
	candidate="${tools_bin}/ffmpeg"
	if tools_readback_ok "${candidate}"; then
		printf '%s\n' "${candidate}"
		return 0
	fi
	if candidate="$(brew_ffmpeg_cli ffmpeg)" && [[ "$(ffmpeg_major "${candidate}")" == 9 ]]; then
		printf '%s\n' "${candidate}"
		return 0
	fi
	if have ffmpeg && [[ "$(ffmpeg_major ffmpeg)" == 9 ]]; then
		command -v ffmpeg
		return 0
	fi
	return 1
}

ffprobe_bin() {
	local candidate
	candidate="${tools_bin}/ffprobe"
	if tools_readback_ok "${candidate}"; then
		printf '%s\n' "${candidate}"
		return 0
	fi
	if candidate="$(brew_ffmpeg_cli ffprobe)" && [[ "$(ffmpeg_major "${candidate}")" == 9 ]]; then
		printf '%s\n' "${candidate}"
		return 0
	fi
	if have ffprobe && [[ "$(ffmpeg_major ffprobe)" == 9 ]]; then
		command -v ffprobe
		return 0
	fi
	return 1
}

missing=0

ok() {
	printf 'OK      %s\n' "$*"
}

need() {
	printf 'MISSING %s\n' "$*"
	missing=1
}

want_tooling() {
	[[ "${mode}" == all || "${mode}" == tooling ]]
}

want_rust() {
	[[ "${mode}" == all || "${mode}" == rust ]]
}

want_supply_chain() {
	[[ "${mode}" == all || "${mode}" == supply-chain ]]
}

cargo_deny_version=0.22.2

installed_cargo_tool_version() {
	cargo "$1" --version 2>/dev/null | awk 'NR == 1 {print $NF; exit}'
}

check_supply_chain() {
	if [[ "$(installed_cargo_tool_version deny)" == "${cargo_deny_version}" ]]; then
		ok "cargo-deny ${cargo_deny_version}"
	else
		need "cargo-deny ${cargo_deny_version} (run: bash scripts/setup.sh supply-chain)"
	fi
}

owns_git_hooks() {
	[[ -e "${repo_root}/.git" ]] &&
		[[ "$(git -C "${repo_root}" rev-parse --show-toplevel)" == "$(cd "${repo_root}" && pwd -P)" ]]
}

git_hooks_installed() {
	local root="${1:-${repo_root}}"
	local hooks original
	hooks="$(git -C "${root}" config --local --get core.hooksPath || true)"
	if [[ -z "${hooks}" ]]; then
		return 1
	fi
	if [[ "${hooks}" != /* ]]; then
		hooks="${root}/${hooks}"
	fi
	if [[ "${hooks}" == "${root}/.githooks" ]]; then
		return 0
	fi
	if [[ ! -f "${hooks}/.cursor-original-hooks-path" ]]; then
		return 1
	fi
	original="$(tr -d '[:space:]' <"${hooks}/.cursor-original-hooks-path")"
	if [[ "${original}" != /* ]]; then
		original="${root}/${original}"
	fi
	[[ "${original}" == "${root}/.githooks" ]]
}

zizmor_version=1.33.1

zizmor_ready() {
	[[ -x "${tools_bin}/zizmor" && "$("${tools_bin}/zizmor" --version)" == "zizmor ${zizmor_version}" ]]
}

linux_linkers=(clang mold)

check_tooling() {
	if is_linux; then
		local absent
		absent="$(missing_apt_packages "${linux_linkers[@]}")"
		if [[ -n "${absent}" ]]; then
			need "Linux linkers ${absent//$'\n'/ } (run: bash scripts/setup.sh tooling)"
		else
			ok "Linux linkers"
		fi
	fi
	if have actionlint; then
		ok "actionlint"
	else
		need "actionlint (run: bash scripts/setup.sh tooling)"
	fi
	if have shellcheck; then
		ok "shellcheck"
	elif is_linux; then
		need "shellcheck (run as root or with sudo: bash scripts/setup.sh tooling)"
	else
		need "shellcheck (run: bash scripts/setup.sh tooling)"
	fi
	if zizmor_ready; then
		ok "zizmor ${zizmor_version}"
	else
		need "zizmor ${zizmor_version} (run: bash scripts/setup.sh tooling)"
	fi
	owns_git_hooks || return 0
	if git_hooks_installed "${repo_root}"; then
		ok "git hooks"
	else
		need "git hooks (run: bash scripts/setup.sh tooling)"
	fi
}

linux_rust_packages=(
	build-essential "${linux_linkers[@]}" nasm pkg-config
	libxkbcommon-dev libxkbcommon-x11-dev libxcb1-dev libwayland-dev
	libfontconfig1-dev libvulkan-dev
	shellcheck
)

missing_apt_packages() {
	local pkg
	for pkg in "$@"; do
		if ! grep -q 'install ok installed' < <(dpkg-query -W -f='${Status}' "${pkg}" 2>/dev/null); then
			printf '%s\n' "${pkg}"
		fi
	done
}

check_rust() {
	local ffprobe_path ffmpeg_path required_rust rustc_ver
	required_rust="$(pinned_rust_channel)"
	if have rustc && have cargo; then
		rustc_ver="$(
			cd "${repo_root}" && rustc --version | awk '{print $2}'
		)"
		if [[ "${rustc_ver}" == "${required_rust}" || "${rustc_ver}" == "${required_rust}".* ]]; then
			ok "rustc ${rustc_ver}"
		else
			need "rustc ${required_rust} (found ${rustc_ver:-none}; rust-toolchain.toml). Add \$HOME/.cargo/bin to PATH so rustup wins over a distro rustc"
		fi
	else
		need "rustc and cargo ${required_rust} (rust-toolchain.toml). Install rustup from https://rustup.rs"
	fi
	if cargo fmt --version >/dev/null 2>&1; then
		ok "rustfmt"
	else
		need "rustfmt (rust-toolchain.toml component)"
	fi
	if cargo clippy -V >/dev/null 2>&1; then
		ok "clippy"
	else
		need "clippy (rust-toolchain.toml component)"
	fi
	if have nasm; then
		ok "nasm"
	else
		need "nasm (run: bash scripts/setup.sh rust)"
	fi
	if opus_installed; then
		ok "libopus ${opus_version}"
	else
		need "libopus ${opus_version} (run: bash scripts/setup.sh rust)"
	fi
	if ffmpeg_path="$(ffmpeg_bin)"; then
		ok "ffmpeg readback (${ffmpeg_path})"
	else
		need "pinned FFmpeg readback CLI (run: bash scripts/setup.sh rust)"
	fi
	if ffprobe_path="$(ffprobe_bin)"; then
		ok "ffprobe readback (${ffprobe_path})"
	else
		need "pinned FFmpeg readback CLI (run: bash scripts/setup.sh rust)"
	fi
	if is_linux; then
		local missing_packages
		mapfile -t missing_packages < <(missing_apt_packages "${linux_rust_packages[@]}")
		if [[ ${#missing_packages[@]} -eq 0 ]]; then
			ok "Linux build and GPUI packages"
		else
			need "Linux packages ${missing_packages[*]} (run as root or with sudo: bash scripts/setup.sh rust)"
		fi
	fi
}

path_with_first() {
	local first="$1" rest="$2:" entry
	local joined="${first}"
	while [[ -n "${rest}" ]]; do
		entry="${rest%%:*}"
		rest="${rest#*:}"
		if [[ -n "${entry}" && "${entry}" != "${first}" ]]; then
			joined="${joined}:${entry}"
		fi
	done
	printf '%s\n' "${joined}"
}

print_env() {
	local ffmpeg ffprobe ffmpeg_dir pkg_config_path
	pkg_config_path="$(path_with_first "$(opus_prefix)/lib/pkgconfig" "${PKG_CONFIG_PATH:-}")"
	printf 'export PKG_CONFIG_PATH=%q\n' "${pkg_config_path}"
	printf 'export ABB_OPUS_VERSION=%q\n' "${opus_version}"
	printf 'export ABB_OPUS_SHA256=%q\n' "${opus_sha256}"
	printf 'export ABB_OPUS_PREFIX=%q\n' "$(opus_prefix)"
	if ffmpeg="$(ffmpeg_bin)"; then
		printf 'export ABB_FFMPEG=%q\n' "${ffmpeg}"
		ffmpeg_dir="$(dirname "${ffmpeg}")"
		if [[ ":${PATH}:" != *":${ffmpeg_dir}:"* ]]; then
			PATH="${ffmpeg_dir}:${PATH}"
		fi
	fi
	if ffprobe="$(ffprobe_bin)"; then
		printf 'export ABB_FFPROBE=%q\n' "${ffprobe}"
	fi
	printf 'export PATH=%q\n' "${PATH}"
}

print_path_line() {
	local brew_ffmpeg_bin rustup_bin="${HOME}/.cargo/bin"
	printf '\nAdd to PATH (this script never edits shell profiles):\n'
	printf '  eval "$(scripts/setup.sh --print-env)"\n'
	if [[ -n "${GITHUB_PATH:-}" ]]; then
		printf '%s\n' "${tools_bin}" >>"${GITHUB_PATH}"
		if [[ -x "${rustup_bin}/rustup" || -x "${rustup_bin}/rustc" ]]; then
			printf '%s\n' "${rustup_bin}" >>"${GITHUB_PATH}"
		fi
		if brew_ffmpeg_bin="$(brew_ffmpeg_cli ffmpeg)"; then
			printf '%s\n' "$(dirname "${brew_ffmpeg_bin}")" >>"${GITHUB_PATH}"
		fi
	fi
}

ffmpeg_cli_release=autobuild-2026-11-30-12-45
ffmpeg_cli_build=n9.1-7-gb19b76de55
ffmpeg_cli_branch=9.1
opus_version=1.6.1
opus_sha256=6ffcb593207be92584df15b32466ed64bbec99109f007c82205f0194572411a1

opus_prefix() {
	printf '%s\n' "$(dirname "${tools_bin}")/opus-${opus_version}"
}

opus_installed() {
	local pc
	pc="$(opus_prefix)/lib/pkgconfig"
	[[ -f "$(opus_prefix)/lib/libopus.a" ]] && have pkg-config &&
		PKG_CONFIG_PATH="${pc}" pkg-config --exists opus &&
		[[ "$(PKG_CONFIG_PATH="${pc}" pkg-config --modversion opus)" == "${opus_version}" ]]
}

if [[ "${print_env_only}" -eq 1 ]]; then
	print_env
	exit 0
fi

if [[ "${check_only}" -eq 1 ]]; then
	if want_tooling; then
		check_tooling
	fi
	if want_rust; then
		check_rust
	fi
	if [[ "${mode}" == supply-chain ]]; then
		check_supply_chain
	fi
	print_path_line
	if [[ "${missing}" -ne 0 ]]; then
		if [[ "${mode}" == all ]]; then
			printf '\nInstall with: bash scripts/setup.sh\n' >&2
		else
			printf '\nInstall with: bash scripts/setup.sh %s\n' "${mode}" >&2
		fi
		exit 1
	fi
	exit 0
fi

brew_pkgs() {
	export HOMEBREW_NO_AUTO_UPDATE=1
	export HOMEBREW_NO_ANALYTICS=1
	log "Installing Homebrew packages: $*"
	brew install "$@"
}

apt_install() {
	local apt_opts=(-o Acquire::Retries=3 -o Acquire::http::Timeout=30 -o Acquire::https::Timeout=30)
	run_as_root apt-get "${apt_opts[@]}" update -q
	run_as_root env DEBIAN_FRONTEND=noninteractive NEEDRESTART_MODE=a apt-get "${apt_opts[@]}" \
		-o Dpkg::Options::=--force-unsafe-io install -y -q --no-install-recommends "$@"
}

ensure_download_tools() {
	is_linux || return 0
	if have curl && have xz && [[ -s /etc/ssl/certs/ca-certificates.crt ]]; then
		return
	fi
	log "Installing download tools"
	apt_install ca-certificates curl xz-utils
}

install_linux_packages() {
	local missing
	mapfile -t missing < <(missing_apt_packages "$@")
	if [[ ${#missing[@]} -eq 0 ]]; then
		return
	fi
	log "Installing Linux packages: ${missing[*]}"
	apt_install "${missing[@]}"
}

install_linux_shellcheck() {
	if have shellcheck; then
		return
	fi
	log "Installing shellcheck"
	apt_install shellcheck
}

install_rust_packages() {
	if is_linux; then
		install_linux_packages "${linux_rust_packages[@]}"
	elif is_darwin; then
		brew_pkgs pkg-config nasm shellcheck actionlint
	else
		printf 'error: setup.sh supports Linux and macOS\n' >&2
		exit 1
	fi
}

ensure_opus() {
	local prefix tmp stage
	if opus_installed; then
		log "Using libopus ${opus_version}"
		return
	fi
	prefix="$(opus_prefix)"
	tmp="$(mktemp -d)"
	log "Building libopus ${opus_version} into ${prefix}"
	curl -fsSL --connect-timeout 20 --max-time 600 --retry 3 --retry-all-errors \
		-o "${tmp}/opus.tar.gz" "https://downloads.xiph.org/releases/opus/opus-${opus_version}.tar.gz"
	if [[ "$(sha256_of "${tmp}/opus.tar.gz")" != "${opus_sha256}" ]]; then
		printf 'error: checksum mismatch for libopus %s\n' "${opus_version}" >&2
		exit 1
	fi
	tar -xzf "${tmp}/opus.tar.gz" -C "${tmp}"
	stage="${tmp}/stage"
	(
		cd "${tmp}/opus-${opus_version}"
		CFLAGS="-O2" ./configure --disable-shared --enable-static --disable-doc \
			--prefix="${prefix}" --libdir="${prefix}/lib"
		make -j"$(getconf _NPROCESSORS_ONLN || printf 1)"
		make install DESTDIR="${stage}"
	)
	strip -S "${stage}${prefix}/lib/libopus.a"
	rm -rf "${prefix}"
	mkdir -p "$(dirname "${prefix}")"
	mv "${stage}${prefix}" "${prefix}"
	rm -rf "${tmp}"
}

pinned_readback_installed() {
	local ff="${tools_bin}/ffmpeg" fp="${tools_bin}/ffprobe"
	[[ -x "${ff}" && -x "${fp}" ]] || return 1
	ffmpeg_cli_matches_pin "$(ffmpeg_version_token "${ff}")" \
		&& ffmpeg_cli_matches_pin "$(ffmpeg_version_token "${fp}")"
}

ensure_readback_cli() {
	if is_darwin; then
		local brew_ffmpeg brew_ffprobe
		if ffmpeg_bin >/dev/null && ffprobe_bin >/dev/null; then
			log "Using FFmpeg 9 readback CLI"
			return
		fi
		brew_pkgs ffmpeg
		hash -r 2>/dev/null || true
		if ffmpeg_bin >/dev/null && ffprobe_bin >/dev/null; then
			log "Using FFmpeg 9 readback CLI"
			return
		fi
		printf 'error: Homebrew ffmpeg is not major version 9\n' >&2
		printf 'command -v ffmpeg: %s\n' "$(command -v ffmpeg 2>/dev/null || printf missing)" >&2
		printf 'command -v ffprobe: %s\n' "$(command -v ffprobe 2>/dev/null || printf missing)" >&2
		printf 'brew --prefix ffmpeg: %s\n' "$(brew --prefix ffmpeg 2>/dev/null || printf missing)" >&2
		if brew_ffmpeg="$(brew_ffmpeg_cli ffmpeg)"; then
			printf 'brew ffmpeg -version: %s\n' "$("${brew_ffmpeg}" -version 2>&1 | awk 'NR==1 {print; exit}')" >&2
		fi
		if brew_ffprobe="$(brew_ffmpeg_cli ffprobe)"; then
			printf 'brew ffprobe -version: %s\n' "$("${brew_ffprobe}" -version 2>&1 | awk 'NR==1 {print; exit}')" >&2
		fi
		if have ffmpeg; then
			printf 'PATH ffmpeg -version: %s\n' "$(ffmpeg -version 2>&1 | awk 'NR==1 {print; exit}')" >&2
		fi
		exit 1
	fi
	if pinned_readback_installed; then
		log "Using FFmpeg readback CLI ${ffmpeg_cli_build}"
		return
	fi
	local asset tmp
	case "$(uname -m)" in
		x86_64) asset="ffmpeg-${ffmpeg_cli_build}-linux64-gpl-${ffmpeg_cli_branch}.tar.xz" ;;
		aarch64 | arm64) asset="ffmpeg-${ffmpeg_cli_build}-linuxarm64-gpl-${ffmpeg_cli_branch}.tar.xz" ;;
		*)
			printf 'error: no FFmpeg CLI build for CPU %s\n' "$(uname -m)" >&2
			exit 1
			;;
	esac
	tmp="$(mktemp -d)"
	log "Installing FFmpeg readback CLI ${ffmpeg_cli_build} into ${tools_bin}"
	fetch_verified "https://github.com/FFmpeg-Builds/FFmpeg-Builds/releases/download/${ffmpeg_cli_release}" \
		"${asset}" checksums.sha256 "${tmp}"
	tar -xJf "${tmp}/${asset}" -C "${tmp}"
	mkdir -p "${tools_bin}"
	install -m 755 "${tmp}/${asset%.tar.xz}/bin/ffmpeg" "${tmp}/${asset%.tar.xz}/bin/ffprobe" "${tools_bin}/"
	rm -rf "${tmp}"
}

actionlint_version=1.7.12

ensure_actionlint() {
	local current=""
	if have actionlint; then
		current="$(actionlint -version | awk 'NR==1 {print; exit}')"
		if [[ "${current}" == "${actionlint_version}" ]]; then
			return
		fi
	fi
	if is_darwin; then
		brew_pkgs actionlint
		return
	fi
	local arch tmp asset
	case "$(uname -m)" in
		x86_64) arch=amd64 ;;
		aarch64 | arm64) arch=arm64 ;;
		*)
			printf 'error: no actionlint build for CPU %s\n' "$(uname -m)" >&2
			exit 1
			;;
	esac
	asset="actionlint_${actionlint_version}_linux_${arch}.tar.gz"
	tmp="$(mktemp -d)"
	log "Installing actionlint ${actionlint_version} into ${tools_bin}"
	fetch_verified "https://github.com/rhysd/actionlint/releases/download/v${actionlint_version}" \
		"${asset}" "actionlint_${actionlint_version}_checksums.txt" "${tmp}"
	tar -xzf "${tmp}/${asset}" -C "${tmp}" actionlint
	mkdir -p "${tools_bin}"
	install -m 755 "${tmp}/actionlint" "${tools_bin}/"
	rm -rf "${tmp}"
}

ensure_shellcheck() {
	if have shellcheck; then
		return
	fi
	if is_linux; then
		if ! can_run_as_root; then
			log "Skipping shellcheck: apt needs root or sudo. Only the tooling lane uses it."
			return
		fi
		install_linux_shellcheck
	elif is_darwin; then
		brew_pkgs shellcheck
	else
		printf 'error: no shellcheck install for %s\n' "$(os_name)" >&2
		exit 1
	fi
}

ensure_zizmor() {
	local triple sha256
	if zizmor_ready; then
		log "Using zizmor ${zizmor_version}"
		return
	fi
	case "$(uname -s)-$(uname -m)" in
		Darwin-arm64)
			triple=aarch64-apple-darwin
			sha256=68516d45723aac36e9c87c47d56e8418009fcb919c6ceb44514d85b9d0c1c011
			;;
		Darwin-x86_64)
			triple=x86_64-apple-darwin
			sha256=8b609d38243c6dd6ddd29bf93d02d886eb507383fe4735b1cde73e66e4de4f29
			;;
		Linux-x86_64)
			triple=x86_64-unknown-linux-gnu
			sha256=3e6a301c7a820a2501915f5a9de8c0486da82bdec7965f068477538a98743d43
			;;
		Linux-aarch64 | Linux-arm64)
			triple=aarch64-unknown-linux-gnu
			sha256=aa487c792a7cbbe86e4f8dccd3b66de33b3b51813c090aaa0842d7ea08a3fc35
			;;
		*)
			printf 'error: no zizmor release for %s %s\n' "$(uname -s)" "$(uname -m)" >&2
			exit 1
			;;
	esac
	install_pinned_binary zizmor "${zizmor_version}" \
		"https://github.com/zizmorcore/zizmor/releases/download/v${zizmor_version}/zizmor-${triple}.tar.gz" \
		"${sha256}"
}

install_pinned_binary() {
	local tool="$1" version="$2" url="$3" sha256="$4" tmp
	tmp="$(mktemp -d)"
	log "Installing ${tool} ${version} into ${tools_bin}"
	curl -fsSL --connect-timeout 20 --max-time 600 --retry 3 --retry-all-errors -o "${tmp}/archive.tgz" "${url}"
	if [[ "$(sha256_of "${tmp}/archive.tgz")" != "${sha256}" ]]; then
		printf 'error: checksum mismatch for %s\n' "${url}" >&2
		exit 1
	fi
	tar -xzf "${tmp}/archive.tgz" -C "${tmp}"
	mkdir -p "${tools_bin}"
	install -m 755 "$(find "${tmp}" -type f -name "${tool}" | head -n 1)" "${tools_bin}/"
	rm -rf "${tmp}"
}

ensure_cargo_deny() {
	local triple sha256
	if [[ "$(installed_cargo_tool_version deny)" == "${cargo_deny_version}" ]]; then
		log "Using cargo-deny ${cargo_deny_version}"
		return
	fi
	case "$(uname -s)-$(uname -m)" in
		Linux-x86_64)
			triple=x86_64-unknown-linux-musl
			sha256=9f831cfb5d03a5093c0810091a7bd3b5e4724a1288cbe5718d8ce8cef2590adf
			;;
		Linux-aarch64 | Linux-arm64)
			triple=aarch64-unknown-linux-musl
			sha256=e35a08517fd126a360361b316af76fbbbb55e608ce765010a9b5a537851b80fd
			;;
		Darwin-arm64)
			triple=aarch64-apple-darwin
			sha256=901e729e66a544985d85762b75d6e109e06a67372c8176a4faf7ef30ec2468cd
			;;
		*)
			printf 'error: no cargo-deny release for %s %s\n' "$(uname -s)" "$(uname -m)" >&2
			exit 1
			;;
	esac
	install_pinned_binary cargo-deny "${cargo_deny_version}" \
		"https://github.com/EmbarkStudios/cargo-deny/releases/download/${cargo_deny_version}/cargo-deny-${cargo_deny_version}-${triple}.tar.gz" \
		"${sha256}"
}

ensure_ffmpeg_source() {
	if [[ -n "${CI:-}" ]]; then
		log "Skipping the offline FFmpeg source: CI has the network and restores built FFmpeg trees"
		return
	fi
	local commit mirror
	commit="$(tr -d '[:space:]' <"${repo_root}/vendor/ffmpeg-sys-next/ffmpeg-revision")"
	mirror="${CARGO_TARGET_DIR:-${repo_root}/target}/abb-ffmpeg-source/${commit}.git"
	if git -C "${mirror}" cat-file -e "${commit}^{commit}" 2>/dev/null; then
		log "Using FFmpeg source ${commit}"
		return
	fi
	log "Fetching FFmpeg source ${commit} for offline builds"
	rm -rf "$(dirname "${mirror}")"
	git init -q --bare "${mirror}"
	git -C "${mirror}" fetch -q --depth=1 https://github.com/FFmpeg/FFmpeg "${commit}"
	git -C "${mirror}" update-ref refs/heads/pinned "${commit}"
}

install_git_hooks() {
	owns_git_hooks || return 0
	if ! git_hooks_installed "${repo_root}"; then
		log "Installing git hooks (core.hooksPath .githooks)"
		git -C "${repo_root}" config core.hooksPath .githooks
	fi
}

require_prerequisites() {
	if is_darwin && [[ "$(uname -m)" != arm64 ]]; then
		printf 'error: ABB supports Apple Silicon Macs only (README, Build from source).\n' >&2
		exit 1
	fi
	if is_darwin && ! have brew; then
		printf 'error: Homebrew is required on macOS. Install it from https://brew.sh, then rerun.\n' >&2
		exit 1
	fi
	if want_rust && ! have cargo; then
		printf 'error: Rust is missing. Install rustup from https://rustup.rs (it reads rust-toolchain.toml), then rerun.\n' >&2
		exit 1
	fi
}

require_prerequisites
ensure_download_tools
if is_linux && ! want_rust; then
	install_linux_packages "${linux_linkers[@]}"
fi
install_git_hooks

if want_tooling; then
	ensure_actionlint
	ensure_shellcheck
	ensure_zizmor
fi

if want_rust; then
	install_rust_packages
	ensure_opus
	ensure_readback_cli
	log "Fetching Cargo crates"
	(cd "${repo_root}" && cargo fetch --locked)
	ensure_ffmpeg_source
fi

if want_supply_chain; then
	ensure_cargo_deny
fi

print_path_line
