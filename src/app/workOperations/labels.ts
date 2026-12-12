import type {
	ActiveStatus,
	ChildJobStatus,
	FinishedStatus,
	OperationKind,
	OperationState,
	WorkProgressStage,
} from '../../lib/generated/tauri';

export type OperationStatus = 'accepted' | ActiveStatus | FinishedStatus;

type Timing = { readonly startedAtMs: number | null; readonly finishedAtMs: number | null };

const STAGES: Record<WorkProgressStage, { readonly status: string; readonly activity: string }> = {
	pending: { status: 'Analyzing', activity: 'analyzing' },
	analyzing: { status: 'Analyzing', activity: 'analyzing' },
	converting: { status: 'Converting', activity: 'converting' },
	writing: { status: 'Writing Metadata', activity: 'writing' },
	cleaning: { status: 'Writing Metadata', activity: 'writing' },
	complete: { status: 'Completed', activity: 'running' },
	failed: { status: 'Failed', activity: 'running' },
	cancelled: { status: 'Cancelled', activity: 'running' },
};

const OPERATION_STATUSES: Record<OperationStatus, string> = {
	accepted: 'Accepted',
	running: 'Running',
	cancelling: 'Cancelling',
	completed: 'Completed',
	cancelled: 'Cancelled',
	failed: 'Failed',
	mixed: 'Mixed result',
};

const CHILD_STATUSES: Record<ChildJobStatus['kind'], string> = {
	queued: 'Queued',
	running: 'Running',
	completed: 'Done',
	skipped: 'Skipped',
	cancelled: 'Cancelled',
	failed: 'Failed',
};

const OPERATION_KINDS: Record<OperationKind, string> = {
	processingBatch: 'Batch',
	metadataSave: 'Metadata',
};

export function stageStatusText(stage: WorkProgressStage): string {
	return STAGES[stage].status;
}

export function stageActivity(stage: WorkProgressStage): string {
	return STAGES[stage].activity;
}

export function operationStatus(state: OperationState): OperationStatus {
	switch (state.phase) {
		case 'accepted':
			return 'accepted';
		case 'active':
		case 'finished':
			return state.status;
	}
}

export function operationStatusLabel(status: OperationStatus): string {
	return OPERATION_STATUSES[status];
}

export function operationTiming(state: OperationState): Timing | null {
	switch (state.phase) {
		case 'accepted':
		case 'active':
			return null;
		case 'finished':
			return state;
	}
}

export function childCancelling(status: ChildJobStatus): boolean {
	switch (status.kind) {
		case 'queued':
		case 'running':
			return status.cancel === 'requested';
		case 'completed':
		case 'skipped':
		case 'cancelled':
		case 'failed':
			return false;
	}
}

export function titleCancelOffered(status: ChildJobStatus): boolean {
	switch (status.kind) {
		case 'queued':
		case 'running':
			return status.cancel === 'offered';
		case 'completed':
		case 'skipped':
		case 'cancelled':
		case 'failed':
			return false;
	}
}

export function childOutputPath(status: ChildJobStatus): string | null {
	return status.kind === 'completed' ? status.outputPath : null;
}

export function childTiming(status: ChildJobStatus): Timing | null {
	switch (status.kind) {
		case 'queued':
		case 'running':
			return null;
		case 'completed':
		case 'skipped':
		case 'cancelled':
		case 'failed':
			return status;
	}
}

export function childStatusLabel(status: ChildJobStatus): string {
	return status.kind === 'queued'
		? `Queued • #${status.position} of ${status.of}`
		: CHILD_STATUSES[status.kind];
}

export function operationKindLabel(kind: OperationKind): string {
	return OPERATION_KINDS[kind];
}
