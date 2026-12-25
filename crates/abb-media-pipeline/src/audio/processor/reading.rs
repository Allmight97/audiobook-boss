use std::path::Path;

use abb_ffmpeg::{AudioFrame, CodecId, Input, Packet, Progress, Rational};

use super::decoder::AudioDecoder;
use super::faad_decoder::packet_trim;
use super::streams::{
    best_audio_stream, decoder_choices, derive_codec_label, open_audio_decoder, open_input_context,
    selection_failure, AudioStreamParams, SourceDecoder,
};
use crate::audio::AacDecoder;
use crate::errors::{sanitize_path_for_display, MediaError, Result};

const PROBE_PACKET_LIMIT: usize = 128;
const PROBE_MIN_FRAMES: usize = 8;

pub(in crate::audio) struct AudioReading {
    pub sample_rate: u32,
    pub channels: u32,
    pub bitrate: Option<u32>,
    pub decoder: SourceDecoder,
    pub codec_label: Option<String>,
    pub codec_id: CodecId,
    pub measured_seconds: Option<f64>,
    pub starts_untrimmed: bool,
}

#[derive(Default)]
struct Tally {
    packets: usize,
    frames: usize,
    samples: u64,
    ticks: i64,
    trimmed: u64,
    trims: bool,
    untimed: bool,
    ended: bool,
}

impl Tally {
    fn count_packet(&mut self, packet: &Packet) {
        self.packets += 1;
        self.untimed |= packet.duration() <= 0;
        let (skip, padding, discard) = packet_trim(packet);
        self.trims |= discard || skip > 0 || padding > 0;
        if !discard {
            self.ticks += packet.duration();
            self.trimmed += u64::from(skip) + u64::from(padding);
        }
    }

    fn drain(
        &mut self,
        decoder: &mut AudioDecoder,
        frame: &mut AudioFrame,
    ) -> std::result::Result<(), abb_ffmpeg::Error> {
        loop {
            match decoder.receive_frame(frame) {
                Ok(Progress::Ready) => {
                    self.frames += usize::from(frame.samples() > 0);
                    self.samples += frame.samples() as u64;
                }
                Ok(Progress::NeedsInput | Progress::Finished) => return Ok(()),
                Err(error) => return Err(error),
            }
        }
    }

    fn packet_seconds(&self, time_base: Rational, rate: u32) -> Option<f64> {
        let seconds_per_tick = f64::from(time_base.numerator) / f64::from(time_base.denominator);
        (!self.untimed)
            .then(|| self.ticks as f64 * seconds_per_tick - self.trimmed as f64 / f64::from(rate))
    }
}

fn layer_failure(error: abb_ffmpeg::Error) -> MediaError {
    MediaError::General(error.to_string())
}

fn cannot_measure(error: impl std::fmt::Display) -> MediaError {
    MediaError::InvalidInput(format!(
        "Cannot read the audio to measure its length: {error}"
    ))
}

struct Probe<'a> {
    input: &'a mut Input,
    decoder: &'a mut AudioDecoder,
    stream_index: usize,
    choice: SourceDecoder,
    path: &'a Path,
}

impl Probe<'_> {
    fn next(&mut self, packet: &mut Packet, strict: bool) -> Result<bool> {
        loop {
            let more = if strict {
                self.input.read_packet(packet).map_err(cannot_measure)?
            } else {
                self.input.read_packet_skipping_invalid(packet)
            };
            if !more || packet.stream_index() == self.stream_index {
                return Ok(more);
            }
        }
    }

    fn failure(&self, step: &str, error: impl std::fmt::Display) -> MediaError {
        MediaError::General(format!(
            "Decoder '{}' {step} for '{}': {error}",
            self.choice.id(),
            sanitize_path_for_display(self.path),
        ))
    }

    fn run(&mut self, strict: bool) -> Result<Tally> {
        let mut tally = Tally::default();
        let mut packet = Packet::new().map_err(layer_failure)?;
        let mut frame = AudioFrame::empty().map_err(layer_failure)?;
        while tally.packets < PROBE_PACKET_LIMIT || (strict && tally.frames < PROBE_MIN_FRAMES) {
            if !self.next(&mut packet, strict)? {
                tally.ended = true;
                break;
            }
            tally.count_packet(&packet);
            self.decoder
                .send_packet(&packet)
                .map_err(|error| self.failure("rejected a packet", error))?;
            self.drain(&mut tally, &mut frame)?;
        }
        if tally.ended || tally.frames < PROBE_MIN_FRAMES {
            self.decoder.send_eof().unwrap_or_else(|error| {
                log::debug!("decoder_probe step=send_eof err={error}");
            });
            self.drain(&mut tally, &mut frame)?;
        }
        if tally.frames >= PROBE_MIN_FRAMES || (tally.ended && tally.frames > 0) {
            return Ok(tally);
        }
        Err(self.failure(
            "decoded too little audio",
            format!("{} frames in {} packets", tally.frames, tally.packets),
        ))
    }

    fn drain(&mut self, tally: &mut Tally, frame: &mut AudioFrame) -> Result<()> {
        match tally.drain(self.decoder, frame) {
            Err(error) if error.os_error().is_none() => {
                Err(self.failure("failed receiving frames", error))
            }
            Ok(()) | Err(_) => Ok(()),
        }
    }

    fn measure(&mut self, mut tally: Tally, time_base: Rational, rate: u32) -> Result<Option<f64>> {
        if rate == 0 {
            return Ok(None);
        }
        let counts_samples = i64::from(time_base.denominator) % i64::from(rate) == 0;
        let by_packets = self.decoder.is_ffmpeg() && counts_samples;
        let mut packet = Packet::new().map_err(cannot_measure)?;
        let mut frame = AudioFrame::empty().map_err(cannot_measure)?;
        while !tally.ended && !(by_packets && tally.untimed) {
            if !self.next(&mut packet, true)? {
                tally.ended = true;
                if !by_packets {
                    self.decoder.send_eof()?;
                    tally
                        .drain(self.decoder, &mut frame)
                        .map_err(cannot_measure)?;
                }
                break;
            }
            tally.count_packet(&packet);
            if !by_packets {
                self.decoder.send_packet(&packet)?;
                tally
                    .drain(self.decoder, &mut frame)
                    .map_err(cannot_measure)?;
            }
        }
        let seconds = if by_packets {
            tally.packet_seconds(time_base, rate)
        } else {
            Some(tally.samples as f64 / f64::from(rate))
        };
        Ok(seconds.filter(|seconds| *seconds > 0.0))
    }
}

pub(in crate::audio) fn read_audio(
    input: Input,
    path: &Path,
    aac_decoder: AacDecoder,
    measure: bool,
) -> Result<AudioReading> {
    let params = best_audio_stream(&input, path)?;
    let choices = decoder_choices(&input, &params, aac_decoder)?;
    let mut unread = Some(input);
    let mut first_failure = None;
    for choice in &choices {
        let input = match unread.take() {
            Some(input) => input,
            None => open_input_context(path)?,
        };
        match read_with(input, path, &params, *choice, measure) {
            Ok(reading) => return Ok(reading),
            Err(ReadFailure::Measuring(error)) => return Err(error),
            Err(ReadFailure::Decoder(error)) => {
                log::warn!(
                    "decoder_probe path={} decoder={} status=failed err={error}",
                    sanitize_path_for_display(path),
                    choice.id(),
                );
                first_failure.get_or_insert_with(|| error.to_string());
            }
        }
    }
    Err(selection_failure(
        path,
        &params,
        &choices,
        first_failure.as_deref(),
    ))
}

enum ReadFailure {
    Decoder(MediaError),
    Measuring(MediaError),
}

fn read_with(
    mut input: Input,
    path: &Path,
    params: &AudioStreamParams,
    choice: SourceDecoder,
    measure: bool,
) -> std::result::Result<AudioReading, ReadFailure> {
    let mut decoder =
        open_audio_decoder(&input, params, choice, path).map_err(ReadFailure::Decoder)?;
    let mut reading = AudioReading {
        sample_rate: decoder.rate(),
        channels: u32::from(decoder.channels()),
        bitrate: match decoder.bit_rate() {
            0 => None,
            rate => Some(rate as u32),
        },
        decoder: choice,
        codec_label: derive_codec_label(params, decoder.profile()),
        codec_id: params.codec,
        measured_seconds: None,
        starts_untrimmed: true,
    };
    let mut probe = Probe {
        input: &mut input,
        decoder: &mut decoder,
        stream_index: params.index,
        choice,
        path,
    };
    let tally = probe.run(measure).map_err(ReadFailure::Decoder)?;
    reading.starts_untrimmed = !tally.trims;
    if measure {
        reading.measured_seconds = probe
            .measure(tally, params.time_base, reading.sample_rate)
            .map_err(ReadFailure::Measuring)?;
    }
    Ok(reading)
}

pub fn probe_builtin_audio_decoder(path: &Path) -> Result<()> {
    let input = open_input_context(path)?;
    let params = best_audio_stream(&input, path)?;
    read_with(input, path, &params, SourceDecoder::Default, false)
        .map(|_| ())
        .map_err(|failure| match failure {
            ReadFailure::Decoder(error) | ReadFailure::Measuring(error) => error,
        })
}
