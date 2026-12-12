type FileListNavigationCommand =
	| 'previous'
	| 'next'
	| 'first'
	| 'last'
	| 'pagePrevious'
	| 'pageNext';

const DEFAULT_FILE_LIST_PAGE_STEP = 10;

type KeyboardNavigationEvent = Pick<
	KeyboardEvent,
	'altKey' | 'ctrlKey' | 'key' | 'metaKey' | 'shiftKey'
>;

type NavigationTargetInput = {
	command: FileListNavigationCommand;
	fileCount: number;
	selectedIndex: number | null;
};

function fileListNavigationCommandFromKey(
	event: KeyboardNavigationEvent,
): FileListNavigationCommand | null {
	if (event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) {
		return null;
	}

	switch (event.key) {
		case 'ArrowUp':
			return 'previous';
		case 'ArrowDown':
			return 'next';
		case 'Home':
			return 'first';
		case 'End':
			return 'last';
		case 'PageUp':
			return 'pagePrevious';
		case 'PageDown':
			return 'pageNext';
		default:
			return null;
	}
}

function resolveFileListNavigationTarget({
	command,
	fileCount,
	selectedIndex,
}: NavigationTargetInput): number | null {
	if (fileCount <= 0) {
		return null;
	}

	const maxIndex = fileCount - 1;
	if (selectedIndex === null || selectedIndex > maxIndex) {
		return command === 'previous' || command === 'last' ? maxIndex : 0;
	}

	const currentIndex = selectedIndex;

	switch (command) {
		case 'previous':
			return Math.max(0, currentIndex - 1);
		case 'next':
			return Math.min(maxIndex, currentIndex + 1);
		case 'first':
			return 0;
		case 'last':
			return maxIndex;
		case 'pagePrevious':
			return Math.max(0, currentIndex - DEFAULT_FILE_LIST_PAGE_STEP);
		case 'pageNext':
			return Math.min(maxIndex, currentIndex + DEFAULT_FILE_LIST_PAGE_STEP);
	}
}

export type FileListKeyCommand =
	| { readonly type: 'navigate'; readonly index: number }
	| { readonly type: 'selectAll' }
	| { readonly type: 'clear' };

export function interpretFileListKeyDown(
	event: KeyboardEvent,
	snapshot: { readonly fileCount: number; readonly selectedAnchor: number | null },
): FileListKeyCommand | null {
	if (isTextInputTarget(event.target)) {
		return null;
	}
	const command = fileListNavigationCommandFromKey(event);
	if (command) {
		const targetIndex = resolveFileListNavigationTarget({
			command,
			fileCount: snapshot.fileCount,
			selectedIndex: snapshot.selectedAnchor,
		});
		if (targetIndex === null) {
			return null;
		}
		return { type: 'navigate', index: targetIndex };
	}
	const key = event.key.toLowerCase();
	if ((event.metaKey || event.ctrlKey) && key === 'a') {
		return { type: 'selectAll' };
	}
	if (key === 'escape') {
		return { type: 'clear' };
	}
	return null;
}

function isTextInputTarget(target: EventTarget | null): boolean {
	if (!target || !(target instanceof HTMLElement)) {
		return false;
	}
	const tagName = target.tagName.toLowerCase();
	return tagName === 'input' || tagName === 'textarea';
}
