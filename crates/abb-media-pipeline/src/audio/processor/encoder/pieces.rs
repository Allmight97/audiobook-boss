use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;

use abb_ffmpeg::{AudioFrame, Packet, Progress};

use super::context::create_audio_encoder;
use crate::audio::{EncoderSettings, EncoderType};
use crate::errors::{MediaError, Result};
use crate::execution::SpareCores;

const PIECE_SECONDS: usize = 30;
const PAUSE_SEARCH_SECONDS: usize = 10;
const LEAD_FRAMES: usize = 32;
const TRAIL_FRAMES: usize = 4;
const SHORTEST_SPLIT_SECONDS: f64 = 120.0;

pub(in crate::audio::processor) fn worth_splitting(
    encoder: EncoderType,
    seconds: f64,
    cores: &SpareCores,
) -> bool {
    let joins_cleanly = matches!(encoder, EncoderType::NativeAac | EncoderType::AacAt);
    joins_cleanly && seconds >= SHORTEST_SPLIT_SECONDS && cores.can_help()
}

pub(super) struct Recipe {
    pub settings: EncoderSettings,
    pub rate: u32,
    pub channels: i32,
    pub global_header: bool,
    pub frame_samples: usize,
}

struct Heard {
    frame: Arc<AudioFrame>,
    loudness: f64,
}

struct Piece {
    frames: Vec<Arc<AudioFrame>>,
    lead: usize,
    keep: Option<usize>,
}

enum Encoding {
    Running(JoinHandle<Result<Vec<Packet>>>),
    Done(Result<Vec<Packet>>),
}

pub(super) struct Pieces {
    recipe: Arc<Recipe>,
    cores: SpareCores,
    stop: Arc<AtomicBool>,
    heard: VecDeque<Heard>,
    lead: usize,
    encoding: VecDeque<Encoding>,
    started: usize,
    helped: usize,
}

impl Pieces {
    pub(super) fn new(recipe: Recipe, cores: SpareCores) -> Self {
        Self {
            recipe: Arc::new(recipe),
            cores,
            stop: Arc::new(AtomicBool::new(false)),
            heard: VecDeque::new(),
            lead: 0,
            encoding: VecDeque::new(),
            started: 0,
            helped: 0,
        }
    }

    pub(super) fn describe(&self) -> String {
        format!(
            "pieces={} pieces_on_spare_cores={}",
            self.started, self.helped
        )
    }

    pub(super) fn push(&mut self, frame: AudioFrame) -> Result<()> {
        self.heard.push_back(Heard {
            loudness: loudness(&frame)?,
            frame: Arc::new(frame),
        });
        let earliest = self.frames_in(PIECE_SECONDS);
        let latest = earliest + self.frames_in(PAUSE_SEARCH_SECONDS);
        if self.heard.len() < self.lead + latest + TRAIL_FRAMES {
            return Ok(());
        }
        let cut = self.quietest(self.lead + earliest, self.lead + latest);
        let piece = Piece {
            frames: self.frames(cut + TRAIL_FRAMES),
            lead: self.lead,
            keep: Some(cut - self.lead),
        };
        self.start(piece);
        self.heard.drain(..cut - LEAD_FRAMES);
        self.lead = LEAD_FRAMES;
        Ok(())
    }

    pub(super) fn end(&mut self) {
        let piece = Piece {
            frames: self.frames(self.heard.len()),
            lead: self.lead,
            keep: None,
        };
        self.heard.clear();
        self.start(piece);
    }

    pub(super) fn next_finished(&mut self) -> Option<Result<Vec<Packet>>> {
        match self.encoding.front()? {
            Encoding::Running(helper) if !helper.is_finished() => None,
            Encoding::Running(_) | Encoding::Done(_) => self.next(),
        }
    }

    pub(super) fn next(&mut self) -> Option<Result<Vec<Packet>>> {
        Some(match self.encoding.pop_front()? {
            Encoding::Done(packets) => packets,
            Encoding::Running(helper) => helper.join().unwrap_or_else(|_| {
                Err(MediaError::General(
                    "Encoding one part of the title stopped unexpectedly.".into(),
                ))
            }),
        })
    }

    fn frames_in(&self, seconds: usize) -> usize {
        seconds * self.recipe.rate as usize / self.recipe.frame_samples
    }

    fn frames(&self, count: usize) -> Vec<Arc<AudioFrame>> {
        let heard = self.heard.iter().take(count);
        heard.map(|heard| Arc::clone(&heard.frame)).collect()
    }

    fn quietest(&self, from: usize, to: usize) -> usize {
        let around = |cut: usize| -> f64 {
            let near = self.heard.range(cut - 2..cut + 2);
            near.map(|heard| heard.loudness).sum()
        };
        (from..to)
            .min_by(|a, b| around(*a).total_cmp(&around(*b)))
            .unwrap_or(from)
    }

    #[expect(
        clippy::disallowed_methods,
        reason = "joined by Pieces::next or by dropping Pieces"
    )]
    fn start(&mut self, piece: Piece) {
        self.started += 1;
        if let Some(keep) = piece.keep {
            log::debug!("encoder_piece number={} frames={keep}", self.started);
        }
        let encoding = match self.cores.take() {
            Some(core) => {
                self.helped += 1;
                let (recipe, stop) = (Arc::clone(&self.recipe), Arc::clone(&self.stop));
                Encoding::Running(std::thread::spawn(move || {
                    let _core = core;
                    encode(&recipe, &piece, &stop)
                }))
            }
            None => Encoding::Done(encode(&self.recipe, &piece, &self.stop)),
        };
        self.encoding.push_back(encoding);
    }
}

impl Drop for Pieces {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        while let Some(left) = self.next() {
            drop(left);
        }
    }
}

fn encode(recipe: &Recipe, piece: &Piece, stop: &AtomicBool) -> Result<Vec<Packet>> {
    let failure = |error| MediaError::General(format!("Encoder failed: {error}"));
    let mut encoder = create_audio_encoder(
        &recipe.settings,
        recipe.rate,
        recipe.channels,
        recipe.global_header,
    )?;
    let mut packets = Vec::with_capacity(piece.frames.len() + LEAD_FRAMES);
    for frame in &piece.frames {
        if stop.load(Ordering::Relaxed) {
            return Err(MediaError::cancelled());
        }
        encoder.send_frame(frame).map_err(failure)?;
        receive(&mut encoder, &mut packets).map_err(failure)?;
    }
    encoder.send_end().map_err(failure)?;
    receive(&mut encoder, &mut packets).map_err(failure)?;
    packets.drain(..piece.lead.min(packets.len()));
    if let Some(keep) = piece.keep {
        packets.truncate(keep);
    }
    Ok(packets)
}

fn receive(
    encoder: &mut abb_ffmpeg::AudioEncoder,
    packets: &mut Vec<Packet>,
) -> abb_ffmpeg::Result<()> {
    loop {
        let mut packet = Packet::new()?;
        match encoder.receive_packet(&mut packet)? {
            Progress::Ready => packets.push(packet),
            Progress::NeedsInput | Progress::Finished => return Ok(()),
        }
    }
}

fn loudness(frame: &AudioFrame) -> Result<f64> {
    let failure = |error| MediaError::General(format!("Cannot read encoder input: {error}"));
    let square = |sample: f64| sample * sample;
    let sum: f64 = if frame.format().is_planar() {
        let mut sum = 0.0;
        for plane in 0..frame.planes() {
            let samples = frame.plane_f32(plane).map_err(failure)?;
            sum += samples
                .iter()
                .map(|sample| square(f64::from(*sample)))
                .sum::<f64>();
        }
        sum
    } else {
        let bytes = frame.packed_bytes().map_err(failure)?;
        let samples = bytes.as_chunks::<2>().0.iter();
        samples
            .map(|sample| square(f64::from(i16::from_ne_bytes(*sample)) / 32_768.0))
            .sum()
    };
    Ok(sum)
}

#[cfg(test)]
#[path = "pieces_tests.rs"]
mod tests;
