import { existsSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { afterEach, describe, expect, it } from 'bun:test';

import { FFMPEG_PROVENANCE, LICENSE_RESOURCES } from './app-bundle';
import { bundleResourceProblems, ffmpegNoticeProblem } from './check-bundled-licenses';

describe('bundled licenses', () => {
	const scratch: string[] = [];
	afterEach(() => {
		for (const dir of scratch.splice(0)) rmSync(dir, { recursive: true, force: true });
	});

	function layout() {
		const root = mkdtempSync(path.join(os.tmpdir(), 'abb-release-licenses-'));
		scratch.push(root);
		mkdirSync(path.join(root, 'vendor/lib'), { recursive: true });
		writeFileSync(path.join(root, 'vendor/lib/COPYING'), 'license text');
		writeFileSync(path.join(root, 'vendor/lib/NOTICE.md'), 'notice text');
		const resourcesDir = path.join(root, 'App.app/Contents/Resources');
		mkdirSync(path.join(resourcesDir, 'licenses'), { recursive: true });
		const resources = [
			['vendor/lib/COPYING', 'licenses/Lib.txt'],
			['vendor/lib/NOTICE.md', 'licenses/Lib-source.md'],
		] as const;
		const check = () => bundleResourceProblems(resources, root, resourcesDir);
		return { resourcesDir, check };
	}

	it('ships the FAAC, FFmpeg, and Opus license text and source notice', () => {
		expect(LICENSE_RESOURCES.map(([, target]) => target)).toEqual([
			'licenses/FAAC-LGPL-2.1.txt',
			'licenses/FAAC-source.md',
			'licenses/FFmpeg-LGPL-2.1.txt',
			'licenses/FFmpeg-source.md',
			'licenses/Opus-BSD.txt',
			'licenses/Opus-source.md',
		]);
		const repoRoot = path.resolve(import.meta.dirname, '..');
		expect(
			LICENSE_RESOURCES.filter(([source]) => !existsSync(path.join(repoRoot, source))),
		).toEqual([]);
	});

	it('passes when every listed resource ships with its source bytes', () => {
		const { resourcesDir, check } = layout();
		writeFileSync(path.join(resourcesDir, 'licenses/Lib.txt'), 'license text');
		writeFileSync(path.join(resourcesDir, 'licenses/Lib-source.md'), 'notice text');
		expect(check()).toEqual([]);
	});

	it('names a missing resource and one that differs from its source', () => {
		const { resourcesDir, check } = layout();
		writeFileSync(path.join(resourcesDir, 'licenses/Lib-source.md'), 'stale notice');
		expect(check()).toEqual([
			'licenses/Lib.txt is missing (from vendor/lib/COPYING)',
			'licenses/Lib-source.md differs from vendor/lib/NOTICE.md',
		]);
	});

	it('names a shipped FFmpeg notice that lacks the pinned commit', () => {
		const { resourcesDir } = layout();
		const resources = [[FFMPEG_PROVENANCE, 'licenses/FFmpeg-source.md']] as const;
		const pinned = 'f'.repeat(40);
		writeFileSync(path.join(resourcesDir, 'licenses/FFmpeg-source.md'), `commit \`${pinned}\``);
		expect(ffmpegNoticeProblem(resources, resourcesDir, pinned)).toBeUndefined();
		expect(ffmpegNoticeProblem(resources, resourcesDir, 'e'.repeat(40))).toBe(
			`licenses/FFmpeg-source.md does not name the pinned FFmpeg commit ${'e'.repeat(40)}`,
		);
		expect(ffmpegNoticeProblem([], resourcesDir, pinned)).toContain('ships no');
	});
});
