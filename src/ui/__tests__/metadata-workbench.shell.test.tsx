import { screen, waitFor } from '@solidjs/testing-library';
import userEvent from '@testing-library/user-event';
import { describe, expect, it, vi } from 'vitest';
import type { MetadataStatus } from '../../lib/generated/tauri';
import { createFakeEngine, type FakeEngine } from '../../test/fixtures/fakeEngine';
import { renderApp } from '../../test/fixtures/renderApp';

const pickAlpha = { openFiles: vi.fn(async () => ['/fixture/media/alpha.wav']) };

function engineWithTaggedBooks({ cover = true } = {}): FakeEngine {
	const engine = createFakeEngine();
	engine.respond = (intent) => {
		if (intent.kind !== 'import') return undefined;
		const outcome = engine.restore('duplicates', 1);
		if (cover)
			engine.change((state) => {
				state.metadata.cover.image = 'session/1/';
			});
		return outcome;
	};
	return engine;
}

function lastIntents(engine: FakeEngine, count: number) {
	return engine.sessionIntents.slice(-count);
}

describe('metadata workbench shell', () => {
	it.each([
		{ name: 'while a cover shows', cover: true, tabIndex: 0 },
		{ name: 'not when no cover shows', cover: false, tabIndex: -1 },
	])('lets Tab reach Clear cover $name', async ({ cover, tabIndex }) => {
		const engine = engineWithTaggedBooks({ cover });
		await renderApp({ engine, input: pickAlpha });
		await userEvent.click(screen.getByRole('button', { name: 'Add audio files' }));
		await waitFor(() => expect(screen.getByLabelText('Book Title')).toHaveValue('Alpha'));
		expect(screen.getByLabelText('Clear cover art')).toHaveAttribute('tabindex', String(tabIndex));
	});

	it('sends a typed title and the save to the engine in that order', async () => {
		const engine = engineWithTaggedBooks();
		await renderApp({ engine, input: pickAlpha });
		await userEvent.click(screen.getByRole('button', { name: 'Add audio files' }));
		await waitFor(() => expect(screen.getByLabelText('Book Title')).toHaveValue('Alpha'));
		const title = screen.getByLabelText<HTMLInputElement>('Book Title');
		title.focus();
		await userEvent.clear(title);
		await userEvent.type(title, 'Edited');
		engine.respond = (intent) => {
			if (intent.kind === 'setField' && intent.value === 'Edited')
				return engine.restore('retitle', 2);
			if (intent.kind !== 'save') return undefined;
			const saved: MetadataStatus = {
				kind: 'saveComplete',
				succeeded: 1,
				failed: 0,
				cancelled: 0,
				waiting: 0,
				held: 0,
				outputs: { updated: 0, elsewhere: 0, restartOffered: 0, failed: 0 },
			};
			engine.change((state) => {
				state.metadata.status = saved;
			});
			return { kind: 'applied' };
		};
		await userEvent.click(screen.getByTestId('metadata-save-btn'));
		await waitFor(() => expect(lastIntents(engine, 2)[1]).toEqual({ kind: 'save' }));
		expect(lastIntents(engine, 2)[0]).toEqual({
			kind: 'setField',
			binding: 1,
			field: 'title',
			value: 'Edited',
		});
		expect(title.value).toBe('Edited');
		expect(screen.getByTestId('metadata-status-message')).toHaveTextContent(
			'Metadata save complete: success=1, failed=0, cancelled=0',
		);
	});

	it('sends each form control to the engine field it edits', async () => {
		const engine = engineWithTaggedBooks();
		await renderApp({ engine, input: pickAlpha });
		await userEvent.click(screen.getByRole('button', { name: 'Add audio files' }));
		await waitFor(() => expect(screen.getByLabelText('Book Title')).toHaveValue('Alpha'));
		engine.respond = () => undefined;
		engine.change((state) => {
			state.metadata.form = { ...state.metadata.form, mode: 'multi' };
		});

		await userEvent.type(screen.getByLabelText('Publication Date'), '2');
		await userEvent.type(screen.getByLabelText('Description'), 'D');
		await userEvent.selectOptions(await screen.findByTestId('meta-series-part-action'), 'blank');

		await waitFor(() =>
			expect(lastIntents(engine, 3)).toEqual([
				{ kind: 'setField', binding: 1, field: 'date', value: '20012' },
				{ kind: 'setField', binding: 1, field: 'description', value: 'D' },
				{ kind: 'setFieldAction', binding: 1, field: 'seriesPart', action: 'blank' },
			]),
		);
	});

	it('saves from the global shortcut', async () => {
		const engine = engineWithTaggedBooks();
		await renderApp({ engine, input: pickAlpha });
		await userEvent.click(screen.getByRole('button', { name: 'Add audio files' }));
		await waitFor(() => expect(screen.getByLabelText('Book Title')).toHaveValue('Alpha'));
		const title = screen.getByLabelText<HTMLInputElement>('Book Title');
		await userEvent.type(title, ' Two');
		window.dispatchEvent(new KeyboardEvent('keydown', { key: 's', metaKey: true, bubbles: true }));
		await waitFor(() =>
			expect(lastIntents(engine, 2)).toEqual([
				{ kind: 'setField', binding: 1, field: 'title', value: 'Alpha Two' },
				{ kind: 'save' },
			]),
		);
	});
});
