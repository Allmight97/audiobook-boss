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
	let inFlight:
		| { readonly entry: { readonly value: V }; readonly promise: Promise<boolean> }
		| undefined;
	let timer: ReturnType<typeof setTimeout> | undefined;
	let disposed = false;
	let discardGeneration = 0;

	function stopTimer(): void {
		clearTimeout(timer);
		timer = undefined;
	}
	onCleanup(() => {
		disposed = true;
		stopTimer();
	});

	function drop(entry: { readonly value: V } | undefined): void {
		if (disposed || held === undefined || held !== entry) return;
		held = undefined;
		bump((n) => n + 1);
	}

	function flush(): Promise<boolean> {
		stopTimer();
		const entry = held;
		if (!entry) return Promise.resolve(true);
		if (inFlight && inFlight.entry === entry) return inFlight.promise;
		const started = discardGeneration;
		const promise = (async () => {
			try {
				await options.send(entry.value);
				return true;
			} catch (error) {
				if (!disposed && discardGeneration === started) options.refuse(error);
				return false;
			} finally {
				if (inFlight?.entry === entry) inFlight = undefined;
				drop(entry);
			}
		})();
		inFlight = { entry, promise };
		return promise;
	}

	return {
		value: () => {
			revision();
			return held?.value;
		},
		set(value) {
			if (disposed) return;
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
			discardGeneration += 1;
			stopTimer();
			drop(held);
		},
	};
}
