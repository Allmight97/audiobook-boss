import { Show, createMemo, createUniqueId, type Accessor } from 'solid-js';
import type { JSX } from '@solidjs/web';

import {
	bitrateEdit,
	type EncodingField,
	type EncodingForm,
	type EncodingScope,
	type PanelView,
} from '../../app/encoding';
import { useAppRuntime } from '../../app/runtime';
import type { SampleRateConfig } from '../../lib/generated/tauri';
import { Select } from '../foundation';
import './encoderView.css';

function sampleRateKey(rate: SampleRateConfig): string {
	return rate === 'auto' ? 'auto' : String(rate.explicit);
}

export function EncoderView(props: { scope: EncodingScope }): JSX.Element {
	const runtime = useAppRuntime();
	const form = createMemo(() => runtime.encoding.form(props.scope));
	const view = createMemo(() => form().view());
	return (
		<Show when={view()}>
			{(shown) => (
				<EncoderPanel form={form()} view={shown} open={props.scope.kind === 'defaults'} />
			)}
		</Show>
	);
}

function EncoderPanel(props: {
	form: EncodingForm;
	view: Accessor<PanelView>;
	open: boolean;
}): JSX.Element {
	const view = props.view;
	const form = () => props.form;
	const mixed = (field: EncodingField) => view().mixedFields.includes(field);
	const shown = <T,>(field: EncodingField, current: T): T | null => (mixed(field) ? null : current);
	const instanceId = createUniqueId();
	const id = (name: string) => `${name}-${instanceId}`;

	return (
		<div
			id={id('encoder-settings-panel')}
			class="encoder-workbench-panel"
			data-testid="encoder-settings-panel"
		>
			<Show when={form().refusal()}>
				<p class="field-hint" role="status" data-testid="audio-edit-refusal">
					{form().refusal()}
				</p>
			</Show>
			<div class="encoder-workbench-grid">
				<div class="encoder-field-row">
					<label for={id('audio-format')}>Output</label>
					<Select
						id={id('audio-format')}
						data-testid="audio-format-select"
						value={shown('format', view().format)}
						placeholder="Mixed"
						options={view().formatOptions}
						onChoose={(value) => form().choose({ field: 'format', value })}
					/>
				</div>
				<div class="encoder-field-row">
					<label for={id('audio-intent')}>Audio handling</label>
					<Select
						id={id('audio-intent')}
						data-testid="audio-intent-select"
						value={shown('intent', view().intent)}
						placeholder="Mixed"
						options={view().intentOptions}
						onChoose={(value) => form().choose({ field: 'intent', value })}
					/>
				</div>
				<Show when={mixed('format')}>
					<p class="field-hint">Choose one output format to edit encoding settings together.</p>
				</Show>
				<Show when={!mixed('format') && !mixed('intent') && view().intent === 'encode'}>
					<details class="encoder-conversion" open={props.open}>
						<summary>Encoding settings · {form().summary()}</summary>
						<div class="encoder-workbench-grid">
							<div class="encoder-field-row">
								<label for={id('adv-encoder')}>Encoder</label>
								<div class="encoder-field-stack">
									<Select
										id={id('adv-encoder')}
										data-testid="encoder-select"
										value={shown('encoder', view().effectiveFlavor)}
										placeholder="Mixed"
										disabled={view().flavorDisabled}
										options={view().flavorOptions}
										onChoose={(value) => form().choose({ field: 'encoder', value })}
									/>
								</div>
							</div>
							<Show when={mixed('encoder')}>
								<p class="field-hint">Choose one encoder to edit its settings together.</p>
							</Show>
							<Show when={!mixed('encoder') && view().native}>
								<div class="encoder-field-row">
									<label for={id('native-speed')}>NMR speed</label>
									<div class="encoder-field-stack">
										<Select
											id={id('native-speed')}
											data-testid="native-speed-select"
											value={shown('nativeSpeed', view().nativeSpeed)}
											placeholder="Mixed"
											options={view().nativeSpeedOptions}
											onChoose={(value) => form().choose({ field: 'nativeSpeed', value })}
											aria-describedby={id('native-speed-hint')}
										/>
										<p id={id('native-speed-hint')} class="field-hint">
											Higher values trade some quality for faster encoding.
										</p>
									</div>
								</div>
							</Show>
							<Show when={!mixed('encoder')}>
								<Show
									when={view().faac}
									fallback={
										<div class="encoder-field-row">
											<span class="label">Profile</span>
											<div
												class="profile-display profile-display-workbench"
												data-testid="profile-display"
											>
												<span class="profile-display-name">{view().profileDisplay}</span>
												<span class="readonly-badge">read-only</span>
											</div>
										</div>
									}
								>
									<div class="encoder-field-row">
										<label for={id('faac-profile')}>Profile</label>
										<div class="encoder-field-stack">
											<Select
												id={id('faac-profile')}
												data-testid="faac-profile-select"
												value={shown('faacProfile', view().faacProfile)}
												placeholder="Mixed"
												options={view().faacProfileOptions}
												onChoose={(value) => form().choose({ field: 'faacProfile', value })}
											/>
										</div>
									</div>
									<div class="encoder-field-row">
										<label for={id('faac-rate-control')}>Rate control</label>
										<Select
											id={id('faac-rate-control')}
											data-testid="faac-rate-control-select"
											value={shown('rateControl', view().rateControl)}
											placeholder="Mixed"
											options={view().rateControlOptions}
											onChoose={(value) => form().choose({ field: 'rateControl', value })}
										/>
									</div>
								</Show>
								<Show when={!mixed('rateControl') && !mixed('faacProfile')}>
									<div class="encoder-field-row">
										<label
											for={id(view().showQuality ? 'output-quality' : 'output-bitrate')}
											id={id('quality-bitrate-label')}
										>
											{view().qualityBitrateLabel}
										</label>
										<div class="encoder-field-stack">
											<Select
												id={id('output-quality')}
												hidden={!view().showQuality}
												data-testid="quality-select"
												value={shown('quality', view().quality)}
												placeholder="Mixed"
												options={view().qualityOptions}
												onChoose={(value) => form().choose({ field: 'quality', value })}
											/>
											<input
												id={id('output-bitrate')}
												data-testid="bitrate-input"
												type="number"
												placeholder={mixed('bitrate') ? 'Mixed' : undefined}
												hidden={view().showQuality}
												min={view().bitrateKbpsMin}
												max={view().bitrateKbpsMax}
												step="1"
												value={shown('bitrate', view().bitrate) ?? ''}
												onChange={async (event) => {
													const input = event.currentTarget;
													const edit = bitrateEdit(input.value);
													if (edit) await form().choose(edit);
													input.value = String(shown('bitrate', view().bitrate) ?? '');
												}}
											/>
										</div>
									</div>
								</Show>
								<div class="encoder-field-row">
									<label for={id('output-samplerate')}>Sample Rate</label>
									<div class="encoder-field-stack">
										<Select
											id={id('output-samplerate')}
											data-testid="samplerate-select"
											value={shown('sampleRate', view().sampleRate)}
											placeholder="Mixed"
											options={view().sampleRateOptions}
											keyOf={sampleRateKey}
											onChoose={(value) => form().choose({ field: 'sampleRate', value })}
										/>
										<Show when={view().sampleRateHint}>
											<p
												id={id('output-samplerate-effective')}
												class="field-hint"
												data-testid="auto-samplerate-hint"
											>
												{view().sampleRateHint}
											</p>
										</Show>
									</div>
								</div>

								<div class="encoder-field-row">
									<label for={id('output-channels')}>Channels</label>
									<div class="encoder-field-stack">
										<Select
											id={id('output-channels')}
											data-testid="channels-select"
											value={shown('channels', view().channels)}
											placeholder="Mixed"
											options={view().channelOptions}
											onChoose={(value) => form().choose({ field: 'channels', value })}
										/>
										<Show when={view().channelsHint}>
											<p
												id={id('output-channels-effective')}
												class="field-hint"
												data-testid="auto-channels-hint"
											>
												{view().channelsHint}
											</p>
										</Show>
									</div>
								</div>
							</Show>
						</div>
					</details>
				</Show>
			</div>
		</div>
	);
}
