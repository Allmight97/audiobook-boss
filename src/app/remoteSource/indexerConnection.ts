import { createEffect, createSignal, type Accessor } from 'solid-js';
import { toUserMessage } from '../../lib/tauri/appError';
import type {
	ConnectionTest,
	IndexerCategoryOption,
	RemoteUiIntent,
} from '../../lib/generated/tauri';
import { createDraft, type EngineLink } from '../engineLink';

export type IndexerConnectionSettingsView = {
	baseUrlDraft: string;
	usesHttp: boolean;
	categoryIdsDraft: number[];
	categoryOptions: readonly IndexerCategoryOption[];
	categoriesRefused: boolean;
	apiKeyDraft: string;
	apiKeyConfigured: boolean;
	saveState: 'idle' | 'saving' | 'saved' | 'error';
	saveError: string;
	testState: 'idle' | 'testing' | 'success' | 'error';
	testMessage: string;
};

export type IndexerConnectionSettings = {
	readonly view: Accessor<IndexerConnectionSettingsView>;
	load(): Promise<void>;
	patch(
		patch: Partial<
			Pick<IndexerConnectionSettingsView, 'baseUrlDraft' | 'categoryIdsDraft' | 'apiKeyDraft'>
		>,
	): void;
	flush(): Promise<void>;
	save(): Promise<void>;
	testConnection(): Promise<void>;
};

const DRAFT_DEBOUNCE_MS = 150;

function testView(
	test: ConnectionTest,
): Pick<IndexerConnectionSettingsView, 'testState' | 'testMessage'> {
	switch (test.kind) {
		case 'idle':
			return { testState: 'idle', testMessage: '' };
		case 'running':
			return { testState: 'testing', testMessage: '' };
		case 'answered':
			return { testState: test.ok ? 'success' : 'error', testMessage: test.message };
		case 'failed':
			return { testState: 'error', testMessage: toUserMessage(test.error) };
	}
}

type ConnectionEdit = {
	readonly baseUrl: string | null;
	readonly apiKey: string | null;
	readonly categoryIds: number[] | null;
};

const NO_EDIT: ConnectionEdit = { baseUrl: null, apiKey: null, categoryIds: null };

export function createIndexerConnectionSettings(
	link: EngineLink,
	appliedReset: Accessor<number>,
): IndexerConnectionSettings {
	const [revision, bump] = createSignal(0, { ownedWrite: true });
	let apiKeyDraft = '';
	let localError = '';
	const changed = () => bump((value) => value + 1);
	const edit = createDraft<ConnectionEdit>({
		debounceMs: DRAFT_DEBOUNCE_MS,
		send: (pending) =>
			link.send({ kind: 'remote', intent: { kind: 'editConnection', ...pending } }),
		refuse: (error) => {
			localError = toUserMessage(error);
			changed();
		},
	});

	let seenReset = appliedReset();
	createEffect(appliedReset, (generation) => {
		if (generation === seenReset) return;
		seenReset = generation;
		edit.discard();
		apiKeyDraft = '';
		localError = '';
		changed();
	});

	async function send(intent: RemoteUiIntent) {
		localError = '';
		changed();
		try {
			return await link.send({ kind: 'remote', intent });
		} catch (error) {
			localError = toUserMessage(error);
			changed();
			return null;
		}
	}

	async function flush(): Promise<void> {
		await edit.flush();
	}

	return {
		view: () => {
			revision();
			const draft = link.remote().connection;
			const keyPending = edit.value()?.apiKey != null;
			if (draft.save.kind === 'succeeded' && !draft.apiKeyEntered && !keyPending && apiKeyDraft) {
				apiKeyDraft = '';
			}
			const saveError =
				draft.save.kind === 'failed'
					? toUserMessage(draft.save.error)
					: draft.draftError
						? toUserMessage(draft.draftError)
						: localError;
			return {
				baseUrlDraft: edit.value()?.baseUrl ?? draft.baseUrl,
				usesHttp: draft.usesHttp,
				categoryIdsDraft: draft.categoryIds,
				categoryOptions: draft.categoryOptions,
				categoriesRefused: draft.emptyCategoriesRefused,
				apiKeyDraft,
				apiKeyConfigured: draft.apiKeyConfigured,
				saveState: saveError
					? 'error'
					: draft.save.kind === 'running'
						? 'saving'
						: draft.save.kind === 'succeeded'
							? 'saved'
							: 'idle',
				saveError,
				...testView(draft.test),
			};
		},
		async load() {
			await send({ kind: 'loadConnection' });
		},
		patch(patch) {
			const pending = edit.value() ?? NO_EDIT;
			if (patch.apiKeyDraft !== undefined) apiKeyDraft = patch.apiKeyDraft;
			localError = '';
			changed();
			edit.set({
				baseUrl: patch.baseUrlDraft ?? pending.baseUrl,
				apiKey: patch.apiKeyDraft ?? pending.apiKey,
				categoryIds: patch.categoryIdsDraft ?? pending.categoryIds,
			});
			if (patch.categoryIdsDraft !== undefined) void flush();
		},
		flush,
		async save() {
			await flush();
			const outcome = await send({ kind: 'saveConnection' });
			if (outcome?.kind === 'remoteSaved') {
				apiKeyDraft = '';
				changed();
			}
		},
		async testConnection() {
			await flush();
			await send({ kind: 'testConnection' });
		},
	};
}
