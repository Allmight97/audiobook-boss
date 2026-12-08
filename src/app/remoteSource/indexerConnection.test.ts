import { afterEach, expect, it, vi } from 'vitest';
import { createFakeEngine, type FakeEngine } from '../../test/fixtures/fakeEngine';
import { createAppRuntime, type AppRuntime } from '../runtime';

let runtime: AppRuntime | undefined;
let engine: FakeEngine;
afterEach(() => runtime?.dispose());
async function open() {
	engine = createFakeEngine();
	engine.change((state) => {
		state.remote.connection = {
			...state.remote.connection,
			baseUrl: 'https://indexer.test',
			categoryIds: [3030],
			apiKeyConfigured: true,
		};
	});
	runtime = await createAppRuntime({ engine });
	return runtime.remoteSource;
}
it('sends edited draft, Test, and Save as separate intents and never reads the saved key', async () => {
	const owner = await open();
	await owner.indexerConnection.load();
	owner.indexerConnection.patch({
		baseUrlDraft: 'https://next.test',
		apiKeyDraft: 'entered-key',
		categoryIdsDraft: [3030, 3000],
	});
	await vi.waitFor(() =>
		expect(engine.sessionIntents).toContainEqual({
			kind: 'remote',
			intent: {
				kind: 'editConnection',
				baseUrl: 'https://next.test',
				apiKey: 'entered-key',
				categoryIds: [3030, 3000],
			},
		}),
	);
	await owner.indexerConnection.testConnection();
	expect(engine.sessionIntents).toContainEqual({
		kind: 'remote',
		intent: { kind: 'testConnection' },
	});
	expect(engine.sessionIntents).not.toContainEqual({
		kind: 'remote',
		intent: { kind: 'saveConnection' },
	});
	engine.respond = () => ({ kind: 'remoteSaved' });
	await owner.indexerConnection.save();
	expect(engine.sessionIntents).toContainEqual({
		kind: 'remote',
		intent: { kind: 'saveConnection' },
	});
});
it('renders engine draft status and preserves the entered key until the engine confirms it was cleared', async () => {
	const owner = await open();
	owner.indexerConnection.patch({ apiKeyDraft: 'new-key' });
	engine.change((state) => {
		state.remote.connection.apiKeyEntered = true;
		state.remote.connection.save = { kind: 'running' };
		state.remote.connection.test = { kind: 'answered', ok: false, message: 'Key rejected' };
	});
	await vi.waitFor(() => expect(owner.indexerConnection.view().saveState).toBe('saving'));
	expect(owner.indexerConnection.view().testMessage).toBe('Key rejected');
	expect(owner.indexerConnection.view().testState).toBe('error');
	expect(owner.indexerConnection.view().apiKeyDraft).toBe('new-key');
	engine.change((state) => {
		state.remote.connection.apiKeyEntered = false;
		state.remote.connection.save = { kind: 'succeeded' };
	});
	await vi.waitFor(() => expect(owner.indexerConnection.view().apiKeyDraft).toBe(''));
	expect(owner.indexerConnection.view().saveState).toBe('saved');
	expect(owner.indexerConnection.view().apiKeyConfigured).toBe(true);
});
it('keeps the reason for a refused edit after Test and Save are refused for it', async () => {
	const owner = await open();
	const reason = {
		code: 'invalid_input',
		category: 'validation',
		message: 'The Indexer API key has a character that cannot be sent in a request. Copy it again.',
		detail: null,
	} as const;
	engine.change((state) => {
		state.remote.connection.draftError = reason;
	});
	engine.respond = () => ({
		kind: 'rejected',
		error: {
			code: 'invalid_input',
			category: 'validation',
			message: 'Correct the Indexer connection details before saving or testing.',
			detail: null,
		},
	});

	await owner.indexerConnection.testConnection();

	expect(owner.indexerConnection.view()).toMatchObject({
		saveState: 'error',
		saveError: reason.message,
	});

	engine.change((state) => {
		state.remote.connection.draftError = null;
	});
	expect(owner.indexerConnection.view().saveError).toBe(
		'Correct the Indexer connection details before saving or testing.',
	);
});
it('reopens from the engine draft without exposing another host’s entered key', async () => {
	await open();
	engine.change((state) => {
		state.remote.connection.apiKeyEntered = true;
		state.remote.connection.baseUrl = 'https://unsaved.test';
	});
	runtime!.dispose();
	runtime = await createAppRuntime({ engine });
	expect(runtime.remoteSource.indexerConnection.view()).toMatchObject({
		baseUrlDraft: 'https://unsaved.test',
		apiKeyDraft: '',
	});
});
it('shows exactly what was typed in the URL field while the engine replies, then the engine draft', async () => {
	const owner = await open();
	let answer: () => void = () => {};
	engine.respond = () =>
		new Promise((resolve) => {
			answer = () => resolve({ kind: 'applied' });
		});

	owner.indexerConnection.patch({ baseUrlDraft: 'HTTPS://Host:443/' });
	expect(owner.indexerConnection.view().baseUrlDraft).toBe('HTTPS://Host:443/');
	owner.indexerConnection.patch({ baseUrlDraft: 'HTTPS://Host:443/books' });
	expect(owner.indexerConnection.view().baseUrlDraft).toBe('HTTPS://Host:443/books');

	engine.change((state) => {
		state.remote.connection.baseUrl = 'HTTPS://Host:443/books';
	});
	answer();
	await vi.waitFor(() =>
		expect(owner.indexerConnection.view().baseUrlDraft).toBe('HTTPS://Host:443/books'),
	);
});
it('keeps a refused URL visible beside its reason', async () => {
	const owner = await open();
	owner.indexerConnection.patch({ baseUrlDraft: 'ftp://indexer.test' });
	engine.change((state) => {
		state.remote.connection.baseUrl = 'ftp://indexer.test';
		state.remote.connection.draftError = {
			code: 'invalid_input',
			category: 'validation',
			message: 'Indexer URL must use http or https.',
			detail: null,
		};
	});

	await vi.waitFor(() =>
		expect(owner.indexerConnection.view()).toMatchObject({
			baseUrlDraft: 'ftp://indexer.test',
			saveError: 'Indexer URL must use http or https.',
		}),
	);
});
it('drops a refused key and its error when settings reset applies', async () => {
	const owner = await open();
	const reason = {
		code: 'invalid_input',
		category: 'validation',
		message: 'The Indexer API key has a character that cannot be sent in a request.',
		detail: null,
	} as const;
	engine.respond = () => ({ kind: 'rejected', error: reason });
	owner.indexerConnection.patch({ apiKeyDraft: 'bad key' });
	await vi.waitFor(() =>
		expect(owner.indexerConnection.view()).toMatchObject({
			apiKeyDraft: 'bad key',
			saveState: 'error',
			saveError: reason.message,
		}),
	);

	await runtime!.settings.setKeepAwakeWhileWorking(false);
	expect(owner.indexerConnection.view()).toMatchObject({
		apiKeyDraft: 'bad key',
		saveError: reason.message,
	});

	engine.respondSettings = () => ({
		kind: 'rejected',
		error: {
			code: 'invalid_input',
			category: 'validation',
			message: "Settings can't be reset while exports are running.",
			detail: null,
		},
	});
	await runtime!.settings.resetAllAppSettings();
	expect(runtime!.settings.dialog().status.reset.kind).toBe('failed');
	expect(owner.indexerConnection.view().saveError).toBe(reason.message);

	engine.respondSettings = () => ({ kind: 'applied' });
	await runtime!.settings.resetAllAppSettings();
	expect(owner.indexerConnection.view()).toMatchObject({
		apiKeyDraft: '',
		saveError: '',
		saveState: 'idle',
	});
});
it('shows the engine’s value once the engine has replied, even if it differs from what was typed', async () => {
	const owner = await open();

	owner.indexerConnection.patch({ baseUrlDraft: 'HTTPS://Host:443/' });
	await vi.waitFor(() =>
		expect(engine.sessionIntents).toContainEqual({
			kind: 'remote',
			intent: expect.objectContaining({ kind: 'editConnection' }),
		}),
	);
	engine.change((state) => {
		state.remote.connection.baseUrl = 'https://host';
	});

	await vi.waitFor(() => expect(owner.indexerConnection.view().baseUrlDraft).toBe('https://host'));
});

it('flushes a pending URL draft before saveConnection without waiting for debounce', async () => {
	const owner = await open();
	engine.respond = () => ({ kind: 'remoteSaved' });

	owner.indexerConnection.patch({ baseUrlDraft: 'https://flushed.test' });
	await owner.indexerConnection.save();

	const remoteIntents = engine.sessionIntents
		.filter((intent) => intent.kind === 'remote')
		.map((intent) => intent.intent.kind);
	expect(remoteIntents.indexOf('editConnection')).toBeGreaterThanOrEqual(0);
	expect(remoteIntents.indexOf('editConnection')).toBeLessThan(
		remoteIntents.indexOf('saveConnection'),
	);
});

it('does not re-send an in-flight category refusal when the user edits the URL', async () => {
	const owner = await open();
	let answerCategory!: (outcome: { kind: 'applied' }) => void;
	engine.respond = (intent) => {
		if (
			intent.kind === 'remote' &&
			intent.intent.kind === 'editConnection' &&
			intent.intent.categoryIds !== null
		) {
			return new Promise((resolve) => {
				answerCategory = resolve;
			});
		}
		return { kind: 'applied' };
	};

	owner.indexerConnection.patch({ categoryIdsDraft: [] });
	owner.indexerConnection.patch({ baseUrlDraft: 'https://good.test' });
	answerCategory({ kind: 'applied' });

	await vi.waitFor(() => {
		const edits = engine.sessionIntents.filter(
			(intent) => intent.kind === 'remote' && intent.intent.kind === 'editConnection',
		);
		expect(edits).toHaveLength(2);
		expect(edits[1]).toEqual({
			kind: 'remote',
			intent: {
				kind: 'editConnection',
				baseUrl: 'https://good.test',
				apiKey: null,
				categoryIds: null,
			},
		});
	});
});

it('does not resurrect a refusal when an in-flight edit rejects after settings reset', async () => {
	const owner = await open();
	const reason = {
		code: 'invalid_input',
		category: 'validation',
		message: 'The Indexer API key has a character that cannot be sent in a request.',
		detail: null,
	} as const;
	let answerEdit!: (outcome: { kind: 'rejected'; error: typeof reason }) => void;
	engine.respond = (intent) => {
		if (intent.kind === 'remote' && intent.intent.kind === 'editConnection') {
			return new Promise((resolve) => {
				answerEdit = resolve;
			});
		}
		return { kind: 'applied' };
	};

	owner.indexerConnection.patch({ apiKeyDraft: 'bad key' });
	const pending = owner.indexerConnection.flush();
	engine.respondSettings = () => ({ kind: 'applied' });
	await runtime!.settings.resetAllAppSettings();
	answerEdit({ kind: 'rejected', error: reason });
	await pending;

	expect(owner.indexerConnection.view()).toMatchObject({
		apiKeyDraft: '',
		saveError: '',
		saveState: 'idle',
	});
});

it('keeps a typed API key while its editConnection send is still in flight during a save succeeded snapshot', async () => {
	const owner = await open();
	let answerEdit!: (outcome: { kind: 'applied' }) => void;
	engine.respond = (intent) => {
		if (intent.kind === 'remote' && intent.intent.kind === 'editConnection') {
			return new Promise((resolve) => {
				answerEdit = resolve;
			});
		}
		return { kind: 'applied' };
	};

	owner.indexerConnection.patch({ apiKeyDraft: 'pending-key' });
	const pending = owner.indexerConnection.flush();
	engine.change((state) => {
		state.remote.connection.save = { kind: 'succeeded' };
		state.remote.connection.apiKeyEntered = false;
	});
	expect(owner.indexerConnection.view().apiKeyDraft).toBe('pending-key');
	answerEdit({ kind: 'applied' });
	await pending;
});

it('keeps a refused API key visible after a prior successful save', async () => {
	const owner = await open();
	engine.change((state) => {
		state.remote.connection.save = { kind: 'succeeded' };
		state.remote.connection.apiKeyEntered = false;
	});
	const reason = {
		code: 'invalid_input',
		category: 'validation',
		message: 'Bad key',
		detail: null,
	} as const;
	engine.respond = () => ({ kind: 'rejected', error: reason });

	owner.indexerConnection.patch({ apiKeyDraft: 'bad-key' });
	await owner.indexerConnection.flush();

	expect(owner.indexerConnection.view()).toMatchObject({
		apiKeyDraft: 'bad-key',
		saveState: 'error',
		saveError: 'Bad key',
	});
});
