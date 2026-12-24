use std::path::{Path, PathBuf};

use abb_ffmpeg::{
    log_level, set_log_level, CodecId, Input, LogLevel, Medium, Packet, SecretOptions,
};
use tempfile::TempDir;

const RATE: u32 = 44_100;

fn write_wav(dir: &Path) -> PathBuf {
    let samples: Vec<u8> = (0..RATE)
        .flat_map(|n| (((n % 100) as i16 - 50) * 300).to_le_bytes())
        .collect();
    let mut bytes = Vec::new();
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&(36 + samples.len() as u32).to_le_bytes());
    bytes.extend_from_slice(b"WAVEfmt ");
    bytes.extend_from_slice(&16_u32.to_le_bytes());
    bytes.extend_from_slice(&1_u16.to_le_bytes());
    bytes.extend_from_slice(&1_u16.to_le_bytes());
    bytes.extend_from_slice(&RATE.to_le_bytes());
    bytes.extend_from_slice(&(RATE * 2).to_le_bytes());
    bytes.extend_from_slice(&2_u16.to_le_bytes());
    bytes.extend_from_slice(&16_u16.to_le_bytes());
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&(samples.len() as u32).to_le_bytes());
    bytes.extend_from_slice(&samples);
    let path = dir.join("tone.wav");
    std::fs::write(&path, bytes).expect("write wav");
    path
}

fn open(path: &Path) -> Input {
    Input::open(path, &SecretOptions::default())
        .expect("open")
        .input
}

#[test]
fn a_wav_reports_its_container_stream_and_measured_length() {
    let dir = TempDir::new().expect("dir");
    let input = open(&write_wav(dir.path()));
    let index = input.best_audio_stream().expect("audio stream");
    let stream = input.streams().remove(index);

    assert_eq!(input.format_name(), "wav");
    assert_eq!(input.duration_micros(), Some(1_000_000));
    assert!(!input.duration_is_estimated());
    assert!(input.chapters().is_empty());
    assert_eq!(stream.medium, Medium::Audio);
    assert_eq!(stream.codec, CodecId::PCM_S16LE);
    assert_eq!((stream.sample_rate, stream.channels), (44_100, 1));
    assert_eq!(stream.duration, Some(i64::from(RATE)));
    assert_eq!(input.attached_picture(index), None);
    assert_eq!(input.stream_extradata(index), None);
    assert_eq!(input.attached_picture(index + 1), None);
}

#[test]
fn a_packet_knows_where_it_came_from_until_that_is_cleared() {
    let dir = TempDir::new().expect("dir");
    let mut input = open(&write_wav(dir.path()));
    let mut packet = Packet::new().expect("packet");

    assert!(input.read_packet(&mut packet).expect("read"));

    assert_eq!(packet.position(), Some(44));
    assert_eq!(packet.dts(), Some(0));
    assert!(!packet.is_discard());
    assert!(!packet.data().is_empty());
    packet.clear_position();
    assert_eq!(packet.position(), None);
}

#[test]
fn the_log_level_reads_back_as_it_was_set() {
    set_log_level(LogLevel::Info);
    assert_eq!(log_level(), Some(LogLevel::Info));

    set_log_level(LogLevel::Warning);
    assert_eq!(log_level(), Some(LogLevel::Warning));
}
