import sessionScenarios from '../../lib/generated/fixtures/session-scenarios.json';
import { recordedFresh } from './recordedFresh';
import type { EngineCapability } from '../../lib/tauri/capabilities/engine';
import type {
	AppSettings,
	AudioFile,
	ProbedAudio,
	AudioSnapshot,
	LookupSnapshot,
	MetadataSnapshot,
	OperationId,
	OperationSnapshot,
	OutputSnapshot,
	RemoteAcquisitionSnapshot,
	RemoteLibrarySnapshot,
	RemoteUiSnapshot,
	SelectionSnapshot,
	SessionIntent,
	SessionOutcome,
	SessionUpdate,
	SettingsIntent,
	SettingsOutcome,
	SettingsSnapshot,
	TitlesSnapshot,
	WorkOperationsUpdate,
} from '../../lib/generated/tauri';

type SessionParts = {
	titles: TitlesSnapshot;
	selection: SelectionSnapshot;
	metadata: MetadataSnapshot;
	lookup: LookupSnapshot;
	audio: AudioSnapshot;
	output: OutputSnapshot;
	remote: RemoteUiSnapshot;
	remoteLibrary: RemoteLibrarySnapshot;
	remoteAcquisition: RemoteAcquisitionSnapshot;
};

type RecordedStep = { readonly outcome: SessionOutcome; readonly update: SessionUpdate };

const RECORDED = sessionScenarios as unknown as ReadonlyArray<{
	readonly name: string;
	readonly steps: readonly RecordedStep[];
}>;

function freshSession(): SessionParts {
	const { revision: _revision, ...parts } = structuredClone(recordedFresh.session);
	return parts as SessionParts;
}

export function defaultAppSettings(): AppSettings {
	return structuredClone(recordedFresh.settings.settings);
}

export function sessionUpdate(
	parts: Pick<SessionUpdate, 'revision'> & Partial<SessionUpdate>,
): SessionUpdate {
	return {
		titles: null,
		selection: null,
		metadata: null,
		lookup: null,
		audio: null,
		output: null,
		remote: null,
		remoteLibrary: null,
		remoteAcquisition: null,
		...parts,
	};
}

type FileIdentity = Partial<Pick<AudioFile, 'inputId' | 'label' | 'artist'>>;

function identity(path: string, overrides: FileIdentity) {
	return {
		inputId: path,
		path,
		label: path.split('/').findLast(Boolean) ?? path,
		artist: null,
		...overrides,
	};
}

export function readyFile(
	path: string,
	overrides: FileIdentity & Partial<ProbedAudio> = {},
): AudioFile {
	const { inputId, label, artist, ...probed } = overrides;
	return {
		...identity(path, { inputId, label, artist }),
		status: 'ready',
		size: 1000,
		duration: 1,
		format: 'mp3',
		bitrate: null,
		sampleRate: null,
		channels: null,
		codecLabel: null,
		selectedDecoder: 'Native',
		chapters: [],
		chapterPlan: { chapters: [], fromCue: false, sourceFingerprint: '' },
		cueSource: null,
		cover: null,
		...probed,
	};
}

export function failedFile(path: string, error: string, overrides: FileIdentity = {}): AudioFile {
	return { ...identity(path, overrides), status: 'failed', error };
}

export function removedFile(path: string, overrides: FileIdentity = {}): AudioFile {
	return { ...identity(path, overrides), status: 'removedFinished' };
}

export type FakeEngine = EngineCapability & {
	readonly sessionIntents: SessionIntent[];
	readonly settingsIntents: SettingsIntent[];
	readonly claimedPreviews: string[];
	readonly openedPreviews: string[];
	readonly cancelledWork: { operationId: OperationId; childJobId?: string }[];
	respondCancel?: () => Promise<void>;
	pressQuitOnce(windowMs: number): void;
	publishOperation(operation: OperationSnapshot): void;
	publishConcurrencyLock(locked: boolean): void;
	respond?: (
		intent: SessionIntent,
	) => SessionOutcome | Promise<SessionOutcome | undefined> | undefined;
	respondPreviewOutput?: (runId: string) => string | Promise<string | undefined> | undefined;
	respondSettings?: (
		intent: SettingsIntent,
	) => SettingsOutcome | Promise<SettingsOutcome | undefined> | undefined;
	seedSettings(patch: Partial<SettingsSnapshot>): void;
	seedAppSettings(patch: Partial<AppSettings>, saveError?: SettingsSnapshot['saveError']): void;
	restore(scenario: string, through: number): SessionOutcome;
	settings(): SettingsSnapshot;
	change(mutate: (state: SessionParts) => void): void;
};

export function createFakeEngine(initialSettings: AppSettings = defaultAppSettings()): FakeEngine {
	let revision = 0;
	const listeners = new Set<(update: SessionUpdate) => void>();
	const settingsListeners = new Set<(snapshot: SettingsSnapshot) => void>();
	const quitPressListeners = new Set<(windowMs: number) => void>();
	const workListeners = new Set<(update: WorkOperationsUpdate) => void>();
	const operations = new Map<OperationId, OperationSnapshot>();
	let workRevision = 0;
	let concurrencyLocked = false;
	const state = freshSession();
	let settingsSnapshot: SettingsSnapshot = {
		...structuredClone(recordedFresh.settings),
		settings: structuredClone(initialSettings),
	};
	let nextSessionSequence = 0;
	let nextSettingsSequence = 0;
	const baseline = new Map<string, string>();

	function stampChangedParts(): Set<string> {
		revision += 1;
		const changed = new Set<string>();
		for (const [name, part] of Object.entries(state)) {
			const { revision: _revision, ...content } = part;
			const serialized = JSON.stringify(content);
			if (baseline.get(name) === serialized) continue;
			baseline.set(name, serialized);
			part.revision = revision;
			changed.add(name);
		}
		return changed;
	}

	function settle(): SessionUpdate {
		const changed = stampChangedParts();
		const parts = Object.fromEntries(
			Object.entries(state).map(([name, part]) => [
				name,
				changed.has(name) ? structuredClone(part) : null,
			]),
		);
		return sessionUpdate({ revision, ...parts });
	}

	function attachSnapshot(): SessionUpdate {
		baseline.clear();
		stampChangedParts();
		return structuredClone({ revision, ...state });
	}

	function publish(): void {
		const update = settle();
		for (const listener of listeners) listener(update);
	}

	function takeSessionTurn(sequence: number): void {
		if (sequence !== nextSessionSequence)
			throw new Error(`session intent ${sequence} arrived out of order`);
		nextSessionSequence += 1;
	}

	const engine: FakeEngine = {
		sessionIntents: [],
		settingsIntents: [],
		claimedPreviews: [],
		openedPreviews: [],
		cancelledWork: [],
		async attach() {
			nextSessionSequence = 0;
			nextSettingsSequence = 0;
			return {
				client: 1,
				session: attachSnapshot(),
				settings: structuredClone(settingsSnapshot),
				workOperations: structuredClone({
					revision: workRevision,
					order: [...operations.keys()],
					operations: [...operations.values()],
					concurrencyLocked,
				}),
			};
		},
		async sessionDispatch(_client, sequence, intent) {
			takeSessionTurn(sequence);
			engine.sessionIntents.push(structuredClone(intent));
			const answered = await engine.respond?.(intent);
			if (!answered && intent.kind === 'import')
				throw new Error('seed the import answer: respond with engine.restore(<scenario>, <step>)');
			return { outcome: answered ?? { kind: 'applied' }, update: settle() };
		},
		async openPreviewOutput(_client, sequence, runId) {
			takeSessionTurn(sequence);
			engine.claimedPreviews.push(runId);
			const path = (await engine.respondPreviewOutput?.(runId)) ?? null;
			if (path) engine.openedPreviews.push(path);
			return { outcome: { kind: 'previewOutput', path }, update: settle() };
		},
		async settingsDispatch(_client, sequence, intent) {
			if (sequence !== nextSettingsSequence)
				throw new Error(`settings intent ${sequence} arrived out of order`);
			nextSettingsSequence += 1;
			engine.settingsIntents.push(structuredClone(intent));
			const outcome = (await engine.respondSettings?.(intent)) ?? {
				kind: 'applied',
			};
			return { outcome, snapshot: structuredClone(settingsSnapshot) };
		},
		async listenSessionUpdates(handler) {
			listeners.add(handler);
			return () => listeners.delete(handler);
		},
		async listenSettingsUpdates(handler) {
			settingsListeners.add(handler);
			return () => settingsListeners.delete(handler);
		},
		async listenQuitPressAgain(handler) {
			quitPressListeners.add(handler);
			return () => quitPressListeners.delete(handler);
		},
		async listenWorkOperations(handler) {
			workListeners.add(handler);
			return () => workListeners.delete(handler);
		},
		async cancelWorkOperation(operationId, childJobId) {
			engine.cancelledWork.push({ operationId, childJobId });
			await engine.respondCancel?.();
		},
		publishOperation(operation) {
			operations.set(operation.operationId, structuredClone(operation));
			workRevision += 1;
			const update = {
				revision: workRevision,
				order: [...operations.keys()],
				changed: operation,
				concurrencyLocked,
			};
			for (const listener of workListeners) listener(structuredClone(update));
		},
		publishConcurrencyLock(locked) {
			concurrencyLocked = locked;
			workRevision += 1;
			const update = {
				revision: workRevision,
				order: [...operations.keys()],
				changed: null,
				concurrencyLocked,
			};
			for (const listener of workListeners) listener(structuredClone(update));
		},
		pressQuitOnce(windowMs) {
			for (const listener of quitPressListeners) listener(windowMs);
		},
		seedSettings(patch) {
			settingsSnapshot = {
				...settingsSnapshot,
				...structuredClone(patch),
				revision: settingsSnapshot.revision + 1,
			};
			for (const listener of settingsListeners) listener(structuredClone(settingsSnapshot));
		},
		seedAppSettings(patch, saveError) {
			engine.seedSettings({
				settings: { ...settingsSnapshot.settings, ...patch },
				saveError,
			});
		},
		restore(scenario, through) {
			const recorded = RECORDED.find((candidate) => candidate.name === scenario);
			if (!recorded) throw new Error(`no recorded scenario named ${scenario}`);
			if (!Number.isInteger(through) || through < 1 || through > recorded.steps.length) {
				throw new Error(
					`${scenario} has no step ${String(through)} (valid: 1..${recorded.steps.length})`,
				);
			}
			const steps = recorded.steps.slice(0, through);
			const last = steps.at(-1)!;
			Object.assign(state, freshSession());
			for (const { update } of steps) {
				for (const [name, part] of Object.entries(update)) {
					if (name !== 'revision' && part !== null)
						Object.assign(state, { [name]: structuredClone(part) });
				}
			}
			publish();
			return structuredClone(last.outcome);
		},
		settings: () => structuredClone(settingsSnapshot),
		change(mutate) {
			mutate(state);
			publish();
		},
	};

	return engine;
}

let current = createFakeEngine();

export function fakeEngine(): FakeEngine {
	return current;
}

export function resetFakeEngine(): void {
	current = createFakeEngine();
}
