import { createSignal, type Accessor } from 'solid-js';
import { logFrontendFailure } from '../../lib/frontendLogBridge';
import { isCancellation, toUserMessage } from '../../lib/tauri/appError';
import { liveEngineCapability, type EngineCapability } from '../../lib/tauri/capabilities/engine';
import type {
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
	SessionReply,
	SessionUpdate,
	SettingsIntent,
	SettingsOutcome,
	SettingsSnapshot,
	TitlesSnapshot,
	WorkOperationsUpdate,
} from '../../lib/generated/tauri';
import { applyWorkOperations, emptyWorkCenterModel, visibleOperations } from './workOperations';

export type EngineLink = {
	readonly titles: Accessor<TitlesSnapshot>;
	readonly selection: Accessor<SelectionSnapshot>;
	readonly metadata: Accessor<MetadataSnapshot>;
	readonly lookup: Accessor<LookupSnapshot>;
	readonly audio: Accessor<AudioSnapshot>;
	readonly output: Accessor<OutputSnapshot>;
	readonly remote: Accessor<RemoteUiSnapshot>;
	readonly remoteLibrary: Accessor<RemoteLibrarySnapshot>;
	readonly remoteAcquisition: Accessor<RemoteAcquisitionSnapshot>;
	readonly settings: Accessor<SettingsSnapshot>;
	readonly workOperations: Accessor<ReadonlyArray<OperationSnapshot>>;
	readonly concurrencyLocked: Accessor<boolean>;
	cancelWork: (operationId: OperationId, childJobId?: string) => Promise<void>;
	send: (intent: SessionIntent) => Promise<SessionOutcome>;
	openPreview: (runId: string) => Promise<SessionOutcome>;
	post: (intent: SessionIntent) => void;
	postAndWait: (intent: SessionIntent) => Promise<void>;
	refuse: (scope: string, error: unknown) => void;
	readonly refusal: Accessor<string | null>;
	dismissRefusal: () => void;
	readonly quitReminder: Accessor<boolean>;
	sendSettings: (intent: SettingsIntent) => Promise<SettingsOutcome>;
	dispose: () => void;
};

const SAVE_RUNNING_NOTICE = 'A Save is running. Try again when it finishes.';
const EDIT_LOST_NOTICE = 'Your edit was not applied because the selection changed.';

function outcomeNotice(outcome: SessionOutcome): string | null {
	if (outcome.kind === 'draftRejected' && outcome.message === null) return SAVE_RUNNING_NOTICE;
	return outcome.kind === 'editLost' ? EDIT_LOST_NOTICE : null;
}

type Attachment = Awaited<ReturnType<EngineCapability['attach']>>;

type Inbound = {
	session: (update: SessionUpdate) => void;
	settings: (snapshot: SettingsSnapshot) => void;
	work: (update: WorkOperationsUpdate) => void;
	quitPressAgain: (windowMs: number) => void;
};

type Part<T> = {
	readonly read: () => T;
	apply(next: T | null | undefined): void;
};

function sessionPart<T extends { readonly revision: number }>(initial: T): Part<T> {
	let value = initial;
	const [revision, bump] = createSignal(0, { ownedWrite: true });
	return {
		read: () => {
			revision();
			return value;
		},
		apply(next) {
			if (!next || next.revision <= value.revision) return;
			value = next;
			bump((n) => n + 1);
		},
	};
}

function present<T>(part: T | null, name: string): T {
	if (part === null) throw new Error(`The engine's first snapshot has no ${name}.`);
	return part;
}

function createLink(
	capability: EngineCapability,
	attachment: Attachment,
	stopListening: () => void,
): { readonly link: EngineLink; readonly inbound: Inbound } {
	const { client, session } = attachment;
	const titles = sessionPart(present(session.titles, 'titles'));
	const selection = sessionPart(present(session.selection, 'selection'));
	const metadata = sessionPart(present(session.metadata, 'metadata'));
	const lookup = sessionPart(present(session.lookup, 'lookup'));
	const audio = sessionPart(present(session.audio, 'audio'));
	const output = sessionPart(present(session.output, 'output'));
	const remote = sessionPart(present(session.remote, 'remote'));
	const remoteLibrary = sessionPart(present(session.remoteLibrary, 'remote library'));
	const remoteAcquisition = sessionPart(present(session.remoteAcquisition, 'remote acquisition'));
	const settings = sessionPart(attachment.settings);
	let work = applyWorkOperations(emptyWorkCenterModel(), attachment.workOperations);
	let operations: ReadonlyArray<OperationSnapshot> = visibleOperations(work);
	const part = () => createSignal(0, { ownedWrite: true });
	const [workRev, bumpWork] = part();
	const [concurrencyLocked, setConcurrencyLocked] = createSignal(work.concurrencyLocked, {
		ownedWrite: true,
	});
	const [refusalRev, bumpRefusal] = part();
	let refusal: string | null = null;
	const [quitReminder, setQuitReminder] = createSignal(false, { ownedWrite: true });
	let quitReminderEnd: ReturnType<typeof setTimeout> | undefined;
	let disposed = false;
	let sessionSequence = 0;
	let settingsSequence = 0;

	function remindOfSecondQuitPress(windowMs: number): void {
		if (disposed) return;
		clearTimeout(quitReminderEnd);
		setQuitReminder(true);
		quitReminderEnd = setTimeout(() => setQuitReminder(false), windowMs);
	}

	function applySession(update: SessionUpdate): void {
		if (disposed) return;
		titles.apply(update.titles);
		selection.apply(update.selection);
		metadata.apply(update.metadata);
		remote.apply(update.remote);
		remoteAcquisition.apply(update.remoteAcquisition);
		remoteLibrary.apply(update.remoteLibrary);
		output.apply(update.output);
		audio.apply(update.audio);
		lookup.apply(update.lookup);
	}

	function applySettings(snapshot: SettingsSnapshot): void {
		if (!disposed) settings.apply(snapshot);
	}

	function applyWork(incoming: WorkOperationsUpdate): void {
		if (disposed) return;
		const next = applyWorkOperations(work, incoming);
		if (next === work) return;
		const lockChanged = next.concurrencyLocked !== work.concurrencyLocked;
		work = next;
		operations = visibleOperations(work);
		if (lockChanged) setConcurrencyLocked(work.concurrencyLocked);
		bumpWork((n) => n + 1);
	}

	function dispatch(
		request: (client: number, sequence: number) => Promise<SessionReply>,
	): Promise<SessionOutcome> {
		return request(client, sessionSequence++).then((reply) => {
			applySession(reply.update);
			if (reply.outcome.kind === 'rejected') throw reply.outcome.error;
			return reply.outcome;
		});
	}

	function showRefusal(message: string): void {
		if (disposed) return;
		refusal = message;
		bumpRefusal((n) => n + 1);
	}

	function send(intent: SessionIntent): Promise<SessionOutcome> {
		return dispatch((id, sequence) => capability.sessionDispatch(id, sequence, intent)).then(
			(outcome) => {
				const notice = outcomeNotice(outcome);
				if (notice !== null) showRefusal(notice);
				return outcome;
			},
		);
	}

	function refuse(scope: string, error: unknown): void {
		if (disposed || isCancellation(error)) return;
		logFrontendFailure(`engineLink.${scope}`, error);
		showRefusal(toUserMessage(error, { fallback: "That change couldn't be applied." }));
	}

	function postAndWait(intent: SessionIntent): Promise<void> {
		return send(intent).then(
			() => undefined,
			(error: unknown) => refuse(intent.kind, error),
		);
	}

	const link: EngineLink = {
		titles: titles.read,
		selection: selection.read,
		metadata: metadata.read,
		audio: audio.read,
		remote: remote.read,
		remoteLibrary: remoteLibrary.read,
		remoteAcquisition: remoteAcquisition.read,
		output: output.read,
		lookup: lookup.read,
		settings: settings.read,
		workOperations: () => {
			workRev();
			return operations;
		},
		concurrencyLocked,
		cancelWork: capability.cancelWorkOperation,
		send,
		openPreview: (runId) =>
			dispatch((id, sequence) => capability.openPreviewOutput(id, sequence, runId)),
		post(intent) {
			void postAndWait(intent);
		},
		postAndWait,
		refuse,
		refusal: () => {
			refusalRev();
			return refusal;
		},
		dismissRefusal() {
			refusal = null;
			bumpRefusal((n) => n + 1);
		},
		quitReminder,
		sendSettings(intent) {
			return capability.settingsDispatch(client, settingsSequence++, intent).then((reply) => {
				applySettings(reply.snapshot);
				return reply.outcome;
			});
		},
		dispose() {
			disposed = true;
			clearTimeout(quitReminderEnd);
			stopListening();
		},
	};
	return {
		link,
		inbound: {
			session: applySession,
			settings: applySettings,
			work: applyWork,
			quitPressAgain: remindOfSecondQuitPress,
		},
	};
}

export async function attachEngineLink(
	capability: EngineCapability = liveEngineCapability,
): Promise<EngineLink> {
	const early: Array<(inbound: Inbound) => void> = [];
	let inbound: Inbound | undefined;
	function deliver(apply: (to: Inbound) => void): void {
		if (inbound) apply(inbound);
		else early.push(apply);
	}
	const listeners = await Promise.allSettled([
		capability.listenSessionUpdates((update) => deliver((to) => to.session(update))),
		capability.listenSettingsUpdates((snapshot) => deliver((to) => to.settings(snapshot))),
		capability.listenWorkOperations((update) => deliver((to) => to.work(update))),
		capability.listenQuitPressAgain((windowMs) => deliver((to) => to.quitPressAgain(windowMs))),
	]);
	const stopListening = () => {
		for (const listener of listeners) {
			if (listener.status === 'fulfilled') listener.value();
		}
	};
	try {
		for (const listener of listeners) {
			if (listener.status === 'rejected') throw listener.reason;
		}
		const attached = createLink(capability, await capability.attach(), stopListening);
		inbound = attached.inbound;
		for (const apply of early) apply(attached.inbound);
		return attached.link;
	} catch (error) {
		stopListening();
		throw error;
	}
}
