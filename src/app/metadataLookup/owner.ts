import { createSignal, type Accessor } from 'solid-js';
import type { EngineLink } from '../engineLink';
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
	setSource: (value: MetadataLookupSource) => void;
	setApplyMode: (value: LookupApplyMode) => void;
	setReplaceCover: (value: boolean) => void;
	reset: () => void;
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
	const [rev, bump] = createSignal(0, { ownedWrite: true });
	let titleDraft: QueryDraft | undefined;
	let authorDraft: QueryDraft | undefined;

	function changed(): void {
		bump((n) => n + 1);
	}

	function currentScope(): readonly [string | undefined, number] {
		return [link.lookup().queuePosition?.path, link.metadata().binding];
	}

	function activeValue(draft: QueryDraft | undefined): string | undefined {
		return draft && sameScope(draft.scope, currentScope()) ? draft.value : undefined;
	}

	function clearDrafts(): void {
		if (titleDraft === undefined && authorDraft === undefined) return;
		titleDraft = undefined;
		authorDraft = undefined;
		changed();
	}

	async function flushQueries(): Promise<boolean> {
		const scope = currentScope();
		const title = titleDraft && sameScope(titleDraft.scope, scope) ? titleDraft : undefined;
		const author = authorDraft && sameScope(authorDraft.scope, scope) ? authorDraft : undefined;
		if (title) {
			try {
				await link.send({ kind: 'lookupSetTitleQuery', value: title.value });
			} catch (error) {
				if (titleDraft === title) {
					titleDraft = undefined;
					changed();
				}
				link.refuse('lookupSetTitleQuery', error);
				return false;
			}
			if (titleDraft === title) {
				titleDraft = undefined;
				changed();
			}
		}
		if (author) {
			try {
				await link.send({ kind: 'lookupSetAuthorQuery', value: author.value });
			} catch (error) {
				if (authorDraft === author) {
					authorDraft = undefined;
					changed();
				}
				link.refuse('lookupSetAuthorQuery', error);
				return false;
			}
			if (authorDraft === author) {
				authorDraft = undefined;
				changed();
			}
		}
		return true;
	}

	return {
		view: () => {
			rev();
			return toLookupState(link.lookup(), {
				titleQuery: activeValue(titleDraft),
				authorQuery: activeValue(authorDraft),
			});
		},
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
			titleDraft = { value, scope: currentScope() };
			changed();
		},
		setAuthorQuery(value) {
			authorDraft = { value, scope: currentScope() };
			changed();
		},
		setSource(source) {
			link.post({ kind: 'lookupSetSource', source });
		},
		setApplyMode(mode) {
			link.post({ kind: 'lookupSetApplyMode', mode });
		},
		setReplaceCover(replace) {
			link.post({ kind: 'lookupSetReplaceCover', replace });
		},
		reset: clearDrafts,
	};
}
