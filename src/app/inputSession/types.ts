import type {
	AudioFile,
	SortDirection,
	SourceSnapshot,
	TitleSnapshot,
} from '../../lib/generated/tauri';

export type SelectionModifiers = {
	readonly multi: boolean;
	readonly range: boolean;
};

export type InputView = {
	readonly titles: ReadonlyArray<TitleSnapshot>;
	readonly sources: ReadonlyArray<SourceSnapshot>;
	readonly selectedSourceIndices: ReadonlyArray<number>;
	readonly selectedTitles: ReadonlyArray<TitleSnapshot>;
	readonly selectedIndices: ReadonlyArray<number>;
	readonly selectedAnchor: number | null;
	readonly orderLocked: boolean;
	readonly errorMessage: string;
	readonly isDragOver: boolean;
	readonly supportText: string;
	readonly sortDirection: SortDirection;
	readonly sortLabel: string;
	readonly orderDiffersFromImport: boolean;
	readonly showRestoreImportOrder: boolean;
	readonly totalSizeBytes: number;
	readonly canGroup: boolean;
};

export type ImportIntent =
	| { readonly type: 'pickFiles' }
	| { readonly type: 'pickFolder' }
	| { readonly type: 'importPaths'; readonly paths: ReadonlyArray<string> };

export function fileIdentityKey(file: AudioFile): string {
	return file.inputId;
}
