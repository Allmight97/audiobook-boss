import type { AudioEdit } from '../../lib/generated/tauri';

export type EncodingField = AudioEdit['field'];

export function bitrateEdit(text: string): AudioEdit | null {
	const kbps = Number(text);
	if (text.trim() === '' || !Number.isInteger(kbps) || kbps < 0) return null;
	return { field: 'bitrate', value: kbps };
}
