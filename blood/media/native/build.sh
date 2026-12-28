#!/usr/bin/env bash
set -euo pipefail

ffmpeg_commit=af0e760de077e781286603f4da79b59923933ac2
faac_commit=fdfc7da3486674b26309b20e7726d945bff96468
faac_version=3.1.2
opus_version=1.6.1
opus_sha256=6ffcb593207be92584df15b32466ed64bbec99109f007c82205f0194572411a1

native="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
root="$(dirname "${native}")/build"
patch="${native}/patches/mov-chapter-start.patch"
jobs="${JOBS:-2}"
MACOSX_DEPLOYMENT_TARGET="$(sed -n 's|.*<key>LSMinimumSystemVersion</key><string>\(.*\)</string>.*|\1|p' "${native}/../../desktop/Info.plist")"
export MACOSX_DEPLOYMENT_TARGET="${MACOSX_DEPLOYMENT_TARGET:?no LSMinimumSystemVersion in Info.plist}"
cc="${CC:-cc}"

host="$(uname -sm)"
case "${host}" in
"Linux x86_64" | "Darwin arm64") ;;
*)
	printf 'error: unsupported host %s\n' "${host}" >&2
	exit 1
	;;
esac
if [[ -n "${FFMPEG_MARCH:-}${FFMPEG_MTUNE:-}" ]]; then
	printf 'error: unset FFMPEG_MARCH and FFMPEG_MTUNE; the build must stay portable\n' >&2
	exit 1
fi

sha256_of() {
	if command -v sha256sum >/dev/null; then sha256sum "$@"; else shasum -a 256 "$@"; fi | cut -d' ' -f1
}

identity="$({
	cat "${BASH_SOURCE[0]}" "${patch}"
	"${cc}" --version
	printf '%s\n' "${MACOSX_DEPLOYMENT_TARGET}"
} | git hash-object --stdin)"
if [[ "${1:-}" != --force && -f "${root}/identity" && "$(cat "${root}/identity")" == "${identity}" ]]; then
	printf 'abb.media native libraries are up to date\n'
	exit 0
fi

mkdir -p "${root}/src"
(cd "${native}/../build" && rm -rf identity include lib work && mkdir include lib work)

fetch_commit() {
	local name="$1" url="$2" commit="$3" dir="${root}/src/$1"
	if [[ ! -d "${dir}/.git" ]]; then git init -q "${dir}"; fi
	if ! git -C "${dir}" cat-file -e "${commit}^{commit}" 2>/dev/null; then
		git -C "${dir}" fetch -q --depth 1 "${url}" "${commit}"
	fi
	git -C "${dir}" checkout -q --force --detach "${commit}"
	git -C "${dir}" clean -qfdx
	if [[ "$(git -C "${dir}" rev-parse HEAD)" != "${commit}" ]]; then
		printf 'error: %s is not at %s\n' "${name}" "${commit}" >&2
		exit 1
	fi
}

fetch_commit ffmpeg https://github.com/FFmpeg/FFmpeg.git "${ffmpeg_commit}"
git -C "${root}/src/ffmpeg" apply "${patch}"
fetch_commit faac https://github.com/FreewareAdvancedAudio/faac.git "${faac_commit}"

opus_prefix="${ABB_OPUS_PREFIX:-${HOME}/.local/share/audiobook-boss/opus-${opus_version}}"
if [[ ! -f "${opus_prefix}/lib/libopus.a" ]]; then
	opus_prefix="${root}/work/opus-prefix"
	archive="${root}/src/opus-${opus_version}.tar.gz"
	if [[ ! -f "${archive}" ]]; then
		curl -fsSL -o "${archive}" "https://downloads.xiph.org/releases/opus/opus-${opus_version}.tar.gz"
	fi
	if [[ "$(sha256_of "${archive}")" != "${opus_sha256}" ]]; then
		rm -f "${archive}"
		printf 'error: checksum mismatch for libopus %s\n' "${opus_version}" >&2
		exit 1
	fi
	tar -xzf "${archive}" -C "${root}/work"
	(
		cd "${root}/work/opus-${opus_version}"
		./configure --quiet --prefix="${opus_prefix}" --enable-static --disable-shared --with-pic \
			--disable-doc --disable-extra-programs CC="${cc}"
		make -j"${jobs}" >/dev/null
		make install >/dev/null
	)
fi
export PKG_CONFIG_PATH="${opus_prefix}/lib/pkgconfig"
if [[ "$(pkg-config --modversion opus)" != "${opus_version}" ]]; then
	printf 'error: libopus %s is required\n' "${opus_version}" >&2
	exit 1
fi
cp "${opus_prefix}/lib/libopus.a" "${root}/lib/"

demuxers=aac,flac,matroska,mov,mp3,wav
muxers=adts,flac,matroska,mp3,mp4,wav
decoders=aac,ac3,adpcm_ima_wav,adpcm_ms,alac,eac3,flac,mjpeg,mp1float,mp2float,mp3float,opus
decoders+=,pcm_alaw,pcm_f32le,pcm_f64le,pcm_mulaw,pcm_s16be,pcm_s16le,pcm_s24be,pcm_s24le
decoders+=,pcm_s32be,pcm_s32le,pcm_u8,vorbis
encoders=aac,libopus
parsers=aac,flac,mjpeg,mpegaudio,opus,vorbis
bsfs=aac_adtstoasc
protocols="file"
selected="mov_muxer ac3_parser eac3_frame_merge_bsf pgs_frame_merge_bsf vp9_superframe_bsf"

platform=()
if [[ "${host}" == "Darwin arm64" ]]; then
	decoders+=,aac_at
	encoders+=,aac_at
	platform+=(--enable-audiotoolbox)
fi

mkdir -p "${root}/work/ffmpeg"
cd "${root}/work/ffmpeg"
"${root}/src/ffmpeg/configure" \
	--prefix="${root}/work/ffmpeg-prefix" --cc="${cc}" \
	--disable-debug --enable-static --disable-shared --enable-pic --enable-pthreads \
	--pkg-config-flags=--static --disable-autodetect --disable-programs --disable-doc \
	--disable-network --disable-avdevice --disable-avfilter --disable-swscale \
	--disable-everything --enable-libopus \
	--enable-demuxer="${demuxers}" --enable-muxer="${muxers}" --enable-decoder="${decoders}" \
	--enable-encoder="${encoders}" --enable-parser="${parsers}" --enable-bsf="${bsfs}" \
	--enable-protocol="${protocols}" ${platform[@]+"${platform[@]}"} >configure.log

{
	for list in demuxer:${demuxers} muxer:${muxers} decoder:${decoders} encoder:${encoders} \
		parser:${parsers} bsf:${bsfs} protocol:${protocols}; do
		tr ',' '\n' <<<"${list#*:}" | sed "s/\$/_${list%%:*}/"
	done
	tr ' ' '\n' <<<"${selected}"
} | tr '[:lower:]' '[:upper:]' | sort >expected.txt
sed -n 's/^#define CONFIG_\(.*\) 1$/\1/p' config_components.h | sort >enabled.txt
if ! diff expected.txt enabled.txt >&2; then
	printf 'error: configure enabled other components than build.sh lists\n' >&2
	exit 1
fi
if ! grep -q '^#define FFMPEG_LICENSE "LGPL version 2.1 or later"$' config.h; then
	printf 'error: FFmpeg would not be LGPL 2.1 or later\n' >&2
	exit 1
fi
make -j"${jobs}" >make.log 2>&1 || {
	tail -40 make.log >&2
	exit 1
}
make install >>make.log 2>&1
cp -R "${root}/work/ffmpeg-prefix/include/." "${root}/include/"
cp "${root}"/work/ffmpeg-prefix/lib/lib*.a "${root}/lib/"

faac_src="${root}/src/faac"
cat >"${root}/work/faac-config.h" <<CONFIG
#define PACKAGE "faac"
#define PACKAGE_VERSION "${faac_version}"
#define FAAC_SBR_DECIMATION 1
#define FAAC_ENCODER_SBR 1
#define FAAC_ENCODER_PS 0
#define FAAC_ENCODER_DRC 1
CONFIG
compile_slice() {
	local name="$1" prefix="$2" channels="$3" source
	shift 3
	local dir="${root}/work/${name}"
	mkdir -p "${dir}"
	for source in "$@"; do
		printf '%s\0' "${source}"
	done | xargs -0 -P "${jobs}" -I{} sh -c '
		"$1" -std=c11 -O3 -fPIC -fno-math-errno -DCOMMON_PREFIX="$2" -DMAX_CHANNELS="$3" \
			-include "$4/work/faac-config.h" -I"$5" -I"$5/include" -I"$5/common" \
			-c "$5/$6" -o "$7/$(printf %s "$6" | tr / _).o"' \
		sh "${cc}" "${prefix}" "${channels}" "${root}" "${faac_src}" {} "${dir}"
	ar rcs "${root}/lib/lib${name}.a" "${dir}"/*.o
}
common=(common/fft.c common/sbr_tables.c common/sfb_tables.c)
faac=(bitstream blockswitch channels cpu_compute faac filtbank frame huff2 huffdata quantize
	ratecontrol stereo tns util sbr sbr_analysis sbr_bitstream sbr_huff_tables resample drc
	drc_analyzer)
faad=(decoder bits asc huffman syntax dequant stereo tns imdct sbr ps sbr_dec_tables coupling)
faac=("${faac[@]/#/libfaac/}")
faad=("${faad[@]/#/libfaad/}")
compile_slice faac faac_ 2 "${faac[@]/%/.c}" "${common[@]}"
compile_slice faad3 faad_ 8 "${faad[@]/%/.c}" "${common[@]}"
cp "${faac_src}/include/faac.h" "${faac_src}/include/faad3.h" "${root}/include/"

rm -rf "${root}/work"
printf '%s\n' "${identity}" >"${root}/identity"
printf 'abb.media native libraries built in %s\n' "${root}"
