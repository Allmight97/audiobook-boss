import type { SourceSnapshot } from '../../lib/generated/tauri';

export type CompanionSummary = {
	readonly text: string;
	readonly title: string;
};

export function companionSummary(sources: ReadonlyArray<SourceSnapshot>): CompanionSummary {
	const names = sources.map((source) => source.companions);
	const pdfCount = names.reduce((count, files) => count + files.length, 0);
	const title = Array.from(new Set(names.flat())).join(', ');
	if (sources.length === 0) return { text: '---', title };
	if (pdfCount === 0) return { text: 'None', title };
	if (sources.length === 1) {
		return { text: pdfCount === 1 ? title || 'PDF attached' : `${pdfCount} PDFs attached`, title };
	}
	const text = `${pdfCount} ${pdfCount === 1 ? 'PDF' : 'PDFs'} across ${sources.length} selected files`;
	return { text, title: text };
}
