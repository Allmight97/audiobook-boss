import { createEffect, createSignal, onCleanup, untrack, type Accessor } from 'solid-js';
import {
	COVER_IMAGE_EXTENSIONS,
	type FieldAction,
	type MetadataField,
	type MetadataSnapshot,
	type MetadataStatus,
	type OutputEdits,
	type TagPreview,
} from '../../lib/generated/tauri';
import { coverSrc } from '../../lib/tauri/coverSrc';
import { logFrontendFailure } from '../../lib/frontendLogBridge';
import { toUserMessage } from '../../lib/tauri/appError';
import {
	liveMetadataCapability,
	type MetadataCapability,
} from '../../lib/tauri/capabilities/metadata';
import { createDraft, type Draft, type EngineLink } from '../engineLink';
import {
	COVER_MESSAGE_MS,
	coverNoticeMessage,
	HIDDEN_COVER_MESSAGE,
	type CoverArtMessage,
	type CoverUiState,
} from './cover';
import { toFormState, type MetadataFormState } from './fields';

type MetadataView = {
	readonly form: MetadataFormState;
	readonly cover: CoverUiState;
	readonly tags: TagPreview;
	readonly saveInProgress: boolean;
	readonly statusMessage: string;
};

export type MetadataOwner = {
	readonly view: Accessor<MetadataView>;
	setFieldValue: (command: { readonly field: MetadataField; readonly value: string }) => void;
	commitField: (field: MetadataField) => Promise<void>;
	flushPendingEdits: () => Promise<void>;
	setFieldAction: (command: {
		readonly field: MetadataField;
		readonly action: FieldAction;
	}) => Promise<void>;
	setCoverHovered: (hovered: boolean) => void;
	setCoverDragOver: (dragOver: boolean) => void;
	setCoverUrlInput: (value: string) => void;
	clearCoverArt: () => void;
	loadCoverArtFromPicker: () => Promise<void>;
	loadCoverArtFromUrl: (rawInput: string) => void;
	applyCoverArtDrop: (paths: ReadonlyArray<string>) => Promise<boolean>;
	save: () => void;
};

type MetadataOwnerDeps = {
	readonly link: EngineLink;
	readonly capability?: MetadataCapability;
};

function waitingText(count: number, text: (files: string) => string): string {
	return count > 0 ? ` ${text(count === 1 ? '1 file' : `${count} files`)}` : '';
}

function outputText(outputs: OutputEdits): string {
	const titles = (count: number) => (count === 1 ? '1 export' : `${count} exports`);
	return (
		(outputs.updated > 0 ? ` ${titles(outputs.updated)} updated.` : '') +
		(outputs.elsewhere > 0
			? ` ${titles(outputs.elsewhere)} already finished keep their folder; their tags now name another.`
			: '') +
		(outputs.restartOffered > 0
			? ` ${titles(outputs.restartOffered)} would move; choose whether to restart.`
			: '') +
		(outputs.failed > 0 ? ` ${titles(outputs.failed)} could not take the edit.` : '')
	);
}

function statusText(status: MetadataStatus | null): string {
	switch (status?.kind) {
		case undefined:
			return '';
		case 'draftInvalid':
			return status.message;
		case 'saveAlreadyInProgress':
			return 'Save already in progress...';
		case 'preparingSave':
			return 'Preparing metadata save...';
		case 'saveInvalid':
			return 'Fix metadata validation errors before saving.';
		case 'noPendingChanges':
			return 'No pending metadata changes';
		case 'groupedEditsKept':
			return 'Title edits saved in this session. Process the title to write them to its merged audiobook.';
		case 'saveComplete':
			return (
				`Metadata save complete: success=${status.succeeded}, failed=${status.failed}, cancelled=${status.cancelled}` +
				waitingText(
					status.waiting,
					(files) => `${files} will be saved when the export reading it finishes.`,
				) +
				waitingText(
					status.held,
					(files) => `${files} from a download was not changed; the edit goes with its exports.`,
				) +
				outputText(status.outputs)
			);
		case 'tagReadFailed':
			return status.more === 0
				? `Could not read the tags of ${status.label}. The fields shown are not its tags.`
				: `Could not read the tags of ${status.label} and ${status.more} other ${status.more === 1 ? 'file' : 'files'}. The fields shown are not their tags.`;
		case 'saveFailed':
			return toUserMessage(status.error, { fallback: 'Metadata save failed.' });
		case 'deferredWritesFinished':
			return (
				waitingText(
					status.written,
					(files) => `${files} saved after the export reading it finished.`,
				) +
				waitingText(
					status.failed,
					(files) =>
						`${files} could not be saved after the export finished. Save again to retry titles still in the list.`,
				)
			).trim();
	}
}

const DRAFT_DEBOUNCE_MS = 150;

type FieldDraft = Draft<{ readonly value: string; readonly binding: number }>;

export function createMetadataOwner(deps: MetadataOwnerDeps): MetadataOwner {
	const { link } = deps;
	const capabilityValue = deps.capability ?? liveMetadataCapability;
	const [rev, bump] = createSignal(0, { ownedWrite: true });
	let disposed = false;
	let isHovered = false;
	let isDragOver = false;
	let urlInputValue = '';
	let localMessage: CoverArtMessage | null = null;
	let localTimer: ReturnType<typeof setTimeout> | undefined;
	let engineSerial: number | null = null;
	let engineTimer: ReturnType<typeof setTimeout> | undefined;
	onCleanup(() => {
		disposed = true;
		clearTimeout(localTimer);
		clearTimeout(engineTimer);
	});

	function changed(): void {
		if (!disposed) bump((n) => n + 1);
	}

	function fieldDraft(field: MetadataField): FieldDraft {
		return createDraft({
			debounceMs: DRAFT_DEBOUNCE_MS,
			send: (entry) => link.send({ kind: 'setField', field, ...entry }),
			refuse: (error) => link.refuse('setField', error),
		});
	}

	const drafts: Readonly<Record<MetadataField, FieldDraft>> = {
		title: fieldDraft('title'),
		date: fieldDraft('date'),
		author: fieldDraft('author'),
		narrator: fieldDraft('narrator'),
		series: fieldDraft('series'),
		seriesPart: fieldDraft('seriesPart'),
		subseries: fieldDraft('subseries'),
		subseriesPart: fieldDraft('subseriesPart'),
		genre: fieldDraft('genre'),
		description: fieldDraft('description'),
	};
	const allDrafts = Object.values(drafts);

	async function flushPendingEdits(): Promise<void> {
		await Promise.all(allDrafts.map((draft) => draft.flush()));
	}

	function showLocalMessage(message: CoverArtMessage | null): void {
		if (disposed) return;
		clearTimeout(localTimer);
		localMessage = message;
		changed();
		if (message === null) return;
		localTimer = setTimeout(() => showLocalMessage(null), COVER_MESSAGE_MS);
	}

	function showEngineNotice(serial: number | null, hides: boolean): void {
		if (disposed) return;
		clearTimeout(engineTimer);
		engineSerial = serial;
		changed();
		if (hides) engineTimer = setTimeout(() => showEngineNotice(null, false), COVER_MESSAGE_MS);
	}

	createEffect(
		() => link.metadata().cover.noticeSerial,
		(serial) => {
			const notice = untrack(() => link.metadata().cover.notice);
			if (!notice) return;
			showLocalMessage(null);
			showEngineNotice(serial, notice.kind !== 'urlRequired');
		},
	);

	function coverMessage(metadata: MetadataSnapshot): CoverArtMessage {
		if (localMessage) return localMessage;
		return metadata.cover.noticeSerial === engineSerial
			? coverNoticeMessage(metadata.cover.notice)
			: HIDDEN_COVER_MESSAGE;
	}

	const view: Accessor<MetadataView> = () => {
		rev();
		const metadata = link.metadata();
		const form = toFormState(metadata.form, (field) => {
			const entry = drafts[field].value();
			return entry?.binding === metadata.binding ? entry.value : undefined;
		});
		return {
			form,
			cover: {
				imageSrc: metadata.cover.image ? coverSrc(metadata.cover.image) : null,
				isLoading: metadata.cover.loading,
				message: coverMessage(metadata),
				isHovered,
				isDragOver,
				urlInputValue,
			},
			tags: metadata.tags,
			saveInProgress: metadata.saveInProgress,
			statusMessage: statusText(metadata.status) || (metadata.form.validationMessage ?? ''),
		};
	};

	async function loadCoverFromFile(path: string): Promise<boolean> {
		try {
			return (await link.send({ kind: 'loadCoverFromFile', path })).kind === 'applied';
		} catch (error) {
			showLocalMessage({
				kind: 'error',
				text: toUserMessage(error, { fallback: 'Unable to load cover art.' }),
			});
			return false;
		}
	}

	return {
		view,
		setFieldValue({ field, value }) {
			drafts[field].set({ value, binding: link.metadata().binding });
		},
		async commitField(field) {
			await drafts[field].flush();
		},
		flushPendingEdits,
		setFieldAction({ field, action }) {
			drafts[field].discard();
			return link.postAndWait({
				kind: 'setFieldAction',
				binding: link.metadata().binding,
				field,
				action,
			});
		},
		setCoverHovered(hovered) {
			isHovered = hovered;
			changed();
		},
		setCoverDragOver(dragOver) {
			isDragOver = dragOver;
			changed();
		},
		setCoverUrlInput(value) {
			urlInputValue = value;
			changed();
		},
		clearCoverArt() {
			urlInputValue = '';
			if (localMessage) {
				showLocalMessage(null);
				showEngineNotice(null, false);
			} else changed();
			link.post({ kind: 'clearCover' });
		},
		async loadCoverArtFromPicker() {
			let selected: string | null;
			try {
				selected = await capabilityValue.openFile({
					title: 'Select Cover Art Image',
					filters: [{ name: 'Image Files', extensions: [...COVER_IMAGE_EXTENSIONS] }],
				});
			} catch (error) {
				logFrontendFailure('metadataSession.openImagePicker', error);
				showLocalMessage({
					kind: 'error',
					text: toUserMessage(error, { fallback: 'Unable to open the image picker.' }),
				});
				return;
			}
			if (!disposed && selected) await loadCoverFromFile(selected);
		},
		loadCoverArtFromUrl(rawInput) {
			const url = rawInput.trim();
			if (url) {
				urlInputValue = url;
				changed();
			}
			link.post({ kind: 'loadCoverFromUrl', url });
		},
		async applyCoverArtDrop(paths) {
			try {
				return (
					(await link.send({ kind: 'loadCoverFromDrop', paths: [...paths] })).kind === 'applied'
				);
			} catch (error) {
				showLocalMessage({
					kind: 'error',
					text: toUserMessage(error, { fallback: 'Unable to load cover art.' }),
				});
				return false;
			}
		},
		save() {
			if (allDrafts.every((draft) => draft.value() === undefined)) {
				link.post({ kind: 'save' });
				return;
			}
			void (async () => {
				await flushPendingEdits();
				if (!disposed) link.post({ kind: 'save' });
			})();
		},
	};
}
