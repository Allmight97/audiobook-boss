use std::path::{Path, PathBuf};

use super::cut_short::SourceRead;
use super::encoder::EncoderSession;
use super::frame_pipeline::{flush_accumulator_tail, process_input_packets, FramePipelineCtx};
use super::preview_state::PreviewState;
use super::run_diagnostics::{
    append_run_record, encoding_log_enabled, write_common_run_fields, write_run_header,
    write_run_identity,
};
use super::workspace::Workspace;
use crate::audio::buffer::SampleAccumulator;
use crate::audio::constants::TEMP_MERGED_FILENAME;
use crate::audio::{AudioFile, EncoderSettings};
use crate::errors::{sanitize_path_for_display, MediaError, Result};
use crate::execution::ProcessingContext;
use crate::metadata::{AudiobookMetadata, PassthroughMetadata};

struct EncodingRunDiagnostics {
    timing: super::run_diagnostics::RunTiming,
    opened_encoder: Option<String>,
    opened_rate: Option<u32>,
    opened_channels: Option<u32>,
    input_facts: Vec<String>,
    encoder_details: Option<String>,
}

pub(super) fn encode(
    context: &ProcessingContext,
    target: &super::ResolvedEncode,
    workspace: &Workspace,
    files: &[AudioFile],
    total_duration: f64,
    metadata: Option<&AudiobookMetadata>,
    passthrough: Option<&PassthroughMetadata>,
) -> Result<(PathBuf, Vec<String>)> {
    let settings = &target.settings;
    let temp_output = workspace
        .dir()
        .join(TEMP_MERGED_FILENAME)
        .with_extension(context.output.final_path().extension().unwrap_or_default());
    log::info!(
        "media_job session_id={} job_id={} artifact={} encoder={:?}",
        context.session.id(),
        context.identity.job_id.as_deref().unwrap_or("unscoped"),
        crate::diagnostics::artifact_id(&temp_output),
        settings.encoder_type
    );
    let cut_short = crate::diagnostics::stage("encode_mux", &temp_output, || {
        let mut diagnostics = encoding_log_enabled().then(|| EncodingRunDiagnostics {
            timing: super::run_diagnostics::RunTiming::start(),
            opened_encoder: None,
            opened_rate: None,
            opened_channels: None,
            input_facts: Vec::new(),
            encoder_details: None,
        });
        let split_across = context.spare_cores.clone().filter(|cores| {
            !context.is_preview()
                && super::encoder::worth_splitting(settings.encoder_type, total_duration, cores)
        });
        let result = super::encoder::setup_encoder(
            &temp_output,
            settings,
            context.sample_rate,
            target.channels,
            metadata,
            passthrough,
            split_across,
        )
        .and_then(|encoder| {
            encode_mux(
                context,
                encoder,
                files,
                total_duration,
                diagnostics.as_mut(),
            )
        });
        if let Some(diagnostics) = diagnostics {
            append_run_record(|| {
                format_in_process_run(
                    context,
                    settings,
                    total_duration,
                    &temp_output,
                    files,
                    &diagnostics,
                    &result,
                )
            });
        }
        result
    })?;
    if context.is_cancelled() {
        return Err(MediaError::cancelled());
    }
    Ok((temp_output, cut_short))
}

fn encode_mux(
    context: &ProcessingContext,
    mut encoder: EncoderSession,
    files: &[AudioFile],
    total_duration: f64,
    mut diagnostics: Option<&mut EncodingRunDiagnostics>,
) -> Result<Vec<String>> {
    if let Some(diagnostics) = diagnostics.as_deref_mut() {
        diagnostics.opened_encoder = Some(encoder.name().to_owned());
        diagnostics.opened_rate = Some(encoder.rate());
        diagnostics.opened_channels = Some(u32::from(encoder.channel_layout().channels()));
    }
    let result = decode_inputs(
        context,
        &mut encoder,
        files,
        total_duration,
        diagnostics
            .as_deref_mut()
            .map(|value| &mut value.input_facts),
    )
    .and_then(|cut_short| {
        if context.is_cancelled() {
            return Err(MediaError::cancelled());
        }
        encoder.finish().map(|()| cut_short)
    });
    if let Some(diagnostics) = diagnostics {
        diagnostics.encoder_details = Some(encoder.diagnostics());
    }
    result
}

fn decode_inputs(
    context: &ProcessingContext,
    encoder: &mut EncoderSession,
    files: &[AudioFile],
    total_duration: f64,
    mut input_facts: Option<&mut Vec<String>>,
) -> Result<Vec<String>> {
    let emitter = context.new_emitter();
    let mut running_pts: i64 = 0;
    let mut last_emit = std::time::Instant::now();
    let mut eta_estimator = super::eta::EtaEstimator::new();
    let file_count = files.len();
    let mut preview_state_storage = context.is_preview().then(|| {
        let per_file_samples =
            crate::execution::preview_config::per_file_samples(file_count, encoder.rate());
        log::info!(
            "preview: {file_count} file(s) × {per_file_samples} samples at {} Hz",
            encoder.rate()
        );
        PreviewState::new(per_file_samples)
    });

    let mut ctx = FramePipelineCtx {
        context,
        emitter: &emitter,
        total_duration: total_duration.max(0.001),
        total_files: file_count,
        target_sample_rate: encoder.rate(),
        running_pts: &mut running_pts,
        last_emit: &mut last_emit,
        eta: &mut eta_estimator,
        current_file_index: 0,
        current_stream_index: 0,
        current_file_name: String::new(),
        preview_state: preview_state_storage.as_mut(),
    };

    let mut accumulator = SampleAccumulator::new(
        encoder.channel_layout().channels() as usize,
        encoder.samples_per_frame(),
        encoder.rate(),
        encoder.channel_layout(),
        encoder.format(),
    )?;

    let mut cut_short = Vec::new();
    for (index, file) in files.iter().enumerate() {
        ctx.current_file_name = file
            .path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("unknown")
            .to_string();
        let probed = file
            .probed()
            .ok_or_else(|| MediaError::InvalidInput("Every title source must be valid.".into()))?;
        let read = decode_input(
            (&file.path, probed.selected_decoder),
            encoder,
            index,
            &mut ctx,
            &mut accumulator,
            input_facts.as_deref_mut(),
        )?;
        if !context.is_preview() {
            cut_short.extend(read.cut_short_warning(
                &file.path,
                probed.duration,
                index + 1 < file_count,
            ));
        }
    }

    flush_accumulator_tail(encoder, &mut ctx, &mut accumulator)?;
    Ok(cut_short)
}

fn decode_input(
    (input_path, source_decoder): (&Path, super::streams::SourceDecoder),
    encoder: &mut EncoderSession,
    file_index: usize,
    ctx: &mut FramePipelineCtx,
    accumulator: &mut SampleAccumulator,
    input_facts: Option<&mut Vec<String>>,
) -> Result<SourceRead> {
    let input_label = sanitize_path_for_display(input_path);
    if ctx.context.is_cancelled() {
        log::warn!(
            "Processing was cancelled before processing file: {}",
            input_label
        );
        return Err(MediaError::cancelled());
    }

    if let Some(ref mut ps) = ctx.preview_state {
        ps.start_new_file();
        log::info!(
            "Preview: starting file {} '{}' at pts={}",
            file_index + 1,
            input_label,
            *ctx.running_pts
        );
    }

    let super::streams::DecodingInput {
        input: mut ictx,
        mut decoder,
        mut resampler,
        stream_index,
        decode_window,
    } = super::streams::setup_decoder_and_resampler(input_path, encoder, source_decoder)?;
    if let Some(input_facts) = input_facts {
        input_facts.push(format!(
            "file={} codec={} decoder={} rate={} channels={}",
            sanitize_path_for_display(input_path),
            decoder.id().name().to_uppercase(),
            decoder.name(),
            decoder.rate(),
            decoder.channels()
        ));
    }

    ctx.current_file_index = file_index;
    ctx.current_stream_index = stream_index;
    process_input_packets(
        &mut ictx,
        &mut decoder,
        encoder,
        &mut resampler,
        decode_window,
        ctx,
        accumulator,
    )?;
    Ok(SourceRead {
        seconds: decoder.decoded_seconds(),
        length_estimated: ictx.duration_is_estimated(),
    })
}

#[expect(
    clippy::let_underscore_must_use,
    reason = "writing to a String cannot fail"
)]
fn format_in_process_run(
    context: &ProcessingContext,
    settings: &EncoderSettings,
    total_duration: f64,
    temp_output: &Path,
    files: &[AudioFile],
    diagnostics: &EncodingRunDiagnostics,
    result: &Result<Vec<String>>,
) -> String {
    use std::fmt::Write as _;

    let status = match result {
        Ok(_) => "success",
        Err(MediaError::Cancellation(_)) => "cancelled",
        Err(_) => "failed",
    };
    let status_detail = result.as_ref().err().map(ToString::to_string);
    let mut output = String::new();
    write_run_header(
        &mut output,
        "in-process-encoder",
        status,
        status_detail.as_deref(),
    );
    output.push_str("stage=encode_mux\n");
    write_common_run_fields(
        &mut output,
        diagnostics.timing.elapsed(),
        settings,
        context.sample_rate,
        diagnostics.opened_encoder.as_deref(),
        diagnostics.opened_rate,
        diagnostics.opened_channels,
    );
    write_run_identity(&mut output, context, total_duration);
    let _ = writeln!(output, "preview={}", context.is_preview());
    let _ = writeln!(
        output,
        "temp_output={}",
        sanitize_path_for_display(temp_output)
    );
    let _ = writeln!(output, "inputs={}", files.len());
    for (index, file) in files.iter().enumerate() {
        if let Some(fact) = diagnostics.input_facts.get(index) {
            let _ = writeln!(output, "input[{index}] {fact}");
        } else {
            let _ = writeln!(
                output,
                "input[{index}] file={} codec=unknown rate=unknown channels=unknown",
                sanitize_path_for_display(&file.path)
            );
        }
    }
    if let Some(details) = diagnostics.encoder_details.as_deref() {
        output.push_str(details);
    }
    output.push_str("--- end in-process-encoder run ---\n\n");
    output
}

#[cfg(test)]
#[path = "engine_tests.rs"]
mod tests;
