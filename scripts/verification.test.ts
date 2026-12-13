import { execFileSync, spawnSync } from 'node:child_process';
import {
	copyFileSync,
	readFileSync,
	mkdtempSync,
	rmSync,
	writeFileSync,
	utimesSync,
	mkdirSync,
	symlinkSync,
} from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { describe, expect, it } from 'bun:test';
import { parse } from 'yaml';
import { PINNED_RUNNERS } from './check-pr-workflow-policy';
import {
	requiredLanes,
	planJobs,
	receiptMatches,
	gateFailures,
	fingerprintFiles,
	laneMap,
	explainPath,
	formatExplanation,
	toolingRatchetIdentity,
	parseLaneTable,
	TOOL_PROBES,
} from './verification';

const repoRoot = path.resolve(import.meta.dirname, '..');
const EMPTY_TREE = '4b825dc642cb6eb9a060e54bf8d69288fbee4904';
const described = parseLaneTable(
	execFileSync('bash', ['scripts/verify.sh', '--describe'], { cwd: repoRoot, encoding: 'utf8' }),
);
const lanes = ['core', 'engine', 'tooling'];
const map = {
	shared: ['Cargo.toml'],
	core: ['crates/*/src/**'],
	engine: ['crates/**'],
	tooling: ['docs/**'],
	'no-lane': ['LICENSE'],
};

describe('lane description', () => {
	it('names exactly the lane functions in verify.sh', () => {
		const verify = readFileSync(path.join(repoRoot, 'scripts/verify.sh'), 'utf8');
		const functions = [...verify.matchAll(/^lane_(\w+)\(\) \{/gm)].map((match) =>
			match[1].replaceAll('_', '-'),
		);
		expect(described.map((lane) => lane.name).toSorted()).toEqual(functions.toSorted());
	});

	it('gives every tool a lane names a version command', () => {
		for (const lane of described)
			for (const tool of lane.tools)
				expect(TOOL_PROBES[tool], `${lane.name} names ${tool}`).toBeDefined();
	});

	it('matches the ci.yml jobs and the jobs the gate waits for', () => {
		const workflow = parse(
			readFileSync(path.join(repoRoot, '.github/workflows/ci.yml'), 'utf8'),
		) as { jobs: Record<string, { needs?: string[] }> };
		const jobs = [...new Set(described.map((lane) => lane.job))];
		for (const job of jobs) expect(Object.keys(workflow.jobs)).toContain(job);
		expect(workflow.jobs.gate.needs?.toSorted()).toEqual(['changes', ...jobs].toSorted());
	});
});

describe('plan --explain', () => {
	const yaml = readFileSync(path.resolve(import.meta.dirname, 'lane-paths.yml'), 'utf8');
	const laneNames = described.map((lane) => lane.name);

	it('limits xtask source changes to core and tooling', () => {
		expect(
			explainPath(yaml, laneNames, 'crates/xtask/src/dev.rs').map((choice) => choice.lane),
		).toEqual(['core', 'tooling']);
	});

	it('names the lane and pattern for a script, an engine path, and a no-lane file', () => {
		expect(
			formatExplanation(
				'scripts/build-app.ts',
				explainPath(yaml, laneNames, 'scripts/build-app.ts'),
			),
		).toBe('scripts/build-app.ts\n  tooling  scripts/**/*.ts');
		expect(
			explainPath(yaml, laneNames, 'crates/abb-engine/src/lib.rs').map((choice) => choice.lane),
		).toEqual(['core', 'engine', 'media', 'host', 'tooling']);
		expect(
			explainPath(yaml, laneNames, 'crates/abb-media-pipeline/src/audio/mod.rs').map(
				(choice) => choice.lane,
			),
		).toEqual(['core', 'engine', 'media', 'host', 'apple', 'tooling']);
		expect(explainPath(yaml, laneNames, 'docs/DECISIONS.md')).toEqual([
			{ lane: 'tooling', pattern: '**/*.md' },
		]);
		expect(formatExplanation('CHANGELOG.md', explainPath(yaml, laneNames, 'CHANGELOG.md'))).toBe(
			'CHANGELOG.md\n  no-lane  CHANGELOG.md  release history, written by hand',
		);
	});
});

describe('tooling ratchet identity', () => {
	it('passes when HEAD is origin/main and follows a base that is not HEAD', () => {
		const root = mkdtempSync(path.join(os.tmpdir(), 'abb-ratchet-base-'));
		const previous = process.env.ABB_FILE_SIZE_BASE;
		try {
			execFileSync('git', ['init', '-q', '-b', 'main'], { cwd: root });
			execFileSync('git', ['config', 'user.email', 'ratchet@example.com'], { cwd: root });
			execFileSync('git', ['config', 'user.name', 'Ratchet Test'], { cwd: root });
			execFileSync('git', ['config', 'commit.gpgsign', 'false'], { cwd: root });
			execFileSync('git', ['config', 'core.fsmonitor', 'false'], { cwd: root });
			mkdirSync(path.join(root, 'no-hooks'));
			execFileSync('git', ['config', 'core.hooksPath', 'no-hooks'], { cwd: root });
			writeFileSync(path.join(root, 'note.txt'), 'one');
			execFileSync('git', ['add', 'note.txt'], { cwd: root });
			execFileSync('git', ['commit', '-qm', 'one'], { cwd: root });
			const first = execFileSync('git', ['rev-parse', 'HEAD'], {
				cwd: root,
				encoding: 'utf8',
			}).trim();
			execFileSync('git', ['update-ref', 'refs/remotes/origin/main', first], { cwd: root });
			process.env.ABB_FILE_SIZE_BASE = 'origin/main';
			expect(toolingRatchetIdentity(root)).toEqual({ head: first, mergeBase: first });
			delete process.env.ABB_FILE_SIZE_BASE;
			expect(toolingRatchetIdentity(root)).toEqual({ head: first, mergeBase: first });
			writeFileSync(path.join(root, 'note.txt'), 'two');
			execFileSync('git', ['add', 'note.txt'], { cwd: root });
			execFileSync('git', ['commit', '-qm', 'two'], { cwd: root });
			const second = execFileSync('git', ['rev-parse', 'HEAD'], {
				cwd: root,
				encoding: 'utf8',
			}).trim();
			process.env.ABB_FILE_SIZE_BASE = 'origin/main';
			expect(toolingRatchetIdentity(root)).toEqual({ head: second, mergeBase: first });
			delete process.env.ABB_FILE_SIZE_BASE;
			expect(toolingRatchetIdentity(root)).toEqual({ head: second, mergeBase: second });
			process.env.ABB_FILE_SIZE_BASE = '0123456789abcdef0123456789abcdef01234567';
			expect(toolingRatchetIdentity(root).mergeBase).toBe(
				'unresolved:0123456789abcdef0123456789abcdef01234567',
			);
		} finally {
			if (previous === undefined) delete process.env.ABB_FILE_SIZE_BASE;
			else process.env.ABB_FILE_SIZE_BASE = previous;
			rmSync(root, { recursive: true, force: true });
		}
	});
});

describe('core lane setup', () => {
	it('checks only the tools core crates need, so the light CI core job can run it', () => {
		const verify = readFileSync(path.join(import.meta.dirname, 'verify.sh'), 'utf8');
		const body = /\nrequire_core\(\) \{\n([\s\S]*?)\n\}\n/.exec(verify)?.[1] ?? '';
		expect(body).toContain('cargo clippy -V');
		expect(body).not.toContain('${setup_bin}');
		expect(body).not.toContain('--check');
	});
});

describe('locked builds', () => {
	it('runs every cargo build, test, and lint in verify.sh with --locked', () => {
		const verify = readFileSync(path.join(import.meta.dirname, 'verify.sh'), 'utf8');
		const unlocked = verify
			.split('\n')
			.filter((line) => /^\s*(?:if !\s+)?cargo (?:test|clippy|build|run|tree|check)\b/.test(line))
			.filter((line) => !line.includes('--locked') && !/cargo \w+ (?:-V|--version)\b/.test(line));
		expect(unlocked).toEqual([]);
	});
});

describe('requiredLanes', () => {
	it('rejects an unmapped file instead of reporting that no proof is needed', () => {
		expect(() => requiredLanes(map, lanes, ['future/worker.rs'], () => true)).toThrow(
			/future\/worker.rs/,
		);
	});

	it('does not report a deleted file as unmapped but still selects lanes for it', () => {
		const exists = (file: string) =>
			file !== 'gone/old.rs' && file !== 'crates/abb-engine/src/b.rs';
		expect(requiredLanes(map, lanes, ['gone/old.rs'], exists)).toEqual([]);
		expect(() => requiredLanes(map, lanes, ['gone/old.rs', 'future/worker.rs'], exists)).toThrow(
			/future\/worker.rs/,
		);
		expect(requiredLanes(map, lanes, ['crates/abb-engine/src/b.rs'], exists)).toEqual([
			'core',
			'engine',
		]);
	});

	it('names every lane a changed file needs when nothing passed', () => {
		expect(requiredLanes(map, lanes, ['crates/abb-engine/src/a.rs'], () => true)).toEqual([
			'core',
			'engine',
		]);
	});
});

describe('platform job planning', () => {
	it('does not provision an empty Linux Rust job for core-only work', () => {
		expect(planJobs(['core'], described)).toEqual({
			core: true,
			tooling: false,
			supplyChain: false,
			rust: [{ os: 'macos-26', lanes: ['core'], native: false }],
		});
	});
	it('adds Apple proof only when a native engine path is exercised', () => {
		expect(planJobs(['engine', 'media'], described).rust).toEqual([
			{ os: 'ubuntu-24.04', lanes: ['engine', 'media'], native: true },
			{ os: 'macos-26', lanes: ['engine', 'media', 'apple'], native: true },
		]);
	});
	it('plans Rust jobs only on the runner labels the workflow policy pins', () => {
		const pinned = Object.values(PINNED_RUNNERS);
		const all = ['core', 'engine', 'media', 'host', 'apple', 'tooling'];
		for (const job of planJobs(all, described).rust) expect(pinned).toContain(job.os);
	});
});

describe('proof receipts', () => {
	it('accepts only a pass for the same input fingerprint', () => {
		expect(
			receiptMatches({ status: 'pass', fingerprint: 'same', tools: { bun: '1.4.3' } }, 'same'),
		).toBe(true);
		expect(
			receiptMatches({ status: 'pass', fingerprint: 'same', tools: { cc: 'unavailable' } }, 'same'),
		).toBe(false);
		for (const status of ['fail', 'skip', 'invalidated']) {
			expect(receiptMatches({ status, fingerprint: 'same', tools: { bun: '1.4.3' } }, 'same')).toBe(
				false,
			);
		}
		expect(
			receiptMatches({ status: 'pass', fingerprint: 'old', tools: { bun: '1.4.3' } }, 'changed'),
		).toBe(false);
	});
});

describe('validation boundaries', () => {
	it('does not accept a shared anchor as an executable lane', () => {
		expect(() => requiredLanes(map, lanes, ['Cargo.toml'], () => true)).toThrow(/Cargo.toml/);
	});
	it('rejects unknown lane names and unexplained exemptions', () => {
		expect(() => laneMap('typo:\n - src/**\n', lanes)).toThrow(/Unknown lane/);
		expect(() => laneMap('no-lane:\n - LICENSE\n', lanes)).toThrow(/reason/);
	});
	it('rejects a selected job that was skipped even when every other job passed', () => {
		const jobs = planJobs(['tooling'], described);
		const results = Object.fromEntries(
			['changes', 'core', 'rust', 'tooling', 'supply-chain'].map((job) => [
				job,
				{ result: job === 'changes' ? 'success' : 'skipped' },
			]),
		);
		expect(gateFailures(jobs, results)).toEqual(['tooling: expected success, received skipped']);
		results.tooling.result = 'success';
		expect(gateFailures(jobs, results)).toEqual([]);
	});
	it('invalidates proof for content changes with unchanged timestamps, deletions, and environment changes', () => {
		const root = mkdtempSync(path.join(os.tmpdir(), 'abb-proof-'));
		try {
			const file = path.join(root, 'input.rs');
			writeFileSync(file, 'before');
			utimesSync(file, 10, 10);
			const before = fingerprintFiles(root, ['input.rs'], { toolchain: 'one' });
			writeFileSync(file, 'after');
			utimesSync(file, 10, 10);
			expect(fingerprintFiles(root, ['input.rs'], { toolchain: 'one' })).not.toBe(before);
			expect(fingerprintFiles(root, ['input.rs'], { toolchain: 'two' })).not.toBe(
				fingerprintFiles(root, ['input.rs'], { toolchain: 'one' }),
			);
			rmSync(file);
			expect(fingerprintFiles(root, ['input.rs'], { toolchain: 'one' })).not.toBe(before);
		} finally {
			rmSync(root, { recursive: true, force: true });
		}
	});
});

it('fingerprints directory aliases such as .claude/skills without reading a directory as a file', () => {
	const root = mkdtempSync(path.join(os.tmpdir(), 'abb-link-proof-'));
	try {
		mkdirSync(path.join(root, 'skills'));
		symlinkSync('skills', path.join(root, 'alias'));
		expect(fingerprintFiles(root, ['alias'], {})).toMatch(/^[a-f0-9]{64}$/);
	} finally {
		rmSync(root, { recursive: true, force: true });
	}
});

describe('verification execution and harness handoff', () => {
	it('retains failure evidence, lets a run from any harness accept the proof, and invalidates an edited input', () => {
		const root = mkdtempSync(path.join(os.tmpdir(), 'abb-verify-run-'));
		const sourceRoot = path.resolve(import.meta.dirname, '..');
		try {
			for (const directory of ['scripts', 'input', 'bin']) mkdirSync(path.join(root, directory));
			for (const file of ['verify.sh', 'verification.ts'])
				copyFileSync(path.join(sourceRoot, 'scripts', file), path.join(root, 'scripts', file));
			writeFileSync(path.join(root, '.gitignore'), '.logs/\nnode_modules\nbin/\n');
			symlinkSync(path.join(sourceRoot, 'node_modules'), path.join(root, 'node_modules'));
			writeFileSync(
				path.join(root, 'scripts/setup.sh'),
				`#!/bin/bash
if [[ "$1" == --print-env ]]; then printf 'export ABB_FFMPEG=/setup/ffmpeg\\nexport PATH="/setup/bin:%s"\\n' "$PATH"; fi
`,
				{ mode: 0o755 },
			);
			writeFileSync(path.join(root, 'scripts/lane-paths.yml'), 'tooling:\n - "**"\n');
			writeFileSync(
				path.join(root, 'scripts/check-workflows.sh'),
				'zizmor --offline .github/workflows\n',
			);
			for (const tool of ['actionlint', 'shellcheck', 'zizmor'])
				writeFileSync(path.join(root, 'bin', tool), '#!/bin/bash\necho "stub 1.0"\n', {
					mode: 0o755,
				});
			writeFileSync(path.join(root, 'input/input.ts'), 'before');
			const realBun = execFileSync('which', ['bun'], { encoding: 'utf8' }).trim();
			writeFileSync(
				path.join(root, 'bin/bun'),
				`#!/bin/bash
if [[ "$1" == --version ]]; then printf 'installer progress: %s\\n' "$RANDOM" >&2; exec "$REAL_BUN" "$@"; fi
if [[ "$1" == scripts/verification.ts ]]; then exec "$REAL_BUN" "$@"; fi
printf 'executed: %s\\n' "$*"
if [[ "$*" == 'run lint:check' ]]; then exit "\${VERIFY_TEST_EXIT:-0}"; fi
`,
				{ mode: 0o755 },
			);
			execFileSync('git', ['init', '-q'], { cwd: root });
			execFileSync('git', ['add', '.'], { cwd: root });
			execFileSync(
				'git',
				[
					'-c',
					'user.name=Test',
					'-c',
					'user.email=test@example.invalid',
					'commit',
					'-qm',
					'fixture',
				],
				{ cwd: root },
			);
			const env: NodeJS.ProcessEnv = {
				...process.env,
				REAL_BUN: realBun,
				PATH: `${root}/bin:${process.env.PATH}`,
			};
			delete env.ABB_FILE_SIZE_BASE;
			const run = (code: string) =>
				spawnSync('bash', ['scripts/verify.sh', 'tooling'], {
					cwd: root,
					env: { ...env, VERIFY_TEST_EXIT: code },
					encoding: 'utf8',
				});
			expect(run('9').status).toBe(1);
			const receiptFile = path.join(
				root,
				'.logs/verification/receipts',
				`${process.platform}-${process.arch}-tooling.json`,
			);
			const failure = JSON.parse(readFileSync(receiptFile, 'utf8'));
			expect(failure.status).toBe('fail');
			expect(readFileSync(path.join(root, failure.log), 'utf8')).toContain('run lint:check');
			expect(run('0').status).toBe(0);
			const [command, ...args] = [
				'bash',
				'-c',
				`eval "$(scripts/setup.sh --print-env)" && exec bun scripts/verification.ts needed ${EMPTY_TREE}`,
			];
			const needed = (harnessPath = env.PATH) =>
				spawnSync(command, args, {
					cwd: root,
					env: { ...env, PATH: harnessPath },
					encoding: 'utf8',
				});
			expect(needed().stdout.trim()).toBe('');
			expect(needed(`${env.PATH}:/another-harness/bin`).stdout.trim()).toBe('');
			expect(JSON.parse(readFileSync(receiptFile, 'utf8')).status).toBe('pass');
			writeFileSync(path.join(root, 'input/input.ts'), 'after');
			expect(needed().stdout.trim()).toBe('tooling');
		} finally {
			rmSync(root, { recursive: true, force: true });
		}
	});
});
