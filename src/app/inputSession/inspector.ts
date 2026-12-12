import type { AudioFile, SourceSnapshot } from '../../lib/generated/tauri';
import { formatAudioBitrate, formatFileSize } from '../../lib/format/audio';
import { pathBasename } from '../../lib/path/basename';
import { companionSummary } from './companions';
import type { InputView } from './types';

type InspectorContextVariant = 'empty' | 'single' | 'multi';

export type InspectorView = {
	readonly contextText: string;
	readonly contextVariant: InspectorContextVariant;
	readonly contextDetail: string;
	readonly bitrateText: string;
	readonly sampleRateText: string;
	readonly channelsText: string;
	readonly codecText: string;
	readonly decoderText: string;
	readonly fileSizeText: string;
	readonly companionsText: string;
	readonly companionsTitle: string;
	readonly combinedSizeText: string;
};

const EMPTY_INSPECTOR_VIEW: InspectorView = {
	contextText: 'No file selected',
	contextVariant: 'empty',
	contextDetail: '',
	bitrateText: '---',
	sampleRateText: '---',
	channelsText: '---',
	codecText: '---',
	decoderText: '---',
	fileSizeText: '---',
	companionsText: '---',
	companionsTitle: '',
	combinedSizeText: '--- MB',
};

export function toInspectorViewFromInput(view: InputView): InspectorView {
	return inspectorFromSources(
		view.sources,
		view.selectedSourceIndices,
		view.titles.length > 0 ? formatFileSize(view.totalSizeBytes) : '--- MB',
	);
}

function inspectorFromSources(
	sources: ReadonlyArray<SourceSnapshot>,
	selectedIndices: ReadonlyArray<number>,
	combinedSizeText: string,
): InspectorView {
	const selectedSources = selectedIndices.flatMap((index) => sources[index] ?? []);
	const selectedFiles = selectedSources.map((source) => source.file);

	if (selectedFiles.length === 0) {
		return { ...EMPTY_INSPECTOR_VIEW, combinedSizeText };
	}

	if (selectedFiles.length === 1 && selectedFiles[0]) {
		const file = selectedFiles[0];
		const index = selectedIndices[0] ?? 0;
		const companion = companionSummary(selectedSources);
		if (file.status !== 'ready') {
			return {
				...EMPTY_INSPECTOR_VIEW,
				combinedSizeText,
				contextText: pathBasename(file.path, { fallback: 'path' }),
				contextVariant: 'single',
				contextDetail: `${index + 1} of ${sources.length}`,
				companionsText: companion.text,
				companionsTitle: companion.title,
			};
		}
		return {
			contextText: pathBasename(file.path, { fallback: 'path' }),
			contextVariant: 'single',
			contextDetail: `${index + 1} of ${sources.length}`,
			bitrateText: formatAudioBitrate(file.bitrate),
			sampleRateText: file.sampleRate ? `${file.sampleRate} Hz` : 'N/A',
			channelsText: file.channels ? `${file.channels} ch` : 'N/A',
			codecText: formatOptionalText(file.codecLabel),
			decoderText: formatOptionalText(file.selectedDecoder),
			fileSizeText: file.size ? formatFileSize(file.size) : 'N/A',
			companionsText: companion.text,
			companionsTitle: companion.title,
			combinedSizeText,
		};
	}

	const companion = companionSummary(selectedSources);
	return {
		contextText: `${selectedFiles.length} files selected`,
		contextVariant: 'multi',
		contextDetail: '',
		bitrateText: '---',
		sampleRateText: '---',
		channelsText: '---',
		codecText: summarizeSharedTextValue(selectedFiles, (file) =>
			file.status === 'ready' ? file.codecLabel : null,
		),
		decoderText: summarizeSharedTextValue(selectedFiles, (file) =>
			file.status === 'ready' ? file.selectedDecoder : null,
		),
		fileSizeText: '---',
		companionsText: companion.text,
		companionsTitle: companion.title,
		combinedSizeText,
	};
}

function formatOptionalText(value: string | null): string {
	return value?.trim() || 'N/A';
}

function summarizeSharedTextValue(
	files: ReadonlyArray<AudioFile>,
	pickValue: (file: AudioFile) => string | null,
): string {
	if (files.length === 0) return '---';
	const values = files.map((file) => {
		const value = pickValue(file);
		return typeof value === 'string' && value.trim().length > 0 ? value.trim() : null;
	});
	if (values.some((value) => value === null)) {
		return 'Mixed';
	}
	const unique = new Set(values);
	if (unique.size !== 1) {
		return 'Mixed';
	}
	return values[0] ?? 'Mixed';
}
