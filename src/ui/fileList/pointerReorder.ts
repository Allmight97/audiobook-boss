type DropEdge = 'top' | 'bottom';

export type FileListDragState =
	| { readonly kind: 'idle' }
	| {
			readonly kind: 'dragging';
			readonly draggedKey: string;
			readonly target: FileListRowHit | null;
	  };

export const IDLE_DRAG_STATE: FileListDragState = { kind: 'idle' };

export function isDraggingRow(state: FileListDragState, key: string): boolean {
	return state.kind === 'dragging' && state.draggedKey === key;
}

export function dropEdgeForRow(state: FileListDragState, key: string): DropEdge | undefined {
	return state.kind === 'dragging' && state.target?.key === key ? state.target.edge : undefined;
}

export type FileListRowHit = { readonly key: string; readonly edge: DropEdge };
export type FileListRowHitTest = (clientX: number, clientY: number) => FileListRowHit | null;
export type GripPointerEvent = PointerEvent & { readonly currentTarget: Element };
export type FileListPointerReorderHandlers = {
	onGripPointerDown: (key: string, event: GripPointerEvent) => void;
	consumePostDragClick: () => boolean;
	dispose: () => void;
};

type Gesture =
	| {
			readonly phase: 'pending';
			readonly key: string;
			readonly pointerId: number;
			readonly startX: number;
			readonly startY: number;
	  }
	| {
			readonly phase: 'engaged';
			readonly key: string;
			readonly pointerId: number;
			target: FileListRowHit | null;
	  };

const REORDER_DRAG_THRESHOLD_PX = 4;

function fileListRowHitFromPoint(clientX: number, clientY: number): FileListRowHit | null {
	if (typeof document.elementFromPoint !== 'function') return null;
	const row = document.elementFromPoint(clientX, clientY)?.closest<HTMLElement>('[data-file-key]');
	if (!row?.dataset.fileKey) return null;
	const rect = row.getBoundingClientRect();
	return {
		key: row.dataset.fileKey,
		edge: clientY < rect.top + rect.height / 2 ? 'top' : 'bottom',
	};
}

export function createFileListPointerReorder(options: {
	readonly setDragState: (state: FileListDragState) => void;
	readonly hitTest?: FileListRowHitTest;
	readonly isBlocked?: () => boolean;
	readonly rowKeys: () => readonly string[];
	readonly onReorder: (fromIndex: number, toIndex: number) => void;
}): FileListPointerReorderHandlers {
	const hitTest = options.hitTest ?? fileListRowHitFromPoint;
	const isBlocked = options.isBlocked ?? (() => false);
	let gesture: Gesture | null = null;
	let capture: {
		readonly grip: Element;
		readonly listener: (event: Event) => void;
	} | null = null;
	let suppressPostDragClick = false;

	function detachWindowListeners(): void {
		window.removeEventListener('pointermove', handlePointerMove);
		window.removeEventListener('pointerup', handlePointerUp);
		window.removeEventListener('pointercancel', handlePointerCancel);
	}
	function detachLostPointerCaptureListener(): void {
		if (capture) capture.grip.removeEventListener('lostpointercapture', capture.listener);
		capture = null;
	}
	function disarmPostDragClickSuppression(): void {
		suppressPostDragClick = false;
		window.removeEventListener('pointerdown', disarmPostDragClickSuppression, true);
	}
	function armPostDragClickSuppression(): void {
		suppressPostDragClick = true;
		window.addEventListener('pointerdown', disarmPostDragClickSuppression, true);
	}
	function resetDragState(): void {
		gesture = null;
		detachWindowListeners();
		detachLostPointerCaptureListener();
		options.setDragState(IDLE_DRAG_STATE);
	}
	function handlePointerMove(event: PointerEvent): void {
		if (!gesture || event.pointerId !== gesture.pointerId) return;
		if (isBlocked()) {
			resetDragState();
			return;
		}
		if (gesture.phase === 'pending') {
			const moved = Math.hypot(event.clientX - gesture.startX, event.clientY - gesture.startY);
			if (moved < REORDER_DRAG_THRESHOLD_PX) return;
			gesture = {
				phase: 'engaged',
				key: gesture.key,
				pointerId: gesture.pointerId,
				target: null,
			};
		}
		const hit = hitTest(event.clientX, event.clientY);
		const target =
			hit && hit.key !== gesture.key && options.rowKeys().includes(hit.key) ? hit : null;
		gesture.target = target;
		options.setDragState({
			kind: 'dragging',
			draggedKey: gesture.key,
			target,
		});
	}
	function reorderOnRelease(key: string, target: FileListRowHit | null): void {
		if (target === null || isBlocked()) return;
		const keys = options.rowKeys();
		const from = keys.indexOf(key);
		const hovered = keys.indexOf(target.key);
		if (from < 0 || hovered < 0) return;
		const insertIndex = target.edge === 'top' ? hovered : hovered + 1;
		const to = from < insertIndex ? insertIndex - 1 : insertIndex;
		if (to !== from) options.onReorder(from, to);
	}
	function handlePointerUp(event: PointerEvent): void {
		if (!gesture || event.pointerId !== gesture.pointerId) return;
		const finished = gesture;
		if (finished.phase === 'engaged') {
			armPostDragClickSuppression();
			reorderOnRelease(finished.key, finished.target);
		}
		resetDragState();
	}
	function handlePointerCancel(event: PointerEvent): void {
		if (!gesture || event.pointerId !== gesture.pointerId) return;
		resetDragState();
	}
	return {
		onGripPointerDown(key, event) {
			if (event.button !== 0 || isBlocked() || !options.rowKeys().includes(key)) return;
			gesture = {
				phase: 'pending',
				key,
				pointerId: event.pointerId,
				startX: event.clientX,
				startY: event.clientY,
			};
			event.preventDefault();
			window.addEventListener('pointermove', handlePointerMove);
			window.addEventListener('pointerup', handlePointerUp);
			window.addEventListener('pointercancel', handlePointerCancel);
			const grip = event.currentTarget;
			const listener = (lostEvent: Event) => {
				if (lostEvent instanceof PointerEvent) handlePointerCancel(lostEvent);
			};
			capture = { grip, listener };
			grip.addEventListener('lostpointercapture', listener, { once: true });
			grip.setPointerCapture(event.pointerId);
		},
		consumePostDragClick() {
			const shouldSuppress = suppressPostDragClick;
			if (shouldSuppress) disarmPostDragClickSuppression();
			return shouldSuppress;
		},
		dispose() {
			disarmPostDragClickSuppression();
			resetDragState();
		},
	};
}
