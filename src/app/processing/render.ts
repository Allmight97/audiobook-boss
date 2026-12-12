import { formatEtaRemaining } from '../../lib/format/eta';
import { coverSrc } from '../../lib/tauri/coverSrc';
import type { OutputSnapshot } from '../../lib/generated/tauri';
import {
	childCancelling,
	childStatusLabel,
	operationStatus,
	operationStatusLabel,
	stageStatusText,
	titleCancelOffered,
} from '../workOperations';
import type { JobListItem, StatusView } from './view';

type PreviewRun = NonNullable<OutputSnapshot['previewRun']>;

function previewStatusText(operation: PreviewRun['operation']): string {
	const { progress } = operation;
	const status = operationStatus(operation);
	if (status === 'mixed' || status === 'cancelling') return operationStatusLabel(status);
	const text = stageStatusText(progress.stage);
	return progress.stage === 'converting' && progress.etaSeconds != null
		? `${text} · ${formatEtaRemaining(progress.etaSeconds)}`
		: text;
}

function previewJobItems({ children }: PreviewRun['operation']): JobListItem[] {
	return children.map((child) => ({
		childJobId: child.childJobId,
		label: child.label,
		status: child.status.kind,
		statusText: childCancelling(child.status)
			? operationStatusLabel('cancelling')
			: child.status.kind === 'queued'
				? childStatusLabel(child.status)
				: (child.message ?? child.progress.message),
		stage: child.progress.stage,
		percentage: child.progress.percentage,
		canCancel: titleCancelOffered(child.status),
	}));
}

export function previewView(preview: PreviewRun): Omit<StatusView, 'concurrencyText'> {
	const { operation } = preview;
	return {
		coverArtSrc: preview.cover ? coverSrc(preview.cover) : null,
		jobItems: previewJobItems(operation),
		counts: operation.counts,
		progressPercentage: operation.progress.percentage,
		statusText: previewStatusText(operation),
		stepText: `Current Step: ${operation.progress.message}`,
		stepTone: 'normal',
		progressActive: operation.phase === 'active',
	};
}
