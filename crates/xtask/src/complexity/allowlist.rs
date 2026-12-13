use super::Exemption;

pub(super) const EXEMPTIONS: &[Exemption] = &[
    Exemption {
        path: "crates/abb-engine/src/bin/abb_dev.rs",
        function: "parse",
        ceiling: 51,
        reason: "Command-line flag dispatch",
    },
    Exemption {
        path: "crates/abb-engine/src/remote_source/ui.rs",
        function: "begin",
        ceiling: 27,
        reason: "Remote UI intent dispatch",
    },
    Exemption {
        path: "crates/abb-engine/src/session/audio_choice.rs",
        function: "apply",
        ceiling: 25,
        reason: "Audio edit dispatch and refusal checks",
    },
    Exemption {
        path: "crates/abb-engine/src/session/runtime.rs",
        function: "begin_rest",
        ceiling: 51,
        reason: "Session intent dispatch",
    },
    Exemption {
        path: "crates/abb-ffmpeg/src/error.rs",
        function: "describe",
        ceiling: 24,
        reason: "FFmpeg layer error descriptions",
    },
    Exemption {
        path: "crates/abb-media-pipeline/src/audio/processor/encoder/context.rs",
        function: "setup_encoder",
        ceiling: 29,
        reason: "Encoder setup stages propagate FFmpeg errors",
    },
    Exemption {
        path: "crates/abb-media-pipeline/src/metadata/embedded_cover.rs",
        function: "read_id3_cover",
        ceiling: 27,
        reason: "ID3 tag and frame bounds checks",
    },
    Exemption {
        path: "crates/abb-media-pipeline/src/metadata/remux.rs",
        function: "remux_into",
        ceiling: 21,
        reason: "Remux stages and cover failures propagate separately",
    },
    Exemption {
        path: "crates/abb-metadata-core/src/chapters.rs",
        function: "parse_cue",
        ceiling: 34,
        reason: "CUE command parsing",
    },
    Exemption {
        path: "crates/abb-output-artifact-core/src/lib.rs",
        function: "render_custom_template",
        ceiling: 22,
        reason: "Naming template placeholder parsing",
    },
];
