import type { JSX } from '@solidjs/web';

import { useAppRuntime } from '../../app/runtime';
import type { ConcurrencyPreference } from '../../lib/generated/tauri';
import { Select } from '../foundation';
import './jobControls.css';

function preferenceKey(preference: ConcurrencyPreference): string {
	return preference.mode === 'fixed' ? String(preference.value) : 'auto';
}

export function ConcurrencyControl(): JSX.Element {
	const settings = useAppRuntime().settings;
	const view = settings.concurrency;

	return (
		<div class="concurrency-control" title="Concurrent Jobs">
			<label class="concurrency-label" for="concurrency-select">
				Number of Jobs:
			</label>
			<Select
				id="concurrency-select"
				class="concurrency-select"
				value={view().preference}
				disabled={view().locked}
				keyOf={preferenceKey}
				options={[
					{ value: { mode: 'auto' }, label: `Auto · ${view().autoEffective} jobs` },
					...view().fixedOptions.map((value) => ({
						value: { mode: 'fixed', value } as const,
						label: String(value),
					})),
				]}
				onChoose={settings.setConcurrency}
			/>
			<span class="sr-only" aria-live="polite">
				{view().label}
			</span>
		</div>
	);
}
