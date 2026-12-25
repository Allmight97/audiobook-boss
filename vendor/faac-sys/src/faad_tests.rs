//! Review probes for the FAAD3 API at FAAC master `9e268a31`, driven by ABB's FAAC
//! output. Each test answers one question an integrator asks of `faad3.h`.

use super::*;
use crate as faac;
use std::{ffi::CStr, mem::size_of, ptr};

const RATE: u32 = 44_100;

struct Encoded {
    asc: Vec<u8>,
    packets: Vec<Vec<u8>>,
    encoder_delay: usize,
}

struct Decoder(*mut faad_decoder);

impl Drop for Decoder {
    fn drop(&mut self) {
        unsafe { faad_decoder_close(&mut self.0) };
    }
}

struct Decoded {
    pcm: Vec<f64>,
    info: faad_stream_info,
    flags: Vec<u32>,
}

/// A non-periodic chirp per channel, so cross-correlation has one peak and a
/// channel swap shows up.
fn source(channels: u32, seconds: f64) -> Vec<f32> {
    let frames = (RATE as f64 * seconds) as usize;
    let mut out = Vec::with_capacity(frames * channels as usize);
    for i in 0..frames {
        let t = i as f64 / RATE as f64;
        for c in 0..channels {
            let (f0, f1) = if c == 0 {
                (150.0, 2500.0)
            } else {
                (2500.0, 300.0)
            };
            let phase = 2.0 * std::f64::consts::PI * (f0 * t + (f1 - f0) * t * t / (2.0 * seconds));
            out.push((phase.sin() * 0.25) as f32);
        }
    }
    out
}

fn encode(profile: faac::faac_object_type, channels: u32, pcm: &[f32]) -> Encoded {
    let mut params = faac::faac_params::default();
    assert_eq!(
        unsafe { faac::faac_params_init(&mut params, size_of::<faac::faac_params>() as u32) },
        faac::FAAC_OK
    );
    params.sample_rate = RATE;
    params.channels = channels;
    params.object_type = profile;
    params.bit_rate = 64_000;
    params.stream_format = faac::FAAC_STREAM_RAW;
    params.input_format = faac::FAAC_INPUT_FLOAT;
    let mut handle = ptr::null_mut();
    assert_eq!(
        unsafe { faac::faac_encoder_open(&params, &mut handle) },
        faac::FAAC_OK
    );
    let mut info = faac::faac_encoder_info {
        struct_size: size_of::<faac::faac_encoder_info>() as u32,
        ..Default::default()
    };
    assert_eq!(
        unsafe { faac::faac_encoder_get_info(handle, &mut info) },
        faac::FAAC_OK
    );
    let (mut asc_ptr, mut asc_len) = (ptr::null(), 0);
    assert_eq!(
        unsafe { faac::faac_encoder_asc(handle, &mut asc_ptr, &mut asc_len) },
        faac::FAAC_OK
    );
    let asc = unsafe { std::slice::from_raw_parts(asc_ptr, asc_len as usize) }.to_vec();

    let chunk = (info.frame_samples * channels) as usize;
    let mut out = vec![0u8; info.max_output_bytes as usize];
    let mut packets = Vec::new();
    let mut push = |input: &[f32], packets: &mut Vec<Vec<u8>>| -> u32 {
        let mut written = 0;
        let data = if input.is_empty() {
            ptr::null()
        } else {
            input.as_ptr().cast()
        };
        assert_eq!(
            unsafe {
                faac::faac_encoder_encode(
                    handle,
                    data,
                    input.len() as u32,
                    out.as_mut_ptr(),
                    info.max_output_bytes,
                    &mut written,
                )
            },
            faac::FAAC_OK
        );
        if written > 0 {
            packets.push(out[..written as usize].to_vec());
        }
        written
    };
    for block in pcm.chunks(chunk) {
        push(block, &mut packets);
    }
    while push(&[], &mut packets) > 0 {}
    assert_eq!(
        unsafe { faac::faac_encoder_close(&mut handle) },
        faac::FAAC_OK
    );
    Encoded {
        asc,
        packets,
        encoder_delay: info.encoder_delay as usize,
    }
}

fn stream_info(dec: *const faad_decoder) -> faad_stream_info {
    let mut info = faad_stream_info {
        struct_size: size_of::<faad_stream_info>() as u32,
        ..Default::default()
    };
    assert_eq!(unsafe { faad_decoder_get_info(dec, &mut info) }, FAAD_OK);
    info
}

/// ABB decodes to float, the only output format it uses.
fn open(asc: &[u8]) -> Decoder {
    let mut cfg = faad_config::default();
    assert_eq!(
        unsafe { faad_config_init(&mut cfg, size_of::<faad_config>() as u32) },
        FAAD_OK
    );
    cfg.stream_format = FAAD_STREAM_RAW;
    cfg.output_format = FAAD_OUTPUT_FLOAT;
    let mut dec = Decoder(ptr::null_mut());
    assert_eq!(
        unsafe { faad_decoder_open(&cfg, asc.as_ptr(), asc.len() as u32, &mut dec.0) },
        FAAD_OK
    );
    dec
}

/// Decodes every packet and returns interleaved float PCM.
fn decode(encoded: &Encoded) -> Decoded {
    let dec = open(&encoded.asc);
    let cap = stream_info(dec.0).max_output_bytes;
    let mut out = vec![0u8; cap as usize];
    let (mut pcm, mut flags) = (Vec::new(), Vec::new());
    for packet in &encoded.packets {
        let (mut consumed, mut written, mut frame_flags) = (0, 0, 0);
        let status = unsafe {
            faad_decode_frame(
                dec.0,
                packet.as_ptr(),
                packet.len() as u32,
                &mut consumed,
                out.as_mut_ptr().cast(),
                cap,
                &mut written,
                &mut frame_flags,
            )
        };
        assert_eq!(status, FAAD_OK, "{}", strerror(status));
        assert_eq!(consumed as usize, packet.len());
        flags.push(frame_flags);
        pcm.extend(
            out[..written as usize]
                .as_chunks::<4>()
                .0
                .iter()
                .map(|b| f32::from_ne_bytes(*b) as f64),
        );
    }
    Decoded {
        pcm,
        info: stream_info(dec.0),
        flags,
    }
}

fn strerror(status: faad_status) -> String {
    unsafe { CStr::from_ptr(faad_strerror(status)) }
        .to_string_lossy()
        .into_owned()
}

fn channel(pcm: &[f64], channels: usize, index: usize) -> Vec<f64> {
    pcm.iter().skip(index).step_by(channels).copied().collect()
}

/// The normalized correlation of the two signals over the same 8,192 samples,
/// one second in.
fn correlation(reference: &[f64], decoded: &[f64]) -> f64 {
    let window = RATE as usize..RATE as usize + 8192;
    let (a, b) = (&reference[window.clone()], &decoded[window]);
    let dot = |x: &[f64], y: &[f64]| x.iter().zip(y).map(|(x, y)| x * y).sum::<f64>();
    dot(a, b) / (dot(a, a) * dot(b, b)).sqrt()
}

#[test]
fn round_trip_keeps_each_stereo_channel_aligned_after_the_reported_delays() {
    let pcm = source(2, 1.5);
    let reference: Vec<f64> = pcm.iter().map(|v| f64::from(*v)).collect();
    for (profile, floor) in [(faac::FAAC_OBJ_LC, 0.98), (faac::FAAC_OBJ_HE_AAC_V1, 0.9)] {
        let encoded = encode(profile, 2, &pcm);
        let decoded = decode(&encoded);
        let trim = encoded.encoder_delay + decoded.info.decoder_delay as usize;
        for c in 0..2 {
            let corr = correlation(
                &channel(&reference, 2, c),
                &channel(&decoded.pcm, 2, c)[trim..],
            );
            assert!(
                corr > floor,
                "profile {profile} channel {c} correlation {corr}"
            );
        }
    }
}

#[test]
fn he_mono_decodes_to_the_stream_channel_count() {
    let pcm = source(1, 1.5);
    let encoded = encode(faac::FAAC_OBJ_HE_AAC_V1, 1, &pcm);
    let decoded = decode(&encoded);
    assert_eq!(decoded.info.channels, 1);
    assert_eq!(decoded.info.channel_mask, 0x4, "mono is FC");
    assert!(decoded.flags.iter().all(|f| f & FAAD_FRAME_PS == 0));
}

#[test]
fn parallel_handles_decode_the_same_pcm_as_sequential_handles() {
    let encoded = encode(faac::FAAC_OBJ_HE_AAC_V1, 2, &source(2, 0.5));
    let expected = decode(&encoded).pcm;
    let start = std::sync::Barrier::new(8);
    std::thread::scope(|scope| {
        let handles: Vec<_> = (0..8)
            .map(|_| {
                scope.spawn(|| {
                    start.wait();
                    decode(&encoded).pcm
                })
            })
            .collect();
        for handle in handles {
            assert_eq!(handle.join().expect("parallel decoder"), expected);
        }
    });
}
