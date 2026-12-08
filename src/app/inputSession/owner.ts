import { createSignal, type Accessor } from 'solid-js';
import {
	type AudioFile,
	type CueChoice,
	SUPPORTED_AUDIO_IMPORT_EXTENSIONS,
	type SessionIntent,
	type TitleSnapshot,
} from '../../lib/generated/tauri';
import { toUserMessage } from '../../lib/tauri/appError';
import { liveInputCapability, type InputCapability } from '../../lib/tauri/capabilities/input';
import type { EngineLink } from '../engineLink';
import { cueNotice, type CueNotice } from './cueNotice';
import { titleDetails, toInputView } from './display';
import {
	fileIdentityKey,
	type ImportIntent,
	type InputView,
	type SelectionModifiers,
} from './types';

export type InputOwner = {
	readonly view: Accessor<InputView>;
	readonly capability: InputCapability;
	detailsFor: (title: TitleSnapshot) => string;
	cueNoticeFor: (file: AudioFile) => CueNotice | null;
	isSelected: (file: AudioFile) => boolean;
	groupSelected: () => void;
	ungroup: (file: AudioFile) => void;
	reorderSources: (file: AudioFile, from: number, to: number) => void;
	importIntent: (intent: ImportIntent) => Promise<void>;
	selectFile: (command: {
		readonly index: number;
		readonly modifiers: SelectionModifiers;
	}) => Promise<boolean>;
	selectAll: () => void;
	clearSelection: () => void;
	setDragOver: (isDragOver: boolean) => void;
	removeFile: (file: AudioFile) => void;
	clearAllFiles: () => void;
	moveFile: (command: { readonly index: number; readonly direction: 'up' | 'down' }) => void;
	reorderFiles: (command: { readonly fromIndex: number; readonly toIndex: number }) => void;
	toggleSort: () => void;
	restoreImportOrder: () => void;
	chooseCue: (inputId: string, choice: CueChoice) => void;
	reset: () => void;
};

export type InputOwnerDeps = {
	readonly link: EngineLink;
	readonly capability?: InputCapability;
};

export function createInputOwner(deps: InputOwnerDeps): InputOwner {
	const { link } = deps;
	const capability = deps.capability ?? liveInputCapability;
	const [rev, bump] = createSignal(0, { ownedWrite: true });
	let localError = '';
	let isDragOver = false;
	function changed(): void {
		bump((n) => n + 1);
	}

	const view: Accessor<InputView> = () => {
		rev();
		return toInputView(link.titles(), link.selection(), {
			errorMessage: localError,
			isDragOver,
		});
	};

	function anchorAt(index: number): AudioFile | undefined {
		return link.titles().titles[index]?.anchor;
	}

	async function applied(intent: SessionIntent): Promise<boolean> {
		try {
			return (await link.send(intent)).kind === 'applied';
		} catch (error) {
			link.refuse(intent.kind, error);
			return false;
		}
	}

	function importPaths(paths: ReadonlyArray<string>): void {
		link.post({ kind: 'import', paths: [...paths] });
	}

	async function pick<A>(
		open: () => Promise<A | null>,
		fallback: string,
	): Promise<A | null | undefined> {
		try {
			return await open();
		} catch (cause) {
			localError = toUserMessage(cause, { fallback });
			changed();
			return undefined;
		}
	}

	async function runImport(intent: ImportIntent): Promise<void> {
		switch (intent.type) {
			case 'pickFiles': {
				const selected = await pick(
					() =>
						capability.openFiles({
							filters: [
								{ name: 'Audio Files', extensions: [...SUPPORTED_AUDIO_IMPORT_EXTENSIONS] },
							],
						}),
					'Failed to open file dialog. Please try again.',
				);
				if (selected?.length) importPaths(selected);
				return;
			}
			case 'pickFolder': {
				const selected = await pick(
					() => capability.openDirectory(),
					'Failed to open folder dialog. Please try again.',
				);
				if (selected) importPaths([selected]);
				return;
			}
			case 'importPaths':
				importPaths(intent.paths);
		}
	}

	return {
		detailsFor: titleDetails,
		cueNoticeFor: cueNotice,
		isSelected(file) {
			return link
				.selection()
				.selectedIndices.some((index) => anchorAt(index)?.inputId === file.inputId);
		},
		groupSelected() {
			link.post({ kind: 'groupSelected' });
		},
		ungroup(file) {
			link.post({ kind: 'ungroup', titleId: fileIdentityKey(file) });
		},
		reorderSources(file, from, to) {
			link.post({
				kind: 'reorderSources',
				titleId: fileIdentityKey(file),
				from,
				to,
			});
		},
		view,
		capability,
		chooseCue(inputId, choice) {
			link.post({ kind: 'chooseCue', inputId, choice });
		},
		async importIntent(intent) {
			if (localError) {
				localError = '';
				changed();
			}
			await runImport(intent);
		},
		selectFile(command) {
			const file = anchorAt(command.index);
			if (!file) return Promise.resolve(false);
			return applied({
				kind: 'selectFile',
				titleId: fileIdentityKey(file),
				modifiers: command.modifiers,
			});
		},
		selectAll() {
			link.post({ kind: 'selectAll' });
		},
		clearSelection() {
			link.post({ kind: 'clearSelection' });
		},
		setDragOver(next) {
			if (isDragOver === next) return;
			isDragOver = next;
			changed();
		},
		removeFile(file) {
			link.post({ kind: 'removeFile', inputId: fileIdentityKey(file) });
		},
		clearAllFiles() {
			link.post({ kind: 'clearAll' });
		},
		moveFile(command) {
			const file = anchorAt(command.index);
			if (!file) return;
			link.post({
				kind: 'moveFile',
				titleId: fileIdentityKey(file),
				direction: command.direction,
			});
		},
		reorderFiles(command) {
			const file = anchorAt(command.fromIndex);
			if (!file) return;
			link.post({
				kind: 'reorderFiles',
				titleId: fileIdentityKey(file),
				to: command.toIndex,
			});
		},
		toggleSort() {
			link.post({ kind: 'toggleSort' });
		},
		restoreImportOrder() {
			link.post({ kind: 'restoreImportOrder' });
		},
		reset() {
			localError = '';
			isDragOver = false;
			changed();
		},
	};
}
