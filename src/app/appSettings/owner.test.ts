import { afterEach, describe, expect, it, vi } from 'vitest';
import {
	createFakeEngine,
	defaultAppSettings,
	type FakeEngine,
} from '../../test/fixtures/fakeEngine';
import { createAppRuntime, type AppRuntime } from '../runtime';
import { logFrontendFailure } from '../../lib/frontendLogBridge';
import type { SettingsOutcome } from '../../lib/generated/tauri';

vi.mock('../../lib/frontendLogBridge', async (importOriginal) => ({
	...(await importOriginal<typeof import('../../lib/frontendLogBridge')>()),
	logFrontendFailure: vi.fn(),
}));

describe('settings owner', () => {
	let runtime: AppRuntime | undefined;
	let engine: FakeEngine;

	afterEach(() => {
		runtime?.dispose();
		runtime = undefined;
	});

	async function open(prepare: (engine: FakeEngine) => void = () => {}): Promise<AppRuntime> {
		engine = createFakeEngine();
		prepare(engine);
		runtime = await createAppRuntime({ engine });
		return runtime;
	}

	function unsaved(message: string) {
		return { code: 'io_error', category: 'io', message, detail: null } as const;
	}

	it('words the job count as Max jobs: N, with (Auto) when the engine picks, from the engine snapshot', async () => {
		const app = await open();

		expect(app.settings.concurrency()).toMatchObject({
			preference: { mode: 'auto' },
			effective: 4,
			autoEffective: 4,
			label: 'Max jobs: 4 (Auto)',
		});
		engine.respondSettings = () => {
			const { concurrency } = engine.settings();
			engine.seedSettings({
				concurrency: { ...concurrency, preference: { mode: 'fixed', value: 2 }, effective: 2 },
			});
			return undefined;
		};
		await app.settings.setConcurrency({ mode: 'fixed', value: 2 });
		expect(app.settings.concurrency()).toMatchObject({
			preference: { mode: 'fixed', value: 2 },
			effective: 2,
			label: 'Max jobs: 2',
			errorMessage: '',
		});
	});

	it('shows an unsaved accepted default as an error until a retry saves it', async () => {
		const app = await open();

		engine.seedAppSettings(
			{ encoderDefaults: { ...engine.settings().settings.encoderDefaults, intent: 'preserve' } },
			unsaved('Disk full'),
		);

		await vi.waitFor(() =>
			expect(app.settings.durability()).toEqual({ state: 'error', message: 'Disk full' }),
		);
		engine.respondSettings = () => {
			engine.seedAppSettings({});
			return undefined;
		};
		await app.settings.retryPersistence();
		expect(app.settings.durability()).toEqual({ state: 'saved', message: '' });
		expect(engine.settings().settings?.encoderDefaults.intent).toBe('preserve');
	});

	it('logs a retry that never reached the engine and says so beside the unsaved notice', async () => {
		const app = await open();
		engine.seedAppSettings(
			{ encoderDefaults: { ...engine.settings().settings.encoderDefaults, intent: 'preserve' } },
			unsaved('Disk full'),
		);
		const dropped = new Error('channel closed');
		engine.settingsDispatch = async () => {
			throw dropped;
		};

		await app.settings.retryPersistence();

		expect(logFrontendFailure).toHaveBeenCalledWith('appSettings.retry', dropped);
		expect(app.settings.durability()).toEqual({
			state: 'error',
			message: "Retry didn't reach ABB. Disk full",
		});

		engine.settingsDispatch = async () => {
			engine.seedAppSettings({});
			return { outcome: { kind: 'applied' }, snapshot: engine.settings() };
		};
		await app.settings.retryPersistence();
		expect(app.settings.durability()).toEqual({ state: 'saved', message: '' });
	});

	it('stops saying a retry never arrived once a later send reaches the engine', async () => {
		const app = await open();
		engine.seedAppSettings(
			{ encoderDefaults: { ...engine.settings().settings.encoderDefaults, intent: 'preserve' } },
			unsaved('Disk full'),
		);
		engine.settingsDispatch = async () => {
			throw new Error('channel closed');
		};
		await app.settings.retryPersistence();
		expect(app.settings.durability().message).toBe("Retry didn't reach ABB. Disk full");

		engine.settingsDispatch = async () => ({
			outcome: { kind: 'applied' },
			snapshot: engine.settings(),
		});
		await app.settings.setKeepAwakeWhileWorking(false);

		expect(app.settings.durability()).toEqual({ state: 'error', message: 'Disk full' });
	});

	it('shows the default import source as saving until the engine replies', async () => {
		const app = await open();
		let release: () => void = () => {};
		const replied = new Promise<void>((resolve) => {
			release = resolve;
		});
		engine.respondSettings = async () => {
			await replied;
			engine.seedAppSettings({ defaultAcquisitionLane: 'indexer' });
			return undefined;
		};

		const saving = app.settings.setDefaultAcquisitionLane('indexer');
		expect(app.settings.dialog().status.lane.kind).toBe('saving');

		release();
		await saving;
		expect(app.settings.dialog().status.lane.kind).toBe('idle');
		expect(app.settings.defaultAcquisitionLane()).toBe('indexer');
	});

	it('shows a refused default import source beside its choice', async () => {
		const app = await open();
		engine.settingsDispatch = async () => ({
			outcome: {
				kind: 'rejected',
				error: {
					code: 'invalid_input',
					category: 'validation',
					message: 'Indexer is not set up.',
					detail: null,
				},
			},
			snapshot: engine.settings(),
		});

		await app.settings.setDefaultAcquisitionLane('indexer');

		expect(app.settings.dialog().status.lane).toEqual({
			kind: 'failed',
			message: 'Indexer is not set up.',
		});
	});

	it('keeps a dialog choice that could not be saved in effect and reports the save once', async () => {
		const app = await open();
		app.settings.openDialog();

		engine.respondSettings = () => {
			engine.seedAppSettings({ startupBehavior: 'pinnedDefaults' }, unsaved('Read-only'));
			return undefined;
		};
		await app.settings.setStartupBehavior('pinnedDefaults');
		expect(app.settings.dialog().settings?.startupBehavior).toBe('pinnedDefaults');
		expect(app.settings.dialog().status.startup.kind).not.toBe('failed');
		expect(app.settings.durability()).toEqual({ state: 'error', message: 'Read-only' });

		engine.respondSettings = () => {
			const { settings } = engine.settings();
			engine.seedAppSettings({
				pinnedDefaults: {
					maxConcurrentJobs: settings.maxConcurrentJobs,
					encoderDefaults: settings.encoderDefaults,
					outputDefaults: settings.outputDefaults,
				},
			});
			return undefined;
		};
		await app.settings.saveCurrentSettingsAsPinnedDefaults();
		expect(app.settings.dialog().settings?.pinnedDefaults).toBeDefined();
		expect(app.settings.durability().state).toBe('saved');

		engine.respondSettings = () => {
			engine.seedSettings({ settings: defaultAppSettings() });
			return undefined;
		};
		await app.settings.resetAllAppSettings();
		expect(app.settings.dialog().status.reset.kind).toBe('idle');
		expect(app.settings.dialog().settings?.pinnedDefaults).toBeNull();
	});

	it('keeps a setting saving until its latest change replies, however earlier ones finish', async () => {
		const app = await open();
		const replies: Array<() => void> = [];
		engine.respondSettings = () =>
			new Promise((resolve) => {
				replies.push(() => resolve(undefined));
			});

		const first = app.settings.setDefaultAcquisitionLane('indexer');
		const second = app.settings.setDefaultAcquisitionLane('audible');
		await vi.waitFor(() => expect(replies).toHaveLength(2));

		replies[0]?.();
		await first;
		expect(app.settings.dialog().status.lane.kind).toBe('saving');

		replies[1]?.();
		await second;
		expect(app.settings.dialog().status.lane.kind).toBe('idle');
	});

	it('shows only the latest change refusal when an earlier one is refused after it', async () => {
		const app = await open();
		const replies: Array<(outcome: SettingsOutcome) => void> = [];
		engine.respondSettings = () =>
			new Promise((resolve) => {
				replies.push(resolve);
			});

		const first = app.settings.setDefaultAcquisitionLane('indexer');
		const second = app.settings.setDefaultAcquisitionLane('audible');
		await vi.waitFor(() => expect(replies).toHaveLength(2));

		replies[1]?.({ kind: 'applied' });
		await second;
		replies[0]?.({
			kind: 'rejected',
			error: { code: 'io_error', category: 'io', message: 'Late refusal', detail: null },
		});
		await first;

		expect(app.settings.dialog().status.lane).toEqual({ kind: 'idle' });
	});
});
