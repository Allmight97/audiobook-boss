import { describe, expect, it } from 'vitest';

import * as appSettings from '../app/appSettings';
import * as encoding from '../app/encoding';
import * as engineLink from '../app/engineLink';
import * as inputSession from '../app/inputSession';
import * as metadataLookup from '../app/metadataLookup';
import * as metadataSession from '../app/metadataSession';
import * as outputPlan from '../app/outputPlan';
import * as processing from '../app/processing';
import * as remoteSource from '../app/remoteSource';
import * as runtime from '../app/runtime';
import * as workOperations from '../app/workOperations';
import * as appSettingsUi from '../ui/appSettings';
import * as collisionDialog from '../ui/collisionDialog';
import * as coverArt from '../ui/coverArt';
import * as encoderPanel from '../ui/encoderPanel';
import * as fileImport from '../ui/fileImport';
import * as fileList from '../ui/fileList';
import * as foundation from '../ui/foundation';
import * as jobControls from '../ui/jobControls';
import * as leftColumn from '../ui/leftColumn';
import * as metadataForm from '../ui/metadataForm';
import * as metadataLookupUi from '../ui/metadataLookup';
import * as metadataManager from '../ui/metadataManager';
import * as outputPanel from '../ui/outputPanel';
import * as previewAudio from '../ui/previewAudio';
import * as remoteSourceUi from '../ui/remoteSource';
import * as statusPanel from '../ui/statusPanel';
import * as tagPreview from '../ui/tagPreview';
import * as workCenter from '../ui/workCenter';

const APP_OWNER_INDEXES = import.meta.glob('../app/*/index.ts');
const UI_OWNER_INDEXES = import.meta.glob('../ui/*/index.ts');

function ownersWithIndex(kind: 'app' | 'ui', modules: Record<string, unknown>): readonly string[] {
	const prefix = `../${kind}/`;
	const suffix = '/index.ts';
	return Object.keys(modules)
		.filter((file) => file.startsWith(prefix) && file.endsWith(suffix))
		.map((file) => `${kind}/${file.slice(prefix.length, -suffix.length)}`)
		.toSorted();
}

function missingStripMessage(owner: string): string {
	return `src/${owner} has an index.ts but no STRIPS entry. Fix: add its hand-written export list to STRIPS in src/__tests__/public-api-strips.contract.test.ts; that edit needs no new permission.`;
}

const STRIPS: ReadonlyArray<readonly [string, object, readonly string[]]> = [
	['app/appSettings', appSettings, ['createSettingsOwner']],
	[
		'app/encoding',
		encoding,
		[
			'bitrateEdit',
			'bitrateModeLabel',
			'codecFamilyLabel',
			'createEncodingOwner',
			'encoderLabel',
			'formatLabel',
			'intentLabel',
		],
	],
	['app/engineLink', engineLink, ['attachEngineLink', 'createDraft']],
	[
		'app/inputSession',
		inputSession,
		[
			'createInputOwner',
			'fileIdentityKey',
			'formatAudioProperties',
			'formatFileDetails',
			'interpretFileListKeyDown',
			'nativeDropTargetAtPoint',
			'toInspectorViewFromInput',
		],
	],
	['app/metadataLookup', metadataLookup, ['createMetadataLookupOwner']],
	['app/metadataSession', metadataSession, ['METADATA_FIELD_DEFINITIONS', 'createMetadataOwner']],
	['app/outputPlan', outputPlan, ['CUSTOM_TEMPLATE_PLACEHOLDER', 'createOutputOwner']],
	['app/processing', processing, ['createProcessingOwner']],
	[
		'app/remoteSource',
		remoteSource,
		[
			'bytesLabel',
			'createRemoteSourceOwner',
			'formatReleaseSizeBytes',
			'progressTitleLabel',
			'releaseProtocolLabel',
		],
	],
	['app/runtime', runtime, ['AppRuntimeProvider', 'createAppRuntime', 'useAppRuntime']],
	[
		'app/workOperations',
		workOperations,
		[
			'childCancelling',
			'childOutputPath',
			'childStatusLabel',
			'childTiming',
			'createWorkOperationsOwner',
			'operationKindLabel',
			'operationStatus',
			'operationStatusLabel',
			'operationTiming',
			'stageActivity',
			'stageStatusText',
			'titleCancelOffered',
		],
	],
	['ui/appSettings', appSettingsUi, ['AppSettingsDialogView', 'SettingsPersistenceNotice']],
	['ui/collisionDialog', collisionDialog, ['CollisionDialogView']],
	['ui/coverArt', coverArt, ['CoverArtView']],
	['ui/encoderPanel', encoderPanel, ['EncoderView']],
	['ui/fileImport', fileImport, ['FileImportView']],
	['ui/fileList', fileList, ['FileListView', 'SelectedAudioSettings']],
	[
		'ui/foundation',
		foundation,
		['Button', 'CoverImage', 'CoverThumb', 'Dialog', 'JobRow', 'Progress', 'Select', 'SplitButton'],
	],
	['ui/jobControls', jobControls, ['ConcurrencyControl', 'GroupTitlesButton']],
	['ui/leftColumn', leftColumn, ['FileInspectorView']],
	['ui/metadataForm', metadataForm, ['MetadataFormView']],
	['ui/metadataLookup', metadataLookupUi, ['MetadataLookupView']],
	['ui/metadataManager', metadataManager, ['MetadataManagerView']],
	['ui/outputPanel', outputPanel, ['OutputView']],
	['ui/previewAudio', previewAudio, ['PreviewAudioControls']],
	['ui/remoteSource', remoteSourceUi, ['RemoteSourceAcquireView']],
	['ui/statusPanel', statusPanel, ['StatusPanelView']],
	['ui/tagPreview', tagPreview, ['TagPreviewView']],
	['ui/workCenter', workCenter, ['WorkCenterView']],
];

describe('owner Public API Strips', () => {
	it('requires a STRIPS entry for every app and ui owner index.ts', () => {
		const listed = new Set(STRIPS.map(([owner]) => owner));
		const missing = [
			...ownersWithIndex('app', APP_OWNER_INDEXES),
			...ownersWithIndex('ui', UI_OWNER_INDEXES),
		].filter((owner) => !listed.has(owner));
		expect(missing, missing.map(missingStripMessage).join('\n')).toEqual([]);
	});

	it.each(STRIPS)('%s exports exactly its strip', (owner, module, expected) => {
		expect(
			Object.keys(module).toSorted(),
			`src/${owner} exports differ from its STRIPS entry. Fix: if the export change is intended, edit that entry in this file; the edit needs no new permission.`,
		).toEqual([...expected].toSorted());
	});
});
