import { createEffect, createMemo, createSignal, For, onSettled, Show } from 'solid-js';
import type { JSX } from '@solidjs/web';

import type {
	AcquisitionLane,
	AppSettings,
	IndexerCategoryOption,
} from '../../lib/generated/tauri';
import { bitrateModeLabel, encoderLabel, formatLabel, intentLabel } from '../../app/encoding';
import { useAppRuntime } from '../../app/runtime';
import { QUIT_SHORTCUT } from '../../lib/platform';
import { Button, Dialog } from '../foundation';
import { EncoderView } from '../encoderPanel';
import { SettingsPersistenceNotice } from './SettingsPersistenceNotice';
import './appSettingsDialog.css';

const RESET_CONFIRM_MS = 4000;

function indexerCategorySummary(
	options: readonly IndexerCategoryOption[],
	selected: readonly number[],
): string {
	return selected
		.map((id) => options.find((option) => option.id === id)?.label ?? `Category ${id}`)
		.join(', ');
}

function toggledIndexerCategories(selected: readonly number[], id: number): number[] {
	return selected.includes(id) ? selected.filter((value) => value !== id) : [...selected, id];
}

function IndexerCategoryPicker(props: {
	readonly options: readonly IndexerCategoryOption[];
	readonly selected: readonly number[];
	readonly refused: boolean;
	readonly onChange: (ids: number[]) => void;
}): JSX.Element {
	const [open, setOpen] = createSignal(false);
	let root: HTMLDivElement | undefined;

	onSettled(() => {
		function handleWindowClick(event: MouseEvent): void {
			if (!open()) return;
			const target = event.target;
			if (target instanceof Node && root?.contains(target)) return;
			setOpen(false);
		}
		window.addEventListener('click', handleWindowClick);
		return () => window.removeEventListener('click', handleWindowClick);
	});

	return (
		<div class="app-settings-category-picker" ref={root}>
			<button
				id="app-settings-indexer-category"
				type="button"
				class="app-settings-path-input app-settings-category-summary"
				data-testid="app-settings-indexer-category"
				aria-haspopup="listbox"
				aria-expanded={open() ? 'true' : 'false'}
				onClick={() => setOpen(!open())}
			>
				<span>{indexerCategorySummary(props.options, props.selected)}</span>
				<span class="app-settings-category-caret" aria-hidden="true">
					▼
				</span>
			</button>
			<div
				class={`app-settings-category-menu${open() ? ' open' : ''}`}
				role="listbox"
				aria-multiselectable="true"
			>
				<For each={props.options} keyed={(option) => option.id}>
					{(option) => (
						<label class="app-settings-category-option">
							<input
								type="checkbox"
								checked={props.selected.includes(option().id)}
								onChange={() =>
									props.onChange(toggledIndexerCategories(props.selected, option().id))
								}
							/>
							{option().label}
						</label>
					)}
				</For>
			</div>
			<Show when={props.refused}>
				<p class="field-hint" role="status" data-testid="indexer-category-required">
					One category is required.{' '}
					<Show when={props.options.find((option) => option.recommended)}>
						{(option) => <>{option().label} is recommended.</>}
					</Show>
				</p>
			</Show>
		</div>
	);
}

function formatConcurrency(settings: Pick<AppSettings, 'maxConcurrentJobs'>): string {
	const preference = settings.maxConcurrentJobs;
	return preference.mode === 'fixed' ? `Fixed (${preference.value})` : 'Auto';
}

function formatEncoderDefaults(settings: Pick<AppSettings, 'encoderDefaults'>): string {
	const { format, intent, settings: encoder } = settings.encoderDefaults;
	const prefix = `${formatLabel(format)} • ${intentLabel(intent)}`;
	if (intent === 'preserve') return prefix;
	return `${prefix} • ${encoderLabel(encoder.encoderType)} • ${encoder.bitrateKbps} kbps • ${bitrateModeLabel(encoder.bitrateMode)}`;
}

function formatOutputDefaults(settings: Pick<AppSettings, 'outputDefaults'>): string {
	return settings.outputDefaults.outputDirectory ?? 'Not set';
}

function IndexerConnectionHelp(props: {
	readonly open: boolean;
	readonly setOpen: (open: boolean) => void;
}): JSX.Element {
	let region: HTMLFieldSetElement | undefined;
	const show = () => props.setOpen(true);
	const hideIfLeft = (next: EventTarget | null) => {
		if (next instanceof Node && region?.contains(next)) return;
		if (region?.contains(document.activeElement)) return;
		props.setOpen(false);
	};
	createEffect(
		() => props.open,
		(open) => {
			const node = region;
			if (!node || !open) return;
			const out = (event: MouseEvent) => hideIfLeft(event.relatedTarget);
			node.addEventListener('mouseout', out);
			return () => node.removeEventListener('mouseout', out);
		},
	);
	return (
		<fieldset
			ref={(element) => (region = element)}
			class="app-settings-connection-help"
			aria-label="Connection security help"
		>
			<button
				type="button"
				class="app-settings-info-button"
				aria-label="About indexer connection security"
				aria-expanded={props.open ? 'true' : 'false'}
				aria-controls="app-settings-connection-help"
				aria-describedby={props.open ? 'app-settings-connection-help' : undefined}
				onClick={show}
				onMouseEnter={show}
				onFocusIn={show}
				onFocusOut={(event) => hideIfLeft(event.relatedTarget)}
			>
				i
			</button>
			<Show when={props.open}>
				<div id="app-settings-connection-help" class="app-settings-help-content" role="tooltip">
					<strong>Use HTTPS when available</strong>
					<p>
						HTTPS encrypts your API key, searches, and results and verifies the server’s identity.
					</p>
					<p>
						Enable HTTPS on Prowlarr or your reverse proxy using a certificate trusted by this
						device. Enter its matching HTTPS address here, then choose Test.
					</p>
					<p>HTTP remains available if you accept an unencrypted connection.</p>
				</div>
			</Show>
		</fieldset>
	);
}

export function AppSettingsDialogView(): JSX.Element {
	const runtime = useAppRuntime();
	const settings = runtime.settings;
	const remoteSource = runtime.remoteSource;
	const state = settings.dialog;
	let audioDefaultsSection: HTMLElement | undefined;
	createEffect(
		() => state().isOpen,
		(ready) => {
			if (ready && audioDefaultsSection?.parentElement)
				audioDefaultsSection.parentElement.scrollTop = 0;
		},
	);
	const isOpen = createMemo(() => state().isOpen);
	const indexerConnection = remoteSource.indexerConnection.view;
	const [indexerHelpOpen, setIndexerHelpOpen] = createSignal(false);
	createEffect(isOpen, (open) => {
		if (!open) setIndexerHelpOpen(false);
	});
	const [resetConfirming, setResetConfirming] = createSignal(false);
	let resetConfirmTimeout: ReturnType<typeof setTimeout> | undefined;

	function cancelResetConfirm(): void {
		clearTimeout(resetConfirmTimeout);
		resetConfirmTimeout = undefined;
		setResetConfirming(false);
	}

	function requestResetConfirm(): void {
		setResetConfirming(true);
		clearTimeout(resetConfirmTimeout);
		resetConfirmTimeout = setTimeout(cancelResetConfirm, RESET_CONFIRM_MS);
	}

	function confirmReset(): void {
		cancelResetConfirm();
		void settings.resetAllAppSettings();
	}

	function handleWindowClickForResetConfirm(event: MouseEvent): void {
		if (!resetConfirming()) return;
		const target = event.target;
		if (target instanceof Element && target.closest('[data-testid="app-settings-reset-row"]')) {
			return;
		}
		cancelResetConfirm();
	}

	createEffect(isOpen, (open) => {
		if (!open) cancelResetConfirm();
	});

	onSettled(() => {
		window.addEventListener('click', handleWindowClickForResetConfirm, true);
		return () => {
			window.removeEventListener('click', handleWindowClickForResetConfirm, true);
			cancelResetConfirm();
		};
	});

	const pinnedDefaults = () => state().settings.pinnedDefaults;
	const startupBehavior = () => state().settings.startupBehavior;
	const defaultAcquisitionLane = (): AcquisitionLane => settings.defaultAcquisitionLane();

	return (
		<Dialog
			id="app-settings-modal"
			open={state().isOpen}
			onClose={() => {
				if (indexerHelpOpen()) setIndexerHelpOpen(false);
				else settings.closeDialog();
			}}
			labelledBy="app-settings-title"
			testId="app-settings-modal"
			unmountWhenClosed
		>
			<Dialog.Header>
				<h3 id="app-settings-title">App Settings</h3>
				<Button
					id="app-settings-close"
					data-testid="app-settings-close"
					onClick={() => settings.closeDialog()}
				>
					Close
				</Button>
			</Dialog.Header>
			<Dialog.Body class="app-settings-body">
				<SettingsPersistenceNotice />
				<section
					class="app-settings-section"
					ref={audioDefaultsSection}
					aria-label="Audio defaults"
				>
					<h4 class="app-settings-section-title">Audio defaults</h4>
					<p class="muted-text">
						Used for newly imported titles. Existing titles keep their settings.
					</p>
					<EncoderView scope={{ kind: 'defaults' }} />
				</section>
				<section class="app-settings-section">
					<h4 class="app-settings-section-title">Power</h4>
					<label class="checkbox-label" data-testid="app-settings-keep-awake-toggle">
						<input
							type="checkbox"
							data-testid="app-settings-keep-awake-checkbox"
							checked={state().settings.keepAwakeWhileWorking}
							disabled={state().status.keepAwake.state === 'saving'}
							onChange={(event) =>
								void settings.setKeepAwakeWhileWorking(event.currentTarget.checked)
							}
						/>
						<span class="option-label">Keep computer awake while working</span>
					</label>
					<p class="muted-text">
						During encoding, Audible acquisition, Indexer handoff, and metadata saves. The display
						can sleep normally; ABB being open and idle does not keep the computer awake.
					</p>
					<Show when={state().status.keepAwake.state === 'error'}>
						<p
							class="app-settings-status app-settings-status-error"
							data-testid="app-settings-power-error"
							role="alert"
						>
							{state().status.keepAwake.error}
						</p>
					</Show>
				</section>
				<Show when={state().quittingAvailable}>
					<section class="app-settings-section">
						<h4 class="app-settings-section-title">Quitting</h4>
						<label class="checkbox-label" data-testid="app-settings-press-quit-twice-toggle">
							<input
								type="checkbox"
								data-testid="app-settings-press-quit-twice-checkbox"
								checked={state().settings.pressQuitTwice}
								disabled={state().status.pressQuitTwice.state === 'saving'}
								onChange={(event) => void settings.setPressQuitTwice(event.currentTarget.checked)}
							/>
							<span class="option-label">Press {QUIT_SHORTCUT} twice to quit</span>
						</label>
						<p class="muted-text">
							The first press shows a reminder, so a stray {QUIT_SHORTCUT} does not close ABB. If
							work is running, ABB asks before it quits.
						</p>
						<Show when={state().status.pressQuitTwice.state === 'error'}>
							<p
								class="app-settings-status app-settings-status-error"
								data-testid="app-settings-quit-error"
								role="alert"
							>
								{state().status.pressQuitTwice.error}
							</p>
						</Show>
					</section>
				</Show>
				<section class="app-settings-section">
					<h4 class="app-settings-section-title">Decoding</h4>
					<p class="muted-text">
						Which decoder reads AAC audio (M4B, M4A, AAC) when titles are imported, previewed, and
						exported. FAAD3 is a new decoder bundled for testing. It reads AAC-LC and HE-AAC; other
						AAC kinds, such as xHE-AAC, still use Auto. A file FAAD3 should read but cannot fails
						instead of switching decoders. Titles already in the list keep the facts read when they
						were imported.
					</p>
					<div class="app-settings-startup-options" role="radiogroup" aria-label="AAC decoder">
						<label class="app-settings-radio">
							<input
								type="radio"
								name="app-settings-aac-decoder"
								value="auto"
								data-testid="app-settings-aac-decoder-auto"
								checked={state().settings.aacDecoder === 'auto'}
								disabled={state().status.aacDecoder.state === 'saving'}
								onChange={() => void settings.setAacDecoder('auto')}
							/>
							Auto (FFmpeg)
						</label>
						<label class="app-settings-radio">
							<input
								type="radio"
								name="app-settings-aac-decoder"
								value="faad"
								data-testid="app-settings-aac-decoder-faad"
								checked={state().settings.aacDecoder === 'faad'}
								disabled={state().status.aacDecoder.state === 'saving'}
								onChange={() => void settings.setAacDecoder('faad')}
							/>
							FAAD3 (bundled)
						</label>
					</div>
					<Show when={state().status.aacDecoder.state === 'error'}>
						<p
							class="app-settings-status app-settings-status-error"
							data-testid="app-settings-decoder-error"
							role="alert"
						>
							{state().status.aacDecoder.error}
						</p>
					</Show>
				</section>
				<section class="app-settings-section">
					<h4 class="app-settings-section-title">Import</h4>
					<p class="muted-text">
						Choose which source the Import button opens by default. Use the caret to pick the other
						source any time.
					</p>
					<div
						class="app-settings-startup-options"
						role="radiogroup"
						aria-label="Default acquisition lane"
					>
						<For each={remoteSource.lanes()} keyed={(lane) => lane.id}>
							{(lane) => (
								<label class="app-settings-radio">
									<input
										type="radio"
										name="app-settings-default-acquisition-lane"
										value={lane().id}
										data-testid={`app-settings-default-lane-${lane().id}`}
										checked={defaultAcquisitionLane() === lane().id}
										disabled={state().status.lane.state === 'saving'}
										onChange={() => void settings.setDefaultAcquisitionLane(lane().id)}
									/>
									{lane().label}
								</label>
							)}
						</For>
					</div>
					<Show when={state().status.lane.state === 'error'}>
						<p
							class="app-settings-status app-settings-status-error"
							data-testid="app-settings-lane-error"
							role="alert"
						>
							{state().status.lane.error}
						</p>
					</Show>
				</section>
				<section class="app-settings-section">
					<div class="app-settings-connection-heading">
						<h4 class="app-settings-section-title">Indexer connection</h4>
						<IndexerConnectionHelp open={indexerHelpOpen()} setOpen={setIndexerHelpOpen} />
					</div>
					<p class="muted-text">
						Your API key is stored in your operating system’s credential store.
					</p>
					<div class="app-settings-path-row">
						<label class="app-settings-field-label" for="app-settings-indexer-url">
							URL
						</label>
						<input
							id="app-settings-indexer-url"
							class="app-settings-path-input"
							data-testid="app-settings-indexer-url"
							type="text"
							placeholder="https://prowlarr.example.com"
							aria-describedby="app-settings-connection-security"
							value={indexerConnection().baseUrlDraft}
							onInput={(event) =>
								remoteSource.indexerConnection.patch({
									baseUrlDraft: event.currentTarget.value,
								})
							}
							onBlur={() => void remoteSource.indexerConnection.flush()}
						/>
					</div>
					<p id="app-settings-connection-security" class="app-settings-connection-security">
						<Show when={indexerConnection().usesHttp} fallback="HTTPS recommended.">
							<strong>HTTP is unencrypted.</strong> Your API key, searches, and results could be
							read or modified by someone able to intercept this connection.
						</Show>
					</p>
					<div class="app-settings-path-row">
						<label class="app-settings-field-label" for="app-settings-indexer-category">
							Categories
						</label>
						<IndexerCategoryPicker
							options={indexerConnection().categoryOptions}
							selected={indexerConnection().categoryIdsDraft}
							refused={indexerConnection().categoriesRefused}
							onChange={(categoryIdsDraft) =>
								remoteSource.indexerConnection.patch({ categoryIdsDraft })
							}
						/>
					</div>
					<div class="app-settings-path-row">
						<label class="app-settings-field-label" for="app-settings-indexer-api-key">
							API key
						</label>
						<input
							id="app-settings-indexer-api-key"
							class="app-settings-path-input"
							data-testid="app-settings-indexer-api-key"
							type="password"
							placeholder={
								indexerConnection().apiKeyConfigured ? 'Replace stored API key' : 'Enter API key'
							}
							value={indexerConnection().apiKeyDraft}
							onInput={(event) =>
								remoteSource.indexerConnection.patch({
									apiKeyDraft: event.currentTarget.value,
								})
							}
							onBlur={() => void remoteSource.indexerConnection.flush()}
						/>
					</div>
					<div class="app-settings-path-row">
						<Button
							tone="primary"
							data-testid="app-settings-indexer-save"
							disabled={indexerConnection().saveState === 'saving'}
							onClick={() => void remoteSource.indexerConnection.save()}
						>
							{indexerConnection().saveState === 'saving' ? 'Saving…' : 'Save'}
						</Button>
						<Button
							data-testid="app-settings-indexer-test"
							disabled={indexerConnection().testState === 'testing'}
							onClick={() => void remoteSource.indexerConnection.testConnection()}
						>
							{indexerConnection().testState === 'testing' ? 'Testing…' : 'Test'}
						</Button>
					</div>
					<Show when={indexerConnection().saveState === 'error'}>
						<p
							class="app-settings-status app-settings-status-error"
							data-testid="app-settings-indexer-save-error"
						>
							{indexerConnection().saveError}
						</p>
					</Show>
					<Show
						when={
							indexerConnection().testState === 'success' ||
							indexerConnection().testState === 'error'
						}
					>
						<p
							class={`app-settings-status${indexerConnection().testState === 'error' ? ' app-settings-status-error' : ''}`}
							data-testid="app-settings-indexer-test-status"
						>
							{indexerConnection().testMessage}
						</p>
					</Show>
					<Show when={indexerConnection().apiKeyConfigured}>
						<p class="muted-text" data-testid="app-settings-indexer-key-configured">
							An API key is configured. Enter a new key only to replace it.
						</p>
					</Show>
				</section>
				<section class="app-settings-section">
					<h4 class="app-settings-section-title">Startup settings</h4>
					<p class="muted-text">
						The encoder, output, and job controls save as you change them. This chooses what the app
						restores on launch.
					</p>
					<div class="app-settings-startup-options" role="radiogroup" aria-label="On launch">
						<label class="app-settings-radio">
							<input
								type="radio"
								name="app-settings-startup-behavior"
								value="rememberLastState"
								data-testid="app-settings-startup-last"
								checked={startupBehavior() === 'rememberLastState'}
								onChange={() => void settings.setStartupBehavior('rememberLastState')}
							/>
							Remember my last settings
						</label>
						<label class="app-settings-radio">
							<input
								type="radio"
								name="app-settings-startup-behavior"
								value="pinnedDefaults"
								data-testid="app-settings-startup-pinned"
								checked={startupBehavior() === 'pinnedDefaults'}
								disabled={!pinnedDefaults()}
								onChange={() => void settings.setStartupBehavior('pinnedDefaults')}
							/>
							Use my pinned defaults
							<Show when={!pinnedDefaults()}>
								<span class="muted-text">(pin defaults first)</span>
							</Show>
						</label>
					</div>
					<div class="app-settings-path-row">
						<Button
							data-testid="app-settings-pin-defaults"
							disabled={state().status.startup.state === 'saving'}
							onClick={() => void settings.saveCurrentSettingsAsPinnedDefaults()}
						>
							Use current settings as defaults
						</Button>
					</div>
					<Show when={state().status.startup.state === 'error'}>
						<p
							class="app-settings-status app-settings-status-error"
							data-testid="app-settings-startup-error"
						>
							{state().status.startup.error}
						</p>
					</Show>
					<dl class="app-settings-summary" data-testid="app-settings-summary">
						<Show
							when={pinnedDefaults()}
							fallback={
								<>
									<dt>Pinned defaults</dt>
									<dd data-testid="app-settings-no-pin">Not pinned yet</dd>
								</>
							}
						>
							{(pinned) => (
								<>
									<dt>Pinned max jobs</dt>
									<dd>{formatConcurrency(pinned())}</dd>
									<dt>Pinned encoder</dt>
									<dd>{formatEncoderDefaults(pinned())}</dd>
									<dt>Pinned output folder</dt>
									<dd>{formatOutputDefaults(pinned())}</dd>
								</>
							)}
						</Show>
					</dl>
				</section>
				<section class="app-settings-section">
					<h4 class="app-settings-section-title">Reset</h4>
					<div class="app-settings-path-row" data-testid="app-settings-reset-row">
						<Show
							when={resetConfirming()}
							fallback={
								<Button
									data-testid="app-settings-reset"
									disabled={state().status.reset.state === 'saving'}
									onClick={requestResetConfirm}
								>
									Reset all settings to defaults
								</Button>
							}
						>
							<span class="muted-text" data-testid="app-settings-reset-confirm-prompt">
								Reset all settings?
							</span>
							<Button
								data-testid="app-settings-reset-confirm"
								disabled={state().status.reset.state === 'saving'}
								onClick={confirmReset}
							>
								Reset
							</Button>
							<Button data-testid="app-settings-reset-cancel" onClick={cancelResetConfirm}>
								Cancel
							</Button>
						</Show>
					</div>
					<Show when={state().status.reset.state === 'error'}>
						<p
							class="app-settings-status app-settings-status-error"
							data-testid="app-settings-error"
						>
							{state().status.reset.error}
						</p>
					</Show>
				</section>
			</Dialog.Body>
		</Dialog>
	);
}
