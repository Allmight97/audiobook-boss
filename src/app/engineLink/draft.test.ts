import { createRoot } from 'solid-js';
import { describe, expect, it, vi } from 'vitest';
import { createDraft } from './draft';

describe('createDraft', () => {
	it('deduplicates concurrent flush calls for the same entry', async () => {
		let resolveSend!: () => void;
		const send = vi.fn(
			() =>
				new Promise<void>((resolve) => {
					resolveSend = resolve;
				}),
		);
		const refuse = vi.fn();

		await createRoot(async (dispose) => {
			const draft = createDraft<string>({ send, refuse });
			draft.set('hello');
			const first = draft.flush();
			const second = draft.flush();
			expect(send).toHaveBeenCalledTimes(1);
			resolveSend();
			expect(await Promise.all([first, second])).toEqual([true, true]);
			expect(draft.value()).toBeUndefined();
			dispose();
		});
	});

	it('does not call refuse when discarded while a flush is in flight', async () => {
		let rejectSend!: (error: unknown) => void;
		const send = vi.fn(
			() =>
				new Promise<void>((_resolve, reject) => {
					rejectSend = reject;
				}),
		);
		const refuse = vi.fn();

		await createRoot(async (dispose) => {
			const draft = createDraft<string>({ send, refuse });
			draft.set('bad');
			const pending = draft.flush();
			draft.discard();
			rejectSend(new Error('rejected'));
			expect(await pending).toBe(false);
			expect(refuse).not.toHaveBeenCalled();
			dispose();
		});
	});

	it('does not call refuse after disposal while a flush is in flight', async () => {
		let rejectSend!: (error: unknown) => void;
		const send = vi.fn(
			() =>
				new Promise<void>((_resolve, reject) => {
					rejectSend = reject;
				}),
		);
		const refuse = vi.fn();

		let pending!: Promise<boolean>;
		const dispose = createRoot((stop) => {
			const draft = createDraft<string>({ send, refuse });
			draft.set('bad');
			pending = draft.flush();
			return stop;
		});
		dispose();
		rejectSend(new Error('rejected'));
		expect(await pending).toBe(false);
		expect(refuse).not.toHaveBeenCalled();
	});
});
