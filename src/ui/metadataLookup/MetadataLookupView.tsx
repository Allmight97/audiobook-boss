import { createSignal, For } from 'solid-js';
import type { JSX } from '@solidjs/web';

import { useAppRuntime } from '../../app/runtime';
import { Button, CoverImage, CoverThumb, Dialog } from '../foundation';
import { coverSrc } from '../../lib/tauri/coverSrc';
import type { OnlineMetadataResult } from '../../lib/generated/tauri';
import './metadataLookup.css';

function formatPublicationDate(value: string | null): string {
	return value || '—';
}

function formatDurationHours(durationSeconds: number | null): string {
	if (!durationSeconds) return '—';
	return `${Math.round(durationSeconds / 3600)}h`;
}

function formatSeriesSummary(result: OnlineMetadataResult): string {
	const parts: string[] = [];
	if (result.series) {
		parts.push(
			result.seriesPart
				? `Series: ${result.series} #${result.seriesPart}`
				: `Series: ${result.series}`,
		);
	}
	if (result.subseries) {
		parts.push(
			result.subseriesPart
				? `Sub-series: ${result.subseries} #${result.subseriesPart}`
				: `Sub-series: ${result.subseries}`,
		);
	}
	return parts.length ? parts.join(' • ') : 'Series: —';
}

function sourceLabel(result: OnlineMetadataResult): string {
	if (result.source === 'audnexus') {
		return result.audibleOnly ? 'Audible-only' : 'Audnexus';
	}
	if (result.source === 'openlibrary') {
		return 'OpenLibrary';
	}
	return result.source;
}

function LookupCoverThumb(props: {
	readonly cover: string | null | undefined;
	readonly title: string;
}): JSX.Element {
	return (
		<CoverThumb>
			<CoverImage
				src={props.cover ? coverSrc(props.cover) : null}
				alt={`${props.title} cover art`}
				testId="metadata-lookup-cover-image"
				eager
				retryable
				missing={<span>No Art</span>}
				failed={<span data-testid="metadata-lookup-cover-error">Preview failed</span>}
			/>
		</CoverThumb>
	);
}

export function MetadataLookupView(): JSX.Element {
	const lookup = useAppRuntime().lookup;
	const view = lookup.view;
	const runLookup = lookup.run;
	const setTitleQuery = lookup.setTitleQuery;
	const setAuthorQuery = lookup.setAuthorQuery;
	const setSource = lookup.setSource;
	const setApplyMode = lookup.setApplyMode;
	const setReplaceCover = lookup.setReplaceCover;
	const [restoreFocus, setRestoreFocus] = createSignal(true);

	function handleQueryKeyDown(event: KeyboardEvent): void {
		if (event.key !== 'Enter') return;
		event.preventDefault();
		void runLookup({ type: 'search' });
	}

	function close(): void {
		setRestoreFocus(true);
		void runLookup({ type: 'close' });
	}

	return (
		<Dialog
			id="metadata-lookup-modal"
			open={view().isOpen}
			onClose={close}
			labelledBy="metadata-lookup-title"
			testId="metadata-lookup-modal"
			restoreFocus={restoreFocus()}
		>
			<Dialog.Header>
				<h3 id="metadata-lookup-title">Find Metadata Online</h3>
				<Button id="metadata-lookup-close" data-testid="metadata-lookup-close" onClick={close}>
					Close
				</Button>
			</Dialog.Header>
			<Dialog.Body>
				<div class="app-modal-controls">
					<div class="app-modal-field app-modal-field-stack">
						<div class="app-modal-field">
							<label for="metadata-lookup-title-query">Title</label>
							<input
								id="metadata-lookup-title-query"
								type="text"
								placeholder="Book title or ASIN (e.g., B01234ABCD)"
								data-testid="metadata-lookup-title-query"
								value={view().titleQuery}
								onInput={(event) => setTitleQuery(event.currentTarget.value)}
								onKeyDown={handleQueryKeyDown}
							/>
						</div>
						<div class="app-modal-field">
							<label for="metadata-lookup-author-query">Author</label>
							<input
								id="metadata-lookup-author-query"
								type="text"
								placeholder="Author"
								data-testid="metadata-lookup-author-query"
								value={view().authorQuery}
								onInput={(event) => setAuthorQuery(event.currentTarget.value)}
								onKeyDown={handleQueryKeyDown}
							/>
						</div>
					</div>
					<div class="app-modal-field">
						<label for="metadata-lookup-source">Source</label>
						<select
							id="metadata-lookup-source"
							data-testid="metadata-lookup-source"
							value={view().source}
							onChange={(event) => {
								const next = event.currentTarget.value;
								if (next === 'auto' || next === 'audnexus' || next === 'openlibrary') {
									setSource(next);
								}
							}}
						>
							<option value="auto">Auto (All Sources)</option>
							<option value="audnexus">Audnexus</option>
							<option value="openlibrary">OpenLibrary</option>
						</select>
					</div>
					<div class="app-modal-field">
						<label for="metadata-lookup-apply-mode">Apply</label>
						<select
							id="metadata-lookup-apply-mode"
							data-testid="metadata-lookup-apply-mode"
							value={view().applyMode}
							onChange={(event) =>
								setApplyMode(event.currentTarget.value === 'queue' ? 'queue' : 'current')
							}
						>
							<option value="current">
								{view().isQueueMode ? 'Apply to current file' : 'Apply to file'}
							</option>
							{view().isQueueMode && <option value="queue">Apply & next in queue</option>}
						</select>
					</div>
					<div class="app-modal-field app-modal-field-toggle">
						<label class="checkbox-label tight">
							<input
								type="checkbox"
								id="metadata-lookup-cover-toggle"
								data-testid="metadata-lookup-cover-toggle"
								checked={view().replaceCoverArt}
								onChange={(event) => setReplaceCover(event.currentTarget.checked)}
							/>
							<span class="option-label">Replace cover art</span>
						</label>
					</div>
					<div class="app-modal-field app-modal-field-button">
						<Button
							id="metadata-lookup-search-btn"
							tone="primary"
							data-testid="metadata-lookup-search-btn"
							onClick={() => void runLookup({ type: 'search' })}
						>
							Search
						</Button>
					</div>
					<div class="app-modal-field app-modal-field-button">
						<Button
							id="metadata-lookup-skip-btn"
							data-testid="metadata-lookup-skip-btn"
							disabled={!view().isQueueMode}
							onClick={() => void runLookup({ type: 'skipQueueItem' })}
						>
							Skip
						</Button>
					</div>
				</div>
				<div id="metadata-lookup-context" class="metadata-lookup-context muted-text">
					{view().queueContext}
				</div>
				<Dialog.Status
					id="metadata-lookup-status"
					tone={
						view().statusVariant === 'error'
							? 'error'
							: view().statusVariant === 'success'
								? 'success'
								: 'neutral'
					}
					class="metadata-lookup-status"
				>
					{view().statusMessage}
				</Dialog.Status>
				<div id="metadata-lookup-results" class="app-modal-results">
					{view().hasSearched && view().results.length === 0 && (
						<div class="app-modal-empty muted-text">
							<p>No online matches found.</p>
							<p class="metadata-lookup-empty-hint">
								Older CD-era or rare audiobook editions may not be indexed. Use manual entry to
								finish metadata for this file.
							</p>
							<Button
								id="metadata-lookup-manual-entry-btn"
								class="metadata-lookup-manual-entry"
								data-testid="metadata-lookup-manual-entry-btn"
								onClick={() => {
									setRestoreFocus(false);
									void runLookup({
										type: 'manualEntry',
										afterClose: () => document.getElementById('meta-title')?.focus(),
									});
								}}
							>
								Use Manual Entry
							</Button>
						</div>
					)}
					<For
						each={view().results}
						keyed={(result) =>
							`${result.source}:${result.title}:${result.authors.join(',')}:${result.publishedDate ?? ''}:${result.durationSeconds ?? ''}`
						}
					>
						{(result, index) => (
							<div class="app-modal-result">
								<LookupCoverThumb cover={result().cover} title={result().title} />
								<div class="metadata-lookup-details">
									<div class="metadata-lookup-title">{result().title}</div>
									<div class="metadata-lookup-meta">
										{result().authors.length
											? `Author: ${result().authors.join(', ')}`
											: 'Author: —'}
									</div>
									<div class="metadata-lookup-meta">
										{result().narrators.length
											? `Narrator: ${result().narrators.join(', ')}`
											: 'Narrator: —'}
									</div>
									<div class="metadata-lookup-meta">{formatSeriesSummary(result())}</div>
									<div class="metadata-lookup-meta">
										Publication {formatPublicationDate(result().publishedDate ?? null)} • Length:{' '}
										{formatDurationHours(result().durationSeconds)}
									</div>
									<span
										class={[
											'metadata-lookup-source',
											{ 'is-secondary-source': result().source === 'openlibrary' },
										]}
									>
										{sourceLabel(result())}
									</span>
								</div>
								<div class="metadata-lookup-actions">
									<Button
										data-index={index()}
										onClick={() => void runLookup({ type: 'applyResult', index: index() })}
									>
										Use Metadata
									</Button>
								</div>
							</div>
						)}
					</For>
				</div>
			</Dialog.Body>
		</Dialog>
	);
}
