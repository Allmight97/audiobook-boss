import { createEffect, createSignal, onCleanup, type Accessor } from 'solid-js';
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
	let disposed = false;
	let apiKeyDraft = '';
	let localError = '';
	let unsent: ConnectionEdit = NO_EDIT;
	let sentBaseUrl: string | null = null;
	let sentKeyCount = 0;
	onCleanup(() => {
		disposed = true;
	});
	const changed = () => {
		if (!disposed) bump((value) => value + 1);
	};
	const edit = createDraft<ConnectionEdit>({
		debounceMs: DRAFT_DEBOUNCE_MS,
		send: async (pending) => {
			unsent = NO_EDIT;
			if (pending.baseUrl !== null) sentBaseUrl = pending.baseUrl;
			if (pending.apiKey !== null) sentKeyCount += 1;
			try {
				return await link.send({ kind: 'remote', intent: { kind: 'editConnection', ...pending } });
			} finally {
				if (pending.baseUrl !== null && sentBaseUrl === pending.baseUrl) sentBaseUrl = null;
				if (pending.apiKey !== null && sentKeyCount > 0) sentKeyCount -= 1;
			}
		},
		refuse: (error) => {
			localError = toUserMessage(error);
			changed();
		},
	});

	let seenReset = appliedReset();
	createEffect(appliedReset, (generation) => {
		if (generation === seenReset) return;
		seenReset = generation;
		unsent = NO_EDIT;
		sentBaseUrl = null;
		sentKeyCount = 0;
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
			const keyPending = edit.value()?.apiKey != null || sentKeyCount > 0;
			if (
				draft.save.kind === 'succeeded' &&
				!draft.apiKeyEntered &&
				!keyPending &&
				!localError &&
				!draft.draftError &&
				apiKeyDraft
			) {
				apiKeyDraft = '';
			}
			const saveError =
				draft.save.kind === 'failed'
					? toUserMessage(draft.save.error)
					: draft.draftError
						? toUserMessage(draft.draftError)
						: localError;
			return {
				baseUrlDraft: edit.value()?.baseUrl ?? sentBaseUrl ?? draft.baseUrl,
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
			if (patch.apiKeyDraft !== undefined) apiKeyDraft = patch.apiKeyDraft;
			localError = '';
			changed();
			unsent = {
				baseUrl: patch.baseUrlDraft ?? unsent.baseUrl,
				apiKey: patch.apiKeyDraft ?? unsent.apiKey,
				categoryIds: patch.categoryIdsDraft ?? unsent.categoryIds,
			};
			edit.set(unsent);
			if (patch.categoryIdsDraft !== undefined) void flush();
		},
		flush,
		async save() {
			await flush();
			if (disposed) return;
			const outcome = await send({ kind: 'saveConnection' });
			if (!disposed && outcome?.kind === 'remoteSaved') {
				apiKeyDraft = '';
				changed();
			}
		},
		async testConnection() {
			await flush();
			if (disposed) return;
			await send({ kind: 'testConnection' });
		},
	};
}
