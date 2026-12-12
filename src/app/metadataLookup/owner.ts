import type { Accessor } from 'solid-js';
import { createDraft, type Draft, type EngineLink } from '../engineLink';
import type { LookupApplyMode, SessionIntent } from '../../lib/generated/tauri';
import { toLookupState, type MetadataLookupSource, type MetadataLookupState } from './state';

type MetadataLookupAction =
	| { type: 'applyResult'; index: number }
	| { type: 'close' }
	| { type: 'manualEntry'; afterClose: () => void }
	| { type: 'open' }
	| { type: 'search' }
	| { type: 'skipQueueItem' };

export type MetadataLookupOwner = {
	readonly view: Accessor<MetadataLookupState>;
	run: (action: MetadataLookupAction) => Promise<void>;
	setTitleQuery: (value: string) => void;
	setAuthorQuery: (value: string) => void;
	setSource: (value: MetadataLookupSource) => Promise<void>;
	setApplyMode: (value: LookupApplyMode) => Promise<void>;
	setReplaceCover: (value: boolean) => void;
};

type QueryDraft = {
	readonly value: string;
	readonly scope: readonly [string | undefined, number];
};

function sameScope(
	left: readonly [string | undefined, number],
	right: readonly [string | undefined, number],
): boolean {
	return left[0] === right[0] && left[1] === right[1];
}

function intentFor(action: MetadataLookupAction, lookupRevision: number): SessionIntent {
	switch (action.type) {
		case 'applyResult':
			return { kind: 'lookupApply', index: action.index, revision: lookupRevision };
		case 'close':
		case 'manualEntry':
			return { kind: 'lookupClose' };
		case 'open':
			return { kind: 'lookupOpen' };
		case 'search':
			return { kind: 'lookupSearch' };
		case 'skipQueueItem':
			return { kind: 'lookupSkip' };
	}
}

export function createMetadataLookupOwner(deps: {
	readonly link: EngineLink;
	readonly beforeOpen?: () => Promise<void>;
}): MetadataLookupOwner {
	const { link } = deps;
	function currentScope(): readonly [string | undefined, number] {
		return [link.lookup().queuePosition?.path, link.metadata().binding];
	}

	type QueryIntent = Extract<
		SessionIntent,
		{ kind: 'lookupSetTitleQuery' | 'lookupSetAuthorQuery' }
	>;
	function queryDraft(intent: (value: string) => QueryIntent): Draft<QueryDraft> {
		return createDraft<QueryDraft>({
			send: (draft) => link.send(intent(draft.value)),
			refuse: (error) => link.refuse(intent('').kind, error),
		});
	}
	const titleDraft = queryDraft((value) => ({ kind: 'lookupSetTitleQuery', value }));
	const authorDraft = queryDraft((value) => ({ kind: 'lookupSetAuthorQuery', value }));

	function activeValue(draft: Draft<QueryDraft>): string | undefined {
		const held = draft.value();
		return held && sameScope(held.scope, currentScope()) ? held.value : undefined;
	}

	function clearDrafts(): void {
		titleDraft.discard();
		authorDraft.discard();
	}

	function flushQuery(draft: Draft<QueryDraft>): Promise<boolean> {
		if (activeValue(draft) === undefined) {
			draft.discard();
			return Promise.resolve(true);
		}
		return draft.flush();
	}

	async function flushQueries(): Promise<boolean> {
		return (await flushQuery(titleDraft)) && (await flushQuery(authorDraft));
	}

	return {
		view: () =>
			toLookupState(link.lookup(), {
				titleQuery: activeValue(titleDraft),
				authorQuery: activeValue(authorDraft),
			}),
		async run(action) {
			if (action.type === 'open') {
				await deps.beforeOpen?.();
				clearDrafts();
			} else if (action.type === 'search') {
				if (!(await flushQueries())) return;
			} else if (action.type !== 'applyResult') {
				clearDrafts();
			}
			const intent = intentFor(action, link.lookup().revision);
			try {
				await link.send(intent);
			} catch (error) {
				link.refuse(intent.kind, error);
				return;
			}
			if (action.type === 'manualEntry') {
				queueMicrotask(action.afterClose);
			}
		},
		setTitleQuery(value) {
			titleDraft.set({ value, scope: currentScope() });
		},
		setAuthorQuery(value) {
			authorDraft.set({ value, scope: currentScope() });
		},
		setSource: (source) => link.postAndWait({ kind: 'lookupSetSource', source }),
		setApplyMode: (mode) => link.postAndWait({ kind: 'lookupSetApplyMode', mode }),
		setReplaceCover(replace) {
			link.post({ kind: 'lookupSetReplaceCover', replace });
		},
	};
}
