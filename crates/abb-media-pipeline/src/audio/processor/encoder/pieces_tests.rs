use super::*;
use abb_ffmpeg::{ChannelLayout, SampleFormat};

const RATE: u32 = 8_000;
const FRAME: usize = 1_024;

fn pieces(cores: SpareCores) -> Pieces {
    let recipe = Recipe {
        settings: EncoderSettings {
            bitrate_kbps: 32,
            ..crate::test_cases::support::encoders::native_encoder_settings()
        },
        rate: RATE,
        channels: 1,
        global_header: true,
        frame_samples: FRAME,
    };
    Pieces::new(recipe, cores)
}

fn frame(index: usize, level: f32) -> AudioFrame {
    let mono = ChannelLayout::default_for(1);
    let mut frame =
        AudioFrame::allocate(SampleFormat::F32_PLANAR, mono, RATE, FRAME).expect("frame");
    for (offset, sample) in frame
        .plane_f32_mut(0)
        .expect("plane")
        .iter_mut()
        .enumerate()
    {
        *sample = level * ((index * FRAME + offset) as f32 * 0.3).sin();
    }
    frame.set_pts(Some((index * FRAME) as i64));
    frame
}

fn encoded(cores: SpareCores, frames: usize, silent: usize) -> Vec<Vec<Packet>> {
    let mut pieces = pieces(cores);
    for index in 0..frames {
        let level = if index.abs_diff(silent) < 3 { 0.0 } else { 0.3 };
        pieces.push(frame(index, level)).expect("push");
    }
    pieces.end();
    std::iter::from_fn(|| pieces.next())
        .map(|piece| piece.expect("piece encodes"))
        .collect()
}

#[test]
fn a_title_is_cut_in_its_pause_and_the_parts_line_up_with_or_without_helpers() {
    let earliest = 30 * RATE as usize / FRAME;
    let silent = earliest + 40;
    for cores in [SpareCores::of(0), SpareCores::of(3)] {
        let parts = encoded(cores, earliest * 2, silent);
        assert_eq!(parts.len(), 2);
        assert!(parts[0].len().abs_diff(silent) <= 2, "{}", parts[0].len());
        let starts: Vec<i64> = parts
            .iter()
            .flatten()
            .map(|packet| packet.pts().expect("pts"))
            .collect();
        assert!(starts
            .windows(2)
            .all(|pair| pair[1] - pair[0] == FRAME as i64));
        assert!(starts[0] <= 0);
        assert!(starts[starts.len() - 1] >= (earliest * 2 - 2) as i64 * FRAME as i64);
    }
}

#[test]
fn a_stopped_title_gives_its_borrowed_cores_back() {
    let cores = SpareCores::of(2);
    let mut stopped = pieces(cores.clone());
    let long_enough_for_two = 90 * RATE as usize / FRAME;
    for index in 0..long_enough_for_two {
        stopped.push(frame(index, 0.3)).expect("push");
    }
    drop(stopped);
    let returned = [cores.take(), cores.take()];
    assert!(returned.iter().all(Option::is_some));
}

#[test]
fn only_long_titles_whose_encoder_joins_cleanly_are_split() {
    let spare = SpareCores::of(1);
    assert!(worth_splitting(EncoderType::NativeAac, 600.0, &spare));
    assert!(worth_splitting(EncoderType::AacAt, 600.0, &spare));
    assert!(!worth_splitting(EncoderType::NativeAac, 60.0, &spare));
    assert!(!worth_splitting(EncoderType::Faac, 600.0, &spare));
    assert!(!worth_splitting(EncoderType::Opus, 600.0, &spare));
    let single = SpareCores::of(0);
    assert!(!worth_splitting(EncoderType::NativeAac, 600.0, &single));
}
