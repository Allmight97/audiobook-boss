import type {
	FrontendAttachment,
	SessionUpdate,
	SettingsSnapshot,
} from '../../lib/generated/tauri';
import sessionFresh from '../../lib/generated/fixtures/session-fresh.json';
import settingsFresh from '../../lib/generated/fixtures/settings-fresh.json';

export const recordedFresh: FrontendAttachment = {
	client: 1,
	session: sessionFresh as unknown as SessionUpdate,
	settings: settingsFresh as unknown as SettingsSnapshot,
	workOperations: { revision: 0, order: [], operations: [], concurrencyLocked: false },
};
