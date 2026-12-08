import type { AudioEdit } from '../../lib/generated/tauri';

export type EncodingField = AudioEdit['field'];

type FieldValue<F extends EncodingField> = Extract<AudioEdit, { field: F }>['value'];

function exhaustiveValues<T extends string>(map: Record<T, T>): readonly T[] {
	return Object.values(map);
}

const FORMATS = exhaustiveValues<FieldValue<'format'>>({
	m4b: 'm4b',
	m4aOpus: 'm4aOpus',
	mkaOpus: 'mkaOpus',
});
const INTENTS = exhaustiveValues<FieldValue<'intent'>>({
	auto: 'auto',
	preserve: 'preserve',
	encode: 'encode',
});
const ENCODERS = exhaustiveValues<FieldValue<'encoder'>>({
	auto: 'auto',
	aac_at: 'aac_at',
	native_aac: 'native_aac',
	faac: 'faac',
	opus: 'opus',
});
const FAAC_PROFILES = exhaustiveValues<FieldValue<'faacProfile'>>({
	auto: 'auto',
	aac_lc: 'aac_lc',
	he_aac_v1: 'he_aac_v1',
});
const RATE_CONTROLS = exhaustiveValues<FieldValue<'rateControl'>>({
	abr: 'abr',
	vbr: 'vbr',
});
const CHANNELS = exhaustiveValues<FieldValue<'channels'>>({
	auto: 'auto',
	mono: 'mono',
	stereo: 'stereo',
});

function oneOf<T extends string>(list: readonly T[], value: string): T | null {
	return list.find((item) => item === value) ?? null;
}

function listedEdit(
	field: 'format' | 'intent' | 'encoder' | 'faacProfile' | 'rateControl' | 'channels',
	value: string,
): AudioEdit | null {
	switch (field) {
		case 'format': {
			const format = oneOf(FORMATS, value);
			return format ? { field, value: format } : null;
		}
		case 'intent': {
			const intent = oneOf(INTENTS, value);
			return intent ? { field, value: intent } : null;
		}
		case 'encoder': {
			const encoder = oneOf(ENCODERS, value);
			return encoder ? { field, value: encoder } : null;
		}
		case 'faacProfile': {
			const profile = oneOf(FAAC_PROFILES, value);
			return profile ? { field, value: profile } : null;
		}
		case 'rateControl': {
			const mode = oneOf(RATE_CONTROLS, value);
			return mode ? { field, value: mode } : null;
		}
		case 'channels': {
			const channels = oneOf(CHANNELS, value);
			return channels ? { field, value: channels } : null;
		}
	}
}

function numberEdit(
	field: 'quality' | 'nativeSpeed' | 'bitrate' | 'sampleRate',
	value: string,
): AudioEdit | null {
	if (field === 'sampleRate' && value === 'auto') return { field, value };
	const number = Number(value);
	if (value.trim() === '' || !Number.isInteger(number) || number < 0) return null;
	switch (field) {
		case 'sampleRate':
			return { field, value: { explicit: number } };
		case 'nativeSpeed':
		case 'quality':
		case 'bitrate':
			return { field, value: number };
	}
}

export function editFor(field: EncodingField, value: string): AudioEdit | null {
	switch (field) {
		case 'quality':
		case 'nativeSpeed':
		case 'bitrate':
		case 'sampleRate':
			return numberEdit(field, value);
		case 'format':
		case 'intent':
		case 'encoder':
		case 'faacProfile':
		case 'rateControl':
		case 'channels':
			return listedEdit(field, value);
	}
}
