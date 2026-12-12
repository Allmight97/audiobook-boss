import type {
	AudioChoice,
	AudioChoiceFacts,
	AudioIntent,
	AudiobookFormat,
	AutoReading,
	BitrateModeKind,
	ChannelConfig,
	CodecFamily,
	EncoderSettingsCapabilities,
	EncoderType,
	FaacProfile,
	FaacRateControl,
	SampleRateConfig,
} from '../../lib/generated/tauri';
import { encoderLabel, formatOptionLabel, intentLabel, profileLabel } from './labels';

type EncodingOption<T> = {
	readonly value: T;
	readonly label: string;
	readonly disabled?: boolean;
};

export type EncodingView = {
	readonly format: AudiobookFormat;
	readonly formatOptions: ReadonlyArray<EncodingOption<AudiobookFormat>>;
	readonly intent: AudioIntent;
	readonly intentOptions: ReadonlyArray<EncodingOption<AudioIntent>>;
	readonly codecFamily: CodecFamily;
	readonly effectiveFlavor: EncoderType;
	readonly flavorOptions: ReadonlyArray<EncodingOption<EncoderType>>;
	readonly flavorDisabled: boolean;
	readonly profileDisplay: string;
	readonly faac: boolean;
	readonly faacProfile: FaacProfile;
	readonly faacProfileOptions: ReadonlyArray<EncodingOption<FaacProfile>>;
	readonly rateControl: FaacRateControl;
	readonly rateControlOptions: ReadonlyArray<EncodingOption<FaacRateControl>>;
	readonly qualityBitrateLabel: 'Quality' | 'Bitrate (kbps)';
	readonly native: boolean;
	readonly bitrateKbpsMax: number;
	readonly nativeSpeed: number;
	readonly nativeSpeedOptions: ReadonlyArray<EncodingOption<number>>;
	readonly showQuality: boolean;
	readonly quality: number;
	readonly qualityOptions: ReadonlyArray<EncodingOption<number>>;
	readonly bitrate: number;
	readonly bitrateKbpsMin: number;
	readonly sampleRate: SampleRateConfig;
	readonly sampleRateOptions: ReadonlyArray<EncodingOption<SampleRateConfig>>;
	readonly sampleRateHint: string | null;
	readonly channels: ChannelConfig;
	readonly channelOptions: ReadonlyArray<EncodingOption<ChannelConfig>>;
	readonly channelsHint: string | null;
};

export type EncodingSource = {
	readonly choice: AudioChoice;
	readonly facts: AudioChoiceFacts;
	readonly capabilities: EncoderSettingsCapabilities | null;
	readonly auto: EncodingAuto | null;
};

export type EncodingAuto = {
	readonly sampleRate: AutoReading;
	readonly channels: AutoReading;
};

const FAAC_PROFILES: Record<FaacProfile, string> = {
	auto: 'Auto · FAAC chooses LC or HE',
	aac_lc: 'AAC-LC',
	he_aac_v1: 'HE-AAC v1',
};

function rateControlOption(mode: BitrateModeKind): EncodingOption<FaacRateControl>[] {
	switch (mode) {
		case 'abr':
			return [{ value: mode, label: 'Average bitrate (ABR)' }];
		case 'vbr':
			return [{ value: mode, label: 'Quality (VBR)' }];
		case 'cbr':
		case 'cvbr':
			return [];
	}
}

function qualityLabel(capabilities: EncoderSettingsCapabilities, value: number): string {
	const standard = capabilities.faacQualityDefault;
	const label = value === standard ? 'Standard' : value < standard ? 'Smaller' : 'Higher';
	return `${label} (${value})`;
}

function channelLabel(value: ChannelConfig): string {
	return value === 'mono' ? 'Mono' : 'Stereo';
}

function autoLabel(reading: AutoReading | undefined, value: (count: number) => string): string {
	if (reading === undefined) return 'Auto · Source audio';
	switch (reading.outcome.kind) {
		case 'value':
			return `Auto · ${value(reading.outcome.value)}`;
		case 'differs':
			return 'Auto · Differs by title';
		case 'unresolved':
			return 'Auto';
	}
}

function kHz(sampleRate: number): string {
	return `${sampleRate / 1000} kHz`;
}

function channelCount(channels: number): string {
	return channels === 1 ? 'Mono' : channels === 2 ? 'Stereo' : `${channels} channels`;
}

function sampleRateHint(source: EncodingSource): string | null {
	const { choice, facts } = source;
	if (choice.sampleRate !== 'auto' && !facts.sampleRateSupported)
		return 'Choose a supported sample rate for this encoder.';
	return source.auto?.sampleRate.problem ?? null;
}

function channelsHint(source: EncodingSource): string | null {
	const problem = source.auto?.channels.problem;
	if (problem) return problem;
	return source.facts.downmixWarning ? 'Surround downmix omits bass effects (LFE).' : null;
}

export function projectView(source: EncodingSource): EncodingView {
	const { choice, facts, capabilities } = source;
	const flavorOptions = facts.encoderOptions.map((option) => ({
		value: option.encoder,
		label: encoderLabel(option.encoder),
		disabled: !option.available,
	}));
	const sampleRateOptions: EncodingOption<SampleRateConfig>[] = capabilities
		? [
				...(capabilities.sampleRateAuto
					? [{ value: 'auto' as const, label: autoLabel(source.auto?.sampleRate, kHz) }]
					: []),
				...capabilities.explicitSampleRates.map((rate) => ({
					value: { explicit: rate },
					label: `${rate} Hz`,
					disabled: !facts.allowedSampleRates.includes(rate),
				})),
			]
		: [];
	const channelOptions = facts.channelOptions.map((value) => ({
		value,
		label: value === 'auto' ? autoLabel(source.auto?.channels, channelCount) : channelLabel(value),
	}));
	const showQuality = facts.bitrateMode.mode === 'vbr';

	return {
		format: choice.format,
		formatOptions: facts.formatOptions.map((option) => ({
			value: option.format,
			label: formatOptionLabel(option),
		})),
		intent: choice.intent,
		intentOptions: facts.intentOptions.map((value) => ({ value, label: intentLabel(value) })),
		codecFamily: facts.codecFamily,
		effectiveFlavor: facts.effectiveEncoder,
		flavorOptions,
		flavorDisabled: facts.encoderLocked,
		profileDisplay: profileLabel(facts.codecFamily, facts.effectiveEncoder),
		qualityBitrateLabel: showQuality ? 'Quality' : 'Bitrate (kbps)',
		native: facts.effectiveEncoder === 'native_aac',
		faac: facts.codecFamily === 'aac' && choice.encoder === 'faac',
		faacProfile: choice.faacProfile,
		faacProfileOptions: facts.faacProfiles.map((profile) => ({
			value: profile,
			label: FAAC_PROFILES[profile],
		})),
		rateControl: choice.faacRateControl,
		rateControlOptions: facts.allowedModes.flatMap(rateControlOption),
		bitrateKbpsMax: facts.bitrateKbpsMax,
		nativeSpeed: choice.nativeSpeed,
		nativeSpeedOptions: facts.nativeSpeedOptions.map((value) => ({
			value,
			label:
				value === 0
					? '0 · Full search (default)'
					: value === facts.nativeSpeedOptions.at(-1)
						? `${value} · Fastest search`
						: String(value),
		})),
		showQuality,
		quality: choice.faacQuality,
		qualityOptions: capabilities
			? capabilities.faacQualityPresets.map((value) => ({
					value,
					label: qualityLabel(capabilities, value),
				}))
			: [],
		bitrate: facts.bitrateKbps,
		bitrateKbpsMin: facts.bitrateKbpsMin,
		sampleRate: choice.sampleRate,
		sampleRateOptions,
		sampleRateHint: sampleRateHint(source),
		channels: choice.channels,
		channelOptions,
		channelsHint: channelsHint(source),
	};
}
