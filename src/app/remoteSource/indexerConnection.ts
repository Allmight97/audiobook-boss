import { createEffect, createSignal, type Accessor } from 'solid-js';
import { toUserMessage } from '../../lib/tauri/appError';
import type {
	ConnectionTest,
	IndexerCategoryOption,
	RemoteUiIntent,
} from '../../lib/generated/tauri';
import type { EngineLink } from '../engineLink';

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
	reset(): void;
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

export function createIndexerConnectionSettings(
	link: EngineLink,
	appliedReset: Accessor<number>,
): IndexerConnectionSettings {
	const [revision, bump] = createSignal(0, { ownedWrite: true });
	let baseUrlDraft: string | undefined;
	let apiKeyDraft = '';
	let apiKeyDirty = false;
	let localError = '';
	let draftTimer: ReturnType<typeof setTimeout> | undefined;
	const changed = () => bump((value) => value + 1);

	function clearDraftTimer(): void {
		if (draftTimer !== undefined) {
			clearTimeout(draftTimer);
			draftTimer = undefined;
		}
	}

	let seenReset = appliedReset();
	function discardLocalEdits(): void {
		clearDraftTimer();
		baseUrlDraft = undefined;
		apiKeyDraft = '';
		apiKeyDirty = false;
		localError = '';
		changed();
	}
	createEffect(appliedReset, (generation) => {
		if (generation === seenReset) return;
		seenReset = generation;
		discardLocalEdits();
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

	async function flush(categoryIds?: number[]): Promise<void> {
		clearDraftTimer();
		const url = baseUrlDraft;
		const key = apiKeyDirty ? apiKeyDraft : undefined;
		if (url === undefined && key === undefined && categoryIds === undefined) return;
		const sentKey = key;
		if (sentKey !== undefined) apiKeyDirty = false;
		try {
			await link.send({
				kind: 'remote',
				intent: {
					kind: 'editConnection',
					baseUrl: url ?? null,
					categoryIds: categoryIds ?? null,
					apiKey: sentKey ?? null,
				},
			});
		} catch (error) {
			localError = toUserMessage(error);
		} finally {
			if (url !== undefined && baseUrlDraft === url) baseUrlDraft = undefined;
			changed();
		}
	}

	function scheduleFlush(): void {
		clearDraftTimer();
		draftTimer = setTimeout(() => {
			draftTimer = undefined;
			void flush();
		}, DRAFT_DEBOUNCE_MS);
	}

	return {
		view: () => {
			revision();
			const draft = link.remote().connection;
			if (draft.save.kind === 'succeeded' && !draft.apiKeyEntered && !apiKeyDirty && apiKeyDraft) {
				apiKeyDraft = '';
			}
			const saveError =
				draft.save.kind === 'failed'
					? toUserMessage(draft.save.error)
					: draft.draftError
						? toUserMessage(draft.draftError)
						: localError;
			return {
				baseUrlDraft: baseUrlDraft ?? draft.baseUrl,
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
			if (patch.baseUrlDraft !== undefined) baseUrlDraft = patch.baseUrlDraft;
			if (patch.apiKeyDraft !== undefined) {
				apiKeyDraft = patch.apiKeyDraft;
				apiKeyDirty = true;
			}
			localError = '';
			changed();
			if (patch.categoryIdsDraft !== undefined) void flush(patch.categoryIdsDraft);
			else scheduleFlush();
		},
		flush: () => flush(),
		async save() {
			await flush();
			const outcome = await send({ kind: 'saveConnection' });
			if (outcome?.kind === 'remoteSaved') {
				apiKeyDraft = '';
				apiKeyDirty = false;
				changed();
			}
		},
		async testConnection() {
			await flush();
			await send({ kind: 'testConnection' });
		},
		reset: discardLocalEdits,
	};
}
