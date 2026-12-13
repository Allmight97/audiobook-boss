import { execFileSync, spawnSync } from 'node:child_process';
import { chmodSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { afterEach, describe, expect, it } from 'bun:test';

const repoRoot = path.resolve(import.meta.dirname, '..');
const bashDir = path.dirname(execFileSync('which', ['bash'], { encoding: 'utf8' }).trim());
const scratch: string[] = [];

afterEach(() => {
	for (const dir of scratch.splice(0)) rmSync(dir, { recursive: true, force: true });
});

function ensureZizmorWith(installedVersion: string | null) {
	const home = mkdtempSync(path.join(os.tmpdir(), 'abb-setup-zizmor-'));
	scratch.push(home);
	const bin = path.join(home, 'bin');
	mkdirSync(bin);
	if (installedVersion) {
		writeFileSync(path.join(bin, 'zizmor'), `#!/bin/bash\necho "zizmor ${installedVersion}"\n`, {
			mode: 0o755,
		});
	}
	const script = [
		`source <(sed '/^require_prerequisites$/,$d' scripts/setup.sh)`,
		'install_pinned_binary() { echo "DOWNLOAD $3 $4"; exit 42; }',
		'ensure_zizmor',
	].join('\n');
	return spawnSync('bash', ['-c', script], {
		cwd: repoRoot,
		encoding: 'utf8',
		env: { PATH: `${bashDir}:/usr/bin:/bin`, HOME: home, ABB_TOOLS_BIN: bin },
	});
}

describe('standalone zizmor', () => {
	it('keeps the pinned tools-folder binary', () => {
		const result = ensureZizmorWith('1.33.1');
		expect(result.status, result.stderr).toBe(0);
		expect(result.stdout).toContain('Using zizmor 1.33.1');
	});

	it('downloads a checksum-pinned release for missing or outdated binaries', () => {
		for (const version of [null, '0.0.1']) {
			const result = ensureZizmorWith(version);
			expect(result.status, result.stderr).toBe(42);
			expect(result.stdout).toContain(
				'DOWNLOAD https://github.com/zizmorcore/zizmor/releases/download/v1.33.1/zizmor-',
			);
			expect(result.stdout).toMatch(/\.tar\.gz [a-f0-9]{64}\s*$/);
		}
	});
});

function toolsBinWith(override: string | null) {
	const home = mkdtempSync(path.join(os.tmpdir(), 'abb-setup-bin-'));
	scratch.push(home);
	const script = [
		`source <(sed '/^require_prerequisites$/,$d' scripts/setup.sh)`,
		'printf "%s\\n" "${tools_bin}"',
	].join('\n');
	const result = spawnSync('bash', ['-c', script], {
		cwd: repoRoot,
		encoding: 'utf8',
		env: {
			PATH: `${bashDir}:/usr/bin:/bin`,
			HOME: home,
			...(override ? { ABB_TOOLS_BIN: override } : {}),
		},
	});
	return { home, result, lines: result.stdout.split('\n') };
}

describe('tools folder', () => {
	it('defaults to an ABB-owned folder, never the shared ~/.local/bin', () => {
		const { home, result, lines } = toolsBinWith(null);
		expect(result.status, result.stderr).toBe(0);
		expect(lines[0]).toBe(path.join(home, '.local', 'share', 'audiobook-boss', 'bin'));
		expect(lines[0]).not.toBe(path.join(home, '.local', 'bin'));
	});

	it('is overridden by ABB_TOOLS_BIN (the folder setup installs into)', () => {
		const override = path.join(os.tmpdir(), 'abb-tools-override');
		const { result, lines } = toolsBinWith(override);
		expect(result.status, result.stderr).toBe(0);
		expect(lines[0]).toBe(override);
	});
});

const setupSh = readFileSync(path.join(repoRoot, 'scripts/setup.sh'), 'utf8');
const pinnedFfmpegRelease = /^ffmpeg_cli_release=(\S+)$/m.exec(setupSh)?.[1];
const pinnedFfmpegBuild = /^ffmpeg_cli_build=(\S+)$/m.exec(setupSh)?.[1];
const pinnedFfmpegBranch = /^ffmpeg_cli_branch=(\S+)$/m.exec(setupSh)?.[1];

function fakeCli(bin: string, name: string, version: string) {
	mkdirSync(bin, { recursive: true });
	const file = path.join(bin, name);
	writeFileSync(file, `#!/bin/bash\necho "ffmpeg version ${version} Copyright"\n`);
	chmodSync(file, 0o755);
}

function readbackCli(version: string) {
	const home = mkdtempSync(path.join(os.tmpdir(), 'abb-setup-ffmpeg-'));
	scratch.push(home);
	const tools = path.join(home, 'tools');
	fakeCli(tools, 'ffmpeg', version);
	fakeCli(tools, 'ffprobe', version);
	const script = [
		`source <(sed '/^require_prerequisites$/,$d' scripts/setup.sh)`,
		'is_darwin() { return 1; }',
		'uname() { if [[ "$1" == -m ]]; then printf x86_64; else printf Linux; fi; }',
		'fetch_verified() { printf "DOWNLOAD %s %s\\n" "$1" "$2"; exit 42; }',
		'ensure_readback_cli',
	].join('\n');
	return spawnSync('bash', ['-c', script], {
		cwd: repoRoot,
		encoding: 'utf8',
		env: {
			PATH: `${bashDir}:/usr/bin:/bin`,
			HOME: home,
			ABB_TOOLS_BIN: tools,
		},
	});
}

describe('FFmpeg readback CLI', () => {
	it('pins a month-end FFmpeg-Builds release (2-year retention) on major 9', () => {
		const match = /^autobuild-(\d{4})-(\d{2})-(\d{2})-\d{2}-\d{2}$/.exec(pinnedFfmpegRelease ?? '');
		expect(match, `expected autobuild-YYYY-MM-DD-HH-MM, got ${pinnedFfmpegRelease}`).not.toBeNull();
		const [, year, month, day] = match as RegExpExecArray;
		const monthNumber = Number(month);
		const dayNumber = Number(day);
		expect(monthNumber).toBeGreaterThanOrEqual(1);
		expect(monthNumber).toBeLessThanOrEqual(12);
		expect(dayNumber).toBeGreaterThanOrEqual(28);
		expect(dayNumber).toBeLessThanOrEqual(31);
		const nextDay = new Date(Date.UTC(Number(year), monthNumber - 1, dayNumber + 1));
		expect(
			nextDay.getUTCDate(),
			`daily FFmpeg-Builds releases expire after 14 days; ${pinnedFfmpegRelease} is not the last day of its month`,
		).toBe(1);
		expect(pinnedFfmpegBranch).toMatch(/^9\.\d+$/);
		expect(pinnedFfmpegBuild).toMatch(
			new RegExp(`^n${pinnedFfmpegBranch?.replace('.', '\\.')}[.-]`),
		);
	});

	it('installs the pinned build when the tools folder has a different FFmpeg 9', () => {
		const result = readbackCli('n9.0.1-1-g0000000000-20261001');
		expect(result.status, result.stderr).toBe(42);
		expect(result.stdout).toContain(
			`DOWNLOAD https://github.com/FFmpeg-Builds/FFmpeg-Builds/releases/download/${pinnedFfmpegRelease} ffmpeg-${pinnedFfmpegBuild}-linux64-gpl-${pinnedFfmpegBranch}.tar.xz`,
		);
	});

	it('keeps the tools-folder CLI when its version is the pinned build', () => {
		const result = readbackCli(`${pinnedFfmpegBuild}-20261031`);
		expect(result.status, result.stderr).toBe(0);
		expect(result.stdout).not.toContain('DOWNLOAD');
		expect(result.stdout).toContain(`Using FFmpeg readback CLI ${pinnedFfmpegBuild}`);
	});
});

describe('tool pins live in setup.sh', () => {
	const workflow = readFileSync(path.join(repoRoot, '.github/workflows/ci.yml'), 'utf8');

	it('has ci.yml call setup.sh instead of installing pinned tools itself', () => {
		expect(workflow).not.toMatch(/taiki-e\/install-action|cargo-(audit|deny)@/);
		expect(workflow).toContain('bash scripts/setup.sh supply-chain');
	});
});
