import { afterEach, describe, expect, it, vi } from 'vitest';
import { liveInputCapability } from '../../lib/tauri/capabilities/input';
import { createFakeEngine, type FakeEngine } from '../../test/fixtures/fakeEngine';
import type { SessionOutcome } from '../../lib/generated/tauri';
import { createAppRuntime, type AppRuntime } from '../runtime';
import { toInspectorViewFromInput } from '.';

describe('input owner', () => {
	let runtime: AppRuntime | undefined;
	let engine: FakeEngine;

	afterEach(() => {
		runtime?.dispose();
		runtime = undefined;
	});

	async function open(input = liveInputCapability): Promise<AppRuntime> {
		engine = createFakeEngine();
		runtime = await createAppRuntime({ engine, input });
		return runtime;
	}

	it('imports the chosen paths and shows the engine titles', async () => {
		const app = await open();
		engine.respond = (intent) =>
			intent.kind === 'import' ? engine.restore('duplicates', 1) : undefined;

		await app.input.importIntent({ type: 'importPaths', paths: ['/fixture/media/alpha.wav'] });

		await vi.waitFor(() => expect(app.input.view().titles).toHaveLength(1));
		expect(engine.sessionIntents).toContainEqual({
			kind: 'import',
			paths: ['/fixture/media/alpha.wav'],
		});
		const view = app.input.view();
		expect(view.titles.map((title) => title.anchor.path)).toEqual(['/fixture/media/alpha.wav']);
	});

	it('words the reason an import added nothing', async () => {
		const app = await open();

		engine.change((state) => {
			state.titles.notice = { kind: 'duplicatesOnly' };
		});
		expect(app.input.view().errorMessage).toBe(
			'No new files added. All analyzed files were already in the list.',
		);

		engine.change((state) => {
			state.titles.notice = { kind: 'noSupportedFiles', formatsText: 'MP3 and M4B' };
		});
		expect(app.input.view().errorMessage).toBe(
			'No supported audio files found. Please use MP3 and M4B files.',
		);

		engine.change((state) => {
			state.titles.notice = {
				kind: 'analysisFailed',
				error: { code: 'io_error', category: 'io', message: 'Disk unreadable', detail: null },
			};
		});
		expect(app.input.view().errorMessage).toBe('Disk unreadable');

		engine.change((state) => {
			state.titles.notice = {
				kind: 'skippedPaths',
				skipped: [
					{
						path: '/books/Locked',
						reason:
							'File validation failed: Cannot read the folder: Permission denied (os error 13)',
					},
					{
						path: '/books/missing.mp3',
						reason:
							'File validation failed: Cannot read it: No such file or directory (os error 2)',
					},
				],
			};
		});
		expect(app.input.view().errorMessage).toBe(
			[
				'Skipped what ABB could not read:',
				'/books/Locked (File validation failed: Cannot read the folder: Permission denied (os error 13))',
				'/books/missing.mp3 (File validation failed: Cannot read it: No such file or directory (os error 2))',
			].join('\n'),
		);
	});

	it('explains a picker that could not open and sends no import', async () => {
		const app = await open({
			...liveInputCapability,
			openDirectory: vi.fn(async () => {
				throw new Error('boom');
			}),
		});

		await app.input.importIntent({ type: 'pickFolder' });

		expect(app.input.view().errorMessage).toBe('boom');
		expect(engine.sessionIntents.some((intent) => intent.kind === 'import')).toBe(false);
	});

	it('reports whether the engine accepted a selection change', async () => {
		const app = await open();
		engine.restore('pair', 1);
		const select = () =>
			app.input.selectFile({ index: 1, modifiers: { multi: false, range: false } });

		expect(await select()).toBe(true);
		engine.respond = (): SessionOutcome => ({ kind: 'draftRejected', message: 'Bad date' });
		expect(await select()).toBe(false);
		engine.respond = (): SessionOutcome => ({
			kind: 'rejected',
			error: {
				code: 'internal_error',
				category: 'internal',
				message: 'Session closed',
				detail: null,
			},
		});
		expect(await select()).toBe(false);
		expect(app.engine.refusal()).toBe('Session closed');
	});

	it('addresses selection by the title the user clicked', async () => {
		const app = await open();
		engine.restore('pair', 1);
		await app.input.selectFile({ index: 1, modifiers: { multi: false, range: false } });
		expect(engine.sessionIntents.filter((intent) => intent.kind === 'selectFile')).toEqual([
			{
				kind: 'selectFile',
				titleId: 'title-2',
				modifiers: { multi: false, range: false },
			},
		]);
	});

	it('addresses removal by the title the user clicked', async () => {
		const app = await open();
		engine.restore('pair', 1);
		const [clicked] = app.input.view().titles.map((title) => title.anchor);
		app.input.removeFile(clicked);
		app.input.removeFile(clicked);
		await vi.waitFor(() =>
			expect(engine.sessionIntents.filter((intent) => intent.kind === 'removeFile')).toEqual([
				{ kind: 'removeFile', inputId: 'title-1' },
				{ kind: 'removeFile', inputId: 'title-1' },
			]),
		);
	});

	it('returns at once and shows the change when the engine replies', async () => {
		const app = await open();
		engine.restore('removal', 2);
		const [clicked] = app.input.view().titles.map((title) => title.anchor);
		let release: () => void = () => {};
		engine.respond = (intent) =>
			intent.kind === 'removeFile'
				? new Promise<SessionOutcome>((resolve) => {
						release = () => resolve(engine.restore('removal', 3));
					})
				: undefined;

		expect(app.input.removeFile(clicked)).toBeUndefined();
		await vi.waitFor(() =>
			expect(engine.sessionIntents.map((intent) => intent.kind)).toContain('removeFile'),
		);
		expect(app.input.view().titles).toHaveLength(3);

		release();
		await vi.waitFor(() =>
			expect(app.input.view().titles.map((title) => title.anchor.path)).toEqual([
				'/fixture/media/beta.wav',
				'/fixture/media/gamma.wav',
			]),
		);
		expect(app.engine.refusal()).toBeNull();
	});

	it('shows why the engine refused a change nothing waited for', async () => {
		const app = await open();
		engine.restore('duplicates', 1);
		engine.respond = (intent): SessionOutcome | undefined =>
			intent.kind === 'clearAll'
				? {
						kind: 'rejected',
						error: {
							code: 'invalid_input',
							category: 'validation',
							message: 'The list is locked.',
							detail: null,
						},
					}
				: undefined;

		app.input.clearAllFiles();

		await vi.waitFor(() => expect(app.engine.refusal()).toBe('The list is locked.'));
		expect(app.input.view().titles).toHaveLength(1);
	});

	it('keeps drag-over state in the view and out of the engine', async () => {
		const app = await open();
		const sent = engine.sessionIntents.length;

		app.input.setDragOver(true);

		expect(app.input.view().isDragOver).toBe(true);
		expect(engine.sessionIntents).toHaveLength(sent);
	});
	it('shows the selected source position and counts every source in a grouped title', async () => {
		const app = await open();
		engine.restore('scatter', 2);
		const inspect = () => toInspectorViewFromInput(app.input.view());
		expect(inspect().contextDetail).toBe('2 of 3');
		engine.restore('grouping', 5);
		expect(inspect().contextText).toBe('2 files selected');
	});

	it('shows no audio facts for a selected title the engine marks failed or removed', async () => {
		const app = await open();
		engine.restore('removal', 1);
		engine.change((state) => {
			const [, bad, gone] = state.titles.titles;
			for (const file of [bad.anchor, bad.sources[0].file]) file.status = 'failed';
			for (const file of [gone.anchor, gone.sources[0].file]) file.status = 'removedFinished';
		});
		const inspect = (index: number) => {
			engine.change((state) => {
				state.selection.selectedIndices = [index];
			});
			return toInspectorViewFromInput(app.input.view());
		};
		expect(inspect(0).codecText).toBe('PCM S16LE');
		expect(inspect(1).codecText).toBe('---');
		expect(inspect(2).codecText).toBe('---');
	});

	it('reports the selected titles and whether one is selected by identity', async () => {
		engine = createFakeEngine();
		engine.restore('scatter', 4);
		runtime = await createAppRuntime({ engine });
		const [a, b, c] = runtime.input.view().titles.map((title) => title.anchor);

		expect(runtime.input.view().selectedTitles.map((title) => title.anchor.inputId)).toEqual([
			a.inputId,
			c.inputId,
		]);
		expect(runtime.input.isSelected(a)).toBe(true);
		expect(runtime.input.isSelected(b)).toBe(false);
		expect(runtime.input.isSelected(c)).toBe(true);
	});

	it('words a grouped title from the engine totals', async () => {
		engine = createFakeEngine();
		engine.restore('grouping', 5);
		runtime = await createAppRuntime({ engine });
		const [title] = runtime.input.view().titles;

		expect(runtime.input.detailsFor(title)).toBe('Ann Author • 0:02 • 172.5 KB • WAV • 2 chapters');
	});
});
