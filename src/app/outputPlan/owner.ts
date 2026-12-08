import { createSignal, type Accessor } from 'solid-js';
import type {
	AudioFile,
	CollisionPolicy,
	NamingPreset,
	OutputPreview,
} from '../../lib/generated/tauri';
import { formatFileSize } from '../../lib/format/audio';
import { tauriClient } from '../../lib/tauri/client';
import type { EngineLink } from '../engineLink';
import { collisionView, type CollisionView } from './collision';
import { EMPTY_PREVIEW_TEXT, EMPTY_PREVIEW_TITLE, type OutputView } from './types';

export type OutputPlanOwner = {
	readonly view: Accessor<OutputView>;
	estimateTitleSizeText: (file: AudioFile) => string | null;
	readonly collision: Accessor<CollisionView>;
	browseDirectory: () => Promise<void>;
	selectNamingPreset: (value: NamingPreset) => void;
	setAbsIncludeYear: (value: boolean) => void;
	editNamingTemplate: (value: string) => void;
	commitNamingTemplate: () => Promise<void>;
	chooseCollisionPolicy: (reviewId: number, policy: CollisionPolicy) => void;
	cancelCollisionReview: (reviewId: number) => void;
	reset: () => void;
};

export type OutputOwnerDeps = {
	readonly link: EngineLink;
};

const TEMPLATE_DEBOUNCE_MS = 150;

function previewText(preview: OutputPreview, directory: string | null): string {
	switch (preview.kind) {
		case 'noDirectory':
			return EMPTY_PREVIEW_TEXT;
		case 'noTitle':
			return directory ?? EMPTY_PREVIEW_TEXT;
		case 'path':
			return preview.path;
		case 'unavailable':
			return preview.message;
	}
}

export function createOutputOwner(deps: OutputOwnerDeps): OutputPlanOwner {
	const { link } = deps;
	const [rev, bump] = createSignal(0, { ownedWrite: true });
	let templateDraft: string | undefined;
	let draftTimer: ReturnType<typeof setTimeout> | undefined;

	function changed(): void {
		bump((n) => n + 1);
	}

	function clearDraftTimer(): void {
		if (draftTimer !== undefined) {
			clearTimeout(draftTimer);
			draftTimer = undefined;
		}
	}

	async function commitNamingTemplate(): Promise<void> {
		clearDraftTimer();
		const template = templateDraft;
		if (template === undefined) return;
		try {
			await link.send({ kind: 'setNamingTemplate', template });
		} catch (error) {
			link.refuse('setNamingTemplate', error);
		} finally {
			if (templateDraft === template) {
				templateDraft = undefined;
				changed();
			}
		}
	}

	const view: Accessor<OutputView> = () => {
		rev();
		const output = link.output();
		const text = previewText(output.preview, output.directory);
		return {
			outputDirectory: output.directory ?? '',
			namingPreset: output.preset,
			namingTemplate: templateDraft ?? output.template,
			absIncludeYear: output.includeYear,
			previewText: text,
			previewTitle: output.preview.kind === 'noDirectory' ? EMPTY_PREVIEW_TITLE : text,
			templateRowHidden: output.preset !== 'customTemplate',
			displayDirectory: output.directory || EMPTY_PREVIEW_TEXT,
		};
	};

	return {
		view,
		estimateTitleSizeText(file) {
			const estimate = link.audio().titles[file.inputId]?.estimate;
			if (!estimate) return null;
			return estimate.kind === 'bytes'
				? `Est. ~ ${formatFileSize(estimate.bytes)}`
				: 'Size varies with audio';
		},
		collision: () => collisionView(link.output().collisionReview),
		async browseDirectory() {
			try {
				const directory = await tauriClient.openDirectory({ title: 'Select Output Directory' });
				if (directory) link.post({ kind: 'setOutputDirectory', directory });
			} catch (cause) {
				link.refuse('openOutputDirectoryPicker', cause);
			}
		},
		selectNamingPreset(value) {
			clearDraftTimer();
			if (templateDraft !== undefined) {
				templateDraft = undefined;
				changed();
			}
			link.post({ kind: 'setNamingPreset', preset: value });
		},
		setAbsIncludeYear(includeYear) {
			link.post({ kind: 'setIncludeYear', includeYear });
		},
		editNamingTemplate(template) {
			templateDraft = template;
			changed();
			clearDraftTimer();
			draftTimer = setTimeout(() => {
				draftTimer = undefined;
				void commitNamingTemplate();
			}, TEMPLATE_DEBOUNCE_MS);
		},
		commitNamingTemplate,
		chooseCollisionPolicy(reviewId, policy) {
			link.post({ kind: 'chooseCollisionPolicy', reviewId, policy });
		},
		cancelCollisionReview(reviewId) {
			link.post({ kind: 'cancelCollisionReview', reviewId });
		},
		reset() {
			clearDraftTimer();
			templateDraft = undefined;
			changed();
		},
	};
}
