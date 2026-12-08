import {
	type AudioFile,
	type InputNotice,
	SUPPORTED_AUDIO_IMPORT_SUPPORT_TEXT,
	type SelectionSnapshot,
	type TitleSnapshot,
	type TitlesSnapshot,
} from '../../lib/generated/tauri';
import { formatAudioBitrate, formatDuration, formatFileSize } from '../../lib/format/audio';
import { toUserMessage } from '../../lib/tauri/appError';
import type { InputView } from './types';

type ReadyFile = AudioFile & { status: 'ready' };

const REMOVED_FINISHED_TEXT =
	'Exported. Its download was removed to save space; acquire it again to export it again.';

export function acceptedChapterCount(file: ReadyFile): number {
	return file.chapterPlan.chapters.length;
}

function readyDetails(
	file: ReadyFile,
	duration: number | null | undefined,
	size: number | null | undefined,
	chapterCount: number,
): string {
	const artistPrefix = file.artist ? `${file.artist} • ` : '';
	const chapterSuffix = chapterCount
		? ` • ${chapterCount} chapter${chapterCount === 1 ? '' : 's'}`
		: '';
	const length = duration ? formatDuration(duration) : '---';
	const bytes = size ? formatFileSize(size) : '---';
	return `${artistPrefix}${length} • ${bytes} • ${file.format}${chapterSuffix}`;
}

export function formatFileDetails(file: AudioFile): string {
	switch (file.status) {
		case 'ready':
			return readyDetails(file, file.duration, file.size, acceptedChapterCount(file));
		case 'removedFinished':
			return REMOVED_FINISHED_TEXT;
		case 'failed':
			return `Error: ${file.error}`;
	}
}

export function titleDetails(title: TitleSnapshot): string {
	const { anchor, totals } = title;
	if (title.sources.length < 2 || anchor.status !== 'ready') return formatFileDetails(anchor);
	return readyDetails(anchor, totals.durationSeconds, totals.sizeBytes, totals.chapterCount);
}

function inputNoticeText(notice: InputNotice | null): string {
	switch (notice?.kind) {
		case undefined:
			return '';
		case 'orderLocked':
			return 'Order locked while processing. Wait for completion to add files.';
		case 'noSupportedFiles':
			return `No supported audio files found. Please use ${notice.formatsText} files.`;
		case 'duplicatesOnly':
			return 'No new files added. All analyzed files were already in the list.';
		case 'skippedPaths':
			return [
				'Skipped what ABB could not read:',
				...notice.skipped.map(({ path, reason }) => `${path} (${reason})`),
			].join('\n');
		case 'analysisFailed':
			return toUserMessage(notice.error, {
				fallback: 'Failed to analyze files. Please try again.',
			});
	}
}

export function toInputView(
	titles: TitlesSnapshot,
	selection: SelectionSnapshot,
	local: {
		readonly errorMessage: string;
		readonly isDragOver: boolean;
	},
): InputView {
	const selected = new Set(selection.selectedIndices);
	const rows = titles.titles.flatMap((title, index) =>
		title.sources.map((source) => ({ source, selected: selected.has(index) })),
	);
	const locked = titles.orderLocked;
	return {
		titles: titles.titles,
		sources: rows.map((row) => row.source),
		selectedSourceIndices: rows.flatMap((row, index) => (row.selected ? [index] : [])),
		selectedTitles: selection.selectedIndices.flatMap((index) => titles.titles[index] ?? []),
		selectedIndices: selection.selectedIndices,
		selectedAnchor: selection.selectedAnchor,
		orderLocked: locked,
		errorMessage: local.errorMessage || inputNoticeText(titles.notice),
		isDragOver: local.isDragOver,
		supportText: SUPPORTED_AUDIO_IMPORT_SUPPORT_TEXT,
		sortDirection: titles.sortDirection,
		sortLabel: titles.sortDirection === 'descending' ? 'Sort: Z-A' : 'Sort: A-Z',
		orderDiffersFromImport: titles.orderDiffersFromImport,
		showRestoreImportOrder: titles.orderDiffersFromImport && !locked,
		totalSizeBytes: titles.totalSizeBytes ?? 0,
		canGroup: selection.canGroup,
	};
}

export function formatAudioProperties(file: AudioFile): string {
	const probed = file.status === 'ready' ? file : null;
	const bitrate = probed?.bitrate ? formatAudioBitrate(probed.bitrate) : 'Bitrate unknown';
	const rate = probed?.sampleRate ? `${probed.sampleRate / 1000} kHz` : 'Sample rate unknown';
	const channels =
		probed?.channels === 1
			? 'Mono'
			: probed?.channels === 2
				? 'Stereo'
				: probed?.channels
					? `${probed.channels} channels`
					: 'Channels unknown';
	return [bitrate, rate, channels, probed?.codecLabel?.trim() || 'Codec unknown'].join(' · ');
}
