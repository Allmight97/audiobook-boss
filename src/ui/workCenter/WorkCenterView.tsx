import { For, Show } from 'solid-js';
import type { JSX } from '@solidjs/web';

import { formatEtaRemaining } from '../../lib/format/eta';
import { useAppRuntime } from '../../app/runtime';
import {
	childCancelling,
	childOutputPath,
	childStatusLabel,
	childTiming,
	operationKindLabel,
	operationStatus,
	operationStatusLabel,
	operationTiming,
	titleCancelOffered,
} from '../../app/workOperations';
import { fileManagerLabel } from '../../lib/platform';
import { JobRow, Progress, type JobRowAction } from '../foundation';
import type { ChildJobSnapshot, OperationSnapshot } from '../../lib/generated/tauri';
import './workCenterView.css';

function withDuration(
	label: string,
	timing: { readonly startedAtMs: number | null; readonly finishedAtMs: number | null } | null,
): string {
	if (timing?.startedAtMs == null || timing.finishedAtMs == null) return label;
	const totalSeconds = Math.max(0, Math.round((timing.finishedAtMs - timing.startedAtMs) / 1000));
	const minutes = Math.floor(totalSeconds / 60);
	const seconds = String(totalSeconds % 60).padStart(2, '0');
	return `${label} in ${String(minutes).padStart(2, '0')}:${seconds}`;
}

function operationStatusText(operation: OperationSnapshot): string {
	const status = operationStatus(operation);
	const label = operationStatusLabel(status);
	return status === 'completed' ? withDuration(label, operationTiming(operation)) : label;
}

function childStatusText(child: ChildJobSnapshot): string {
	const { status } = child;
	const label = childCancelling(status)
		? operationStatusLabel('cancelling')
		: status.kind === 'completed'
			? withDuration(childStatusLabel(status), childTiming(status))
			: childStatusLabel(status);
	return status.kind === 'running' && child.progress.etaSeconds != null
		? `${label} · ${formatEtaRemaining(child.progress.etaSeconds)}`
		: label;
}

function canCancelSeparateTitle(operation: OperationSnapshot, child: ChildJobSnapshot): boolean {
	return operation.children.length > 1 && titleCancelOffered(child.status);
}

function childReason(child: ChildJobSnapshot): string | null {
	const { kind } = child.status;
	if (kind === 'failed') return child.message ?? null;
	const endNote = kind === 'skipped' || kind === 'cancelled' ? child.message : null;
	const notes = [
		endNote,
		child.supplementalWarning,
		...child.warnings,
		outputUpdateText(child),
	].filter(Boolean);
	return notes.length > 0 ? notes.join(' ') : null;
}

function outputUpdateText(child: ChildJobSnapshot): string | null {
	const status = child.outputUpdate?.status;
	switch (status?.kind) {
		case 'waiting':
			return 'Tag edit waiting to be written.';
		case 'applied':
			return 'Tags updated.';
		case 'failed':
			return `Tags not updated: ${status.message}`;
		case 'notApplied':
		case undefined:
			return null;
	}
}

export function WorkCenterView(): JSX.Element {
	const runtime = useAppRuntime();
	const workOperations = runtime.workOperations;
	const offerFor = (operation: OperationSnapshot, child: ChildJobSnapshot) =>
		runtime.processing
			.restartOffers()
			.find(
				(offer) => offer.operationId === operation.operationId && offer.titleId === child.inputId,
			);
	const view = workOperations.view;
	const childActions = (operation: OperationSnapshot, child: ChildJobSnapshot): JobRowAction[] => {
		const actions: JobRowAction[] = [];
		if (canCancelSeparateTitle(operation, child))
			actions.push({
				id: 'cancel',
				label: 'Cancel',
				title: `Cancel ${child.label} only`,
				onAction: () => void workOperations.cancel(operation.operationId, child.childJobId),
			});
		const offer = offerFor(operation, child);
		if (offer)
			actions.push(
				{
					id: 'restart',
					label: 'Restart',
					title: `Restart at ${offer.to}`,
					onAction: () => void runtime.processing.restart(offer),
				},
				{
					id: 'keepLocation',
					label: 'Keep Location',
					title: `Keep ${offer.from} and apply the latest tags`,
					onAction: () => void runtime.processing.keepLocation(offer),
				},
			);
		const outputPath = childOutputPath(child.status);
		if (outputPath)
			actions.push({
				id: 'reveal',
				label: fileManagerLabel(),
				title: outputPath,
				onAction: () => void workOperations.revealOutput(outputPath),
			});
		return actions;
	};

	return (
		<section class="panel work-center" aria-label="Work Center">
			<div class="work-center-header">
				<div>
					<h3>Work Center</h3>
					<p>
						{view().operations.length} operation{view().operations.length === 1 ? '' : 's'}
					</p>
				</div>
			</div>

			<Show when={view().error}>
				{(error) => <div class="work-center-error">{error().message}</div>}
			</Show>

			<Show
				when={view().operations.length > 0}
				fallback={<div class="work-center-empty">No background work.</div>}
			>
				<div class="work-operation-list">
					<For each={view().operations} keyed={(operation) => operation.operationId}>
						{(operation) => (
							<section class={`work-operation is-${operationStatus(operation())}`}>
								<div class="work-operation-topline">
									<div class="work-operation-title-group">
										<span class="work-kind">{operationKindLabel(operation().kind)}</span>
										<span class="work-title" title={operation().title}>
											{operation().title}
										</span>
									</div>
									<div class="work-operation-actions">
										<span
											class={`work-status is-${operationStatus(operation())}`}
											data-status={operationStatus(operation())}
										>
											{operationStatusText(operation())}
										</span>
										<button
											class="work-action-button"
											type="button"
											disabled={
												!operation().cancellable ||
												view().cancelPendingByOperationId[operation().operationId] === true
											}
											onClick={() => void workOperations.cancel(operation().operationId)}
										>
											Cancel
										</button>
									</div>
								</div>
								<div class="work-progress-row">
									<Progress
										value={operation().progress.percentage}
										label={`${operation().title} progress`}
										active={operation().phase === 'active'}
										class="work-progress-track"
									/>
									<span class="work-progress-value">
										{operation().progress.percentage.toFixed(0)}%
										<Show
											when={
												operationStatus(operation()) === 'running' &&
												operation().progress.etaSeconds != null
											}
										>
											· {formatEtaRemaining(operation().progress.etaSeconds ?? 0)}
										</Show>
									</span>
								</div>
								<div class="work-summary" title={operation().progress.message}>
									{operation().progress.message}
								</div>
								<Show when={operation().logTail.length > 0}>
									<div class="work-log-tail" role="log" aria-label="Recent operation activity">
										<For each={operation().logTail}>{(entry) => <div>{entry.message}</div>}</For>
									</div>
								</Show>
								<div class="work-child-list">
									<For each={operation().children} keyed={(child) => child.childJobId}>
										{(child) => (
											<>
												<JobRow
													class="work-child-row"
													status={child().status.kind}
													label={child().label}
													labelTitle={child().sourcePath ?? child().label}
													statusText={childStatusText(child())}
													actions={childActions(operation(), child())}
												/>
												<Show when={childReason(child())}>
													{(reason) => (
														<div class="work-child-reason" title={reason()}>
															{reason()}
														</div>
													)}
												</Show>
											</>
										)}
									</For>
								</div>
							</section>
						)}
					</For>
				</div>
			</Show>
		</section>
	);
}
