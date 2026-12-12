import { execFileSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import path from 'node:path';
import { parseArgs } from 'node:util';
import { commentFindings, isPolicyFile } from './comment-policy';
import { repoVersionReleaseFindings } from './version-files';

export interface Finding {
	file: string;
	line: number;
	message: string;
}

interface Rule {
	appliesTo: (file: string) => boolean;
	comment?: RegExp;
	recorded?: (file: string, line: string) => boolean;
	findIn: (line: string, insideCapture: boolean) => string | null;
	message: string;
}

interface LineRecord {
	file: string;
	anchor: string;
	reason: string;
}

const OWNED_SHELL = (file: string) =>
	(file.endsWith('.sh') && !file.startsWith('vendor/')) || file.startsWith('.githooks/');
const OWNED_RUST = (file: string) => file.endsWith('.rs') && !file.startsWith('vendor/');
const RUST_TEST_FILE = (file: string) =>
	/(^|\/|_)tests\.rs$/.test(file) || /(^|\/)(tests|test_cases)\//.test(file);
const ENGINE_TIER_SOURCES = ['crates/abb-engine/src/', 'crates/abb-media-pipeline/src/'];
const ENGINE_TIER_SOURCE = (file: string) =>
	ENGINE_TIER_SOURCES.some((root) => file.startsWith(root));
const FAAC_AND_FAAD_ADAPTERS = new Set([
	'crates/abb-media-pipeline/src/audio/processor/encoder/faac.rs',
	'crates/abb-media-pipeline/src/audio/processor/faad_decoder.rs',
]);
const ENGINE_OUTSIDE_CODEC_ADAPTERS = (file: string) =>
	OWNED_RUST(file) &&
	!RUST_TEST_FILE(file) &&
	ENGINE_TIER_SOURCE(file) &&
	!FAAC_AND_FAAD_ADAPTERS.has(file);
const SOLID_SOURCE = (file: string) => file.startsWith('src/') && file.endsWith('.tsx');
const DESTRUCTURED_PROPS =
	/\bfunction [A-Z]\w*\s*\(\s*\{|\b(?:const|let) [A-Z]\w*\s*=\s*\(\s*\{|\b(?:const|let)\s*\{[^}]*\}\s*=\s*props\b/;
const ENGINE_DIR = (dir: string) => (file: string) =>
	OWNED_RUST(file) &&
	!RUST_TEST_FILE(file) &&
	ENGINE_TIER_SOURCES.some((root) => file.startsWith(`${root}${dir}/`));
const PURE_CORE = (file: string) =>
	OWNED_RUST(file) && !RUST_TEST_FILE(file) && /^crates\/abb-[a-z-]+-core\/src\//.test(file);
const PROCESSING_SOURCE = (file: string) =>
	file === 'crates/abb-media-pipeline/src/processing.rs' || ENGINE_DIR('processing')(file);
const FRONTEND_TEST = (file: string) => /^src\/.*\.test\.tsx?$/.test(file);
const FORMAT_CLASSIFIER_HOMES = new Set([
	'crates/abb-media-pipeline/src/metadata/container.rs',
	'crates/abb-media-pipeline/src/audio/format.rs',
]);
const FORMAT_ONLY_NAME = '"(?:matroska|mov|mj2|3gp|3g2|adts|ipod)"';
const EXTENSION_LIKE_NAME = '"(?:mp4|m4a|mp3|wav|flac|ogg|webm|aac)"';
const COMPARE_BEFORE = '(?:==|!=)\\s*';
const COMPARE_AFTER = '\\s*(?:==|!=|=>|if\\b|\\|)';
const COMPARE_CALL = '\\b(?:contains|starts_with|ends_with)\\(\\s*';
const comparesNamed = (name: string) =>
	new RegExp(`${COMPARE_BEFORE}${name}|${name}${COMPARE_AFTER}|${COMPARE_CALL}${name}`);
const FORMAT_NAME_COMPARISONS = [
	comparesNamed(FORMAT_ONLY_NAME),
	new RegExp(
		`(?=.*\\b(?:format_name|muxer_name|container_name|demuxer)\\b).*(${comparesNamed(EXTENSION_LIKE_NAME).source})`,
	),
	/\bmatch\s+[^{]*\b(?:format_name|muxer_name)\(\)/,
];
const FFMPEG_LAYER = (file: string) =>
	OWNED_RUST(file) && !RUST_TEST_FILE(file) && file.startsWith('crates/abb-ffmpeg/src/');
const SCRIPT_SOURCE = (file: string) =>
	/\.(ts|tsx|js|mjs)$/.test(file) &&
	!file.startsWith('vendor/') &&
	!file.startsWith('src/lib/generated/');
const UVX_CALL = /(?:^\s*|[=(]\s*|\$\(\s*|&&\s*|;\s*)uvx\s+(?!--version\b)/;
const PROFILE_WRITE =
	/(?:>>?|\btee(?:\s+-a)?)\s*"?(?:\$HOME|\$\{HOME\}|~)\/\.(?:zshrc|zprofile|bashrc|bash_profile|profile)\b/;
const CODE_ONLY = (line: string) => line.replace(/"(?:[^"\\]|\\.)*"/g, '""').replace(/\/\/.*$/, '');

const GNU_ONLY = [
	/\b(sed|grep)\b[^|]*\\[?+|]/,
	/\bsed\b[^#|]*\s-i\b/,
	/\bgrep\b[^#|]*\s-[a-zA-Z]*P/,
	/\breadlink -f\b/,
	/\bdate\b[^#|]*\s-d\b/,
	/\bstat -c\b/,
	/\s-printf\b/,
	/\bdeclare -A\b/,
	/\b(mapfile|readarray)\b/,
	/\$\{\w+(,,|\^\^)\}/,
];
const OWNED_SOURCE = (file: string) =>
	/\.(rs|ts|tsx|mjs|css|sh|toml|ya?ml)$/.test(file) &&
	!file.startsWith('vendor/') &&
	file !== 'src/lib/generated/tauri.ts';
const STAND_IN_COMMENT =
	/(?:^|\s)(?:\/\/+|#|\/\*+|\*)\s*([-=]{3,}\s*\S.*?\s*[-=]{3,}|EXCEPTION:|DO NOT REMOVE)/;
const HISTORY_COMMENT =
	/(?:^|\s)(?:\/\/+[!/]?|#|\/\*+|\*)\s.*\b(as it did|did under|this branch|this PR|formerly|dropped because|used to be)\b|(?:^|\s)(?:\/\/+|#)\s.*\b([0-9a-f]{8}:[\w./-]+:\d+)/;
const EXCUSE_COMMENT =
	/^\s*\/\/+[!/]?\s*(shortcut|TODO|FIXME|HACK|XXX|workaround)\b|^\s*\/\/.*(intentional architecture|not (?:a )?temporary)/;
const PLANNING_COMMENT = /^\s*\/\/.*(\(#\d+ (?:Branch|residual|follow-?up|phase))/;
const UNENFORCED_CLAIM = /^\s*\/\/.*\b(never panics?|cannot panic|will not panic)\b/;
type PinReason = `${string}; unpin when ${string}`;

const CARGO_EXACT_PIN_REASONS: Readonly<Record<string, PinReason>> = {
	gpui: 'pre-1.0 GUI runtime that breaks across minor releases and must match gpui-base; unpin when gpui 1.0 is stable',
	gpui_platform: 'same synchronized GPUI release family as gpui; unpin when gpui 1.0 is stable',
	specta:
		'prerelease family whose generated TS contract changes between RCs; unpin when specta 2.0.0 is stable',
	'specta-typescript': 'same specta prerelease family as specta; unpin when specta 2.0.0 is stable',
	'tauri-specta': 'same specta prerelease family as specta; unpin when specta 2.0.0 is stable',
};

const PACKAGE_EXACT_PIN_REASONS: Readonly<Record<string, PinReason>> = {
	'@solidjs/testing-library': 'prerelease that must match Solid 2; unpin when its 1.0 is stable',
};

const SHELL_ALLOWANCES: readonly (LineRecord & { kind: 'gnu' | 'silence' })[] = [
	{
		file: 'scripts/setup.sh',
		kind: 'silence',
		anchor: 'version="$("$@" --version 2>/dev/null',
		reason: 'no version reads as unsupported Node, which the caller reports',
	},
	{
		file: 'scripts/setup.sh',
		kind: 'silence',
		anchor: 'brew --prefix ffmpeg 2>/dev/null)" || return 1',
		reason: 'brew errors when ffmpeg is absent; absent is the answer',
	},
	{
		file: 'scripts/setup.sh',
		kind: 'silence',
		anchor: 'config --local --get core.hooksPath || true',
		reason: 'an unset key exits 1 and means not installed',
	},
	{
		file: 'scripts/setup.sh',
		kind: 'silence',
		anchor: "dpkg-query -W -f='${Status}'",
		reason: 'an unknown package exits nonzero and means install it',
	},
	{
		file: 'scripts/setup.sh',
		kind: 'gnu',
		anchor: 'mapfile -t missing_packages',
		reason: 'runs only inside the is_linux branch',
	},
	{
		file: 'scripts/setup.sh',
		kind: 'gnu',
		anchor: 'mapfile -t missing <',
		reason: 'install_linux_packages runs only on Linux',
	},
	{
		file: 'scripts/setup.sh',
		kind: 'silence',
		anchor: 'command -v ffmpeg:',
		reason: 'diagnostic line; "missing" is the answer',
	},
	{
		file: 'scripts/setup.sh',
		kind: 'silence',
		anchor: 'command -v ffprobe:',
		reason: 'diagnostic line; "missing" is the answer',
	},
	{
		file: 'scripts/setup.sh',
		kind: 'silence',
		anchor: 'brew --prefix ffmpeg:',
		reason: 'diagnostic line; "missing" is the answer',
	},
	{
		file: 'scripts/setup.sh',
		kind: 'silence',
		anchor: 'cat-file -e "${commit}^{commit}" 2>/dev/null',
		reason: 'a missing mirror exits nonzero and means fetch it',
	},
	{
		file: 'scripts/dev-tauri-log.sh',
		kind: 'silence',
		anchor: 'output="$("$@" 2>/dev/null)"',
		reason: 'optional tool probe; the else branch prints unavailable',
	},
	{
		file: 'scripts/dev-tauri-log.sh',
		kind: 'silence',
		anchor: 'git status --short 2>/dev/null || true',
		reason: 'the summary also runs outside a git checkout',
	},
];

const PERMISSION_FAKE_SITES: readonly LineRecord[] = [
	{
		file: 'crates/abb-engine/src/app_settings/contract_tests.rs',
		anchor: 'from_mode(0o000)',
		reason: 'the test returns early when root can still read it',
	},
	{
		file: 'crates/abb-engine/tests/all_tests.rs',
		anchor: 'from_mode(0o444)',
		reason: 'as root, abb-dev runs as nobody, which cannot write it',
	},
];

function recordedLine(records: readonly LineRecord[], file: string, line: string): boolean {
	return records.some((record) => record.file === file && line.includes(record.anchor));
}

const FILE_PIN_REASONS: readonly { file: string; anchor: string; reason: PinReason }[] = [
	{
		file: 'rust-toolchain.toml',
		anchor: 'channel = "',
		reason:
			'one exact Rust release, so every agent and CI compile with the same rustc; unpin when the owner moves to a newer Rust',
	},
];

const EXACT_CRATE = /^\s*([A-Za-z0-9_-]+)\s*=/;

const SILENCED = /2>\s*\/dev\/null|\|\|\s*true\b/;
const CAPTURE_WITH_SILENCE = /\$\((?:[^()]|\([^()]*\))*(2>\s*\/dev\/null|\|\|\s*true\b)/;

const RULES: Rule[] = [
	{
		appliesTo: (file) =>
			OWNED_RUST(file) &&
			!RUST_TEST_FILE(file) &&
			file !== 'crates/abb-media-pipeline/src/audio/output_header.rs',
		comment: /^\s*\/\//,
		findIn: (line) => CODE_ONLY(line).match(/\.write_header(?:_with)?\(/)?.[0] ?? null,
		message:
			'writes an output header outside its owner, which pins the MP4 movie timescale so long chapters survive. Fix: call `crate::audio::write_output_header`.',
	},
	{
		appliesTo: PURE_CORE,
		comment: /^\s*\/\//,
		findIn: (line) => CODE_ONLY(line).match(/\b(?:std::(?:fs|net|process)|tokio)::/)?.[0] ?? null,
		message:
			'does I/O in a pure core. Fix: take the bytes, paths, or facts as input and let an engine-tier crate do the I/O.',
	},
	{
		appliesTo: (file) => PURE_CORE(file) && file.startsWith('crates/abb-remote-source-core/'),
		comment: /^\s*\/\//,
		findIn: (line) => CODE_ONLY(line).match(/audible|indexer|prowlarr/i)?.[0] ?? null,
		message:
			'names a provider in the provider-neutral core. Fix: put provider rules in abb-audible-core or the engine provider module.',
	},
	{
		appliesTo: (file) => SOLID_SOURCE(file) && file !== 'src/ui/foundation/CoverImage.tsx',
		comment: /^\s*(\/\/|\*|\/\*)/,
		findIn: (line) => line.match(/<img\b/)?.[0] ?? null,
		message:
			'renders a cover outside CoverImage, which owns lazy loading, the fade-in, and the broken-image state. Fix: render `<CoverImage>` from src/ui/foundation.',
	},
	{
		appliesTo: (file) => SOLID_SOURCE(file) && file !== 'src/ui/foundation/Select.tsx',
		comment: /^\s*(\/\/|\*|\/\*)/,
		findIn: (line) => line.match(/<select\b/)?.[0] ?? null,
		message:
			'renders a raw `<select>` outside Select, which snaps back to the engine value on refusal. Fix: render `<Select>` from src/ui/foundation.',
	},
	{
		appliesTo: (file) =>
			/^src\/.*\.(?:css|tsx?)$/.test(file) &&
			!/\.test\.tsx?$/.test(file) &&
			!file.startsWith('src/ui/foundation/') &&
			!file.startsWith('src/lib/generated/') &&
			!file.startsWith('src/test/'),
		comment: /^\s*(\/\/|\*|\/\*)/,
		findIn: (line) =>
			line.match(
				/\.abb-[a-z][a-z0-9-]*|\bclass(?:Name)?=\s*["'][^"']*\babb-[a-z][a-z0-9-]*/,
			)?.[0] ?? null,
		message:
			'targets a private `.abb-*` foundation class outside src/ui/foundation. Fix: pass a prop on the foundation primitive instead.',
	},
	{
		appliesTo: (file) =>
			/^src\/.*\.tsx?$/.test(file) &&
			!/\.test\.tsx?$/.test(file) &&
			!file.startsWith('src/lib/platform/'),
		comment: /^\s*(\/\/|\*|\/\*)/,
		findIn: (line) => line.match(/navigator\.userAgent|⌘Q/)?.[0] ?? null,
		message:
			'words the host OS outside src/lib/platform. Fix: import the helper or constant from src/lib/platform.',
	},
	{
		appliesTo: SCRIPT_SOURCE,
		findIn: (line) =>
			/\boxlint-disable/.test(line) && !line.includes(' -- ') ? 'oxlint-disable' : null,
		message:
			'suppresses a lint without a reason. Fix: name the rule and give its reason after ` -- `.',
	},
	{
		appliesTo: OWNED_SHELL,
		comment: /^\s*#/,
		findIn: (line) => (UVX_CALL.test(line) && !line.includes('--exclude-newer') ? 'uvx' : null),
		message:
			'runs a Python tool without the release wait. Fix: call `uvx --exclude-newer "5 days"` (scripts/AGENTS.md, Dependencies).',
	},
	{
		appliesTo: OWNED_SHELL,
		comment: /^\s*#/,
		findIn: (line) => line.match(PROFILE_WRITE)?.[0] ?? null,
		message:
			'writes a shell profile; setup never edits profiles. Fix: print the line for the owner, or export it through `setup.sh --print-env`.',
	},
	{
		appliesTo: ENGINE_DIR('metadata'),
		comment: /^\s*\/\//,
		findIn: (line) => line.match(/\bcrate::audio::(?:\{[^}]*)?\bAudioFile\b/)?.[0] ?? null,
		message:
			'reads the audio import model from metadata. Fix: pass the paths or tag facts metadata needs (`PassthroughSource`).',
	},
	{
		appliesTo: ENGINE_DIR('audio'),
		comment: /^\s*\/\//,
		findIn: (line) => line.match(/\bcrate::processing\b/)?.[0] ?? null,
		message:
			'reaches up into processing from the audio pipeline. Fix: import the leaf name from crate::execution, which processing only re-exports.',
	},
	{
		appliesTo: ENGINE_DIR('work_runtime'),
		comment: /^\s*\/\//,
		findIn: (line) => line.match(/\bcrate::remote_source\b/)?.[0] ?? null,
		message:
			'reaches into remote_source from an owner that takes provider-neutral facts. Fix: receive the provider-neutral fact through its caller, so provider rules stay in remote_source.',
	},
	{
		appliesTo: ENGINE_DIR('audio'),
		comment: /^\s*\/\//,
		findIn: (line) => CODE_ONLY(line).match(/\bfs::(?:rename|copy|hard_link)\b/)?.[0] ?? null,
		message:
			'moves a file outside the output artifact boundary. Fix: stage locally and commit through crate::output_artifact, which publishes only complete content.',
	},
	{
		appliesTo: (file) =>
			OWNED_RUST(file) &&
			!RUST_TEST_FILE(file) &&
			ENGINE_TIER_SOURCE(file) &&
			!FORMAT_CLASSIFIER_HOMES.has(file),
		comment: /^\s*\/\//,
		findIn: (line) => {
			for (const pattern of FORMAT_NAME_COMPARISONS) {
				const found = line.match(pattern);
				if (found) return found[0].trim();
			}
			return null;
		},
		message:
			'compares an FFmpeg format or muxer name. Fix: ask `Container` (metadata/container.rs) or `audio::format` (`is_mp4_family_format`, `is_matroska_format`, `muxer_for_path`) for the format fact.',
	},
	{
		appliesTo: (file) =>
			/^src\/.*\.(?:tsx?|css)$/.test(file) &&
			file !== 'src/styles.css' &&
			!file.startsWith('src/lib/generated/'),
		comment: /^\s*(\/\/|\*|\/\*)/,
		findIn: (line) => line.match(/(?:@import|\bimport\b)[^;]*foundation\.css/)?.[0] ?? null,
		message:
			'imports the foundation stylesheet outside `src/styles.css`. Fix: only `src/styles.css` imports `internal/foundation.css`; a view imports its own stylesheet.',
	},
	{
		appliesTo: FRONTEND_TEST,
		comment: /^\s*(\/\/|\*|\/\*)/,
		findIn: (line) =>
			line.match(
				/\bgetElementsByClassName\b|\.classList\b|\.className\b|\btoHaveClass\(|\b(?:getAttribute|toHaveAttribute)\(\s*['"]class['"]/,
			)?.[0] ?? null,
		message:
			'reads CSS classes in a test, so a style refactor breaks it. Fix: find the element by role and accessible name, or read a data attribute.',
	},
	{
		appliesTo: (file) =>
			ENGINE_DIR('session')(file) &&
			!file.endsWith('/runtime.rs') &&
			!file.startsWith('crates/abb-engine/src/session/runtime/'),
		comment: /^\s*\/\//,
		findIn: (line) =>
			CODE_ONLY(line).match(/\b(?:std|tokio)::fs\b|\bFile::(?:open|create)\b/)?.[0] ?? null,
		message:
			'does file I/O in a session state module. Fix: return a ticket (`ReadTicket`, `SavePlan`, `PlanTicket`) and let `runtime.rs` or `runtime/` perform the I/O.',
	},
	{
		appliesTo: (file) => file === 'src/test/fixtures/fakeEngine.ts',
		comment: /^\s*(\/\/|\*|\/\*)/,
		findIn: (line) =>
			line.match(
				/\bintent\.kind\b(?!\s*===\s*'import')|\.(?:totals|totalSizeBytes|canGroup)\s*=(?!=)/,
			)?.[0] ?? null,
		message:
			'puts a product rule in the fake engine. Fix: seed the answer on the intent, or add a recorded scenario (src/app/AGENTS.md, Tests).',
	},
	{
		appliesTo: SOLID_SOURCE,
		comment: /^\s*(\/\/|\*|\/\*)/,
		findIn: (line) => CODE_ONLY(line).match(DESTRUCTURED_PROPS)?.[0] ?? null,
		message:
			'destructures Solid component props, which reads each prop once and drops its reactivity. Fix: read `props.name`, or split props with `omit`.',
	},
	{
		appliesTo: OWNED_SHELL,
		comment: /^\s*#/,
		recorded: (file, line) =>
			recordedLine(
				SHELL_ALLOWANCES.filter((record) => record.kind === 'gnu'),
				file,
				line,
			),
		findIn: (line) => GNU_ONLY.map((pattern) => line.match(pattern)?.[0]).find(Boolean) ?? null,
		message:
			'is GNU-only or needs bash 4; macOS runs BSD tools and bash 3.2. Fix: use sed -E, awk, or a portable form, or add `{ file, anchor, reason }` to SHELL_ALLOWANCES in scripts/check-known-mistakes.ts with why it runs only on Linux.',
	},
	{
		appliesTo: OWNED_SHELL,
		comment: /^\s*#/,
		recorded: (file, line) =>
			recordedLine(
				SHELL_ALLOWANCES.filter((record) => record.kind === 'silence'),
				file,
				line,
			),
		findIn: (line, insideCapture) =>
			line.match(CAPTURE_WITH_SILENCE)?.[1] ??
			(insideCapture ? (line.match(SILENCED)?.[0] ?? null) : null),
		message:
			'hides an error inside a command substitution, so a failure reads as empty output. Fix: let it fail, capture with 2>&1, or add `{ file, anchor, reason }` to SHELL_ALLOWANCES in scripts/check-known-mistakes.ts with why the error does not matter.',
	},
	{
		appliesTo: OWNED_RUST,
		comment: /^\s*\/\//,
		recorded: (file, line) => recordedLine(PERMISSION_FAKE_SITES, file, line),
		findIn: (line) =>
			line.match(/\b(from_mode|set_mode)\(0o[0145][0-7]{2}\)|\bchattr\b/)?.[0] ?? null,
		message:
			'fakes an I/O failure with permission bits, which root ignores (cloud containers run as root). Fix: put a file where a directory is expected, or the reverse, or add `{ file, anchor, reason }` to PERMISSION_FAKE_SITES in scripts/check-known-mistakes.ts with why the test runs unprivileged.',
	},
	{
		appliesTo: (file) => OWNED_RUST(file) && !RUST_TEST_FILE(file),
		comment: /^\s*\/\//,
		findIn: (line) => line.match(/^\s*(#\[test\]|#\[tokio::test|proptest!)/)?.[1] ?? null,
		message:
			'is a rust test outside a test file. Fix: move the test module to a sibling `<file>_tests.rs` (`#[cfg(test)] #[path = "<file>_tests.rs"] mod tests;`); tests live in files named `*tests.rs` and under `tests/` or `test_cases/`.',
	},
	{
		appliesTo: ENGINE_OUTSIDE_CODEC_ADAPTERS,
		comment: /^\s*\/\//,
		findIn: (line) =>
			CODE_ONLY(line).match(/\bunsafe\s*(\{|fn\b|impl\b|trait\b|extern\b)/)?.[0] ?? null,
		message:
			'is unsafe in the engine. Fix: call `abb_ffmpeg` for FFmpeg work and add a missing operation there; only the FAAC and FAAD3 adapters hold `unsafe`.',
	},
	{
		appliesTo: OWNED_SOURCE,
		findIn: (line) => {
			const match = line.match(HISTORY_COMMENT);
			return match ? (match[1] ?? match[2]) : null;
		},
		message:
			"is a comment that narrates history. Fix: delete it and state today's rule as a name, type, test, or check.",
	},
	{
		appliesTo: OWNED_RUST,
		findIn: (line) => line.match(EXCUSE_COMMENT)?.[1] ?? line.match(EXCUSE_COMMENT)?.[2] ?? null,
		message:
			'is a comment that excuses code. Fix: fix the code, or record the gap in an issue; do not leave it in code.',
	},
	{
		appliesTo: OWNED_RUST,
		findIn: (line) => line.match(PLANNING_COMMENT)?.[1] ?? null,
		message:
			'is a comment that cites planning jargon. Fix: state the rule; keep at most an issue number.',
	},
	{
		appliesTo: OWNED_RUST,
		findIn: (line) => line.match(/^\s*\/\/\s*(Safety:)/)?.[1] ?? null,
		message:
			'looks like a safety comment but is not one. Fix: write `// SAFETY:` directly above an `unsafe` block, or delete the comment.',
	},
	{
		appliesTo: OWNED_RUST,
		findIn: (line) => line.match(UNENFORCED_CLAIM)?.[1] ?? null,
		message:
			'is a comment that claims what nothing enforces. Fix: return a `Result`, assert it, or drop the claim.',
	},
	{
		appliesTo: OWNED_RUST,
		findIn: (line) => line.match(/^\s*\/\/\/.*(\(None if [a-z ]+\))/)?.[1] ?? null,
		message:
			'restates the `Option` in its doc, and the doc reaches the generated TypeScript. Fix: state the unit or meaning only.',
	},
	{
		appliesTo: OWNED_RUST,
		findIn: (line) => line.match(/reason\s*=\s*"(joined by (?:the|a) )/)?.[1] ?? null,
		message:
			'gives a vague join reason. Fix: name the function that joins the task, as `joined by <function>`.',
	},
	{
		appliesTo: OWNED_SOURCE,
		findIn: (line) => line.match(STAND_IN_COMMENT)?.[1] ?? null,
		message:
			'is a comment that stands in for structure or enforcement. Fix: split the code where a banner sits, follow the rule an EXCEPTION stamp excuses, and replace a scare comment with a name, type, test, or check.',
	},
];

function testModuleFindings(file: string, lines: string[]): Finding[] {
	if (!OWNED_RUST(file) || RUST_TEST_FILE(file)) return [];
	const base = path.basename(file, '.rs');
	const folder = path.basename(path.dirname(file));
	const allowed =
		base === 'mod'
			? [`${folder}_tests.rs`, 'tests.rs']
			: folder === 'bin'
				? [`${base}/tests.rs`]
				: [`${base}_tests.rs`];
	const expected = allowed[0];
	return lines.flatMap((line, index) => {
		if (!/^\s*mod tests;/.test(line)) return [];
		const declared = lines[index - 1]?.match(/#\[path = "([^"]+)"\]/)?.[1] ?? 'tests.rs';
		if (allowed.includes(declared)) return [];
		return [
			{
				file,
				line: index + 1,
				message: `\`mod tests;\` loads ${declared}, not the sibling ${expected}. Fix: \`#[cfg(test)] #[path = "${expected}"] mod tests;\` (AGENTS.md, Testing And Proof).`,
			},
		];
	});
}

const SELECTOR_CALL =
	/\b(querySelector(?:All)?|closest|matches)\s*(?:<[^>]*>)?\(\s*$|\b(querySelector(?:All)?|closest|matches)\s*(?:<[^>]*>)?\(\s*(['"`])(.*?)\3/;

function classSelectorFindings(file: string, lines: string[]): Finding[] {
	if (!FRONTEND_TEST(file)) return [];
	return lines.flatMap((line, index) => {
		const call = line.match(SELECTOR_CALL);
		if (!call) return [];
		const selector = call[4] ?? lines[index + 1]?.match(/^\s*(['"`])(.*?)\1/)?.[2] ?? '';
		if (!/\.[A-Za-z_-]/.test(selector.replace(/\[[^\]]*\]/g, ''))) return [];
		return [
			{
				file,
				line: index + 1,
				message: `\`${selector}\` selects by CSS class in a test, so a style refactor breaks it. Fix: find the element by role and accessible name, and read a \`data-state\` or \`data-status\` attribute.`,
			},
		];
	});
}

const OUTPUT_ARTIFACT_REEXPORT =
	/\bpub(?:\([^)]*\))?\s+use\s+crate::(?:\{[^;]*?\b)?output_artifact\b/g;

function processingReexportFindings(file: string, text: string): Finding[] {
	if (!PROCESSING_SOURCE(file)) return [];
	const code = text.replace(/^\s*\/\/.*$/gm, '');
	return [...code.matchAll(OUTPUT_ARTIFACT_REEXPORT)].map((match) => ({
		file,
		line: code.slice(0, match.index).split('\n').length,
		message: `\`${match[0].replace(/\s+/g, ' ')}\` re-exports output artifact types from processing, which gives one type two import paths. Fix: callers import it from \`crate::output_artifact\`.`,
	}));
}

const PUBLIC_ITEM =
	/^\s*pub\s+(?:(?:const|unsafe|async|extern\s+"C")\s+)*(?:fn|type)\b|^\s*pub\s+\w+\s*:/;

function ffmpegPointerFindings(file: string, lines: string[]): Finding[] {
	if (!FFMPEG_LAYER(file)) return [];
	return lines.flatMap((line, index) => {
		if (!PUBLIC_ITEM.test(line)) return [];
		let end = index;
		if (/:\s*$/.test(line)) {
			end = Math.min(index + 1, lines.length - 1);
		} else if (/\b(?:fn|type)\b/.test(line)) {
			while (end < lines.length - 1 && !/[{;]\s*$/.test(lines[end])) end += 1;
		}
		const signature = lines
			.slice(index, end + 1)
			.join(' ')
			.split('{')[0];
		if (!/\*\s*(?:const|mut)\b/.test(signature)) return [];
		return [
			{
				file,
				line: index + 1,
				message:
					'puts a raw pointer in the public abb-ffmpeg surface, so the engine would hold an FFmpeg lifetime. Fix: take and return owned values or a borrowing wrapper; keep pointers `pub(crate)`.',
			},
		];
	});
}

function exactCrate(line: string): string | null {
	if (!/"=\d/.test(line) || /^\s*#/.test(line)) return null;
	return EXACT_CRATE.exec(line)?.[1] ?? null;
}

export function cargoPinFindings(file: string, text: string): Finding[] {
	if (path.basename(file) !== 'Cargo.toml' || file.startsWith('vendor/')) return [];
	const lines = text.split('\n');
	const findings = lines.flatMap((line, index) => {
		const name = exactCrate(line);
		if (!name || name in CARGO_EXACT_PIN_REASONS) return [];
		return [
			{
				file,
				line: index + 1,
				message: `\`${line.trim()}\` is an exact pin without a recorded reason. Fix: add \`<crate>: "<why>; unpin when <trigger>"\` to CARGO_EXACT_PIN_REASONS in scripts/check-known-mistakes.ts.`,
			},
		];
	});
	if (file !== 'Cargo.toml') return findings;
	const pinned = new Set(
		lines.flatMap((line) => {
			const name = exactCrate(line);
			return name ? [name] : [];
		}),
	);
	return [
		...findings,
		...Object.entries(CARGO_EXACT_PIN_REASONS).flatMap(([name, reason]) =>
			pinned.has(name)
				? []
				: [
						{
							file,
							line: 1,
							message: `\`${name}\` is recorded in CARGO_EXACT_PIN_REASONS but is not an exact pin. Fix: delete that record when the pin is gone (${reason}).`,
						},
					],
		),
	];
}

function staleLineRecords(
	file: string,
	text: string,
	records: readonly LineRecord[],
	table: string,
): Finding[] {
	return records
		.filter((record) => record.file === file && !text.includes(record.anchor))
		.map((record) => ({
			file,
			line: 1,
			message: `\`${record.file}\` no longer contains \`${record.anchor}\`. Fix: update that anchor in ${table} in scripts/check-known-mistakes.ts. Recorded reason: ${record.reason}`,
		}));
}

export function shellAllowanceFindings(file: string, text: string): Finding[] {
	return staleLineRecords(file, text, SHELL_ALLOWANCES, 'SHELL_ALLOWANCES');
}

export function permissionFakeFindings(file: string, text: string): Finding[] {
	return staleLineRecords(file, text, PERMISSION_FAKE_SITES, 'PERMISSION_FAKE_SITES');
}

export function filePinFindings(file: string, text: string): Finding[] {
	return FILE_PIN_REASONS.filter((pin) => pin.file === file && !text.includes(pin.anchor)).map(
		(pin) => ({
			file,
			line: 1,
			message: `\`${pin.file}\` no longer contains \`${pin.anchor}\`. Fix: update that anchor in FILE_PIN_REASONS in scripts/check-known-mistakes.ts and keep its unpin trigger. Recorded reason: ${pin.reason}`,
		}),
	);
}

export function packagePinFindings(
	packageJson: string,
	reasons: Readonly<Record<string, PinReason>> = PACKAGE_EXACT_PIN_REASONS,
): Finding[] {
	const manifest = JSON.parse(packageJson) as {
		dependencies?: Record<string, string>;
		devDependencies?: Record<string, string>;
		overrides?: Record<string, string>;
	};
	const exact = Object.entries({ ...manifest.dependencies, ...manifest.devDependencies })
		.filter(([, version]) => /^(?:npm:[^@]+@)?\d/.test(version))
		.map(([name]) => name);
	const overrides = Object.keys(manifest.overrides ?? {}).map((name) => `${name} (override)`);
	const active = new Set([...exact, ...overrides]);
	const missing = [...active]
		.filter((pin) => !reasons[pin])
		.map((pin) => ({
			file: 'package.json',
			line: 1,
			message: `\`${pin}\` is an exact pin without a recorded reason. Fix: add \`'${pin}': '<why>; unpin when <trigger>'\` to PACKAGE_EXACT_PIN_REASONS in scripts/check-known-mistakes.ts.`,
		}));
	const stale = Object.entries(reasons)
		.filter(([pin]) => !active.has(pin))
		.map(([pin, reason]) => ({
			file: 'scripts/check-known-mistakes.ts',
			line: 1,
			message: `\`${pin}\` is recorded in PACKAGE_EXACT_PIN_REASONS but is not an exact pin or override in package.json. Fix: delete that record (${reason}).`,
		}));
	return [...missing, ...stale];
}

export function checkFile(file: string, text: string): Finding[] {
	const rules = RULES.filter((rule) => rule.appliesTo(file));
	const findings: Finding[] = [
		...testModuleFindings(file, text.split('\n')),
		...classSelectorFindings(file, text.split('\n')),
		...ffmpegPointerFindings(file, text.split('\n')),
		...processingReexportFindings(file, text),
		...cargoPinFindings(file, text),
	];
	let insideCapture = false;
	const lines = text.split('\n');
	lines.forEach((line, index) => {
		if (/^\s*\)/.test(line)) {
			insideCapture = false;
		}
		for (const rule of rules) {
			if (rule.comment?.test(line) || rule.recorded?.(file, line)) {
				continue;
			}
			const match = rule.findIn(line, insideCapture);
			if (match) {
				findings.push({ file, line: index + 1, message: `\`${match}\` ${rule.message}` });
			}
		}
		if (/\$\(\s*$/.test(line)) {
			insideCapture = true;
		}
	});
	return findings;
}

const SAMPLES_DIR = 'crates/abb-engine/src/app_settings/saved_settings/';
const CHANGE_VERB: Record<string, string> = {
	M: 'modified',
	D: 'deleted',
	R: 'renamed',
	T: 'changed',
};

export function frozenSampleFindings(nameStatus: string): Finding[] {
	return nameStatus.split('\n').flatMap((entry) => {
		const [status, file] = entry.split('\t');
		if (!file?.startsWith(SAMPLES_DIR) || status.startsWith('A')) return [];
		const verb = CHANGE_VERB[status[0]] ?? 'changed';
		return [
			{
				file,
				line: 1,
				message: `was ${verb}. Samples are frozen saved-settings files from real releases. Fix: restore it and add a new sample instead, so every release's saved file keeps loading.`,
			},
		];
	});
}

function git(repoRoot: string, args: string[]): string {
	return execFileSync('git', args, { cwd: repoRoot, encoding: 'utf8' });
}

function mergeBaseWith(repoRoot: string, ref: string): string {
	const resolved = git(repoRoot, [
		'rev-parse',
		'--verify',
		'--end-of-options',
		`${ref}^{commit}`,
	]).trim();
	return git(repoRoot, ['merge-base', '--', resolved, 'HEAD']).trim();
}

function stagedBase(repoRoot: string): string {
	try {
		return mergeBaseWith(repoRoot, 'origin/main');
	} catch {
		return 'HEAD';
	}
}

export function changedSampleFindings(repoRoot: string, against?: string): Finding[] {
	if (against === undefined) {
		return frozenSampleFindings(
			git(repoRoot, ['diff', '--cached', '--find-renames', '--name-status', stagedBase(repoRoot)]),
		);
	}
	return frozenSampleFindings(
		git(repoRoot, [
			'diff',
			'--find-renames',
			'--name-status',
			mergeBaseWith(repoRoot, against),
			'HEAD',
		]),
	);
}

function sampleFindings(repoRoot: string, against?: string): Finding[] {
	try {
		return changedSampleFindings(repoRoot, against);
	} catch (error) {
		throw new Error(
			`check-known-mistakes: cannot compare with ${against ?? 'the staged index'}. Fetch the base with its ancestry; a missing base fails closed.`,
			{ cause: error },
		);
	}
}

function main(): number {
	const { values } = parseArgs({ options: { against: { type: 'string' } } });
	const repoRoot = path.resolve(import.meta.dirname, '..');
	const tracked = execFileSync('git', ['ls-files'], { cwd: repoRoot, encoding: 'utf8' })
		.split('\n')
		.filter(Boolean);
	const ruleFiles = tracked.filter(
		(file) =>
			OWNED_RUST(file) ||
			path.basename(file) === 'Cargo.toml' ||
			RULES.some((rule) => rule.appliesTo(file)),
	);
	const findings = [
		...ruleFiles.flatMap((file) =>
			checkFile(file, readFileSync(path.join(repoRoot, file), 'utf8')),
		),
		...tracked
			.filter(isPolicyFile)
			.flatMap((file) => commentFindings(file, readFileSync(path.join(repoRoot, file), 'utf8'))),
		...packagePinFindings(readFileSync(path.join(repoRoot, 'package.json'), 'utf8')),
		...FILE_PIN_REASONS.flatMap((pin) =>
			filePinFindings(pin.file, readFileSync(path.join(repoRoot, pin.file), 'utf8')),
		),
		...[...new Set(SHELL_ALLOWANCES.map((record) => record.file))].flatMap((file) =>
			shellAllowanceFindings(file, readFileSync(path.join(repoRoot, file), 'utf8')),
		),
		...[...new Set(PERMISSION_FAKE_SITES.map((record) => record.file))].flatMap((file) =>
			permissionFakeFindings(file, readFileSync(path.join(repoRoot, file), 'utf8')),
		),
		...sampleFindings(repoRoot, values.against),
		...repoVersionReleaseFindings(repoRoot),
	];
	for (const finding of findings) {
		console.error(`${finding.file}:${finding.line}: ${finding.message}`);
	}
	return findings.length === 0 ? 0 : 1;
}

if (import.meta.main) {
	process.exit(main());
}
