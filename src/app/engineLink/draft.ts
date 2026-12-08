import { createSignal, onCleanup } from 'solid-js';

export type Draft<V> = {
	readonly value: () => V | undefined;
	set: (value: V) => void;
	flush: () => Promise<boolean>;
	discard: () => void;
};

export type DraftOptions<V> = {
	readonly send: (value: V) => Promise<unknown>;
	readonly refuse: (error: unknown) => void;
	readonly debounceMs?: number;
};

export function createDraft<V>(options: DraftOptions<V>): Draft<V> {
	const [revision, bump] = createSignal(0, { ownedWrite: true });
	let held: { readonly value: V } | undefined;
	let timer: ReturnType<typeof setTimeout> | undefined;

	function stopTimer(): void {
		clearTimeout(timer);
		timer = undefined;
	}
	onCleanup(stopTimer);

	function drop(entry: { readonly value: V } | undefined): void {
		if (held === undefined || held !== entry) return;
		held = undefined;
		bump((n) => n + 1);
	}

	async function flush(): Promise<boolean> {
		stopTimer();
		const entry = held;
		if (!entry) return true;
		try {
			await options.send(entry.value);
			return true;
		} catch (error) {
			options.refuse(error);
			return false;
		} finally {
			drop(entry);
		}
	}

	return {
		value: () => {
			revision();
			return held?.value;
		},
		set(value) {
			held = { value };
			bump((n) => n + 1);
			const delay = options.debounceMs;
			if (delay === undefined) return;
			stopTimer();
			timer = setTimeout(() => {
				timer = undefined;
				void flush();
			}, delay);
		},
		flush,
		discard() {
			stopTimer();
			drop(held);
		},
	};
}
