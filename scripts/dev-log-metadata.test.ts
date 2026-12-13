import { describe, expect, it } from 'bun:test';

import { parseMetadataStageLine } from './dev-log-metadata';

describe('dev-log-metadata', () => {
	it('ignores stage starts and parses completed metadata stage metrics', () => {
		expect(
			parseMetadataStageLine('media_stage stage=metadata_replace status=start artifact=abc'),
		).toBeNull();
		expect(
			parseMetadataStageLine('media_stage stage=encode_mux status=ok artifact=abc elapsed_ms=10'),
		).toBeNull();

		const parsed = parseMetadataStageLine(
			'[2026-11-27T12:00:00Z INFO abb_media_pipeline] media_stage stage=metadata_replace status=ok artifact=a1 elapsed_ms=280 sync_ms=250 chmod_ms=4 rename_ms=12',
		);
		expect(parsed).toEqual({
			stage: 'metadata_replace',
			status: 'ok',
			artifact: 'a1',
			elapsedMs: 280,
			syncMs: 250,
			chmodMs: 4,
			renameMs: 12,
		});
	});
});
