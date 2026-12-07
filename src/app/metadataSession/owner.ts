import { createEffect, createSignal, untrack, type Accessor } from 'solid-js';
import {
	COVER_IMAGE_EXTENSIONS,
	type FieldAction,
	type MetadataField,
	type MetadataSnapshot,
	type MetadataStatus,
	type OutputEdits,
	type SessionIntent,
	type TagPreview,
} from '../../lib/generated/tauri';
import { coverSrc } from '../../lib/tauri/coverSrc';
import { logFrontendFailure } from '../../lib/frontendLogBridge';
import { toUserMessage } from '../../lib/tauri/appError';
import {
	liveMetadataCapability,
	type MetadataCapability,
} from '../../lib/tauri/capabilities/metadata';
import type { EngineLink } from '../engineLink';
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
	}) => void;
	setCoverHovered: (hovered: boolean) => void;
	setCoverDragOver: (dragOver: boolean) => void;
	setCoverUrlInput: (value: string) => void;
	clearCoverArt: () => void;
	loadCoverArtFromPicker: () => Promise<void>;
	loadCoverArtFromUrl: (rawInput: string) => void;
	applyCoverArtDrop: (paths: ReadonlyArray<string>) => Promise<boolean>;
	save: () => void;
	reset: () => void;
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

type EngineCoverSlot = { readonly kind: 'engine'; readonly serial: number };

type CoverMessageSlot =
	| { readonly kind: 'none' }
	| {
			readonly kind: 'local';
			readonly message: CoverArtMessage;
			readonly resumes?: EngineCoverSlot;
	  }
	| EngineCoverSlot;

const NO_COVER_MESSAGE: CoverMessageSlot = { kind: 'none' };
const DRAFT_DEBOUNCE_MS = 150;

export function createMetadataOwner(deps: MetadataOwnerDeps): MetadataOwner {
	const { link } = deps;
	const capabilityValue = deps.capability ?? liveMetadataCapability;
	const [rev, bump] = createSignal(0, { ownedWrite: true });
	let isHovered = false;
	let isDragOver = false;
	let urlInputValue = '';
	let coverSlot: CoverMessageSlot = NO_COVER_MESSAGE;
	let slotTimer: ReturnType<typeof setTimeout> | undefined;
	const drafts = new Map<MetadataField, { readonly value: string; readonly binding: number }>();
	let draftTimer: ReturnType<typeof setTimeout> | undefined;

	function changed(): void {
		bump((n) => n + 1);
	}

	function clearDraftTimer(): void {
		if (draftTimer !== undefined) {
			clearTimeout(draftTimer);
			draftTimer = undefined;
		}
	}

	async function sendDraft(
		field: MetadataField,
		entry: { readonly value: string; readonly binding: number },
	): Promise<void> {
		if (link.metadata().binding !== entry.binding) {
			if (drafts.get(field) === entry) {
				drafts.delete(field);
				changed();
			}
			return;
		}
		const intent: SessionIntent = {
			kind: 'setField',
			binding: entry.binding,
			field,
			value: entry.value,
		};
		try {
			await link.send(intent);
		} catch (error) {
			link.refuse(intent.kind, error);
		} finally {
			if (drafts.get(field) === entry) {
				drafts.delete(field);
				changed();
			}
		}
	}

	async function commitField(field: MetadataField): Promise<void> {
		const entry = drafts.get(field);
		if (!entry) return;
		if (drafts.size === 1) clearDraftTimer();
		await sendDraft(field, entry);
	}

	async function flushPendingEdits(): Promise<void> {
		clearDraftTimer();
		const pending = [...drafts.entries()];
		await Promise.all(
			pending.map(([field, entry]) =>
				drafts.get(field) === entry ? sendDraft(field, entry) : Promise.resolve(),
			),
		);
	}

	function scheduleFlush(): void {
		clearDraftTimer();
		draftTimer = setTimeout(() => {
			draftTimer = undefined;
			void flushPendingEdits();
		}, DRAFT_DEBOUNCE_MS);
	}

	function showInSlot(slot: CoverMessageSlot, hides: boolean): void {
		if (slotTimer !== undefined) clearTimeout(slotTimer);
		slotTimer = undefined;
		coverSlot = slot;
		changed();
		if (!hides) return;
		slotTimer = setTimeout(() => {
			slotTimer = undefined;
			coverSlot = slot.kind === 'local' && slot.resumes ? slot.resumes : NO_COVER_MESSAGE;
			changed();
		}, COVER_MESSAGE_MS);
	}

	function untimedNoticeInSlot(): EngineCoverSlot | undefined {
		switch (coverSlot.kind) {
			case 'local':
				return coverSlot.resumes;
			case 'engine': {
				const { cover } = link.metadata();
				return cover.notice?.kind === 'urlRequired' && cover.noticeSerial === coverSlot.serial
					? coverSlot
					: undefined;
			}
			case 'none':
				return undefined;
		}
	}

	function showLocalMessage(message: CoverArtMessage): void {
		showInSlot({ kind: 'local', message, resumes: untimedNoticeInSlot() }, true);
	}

	createEffect(
		() => link.metadata().cover.noticeSerial,
		(serial) => {
			const notice = untrack(() => link.metadata().cover.notice);
			if (!notice) return;
			showInSlot({ kind: 'engine', serial }, notice.kind !== 'urlRequired');
		},
	);

	function coverMessage(metadata: MetadataSnapshot): CoverArtMessage {
		switch (coverSlot.kind) {
			case 'none':
				return HIDDEN_COVER_MESSAGE;
			case 'local':
				return coverSlot.message;
			case 'engine':
				return metadata.cover.noticeSerial === coverSlot.serial
					? coverNoticeMessage(metadata.cover.notice)
					: HIDDEN_COVER_MESSAGE;
		}
	}

	const view: Accessor<MetadataView> = () => {
		rev();
		const metadata = link.metadata();
		const form = toFormState(metadata.form, (field) => {
			const entry = drafts.get(field);
			return entry && entry.binding === metadata.binding ? entry.value : undefined;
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
			drafts.set(field, { value, binding: link.metadata().binding });
			changed();
			scheduleFlush();
		},
		commitField,
		flushPendingEdits,
		setFieldAction({ field, action }) {
			if (drafts.delete(field)) {
				if (drafts.size === 0) clearDraftTimer();
				changed();
			}
			link.post({ kind: 'setFieldAction', binding: link.metadata().binding, field, action });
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
			if (coverSlot.kind === 'local') showInSlot(NO_COVER_MESSAGE, false);
			else changed();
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
			if (selected) await loadCoverFromFile(selected);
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
			if (drafts.size === 0) {
				link.post({ kind: 'save' });
				return;
			}
			void flushPendingEdits().then(() => link.post({ kind: 'save' }));
		},
		reset() {
			clearDraftTimer();
			drafts.clear();
			isHovered = false;
			isDragOver = false;
			urlInputValue = '';
			showInSlot(NO_COVER_MESSAGE, false);
		},
	};
}
