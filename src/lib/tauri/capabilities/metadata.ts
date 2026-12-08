import { tauriClient, type DialogOptions } from '../client';

export interface MetadataCapability {
	openFile: (options?: DialogOptions) => Promise<string | null>;
}

export const liveMetadataCapability: MetadataCapability = {
	openFile: (options) => tauriClient.openFile(options),
};
