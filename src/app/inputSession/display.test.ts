import { describe, expect, it } from 'vitest';
import type { AudioFile, TitleSnapshot, TitleTotals } from '../../lib/generated/tauri';
import { failedFile, readyFile, removedFile } from '../../test/fixtures/fakeEngine';
import { cueNotice } from './cueNotice';
import { formatFileDetails, titleDetails } from './display';

const REMOVED =
	'Exported. Its download was removed to save space; acquire it again to export it again.';

describe('file details', () => {
	it('shows a failed file as an error', () => {
		const file = failedFile('/books/broken.m4b', 'Broken audio source');

		expect(formatFileDetails(file)).toBe('Error: Broken audio source');
	});

	it('shows an exported title whose download was removed without an error prefix', () => {
		const file = removedFile('/books/done.m4b');

		expect(formatFileDetails(file)).toBe(REMOVED);
	});

	it('shows a ready file by its facts, with --- for what the engine left out', () => {
		const file = readyFile('/books/a.m4b', {
			artist: 'Author',
			duration: 3600,
			size: 2048,
			format: 'M4B',
		});

		expect(formatFileDetails(file)).toBe('Author • 1:00:00 • 2.0 KB • M4B');
		const unmeasured = readyFile('/books/a.m4b', {
			artist: 'Author',
			duration: null,
			size: null,
			format: 'M4B',
		});
		expect(formatFileDetails(unmeasured)).toBe('Author • --- • --- • M4B');
	});
});

describe('title details', () => {
	const totals: TitleTotals = {
		chapterCount: 3,
		durationSeconds: 7200,
		sizeBytes: 4096,
	};
	const title = (anchor: AudioFile, files: AudioFile[], withTotals = totals): TitleSnapshot => ({
		anchor,
		sources: files.map((file) => ({ file, companions: [] })),
		totals: withTotals,
	});
	const group = (anchor: AudioFile, withTotals = totals) =>
		title(anchor, [anchor, readyFile('/books/z.m4b')], withTotals);

	it('combines a ready group from the engine totals', () => {
		const anchor = readyFile('/books/a.m4b', { artist: 'Author', format: 'M4B' });

		expect(titleDetails(group(anchor))).toBe('Author • 2:00:00 • 4.0 KB • M4B • 3 chapters');
		expect(
			titleDetails(group(anchor, { chapterCount: 0, durationSeconds: null, sizeBytes: null })),
		).toBe('Author • --- • --- • M4B');
	});

	it('shows the engine text of a group that is not ready', () => {
		const failed = failedFile('/books/a.m4b', 'Broken audio source');
		const removed = removedFile('/books/b.m4b');

		expect(titleDetails(group(failed))).toBe('Error: Broken audio source');
		expect(titleDetails(group(removed))).toBe(REMOVED);
	});

	it('shows a single title by its own file', () => {
		const file = readyFile('/books/a.m4b', {
			duration: 60,
			size: 1024,
			format: 'M4B',
		});

		expect(titleDetails(title(file, [file]))).toBe('1:00 • 1.0 KB • M4B');
	});
});

describe('cue notice', () => {
	const withCue = (
		status: 'ready' | 'needsConfirmation' | 'invalid' | 'ignored' | 'embeddedPreferred',
		actions: ('confirmHundredths' | 'ignore')[],
	) =>
		readyFile('/books/a.mp3', {
			chapterPlan: {
				chapters: [{ title: 'One', startMs: 0, endMs: 1000 }],
				fromCue: true,
				sourceFingerprint: '1:1',
			},
			cueSource: { fileName: 'a.cue', status, message: 'About the CUE.', actions },
		});

	it('offers exactly the actions the engine lists, labelled', () => {
		expect(cueNotice(withCue('needsConfirmation', ['confirmHundredths', 'ignore']))).toEqual({
			summary: '1 chapter from a.cue',
			message: 'About the CUE.',
			note: 'This CUE uses nonstandard timestamps. Interpret the final field as hundredths of a second?',
			actions: [
				{ choice: 'confirmHundredths', label: 'Use hundredths' },
				{ choice: 'ignore', label: 'Ignore CUE' },
			],
		});
		expect(cueNotice(withCue('ready', ['ignore']))?.note).toBe('CUE chapters accepted.');
		expect(cueNotice(withCue('ready', []))?.actions).toEqual([]);
	});

	it('names the chapter source only for a CUE that supplies chapters', () => {
		expect(cueNotice(withCue('embeddedPreferred', []))?.summary).toBe(
			'1 chapter from embedded audio',
		);
		expect(cueNotice(withCue('ignored', []))).toMatchObject({
			summary: null,
			note: 'CUE ignored. Converting without its chapters.',
		});
		expect(cueNotice(withCue('invalid', ['ignore']))?.summary).toBeNull();
	});

	it('has no notice without a CUE', () => {
		expect(cueNotice(readyFile('/books/a.m4b'))).toBeNull();
	});
});
