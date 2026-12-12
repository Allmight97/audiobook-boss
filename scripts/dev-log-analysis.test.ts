import { readFileSync } from 'node:fs';
import path from 'node:path';
import { describe, expect, it } from 'vitest';

import {
	FAILURE_EXPLANATIONS,
	analyzeDevLog,
	renderDevLogAnalysis,
	stripAnsi,
} from './dev-log-analysis';

const APP_START = '[2026-07-10T15:15:21Z INFO  audiobook_boss] Starting AudioBook Boss application';

describe('analyzeDevLog', () => {
	it('classifies a completed operation and job as clean', () => {
		const analysis = analyzeDevLog(
			[
				APP_START,
				'work_operation event=accepted operation_id=op-1 kind=processing_batch status=accepted total=1 succeeded=0 skipped=0 cancelled=0 failed=0',
				'work_operation event=running operation_id=op-1 kind=processing_batch status=running total=1 succeeded=0 skipped=0 cancelled=0 failed=0',
				'processing_job event=started operation_id=op-1 job_id=job-1 input_index=0 kind=processing_batch status=running',
				'processing_job event=terminal operation_id=op-1 job_id=job-1 input_index=0 kind=processing_batch status=success elapsed_ms=42',
				'work_operation event=terminal operation_id=op-1 kind=processing_batch status=completed total=1 succeeded=1 skipped=0 cancelled=0 failed=0',
			].join('\n'),
			'',
			0,
		);

		expect(analysis.health).toBe('clean');
		expect(analysis.unmatchedOperationIds).toEqual([]);
		expect(analysis.unmatchedJobIds).toEqual([]);
		expect(analysis.operations[0]).toMatchObject({
			id: 'op-1',
			status: 'completed',
			terminal: true,
		});
		expect(analysis.jobs[0]).toMatchObject({ id: 'job-1', status: 'success', elapsedMs: 42 });
	});

	it('treats cancellation as terminal truth rather than failure', () => {
		const analysis = analyzeDevLog(
			[
				APP_START,
				'work_operation event=accepted operation_id=op-cancel kind=processing_batch status=accepted total=1 succeeded=0 skipped=0 cancelled=0 failed=0',
				'processing_job event=started operation_id=op-cancel job_id=job-cancel input_index=0 kind=processing_batch status=running',
				'processing_job event=terminal operation_id=op-cancel job_id=job-cancel input_index=0 kind=processing_batch status=cancelled elapsed_ms=12',
				'work_operation event=terminal operation_id=op-cancel kind=processing_batch status=cancelled total=1 succeeded=0 skipped=0 cancelled=1 failed=0',
			].join('\n'),
			'',
			0,
		);

		expect(analysis.health).toBe('clean');
		expect(analysis.jobs[0].status).toBe('cancelled');
	});

	it('classifies recovered Vite errors and restarts as degraded', () => {
		const analysis = analyzeDevLog(
			[
				APP_START,
				'8:25:50 AM [vite] Internal server error: Invalid declaration',
				'8:25:55 AM [vite] server restarted.',
				APP_START,
			].join('\n'),
			'',
			0,
		);

		expect(analysis.health).toBe('degraded');
		expect(analysis.appStarts).toBe(2);
		expect(analysis.appRestarts).toBe(1);
		expect(analysis.viteRestarts).toBe(1);
		expect(analysis.viteInternalErrors).toBe(1);
	});

	it('keeps a terminal mixed outcome clean when no item failed', () => {
		const analysis = analyzeDevLog(
			[
				APP_START,
				'work_operation event=accepted operation_id=op-mixed kind=processing_batch status=accepted total=2 succeeded=0 skipped=0 cancelled=0 failed=0',
				'work_operation event=terminal operation_id=op-mixed kind=processing_batch status=mixed total=2 succeeded=1 skipped=1 cancelled=0 failed=0',
			].join('\n'),
			'',
			0,
		);

		expect(analysis.health).toBe('clean');
		expect(analysis.operations[0]).toMatchObject({ status: 'mixed', failed: 0, terminal: true });
	});

	it('classifies typed terminal failures as failed', () => {
		const analysis = analyzeDevLog(
			[
				APP_START,
				'processing_job event=started operation_id=op-2 job_id=job-2 input_index=3 kind=processing_batch status=running',
				'processing_job event=terminal operation_id=op-2 job_id=job-2 input_index=3 kind=processing_batch status=failed elapsed_ms=9 code=ffmpeg_error category=toolchain',
			].join('\n'),
			'',
			0,
		);

		expect(analysis.health).toBe('failed');
		expect(analysis.reasons).toContain(
			'Processing job job-2 failed (ffmpeg_error/toolchain). The native FFmpeg pipeline reported an error.',
		);
		expect(renderDevLogAnalysis(analysis)).toContain(
			'ffmpeg_error/toolchain — The native FFmpeg pipeline reported an error.',
		);
	});

	it('keeps an unknown typed error visible without inventing an explanation', () => {
		const analysis = analyzeDevLog(
			[
				APP_START,
				'processing_job event=started operation_id=op-new job_id=job-new input_index=0 kind=processing_batch status=running',
				'processing_job event=terminal operation_id=op-new job_id=job-new input_index=0 kind=processing_batch status=failed elapsed_ms=4 code=future_failure category=future',
			].join('\n'),
			'',
			0,
		);

		expect(analysis.health).toBe('failed');
		expect(renderDevLogAnalysis(analysis)).toContain('future_failure/future');
	});

	it.each([
		{ name: 'wrapper failure', log: APP_START, exitStatus: 1 },
		{ name: 'panic', log: `${APP_START}\nthread main panicked at source.rs:10`, exitStatus: 0 },
		{
			name: 'compiler failure',
			log: `${APP_START}\nerror[E0308]: mismatched types`,
			exitStatus: 0,
		},
	])('classifies $name as failed', ({ log, exitStatus }) => {
		expect(analyzeDevLog(log, '', exitStatus).health).toBe('failed');
	});

	it('classifies unmatched lifecycle starts as interrupted', () => {
		const analysis = analyzeDevLog(
			[
				APP_START,
				'work_operation event=accepted operation_id=op-3 kind=processing_merge status=accepted total=1 succeeded=0 skipped=0 cancelled=0 failed=0',
				'processing_job event=started operation_id=op-3 job_id=job-3 input_index=none kind=processing_merge status=running',
			].join('\n'),
			'',
			0,
		);

		expect(analysis.health).toBe('interrupted');
		expect(analysis.unmatchedOperationIds).toEqual(['op-3']);
		expect(analysis.unmatchedJobIds).toEqual(['job-3']);
	});

	it('classifies orphan terminal records as indeterminate', () => {
		const analysis = analyzeDevLog(
			[
				APP_START,
				'processing_job event=terminal operation_id=op-orphan job_id=job-orphan input_index=0 kind=processing_batch status=success elapsed_ms=4',
			].join('\n'),
			'',
			0,
		);

		expect(analysis.health).toBe('indeterminate');
		expect(analysis.orphanJobIds).toEqual(['job-orphan']);
	});

	it('requires an accepted operation record before later lifecycle events', () => {
		const analysis = analyzeDevLog(
			[
				APP_START,
				'work_operation event=running operation_id=op-unaccepted kind=processing_batch status=running total=1 succeeded=0 skipped=0 cancelled=0 failed=0',
				'work_operation event=terminal operation_id=op-unaccepted kind=processing_batch status=completed total=1 succeeded=1 skipped=0 cancelled=0 failed=0',
			].join('\n'),
			'',
			0,
		);

		expect(analysis.health).toBe('indeterminate');
		expect(analysis.orphanOperationIds).toEqual(['op-unaccepted']);
	});

	it.each([
		'processing_job event=terminal operation_id=op-bad job_id=job-bad input_index=0 kind=processing_batch status=unknown elapsed_ms=4',
		'processing_job event=finished operation_id=op-bad job_id=job-bad input_index=0 kind=processing_batch status=success elapsed_ms=4',
		'work_operation event=terminal operation_id=op-bad kind=processing_batch status=unknown total=1 succeeded=1 skipped=0 cancelled=0 failed=0',
	])('classifies an invalid lifecycle record as indeterminate: %s', (record) => {
		const analysis = analyzeDevLog(`${APP_START}\n${record}`, '', 0);

		expect(analysis.health).toBe('indeterminate');
		expect(analysis.malformedLifecycleLines).toBe(1);
	});

	it('rejects typed failure fields on a successful job', () => {
		const analysis = analyzeDevLog(
			[
				APP_START,
				'processing_job event=started operation_id=op-bad-fields job_id=job-bad-fields input_index=0 kind=processing_batch status=running',
				'processing_job event=terminal operation_id=op-bad-fields job_id=job-bad-fields input_index=0 kind=processing_batch status=success elapsed_ms=4 code=ffmpeg_error category=toolchain',
			].join('\n'),
			'',
			0,
		);

		expect(analysis.health).toBe('indeterminate');
		expect(analysis.malformedLifecycleLines).toBe(1);
	});

	it('degrades on actionable backend warnings', () => {
		const analysis = analyzeDevLog(
			`${APP_START}\n[WARN audiobook_boss] output_parent_cleanup status=terminal_cleanup_err err=permission denied`,
			'',
			0,
		);

		expect(analysis.health).toBe('degraded');
		expect(analysis.rustWarnings).toBe(1);
		expect(analysis.actionableRustWarnings).toBe(1);
	});

	it('does not degrade an otherwise clean cancellation for its expected warning', () => {
		const analysis = analyzeDevLog(
			[
				APP_START,
				'processing_job event=started operation_id=op-cancel job_id=job-cancel input_index=0 kind=processing_batch status=running',
				'[WARN audiobook_boss] processing_job event=terminal operation_id=op-cancel job_id=job-cancel input_index=0 kind=processing_batch status=cancelled elapsed_ms=12',
			].join('\n'),
			'',
			0,
		);

		expect(analysis.health).toBe('clean');
		expect(analysis.rustWarnings).toBe(1);
		expect(analysis.actionableRustWarnings).toBe(0);
	});

	it('does not treat normal signal-based dev shutdown as failure', () => {
		const analysis = analyzeDevLog(
			`${APP_START}\nerror: script "dev" exited with code 143`,
			'',
			143,
		);

		expect(analysis.health).toBe('clean');
		expect(analysis.childExitCodes).toEqual([143]);
	});

	it('strips ANSI before recognizing lifecycle records', () => {
		const escapeCode = String.fromCharCode(27);
		const colored = `${escapeCode}[32m${APP_START}${escapeCode}[0m\n${escapeCode}[31mprocessing_job event=started operation_id=foreground job_id=job-ansi input_index=none kind=processing_merge status=running${escapeCode}[0m`;
		const analysis = analyzeDevLog(colored, '', 0);

		expect(stripAnsi(colored)).not.toContain(escapeCode);
		expect(analysis.health).toBe('interrupted');
		expect(analysis.unmatchedJobIds).toEqual(['job-ansi']);
	});

	it('strips terminal hyperlink sequences without removing their label', () => {
		const escapeCode = String.fromCharCode(27);
		const linked = `${escapeCode}]8;;https://doc.rust-lang.org${escapeCode}\\dev${escapeCode}]8;;${escapeCode}\\ profile`;

		expect(stripAnsi(linked)).toBe('dev profile');
	});

	it('is indeterminate when lifecycle evidence is malformed or startup is absent', () => {
		const analysis = analyzeDevLog('work_operation event=accepted status=accepted', '', 0);

		expect(analysis.health).toBe('indeterminate');
		expect(analysis.malformedLifecycleLines).toBe(1);
		expect(analysis.reasons).toContain('No application startup record was captured.');
	});

	it('lists an output-plan collision without treating it as session failure', () => {
		const analysis = analyzeDevLog(
			[
				APP_START,
				'output_plan phase=process reviewed=true policy=Fail input_index=Some(0) kind=Final action=ReviewRequired requested=/out/Book One.m4b resolved=/out/Book One.m4b collision_kind=ExistingFile collision_path=/out/Book One.m4b',
			].join('\n'),
			'',
			0,
		);

		expect(analysis.health).toBe('clean');
		expect(analysis.outputPlanEvents).toEqual([
			{
				phase: 'process',
				reviewed: true,
				policy: 'Fail',
				inputIndex: 'Some(0)',
				kind: 'Final',
				action: 'ReviewRequired',
				requested: '/out/Book One.m4b',
				resolved: '/out/Book One.m4b',
				collisionKind: 'ExistingFile',
				collisionPath: '/out/Book One.m4b',
			},
		]);
		expect(renderDevLogAnalysis(analysis)).toContain('ExistingFile');
		expect(renderDevLogAnalysis(analysis)).toContain('Book One.m4b');
	});

	it('keeps spaced output paths on an output-plan record', () => {
		const analysis = analyzeDevLog(
			`${APP_START}\noutput_plan phase=preflight reviewed=false policy=RenameNew input_index=None kind=Preview action=RenameNew requested=/out/My Book.m4b resolved=/out/My Book (2).m4b collision_kind=BatchDuplicate collision_path=/out/My Book.m4b`,
			'',
			0,
		);

		expect(analysis.outputPlanEvents[0]).toMatchObject({
			requested: '/out/My Book.m4b',
			resolved: '/out/My Book (2).m4b',
			collisionKind: 'BatchDuplicate',
		});
	});

	it('reports an output-plan record whatever values its fields carry', () => {
		const analysis = analyzeDevLog(
			`${APP_START}\noutput_plan phase=verify reviewed=true policy=KeepBoth input_index=Some(1) kind=Sidecar action=Archive requested=/out/a.m4b resolved=/out/a.m4b collision_kind=Unlisted collision_path=/out/a.m4b`,
			'',
			0,
		);

		expect(analysis.malformedOutputPlanLines).toBe(0);
		expect(analysis.outputPlanEvents).toHaveLength(1);
		expect(analysis.outputPlanEvents[0]).toMatchObject({
			phase: 'verify',
			policy: 'KeepBoth',
			kind: 'Sidecar',
			action: 'Archive',
			collisionKind: 'Unlisted',
		});
	});

	it('does not fail a session for an unparseable output-plan line', () => {
		const analysis = analyzeDevLog(
			`${APP_START}\noutput_plan phase=process reviewed=true policy=Fail`,
			'',
			0,
		);

		expect(analysis.health).toBe('clean');
		expect(analysis.malformedOutputPlanLines).toBe(1);
		expect(analysis.outputPlanEvents).toEqual([]);
	});

	it('ignores unstructured output_plan warning lines', () => {
		const analysis = analyzeDevLog(
			`${APP_START}\n[WARN audiobook_boss] output_plan source canonicalization failed path=/tmp/book.m4b error=permission denied`,
			'',
			0,
		);

		expect(analysis.outputPlanEvents).toEqual([]);
		expect(analysis.malformedOutputPlanLines).toBe(0);
	});

	it('shows bounded encoder diagnostics without treating mux completion as artifact success', () => {
		const log = Array.from({ length: 7 }, (_, index) =>
			[
				`--- in-process-encoder run ${index} ---`,
				'status=success',
				`job_id=job-${index}`,
				'encoder=aac_at',
				'stage=encode_mux',
				'encoder_settings encoder_type=AacAt bitrate_mode=Cvbr bitrate_kbps=64',
				'elapsed_ms=1200',
				'--- end in-process-encoder run ---',
			].join('\n'),
		).join('\n');
		const analysis = analyzeDevLog(APP_START, log, 0);
		expect(analysis.inProcessEncoderDetails).toHaveLength(5);
		expect(analysis.jobs).toEqual([]);
		const summary = renderDevLogAnalysis(analysis);
		expect(summary).toContain('encoder=aac_at');
		expect(summary).toContain('elapsed_ms=1200');
		expect(summary).not.toContain('job_id=job-0');
	});

	it('retains the shared requested/opened timing facts from new encoder records', () => {
		const analysis = analyzeDevLog(
			APP_START,
			[
				'--- in-process-encoder run 1 ---',
				'status=success',
				'elapsed_monotonic_ms=1200',
				'elapsed_wallclock_ms=1250',
				'requested_settings encoder=NativeAac bitrate_mode=Cbr bitrate_kbps=64 rate=44100 channels=Stereo native_aac_speed=2',
				'opened_settings encoder=aac rate=44100 channels=2',
				'--- end in-process-encoder run ---',
			].join('\n'),
			0,
		);

		expect(analysis.inProcessEncoderDetails[0]).toContain('elapsed_monotonic_ms=1200');
		expect(analysis.inProcessEncoderDetails[0]).toContain('elapsed_wallclock_ms=1250');
		expect(analysis.inProcessEncoderDetails[0]).toContain('native_aac_speed=2');
		expect(analysis.inProcessEncoderDetails[0]).toContain(
			'opened_settings encoder=aac rate=44100 channels=2',
		);
	});

	it.each(['failed'])('classifies in-process encoder status=%s as failed', (status) => {
		const encodingLog = [
			'--- in-process-encoder run 1783700000 ---',
			'run_id=test-run',
			`status=${status}`,
			'encoder=aac_at',
			'job_id=job-apple',
			'--- end in-process-encoder run ---',
		].join('\n');
		const analysis = analyzeDevLog(APP_START, encodingLog, 0);

		expect(analysis.health).toBe('failed');
		expect(analysis.inProcessEncoderStatuses).toMatchObject({ [status]: 1 });
	});

	it('accepts an in-process encoder cancellation correlated to a cancelled job', () => {
		const analysis = analyzeDevLog(
			[
				APP_START,
				'processing_job event=started operation_id=op-apple job_id=job-apple input_index=0 kind=processing_batch status=running',
				'[WARN audiobook_boss] processing_job event=terminal operation_id=op-apple job_id=job-apple input_index=0 kind=processing_batch status=cancelled elapsed_ms=12',
			].join('\n'),
			[
				'--- in-process-encoder run 1 ---',
				'status=cancelled',
				'job_id=job-apple',
				'--- end in-process-encoder run ---',
			].join('\n'),
			0,
		);

		expect(analysis.health).toBe('clean');
		expect(analysis.inProcessEncoderStatuses).toEqual({ cancelled: 1 });
	});

	it('classifies an uncorrelated in-process encoder cancellation as interrupted', () => {
		const encodingLog = [
			'--- in-process-encoder run 1 ---',
			'status=cancelled',
			'job_id=job-apple',
			'--- end in-process-encoder run ---',
		].join('\n');
		const analysis = analyzeDevLog(APP_START, encodingLog, 0);

		expect(analysis.health).toBe('interrupted');
	});

	it('classifies a truncated in-process encoder run as indeterminate', () => {
		const encodingLog = [
			'--- in-process-encoder run 1 ---',
			'status=success',
			'encoder=native_aac',
		].join('\n');
		const analysis = analyzeDevLog(APP_START, encodingLog, 0);

		expect(analysis.health).toBe('indeterminate');
		expect(analysis.malformedInProcessEncoderRuns).toBe(1);
	});
});

it('exposes build identity, stage failures and effective codec diagnostics without changing job outcomes', () => {
	const main = [
		APP_START,
		'build_checkout revision=abc dirty=false checkout="main"',
		'build_identity app_id=dev.main libavcodec=1 libavformat=2',
		'media_job session_id=s job_id=j artifact=a encoder=native_aac',
		'encoder_effective encoder=aac rate=44100 channels=2',
		'decode_open input=/books/a.m4b decoder=faad3 rate=44100 channels=2 object_type=5 frame_samples=2048 decoder_delay=962 bit_rate=64000',
		'decode_summary input=/books/a.m4b decoder=faad3 packets=10 emitted_samples=20480 delay_trimmed=962',
		'media_stage stage=metadata_open_input status=error artifact=a exists=false',
		'metadata_plan artifact=a writer=mp4_native fields=Title=set,Comment=clear',
		'media_cleanup reason=guard_drop session_id=s pid=1',
		'supplemental_pdf_commit status=ok bytes=2269096',
	].join('\n');
	const encoding = [
		'--- in-process-encoder run 1 ---',
		'status=success',
		'job_id=j',
		'ffmpeg_version=9.0',
		'faac_version=1.31 profile=HE-AAC-v1',
		'submitted_samples=2048 encoded_packets=1',
		'first_packet_pts=0 mux_finished=true',
		'--- end in-process-encoder run ---',
	].join('\n');
	const analysis = analyzeDevLog(main, encoding, 0);
	const summary = renderDevLogAnalysis(analysis);
	expect(summary).toContain('build_identity app_id=dev.main');
	expect(summary).toContain('metadata_open_input status=error artifact=a exists=false');
	expect(summary).toContain('encoder_effective encoder=aac rate=44100 channels=2');
	expect(summary).toContain('decode_open input=/books/a.m4b decoder=faad3');
	expect(summary).toContain('decode_summary input=/books/a.m4b decoder=faad3 packets=10');
	expect(summary).toContain('supplemental_pdf_commit status=ok bytes=2269096');
	expect(summary).toContain('faac_version=1.31 profile=HE-AAC-v1');
	expect(summary).toContain('mux_finished=true');
	expect(analysis.jobs).toEqual([]);
});

it('keeps title decisions and output observations visible despite stage noise', () => {
	const decision = 'audio_decision job_id=book-1 request=Preserve action=Preserve';
	const source = 'audio_source job_id=book-1 source_index=0 source_path="/books/source.m4b"';
	const intent = 'metadata_intent job_id=book-1 input_index=0 intent=title=set,artist=set';
	const output = 'audio_output job_id=book-1 status=observed sample_rate=44100';
	const analysis = analyzeDevLog(
		[
			APP_START,
			decision,
			source,
			intent,
			...Array(110).fill('media_stage stage=probe status=ok'),
			output,
		].join('\n'),
		'',
		0,
	);
	expect(analysis.audioDecisions).toEqual([decision, source, intent, output]);
	expect(renderDevLogAnalysis(analysis)).toContain(source);
});

it('explains every AppErrorCode log_label emitted by the pipeline', () => {
	const errorsRs = readFileSync(
		path.resolve(import.meta.dirname, '../crates/abb-media-pipeline/src/errors.rs'),
		'utf8',
	);
	const block = /impl AppErrorCode \{[\s\S]*?\n\}/.exec(errorsRs)?.[0] ?? '';
	const labels = [...block.matchAll(/=>\s*"([a-z_]+)"/g)].map(([, label]) => label).toSorted();
	expect(labels.length, 'AppErrorCode::log_label yielded no labels').toBeGreaterThan(0);
	expect(
		Object.keys(FAILURE_EXPLANATIONS).toSorted(),
		'Keep FAILURE_EXPLANATIONS in scripts/dev-log-analysis.ts aligned with AppErrorCode::log_label',
	).toEqual(labels);
});
