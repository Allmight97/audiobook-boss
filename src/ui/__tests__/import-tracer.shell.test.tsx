import { screen, within } from '@solidjs/testing-library';
import userEvent from '@testing-library/user-event';
import { describe, expect, it, vi } from 'vitest';
import type { ProbedAudio } from '../../lib/generated/tauri';
import { createFakeEngine, type FakeEngine } from '../../test/fixtures/fakeEngine';
import { renderApp } from '../../test/fixtures/renderApp';

const pickAlpha = { openFiles: vi.fn(async () => ['/fixture/media/alpha.wav']) };

function engineImportingAlpha(facts: Partial<ProbedAudio> = {}): FakeEngine {
	const engine = createFakeEngine();
	engine.respond = (intent) => {
		if (intent.kind !== 'import') return undefined;
		const outcome = engine.restore('duplicates', 1);
		engine.change((state) => {
			Object.assign(state.titles.titles[0].anchor, facts);
			Object.assign(state.titles.titles[0].sources[0].file, facts);
		});
		return outcome;
	};
	return engine;
}

describe('Solid import tracer shell', () => {
	it('renders an analyzed local import row from picker intent', async () => {
		const user = userEvent.setup();
		const engine = engineImportingAlpha();
		await renderApp({ engine, input: pickAlpha });

		await user.click(screen.getByRole('button', { name: 'Add audio files' }));
		const row = await screen.findByRole('option', { name: 'Alpha' });
		expect(within(row).getByText('Alpha')).toBeInTheDocument();
		expect(within(row).getByText(/Ann Author/)).toBeInTheDocument();
		expect(screen.getByRole('region', { name: 'Input and File Order' })).toBeInTheDocument();
		expect(screen.getByRole('region', { name: 'Selected File Properties' })).toBeInTheDocument();
		expect(screen.getByRole('region', { name: 'Metadata Manager' })).toBeInTheDocument();
	});

	it("counts a CUE-backed file's chapters from its CUE plan", async () => {
		const user = userEvent.setup();
		const one = { title: 'One', startMs: 0, endMs: 400 };
		const two = { title: 'Two', startMs: 400, endMs: 1000 };
		const engine = engineImportingAlpha({
			chapterPlan: { chapters: [one, two], fromCue: true, sourceFingerprint: '1:1' },
			cueSource: {
				fileName: 'alpha.cue',
				status: 'ready',
				message: '',
				actions: ['ignore'],
			},
		});
		await renderApp({ engine, input: pickAlpha });

		await user.click(screen.getByRole('button', { name: 'Add audio files' }));
		const row = await screen.findByRole('option', { name: 'Alpha' });
		expect(within(row).getByText(/• 2 chapters$/)).toBeInTheDocument();
		expect(within(row).getByText('2 chapters from alpha.cue')).toBeInTheDocument();
	});

	it.each(['ignored', 'invalid'] as const)(
		'names no chapter source for a CUE with status %s',
		async (status) => {
			const user = userEvent.setup();
			const engine = engineImportingAlpha({
				chapterPlan: { chapters: [], fromCue: false, sourceFingerprint: '1:1' },
				cueSource: { fileName: 'alpha.cue', status, message: 'About the CUE.', actions: [] },
			});
			await renderApp({ engine, input: pickAlpha });

			await user.click(screen.getByRole('button', { name: 'Add audio files' }));
			const row = await screen.findByRole('option', { name: 'Alpha' });
			expect(within(row).getByText('About the CUE.')).toBeInTheDocument();
			expect(within(row).queryByText(/chapters? from/)).toBeNull();
		},
	);

	it('names a row and its reorder grip by the title label, not the file name', async () => {
		const user = userEvent.setup();
		const engine = engineImportingAlpha();
		await renderApp({ engine, input: pickAlpha });

		await user.click(screen.getByRole('button', { name: 'Add audio files' }));
		const row = await screen.findByRole('option', { name: 'Alpha' });
		expect(within(row).getByRole('button', { name: 'Reorder Alpha' })).toBeInTheDocument();
	});
});
