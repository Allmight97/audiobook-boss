#!/usr/bin/env bash
set -euo pipefail
source "$(dirname "$0")/../lib.sh"

duration_of() {
	ffprobe -hide_banner -loglevel error -show_entries format=duration -of default=nw=1:nk=1 "$1"
}

chapter_count_of() {
	ffprobe -hide_banner -loglevel error -show_chapters -show_entries chapter=start_time -of csv=p=0 "$1" |
		awk 'NF { n++ } END { print n + 0 }'
}

within_tolerance() {
	awk -v a="$1" -v b="$2" -v t="$3" 'BEGIN { d = a - b; if (d < 0) d = -d; exit d > t }'
}

work="${INPUTS}/synthetic"
mkdir -p "${work}"

part1="${work}/part1.mp3"
part2="${work}/part2.mp3"
book="${work}/book.m4b"
meta="${work}/chapters.ffmeta"

cat >"${meta}" <<'EOF'
;FFMETADATA1
title=Synthetic Original
artist=Synth Author
album=Synthetic Original

[CHAPTER]
TIMEBASE=1/1000
START=0
END=1500
title=Chapter 1

[CHAPTER]
TIMEBASE=1/1000
START=1500
END=3000
title=Chapter 2
EOF

ffmpeg -hide_banner -loglevel error -y -f lavfi -i "sine=frequency=440:duration=2" -c:a libmp3lame -b:a 128k -ar 44100 -ac 1 "${part1}"
ffmpeg -hide_banner -loglevel error -y -f lavfi -i "sine=frequency=660:duration=2" -c:a libmp3lame -b:a 128k -ar 44100 -ac 1 "${part2}"
ffmpeg -hide_banner -loglevel error -y -f lavfi -i "sine=frequency=520:duration=3" -i "${meta}" \
	-map 0:a -map_metadata 1 -c:a aac -b:a 64k -ar 44100 -ac 1 -f ipod "${book}"

editable="${work}/editable.m4b"
cp "${book}" "${editable}"
abb_dev synthetic-save --set "title=Edited Title" --set "author=Edited Author" --save "${editable}" \
	>"${EVIDENCE}/synthetic-save.txt" 2>&1
[[ "$(format_tag "${editable}" title)" == "Edited Title" ]] || fail "save did not persist title"
[[ "$(format_tag "${editable}" artist)" == "Edited Author" ]] || fail "save did not persist author"
abb_dev synthetic-save-reimport --json "${editable}" >"${EVIDENCE}/synthetic-save-reimport.json"

out_preserve="${work}/out-preserve"
abb_dev synthetic-preserve --intent preserve --out "${out_preserve}" --export "${book}" \
	>"${EVIDENCE}/synthetic-preserve.txt" 2>&1
preserved="$(find "${out_preserve}" -type f -name '*.m4b')"
[[ -n "${preserved}" && "$(printf '%s\n' "${preserved}" | wc -l)" -eq 1 ]] ||
	fail "preserve expected one m4b, found: ${preserved}"
within_tolerance "$(duration_of "${book}")" "$(duration_of "${preserved}")" 0.25 ||
	fail "preserve duration drifted"
[[ "$(chapter_count_of "${preserved}")" -eq 2 ]] || fail "preserve lost chapters"
abb_dev synthetic-preserve-reimport --json "${preserved}" >"${EVIDENCE}/synthetic-preserve-reimport.json"

parity_ref="${EVIDENCE}/synthetic-parity.json"
out_preserve_2="${work}/out-preserve-2"
abb_dev synthetic-preserve-2 --intent preserve --out "${out_preserve_2}" --export "${book}" \
	>"${EVIDENCE}/synthetic-preserve-2.txt" 2>&1
preserved_2="$(find "${out_preserve_2}" -type f -name '*.m4b')"
[[ -n "${preserved_2}" && "$(printf '%s\n' "${preserved_2}" | wc -l)" -eq 1 ]] ||
	fail "second preserve expected one m4b, found: ${preserved_2}"
abb_dev_parity record "${preserved}" --reference "${parity_ref}" \
	>"${EVIDENCE}/synthetic-parity-record.txt" 2>&1
abb_dev_parity check "${preserved_2}" --reference "${parity_ref}" \
	>"${EVIDENCE}/synthetic-parity-check.txt" 2>&1

out_encode="${work}/out-encode"
abb_dev synthetic-encode --intent encode --format m4b --bitrate 64 --out "${out_encode}" --export "${book}" \
	>"${EVIDENCE}/synthetic-encode.txt" 2>&1
encoded="$(find "${out_encode}" -type f -name '*.m4b')"
[[ -n "${encoded}" && "$(printf '%s\n' "${encoded}" | wc -l)" -eq 1 ]] ||
	fail "encode expected one m4b, found: ${encoded}"
within_tolerance "$(duration_of "${book}")" "$(duration_of "${encoded}")" 0.25 ||
	fail "encode duration drifted"
[[ "$(chapter_count_of "${encoded}")" -eq 2 ]] || fail "encode lost chapters"
abb_dev synthetic-encode-reimport --json "${encoded}" >"${EVIDENCE}/synthetic-encode-reimport.json"

out_merge="${work}/out-merge"
abb_dev synthetic-merge --merge --set "title=Merged Synth" --set "author=Synth Author" \
	--format m4b --intent encode --out "${out_merge}" --export "${part1}" "${part2}" \
	>"${EVIDENCE}/synthetic-merge.txt" 2>&1
merged="$(find "${out_merge}" -type f -name '*.m4b')"
[[ -n "${merged}" && "$(printf '%s\n' "${merged}" | wc -l)" -eq 1 ]] ||
	fail "merge expected one m4b, found: ${merged}"
within_tolerance "4.0" "$(duration_of "${merged}")" 0.35 ||
	fail "merge duration unexpected: $(duration_of "${merged}")"
[[ "$(chapter_count_of "${merged}")" -eq 2 ]] ||
	fail "merge expected 2 chapters, got $(chapter_count_of "${merged}")"
abb_dev synthetic-merge-reimport --json "${merged}" >"${EVIDENCE}/synthetic-merge-reimport.json"

abb_dev synthetic-collision --merge --set "title=Merged Synth" --set "author=Synth Author" \
	--format m4b --intent encode --on-collision rename --out "${out_merge}" --export "${part1}" "${part2}" \
	>"${EVIDENCE}/synthetic-collision.txt" 2>&1
collision_count="$(find "${out_merge}" -type f -name '*.m4b' | wc -l | awk '{ print $1 }')"
[[ "${collision_count}" -eq 2 ]] ||
	fail "collision rename expected 2 m4b files, found ${collision_count}"
