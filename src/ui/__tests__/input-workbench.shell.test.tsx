import { fireEvent, screen, waitFor, within } from '@solidjs/testing-library';
import userEvent from '@testing-library/user-event';
import { describe, expect, it, onTestFinished, vi } from 'vitest';
import {
	SUPPORTED_AUDIO_IMPORT_EXTENSIONS,
	SUPPORTED_AUDIO_IMPORT_SUPPORT_TEXT,
	type SessionIntent,
	type SessionOutcome,
} from '../../lib/generated/tauri';
import {
	createFakeEngine,
	failedFile,
	removedFile,
	type FakeEngine,
} from '../../test/fixtures/fakeEngine';
import { renderApp } from '../../test/fixtures/renderApp';
import type { InputCapability } from '../../lib/tauri/capabilities/input';
import { tauriClient } from '../../lib/tauri/client';

const REMOVAL_NOTE =
	'Exported. Its download was removed to save space; acquire it again to export it again.';

const ALPHA = '/fixture/media/alpha.wav';
const THREE_BOOKS = [ALPHA, '/fixture/media/beta.wav', '/fixture/media/gamma.wav'];

let engine: FakeEngine;

async function start(
	options: {
		imported?: readonly [scenario: string, step: number];
		answer?: (intent: SessionIntent) => SessionOutcome | undefined;
		input?: Partial<InputCapability>;
	} = {},
) {
	engine = createFakeEngine();
	const { imported, answer } = options;
	engine.respond = (intent) => {
		if (intent.kind === 'import' && imported) return engine.restore(...imported);
		return answer?.(intent);
	};
	return await renderApp({ engine, input: options.input });
}

async function importBooks(
	runtime: Awaited<ReturnType<typeof start>>['runtime'],
	paths: string[],
): Promise<void> {
	await runtime.input.importIntent({ type: 'importPaths', paths });
	await waitFor(() => expect(runtime.input.view().titles.length).toBeGreaterThan(0));
}

describe('Solid input workbench', () => {
	it('imports audio and enables grouping only for multiple selected titles', async () => {
		const user = userEvent.setup();
		const { runtime } = await start({
			input: { openFiles: vi.fn(async () => [ALPHA]) },
			imported: ['duplicates', 1],
		});

		await user.click(screen.getByRole('button', { name: 'Add audio files' }));
		const row = await screen.findByRole('option', { name: 'Alpha' });
		expect(within(row).getByText('705.6 kbps · 44.1 kHz · Mono · PCM S16LE')).toBeVisible();
		expect(runtime.input.view().titles).toHaveLength(1);
		expect(screen.getByRole('button', { name: 'Group as one title' })).toBeDisabled();
		expect(runtime.input.view().selectedIndices).toEqual([0]);
	});

	it('opens the picker with the engine import formats and shows the engine support text', async () => {
		const user = userEvent.setup();
		const openFiles = vi.fn(async () => []);
		const { runtime } = await start({ input: { openFiles } });

		expect(runtime.input.view().supportText).toBe(SUPPORTED_AUDIO_IMPORT_SUPPORT_TEXT);
		await user.click(screen.getByRole('button', { name: 'Add audio files' }));

		expect(openFiles).toHaveBeenCalledWith({
			filters: [{ name: 'Audio Files', extensions: [...SUPPORTED_AUDIO_IMPORT_EXTENSIONS] }],
		});
	});

	it('edits only selected titles through one mixed-value audio editor', async () => {
		const user = userEvent.setup();
		const selected: Record<string, number> = { 'title-1': 8, 'title-2': 9, 'title-3': 10 };
		const { runtime } = await start({
			imported: ['mixed-audio', 7],
			answer: (intent) =>
				intent.kind === 'selectFile'
					? engine.restore('mixed-audio', selected[intent.titleId])
					: undefined,
		});
		await importBooks(runtime, THREE_BOOKS);
		await runtime.input.selectFile({
			index: 0,
			modifiers: { multi: false, range: false },
		});
		await runtime.input.selectFile({
			index: 1,
			modifiers: { multi: true, range: false },
		});
		await user.click(screen.getByRole('button', { name: 'Audio settings · 2 titles' }));
		const editor = screen.getByRole('dialog', {
			name: 'Audio settings for 2 selected titles',
		});
		await user.click(within(editor).getByText(/Encoding settings/));
		expect(within(editor).getByLabelText('Channels')).toHaveValue('');
		expect(within(editor).getByLabelText('Profile')).toHaveValue('');

		await user.selectOptions(within(editor).getByLabelText('Channels'), 'mono');
		await waitFor(() =>
			expect(engine.sessionIntents).toContainEqual({
				kind: 'setTitleAudio',
				titleIds: ['title-1', 'title-2'],
				edit: { field: 'channels', value: 'mono' },
			}),
		);
		await user.keyboard('{Escape}');
		expect(screen.queryByRole('dialog', { name: /Audio settings for/ })).not.toBeInTheDocument();

		await user.click(screen.getByRole('button', { name: 'Audio plan for Gamma' }));
		const titleEditor = screen.getByRole('dialog', { name: 'Audio plan' });
		await user.selectOptions(within(titleEditor).getByLabelText('Audio handling'), 'encode');
		await waitFor(() =>
			expect(engine.sessionIntents).toContainEqual({
				kind: 'setTitleAudio',
				titleIds: ['title-3'],
				edit: { field: 'intent', value: 'encode' },
			}),
		);
		expect(runtime.input.view().selectedIndices).toEqual([0, 1]);
		await user.keyboard('{Escape}');
		await user.click(screen.getByRole('button', { name: 'Audio settings · 2 titles' }));
		await runtime.input.selectFile({
			index: 2,
			modifiers: { multi: false, range: false },
		});
		expect(screen.queryByRole('dialog', { name: /Audio settings for/ })).not.toBeInTheDocument();
	});

	it('shows the engine plan, its failure, and the estimate in the audio plan popover', async () => {
		const user = userEvent.setup();
		const { runtime } = await start({ imported: ['grouping', 2] });
		await importBooks(runtime, THREE_BOOKS);
		engine.change((state) => {
			state.audio.titles['title-1'].plan = { kind: 'pending' };
			state.audio.titles['title-1'].estimate = null;
		});
		const indicator = await screen.findByRole('button', {
			name: 'Audio plan for Alpha',
		});
		const row = screen.getByRole('option', { name: 'Alpha' });
		expect(within(row).queryByTitle('Estimated output size')).not.toBeInTheDocument();

		await user.click(indicator);
		const popup = screen.getByRole('dialog', { name: 'Audio plan' });
		expect(popup).toHaveTextContent('Checking source audio…');

		engine.restore('grouping', 3);
		await waitFor(() => expect(popup).toHaveTextContent('Mono'));
		expect(popup).toHaveTextContent('Opus input rate48 kHz');
		expect(popup).toHaveTextContent('Encoding is required for the selected M4A output.');
		expect(within(row).getByTitle('Estimated output size')).toHaveTextContent('8.0 KB');

		engine.change((state) => {
			state.audio.titles['title-1'].plan = {
				kind: 'failed',
				message: 'Sources cannot be joined',
				field: null,
			};
			state.audio.titles['title-1'].estimate = null;
		});
		await waitFor(() => expect(popup).toHaveTextContent('Sources cannot be joined'));
		expect(within(row).queryByTitle('Estimated output size')).not.toBeInTheDocument();
	});

	it('shows a grouped title the engine marks failed as failed, with its error', async () => {
		const { runtime } = await start({ imported: ['grouping', 5] });
		await importBooks(runtime, THREE_BOOKS);
		engine.change((state) => {
			const [title] = state.titles.titles;
			const { path, inputId, label } = title.anchor;
			title.anchor = failedFile(path, 'Broken audio source', { inputId, label });
		});
		await waitFor(() => {
			const row = screen.getByRole('option', { name: 'Alpha' });
			expect(row).toHaveAttribute('data-state', 'failed');
			expect(row).toHaveTextContent('Error: Broken audio source');
		});
	});

	it('shows an exported title whose download was removed as finished, not as an error', async () => {
		const { runtime } = await start({ imported: ['duplicates', 1] });
		await importBooks(runtime, [ALPHA]);
		engine.change((state) => {
			const [title] = state.titles.titles;
			const { path, inputId, label } = title.anchor;
			title.anchor = removedFile(path, { inputId, label });
		});
		const row = await screen.findByRole('option', { name: 'Alpha' });
		engine.change((state) => {
			state.audio.titles['title-1'].plan = {
				kind: 'failed',
				message: 'Source is not valid',
				field: null,
			};
			state.audio.titles['title-1'].estimate = null;
		});
		await waitFor(() => expect(row).toHaveTextContent(REMOVAL_NOTE));
		expect(row).toHaveAttribute('data-state', 'removedFinished');
		expect(row).not.toHaveTextContent('Error:');
		expect(row).not.toHaveTextContent('Choose audio');
		expect(screen.queryByRole('button', { name: 'Audio plan for Alpha' })).toBeNull();
		expect(screen.queryByTitle('Estimated output size')).toBeNull();
	});

	it('keeps a grouped title’s PDF chip when only a later source has a companion', async () => {
		const { runtime } = await start({ imported: ['grouping', 5] });
		await importBooks(runtime, THREE_BOOKS);
		engine.change((state) => {
			const [group] = state.titles.titles;
			const later = group.sources.find((source) => source.file.inputId === 'title-2');
			if (later) later.companions = ['Guide.pdf'];
		});
		await waitFor(() => {
			const row = screen.getByRole('option', { name: 'Alpha' });
			expect(within(row).getByText('PDF')).toBeVisible();
		});
	});

	it("shows a grouped title's chapter total from the engine", async () => {
		const { runtime } = await start({ imported: ['grouping', 5] });
		await importBooks(runtime, THREE_BOOKS);
		await waitFor(() => {
			const row = screen.getByRole('option', { name: 'Alpha' });
			expect(row).toHaveTextContent('2 chapters');
		});
	});

	it('edits one stack through its audio popover', async () => {
		const user = userEvent.setup();
		const { runtime } = await start({
			imported: ['grouping', 5],
			answer: (intent) =>
				intent.kind === 'applyDefaultAudio' ? engine.restore('grouping', 6) : undefined,
		});
		await importBooks(runtime, THREE_BOOKS);
		const stack = () => runtime.input.view().titles[0].anchor;
		await waitFor(() => expect(runtime.encoding.plan(stack()).kind).toBe('choiceRequired'));
		const indicator = screen.getByRole('button', {
			name: 'Audio plan for Alpha',
		});
		await user.hover(indicator);
		const popup = await screen.findByRole('dialog', { name: 'Audio plan' });
		expect(popup).toHaveTextContent('Choose this title’s audio');
		expect(popup.parentElement).toBe(document.body);
		fireEvent.mouseLeave(indicator);
		fireEvent.mouseEnter(popup);
		await new Promise((resolve) => setTimeout(resolve, 250));
		expect(popup).toBeInTheDocument();
		const selections = () => engine.sessionIntents.filter((intent) => intent.kind === 'selectFile');
		const beforeHeadingClick = selections().length;
		await user.click(within(popup).getByText('Choose this title’s audio'));
		expect(selections()).toHaveLength(beforeHeadingClick);
		await user.click(indicator);
		await user.click(within(popup).getByRole('button', { name: 'Apply App Settings' }));
		await waitFor(() => expect(runtime.encoding.plan(stack()).kind).not.toBe('choiceRequired'));
		expect(engine.sessionIntents).toContainEqual({
			kind: 'applyDefaultAudio',
			titleIds: ['title-1'],
		});
		expect(within(popup).queryByRole('option', { name: /App default/ })).not.toBeInTheDocument();
		await user.selectOptions(within(popup).getByLabelText('Output'), 'm4aOpus');
		await waitFor(() =>
			expect(engine.sessionIntents).toContainEqual({
				kind: 'setTitleAudio',
				titleIds: ['title-1'],
				edit: { field: 'format', value: 'm4aOpus' },
			}),
		);
		await user.click(within(popup).getByText('Using AAC with M4B'));
		await new Promise((resolve) => setTimeout(resolve, 50));
		expect(popup).toBeInTheDocument();
		await user.keyboard('{Escape}');
		fireEvent.focus(indicator);
		fireEvent.mouseEnter(indicator);
		expect(screen.queryByRole('dialog', { name: 'Audio plan' })).not.toBeInTheDocument();
	});

	it('says why the Opus compatibility page did not open', async () => {
		const user = userEvent.setup();
		const { runtime } = await start({ imported: ['grouping', 2] });
		await importBooks(runtime, THREE_BOOKS);
		const openUrl = vi.spyOn(tauriClient, 'openUrl').mockRejectedValueOnce({
			code: 'opener_failed',
			category: 'io',
			message: 'No browser could be started.',
			detail: null,
		});
		const indicator = screen.getByRole('button', { name: 'Audio plan for Alpha' });
		await user.click(indicator);
		const popup = await screen.findByRole('dialog', { name: 'Audio plan' });

		await user.click(within(popup).getByRole('button', { name: 'Player compatibility' }));

		expect(openUrl).toHaveBeenCalledTimes(1);
		expect(await within(popup).findByText('No browser could be started.')).toBeInTheDocument();
	});

	it('handles keyboard actions only from the focused listbox', async () => {
		const selected: Record<string, number> = { 'title-1': 2, 'title-2': 3 };
		const { runtime } = await start({
			imported: ['pair', 1],
			answer: (intent) => {
				if (intent.kind === 'selectFile') return engine.restore('pair', selected[intent.titleId]);
				if (intent.kind === 'selectAll') return engine.restore('pair', 4);
				return undefined;
			},
		});
		void runtime.input.importIntent({
			type: 'importPaths',
			paths: [ALPHA, '/fixture/media/beta.wav'],
		});
		const listbox = await screen.findByRole('listbox', { name: 'Audio files' });
		await waitFor(() => {
			expect(within(listbox).getAllByRole('option')).toHaveLength(2);
		});
		fireEvent.keyDown(listbox, { key: 'ArrowDown' });
		await waitFor(() => {
			expect(runtime.input.view().selectedIndices).toEqual([0]);
		});

		const [first] = within(listbox).getAllByRole('option');
		first.focus();
		const selections = () => engine.sessionIntents.filter((intent) => intent.kind === 'selectFile');
		const before = selections().length;
		fireEvent.keyDown(first, { key: 'ArrowDown' });
		await waitFor(() => {
			expect(runtime.input.view().selectedIndices).toEqual([1]);
		});
		expect(selections()).toHaveLength(before + 1);

		fireEvent.keyDown(document.body, { key: 'ArrowDown' });
		expect(runtime.input.view().selectedIndices).toEqual([1]);

		fireEvent.keyDown(listbox, { key: 'a', ctrlKey: true });
		await waitFor(() => {
			expect(runtime.input.view().selectedIndices).toEqual([0, 1]);
		});
	});

	it('routes cover-art drops away from import and imports file-area drops', async () => {
		const cover = document.createElement('div');
		cover.id = 'cover-art-area';
		document.body.appendChild(cover);
		onTestFinished(() => cover.remove());
		cover.getBoundingClientRect = () => ({
			left: 0,
			right: 100,
			top: 0,
			bottom: 100,
			width: 100,
			height: 100,
			x: 0,
			y: 0,
			toJSON: () => ({}),
		});

		const { input } = await start({ imported: ['duplicates', 1] });
		await waitFor(() => {
			expect(input.dropListening()).toBe(true);
		});

		const container = screen.getByLabelText('File list');
		container.getBoundingClientRect = () => ({
			left: 150,
			right: 400,
			top: 150,
			bottom: 350,
			width: 250,
			height: 200,
			x: 150,
			y: 150,
			toJSON: () => ({}),
		});

		input.drop(['/tmp/image.png'], { x: 50, y: 50 });
		await waitFor(() => {
			expect(engine.sessionIntents).toContainEqual({
				kind: 'loadCoverFromDrop',
				paths: ['/tmp/image.png'],
			});
		});
		expect(engine.sessionIntents.some((intent) => intent.kind === 'import')).toBe(false);

		input.drop([ALPHA], { x: 200, y: 200 });
		await waitFor(() => {
			expect(engine.sessionIntents).toContainEqual({ kind: 'import', paths: [ALPHA] });
		});
	});

	it('shows the engine order lock and its refused-import notice', async () => {
		await start();
		engine.change((state) => {
			state.titles.orderLocked = true;
			state.titles.notice = { kind: 'orderLocked' };
		});
		await waitFor(() => {
			expect(screen.getByTestId('file-order-lock')).toBeVisible();
			expect(screen.getByText(/Wait for completion to add files/)).toBeInTheDocument();
		});
	});
});
