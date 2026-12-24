use super::*;

#[test]
fn frame_plan_uses_aac_quantum_for_variable_frame_encoders() {
    for encoder in [EncoderType::NativeAac, EncoderType::AacAt] {
        assert_eq!(
            samples_per_frame(0, encoder)
                .expect("resolved AAC encoder should have an explicit frame quantum"),
            1024
        );
    }
}
