use std::ffi::c_int;
use std::ptr::NonNull;
use std::slice;

use ffmpeg_sys_next as sys;

use crate::error::{Error, Result, Step};

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct SampleFormat(c_int);

impl std::fmt::Debug for SampleFormat {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        use sys::AVSampleFormat as F;
        let name = match self.to_sys(Step::AllocateFrame) {
            Ok(F::AV_SAMPLE_FMT_U8) => "U8(Packed)",
            Ok(F::AV_SAMPLE_FMT_S16) => "I16(Packed)",
            Ok(F::AV_SAMPLE_FMT_S32) => "I32(Packed)",
            Ok(F::AV_SAMPLE_FMT_S64) => "I64(Packed)",
            Ok(F::AV_SAMPLE_FMT_FLT) => "F32(Packed)",
            Ok(F::AV_SAMPLE_FMT_DBL) => "F64(Packed)",
            Ok(F::AV_SAMPLE_FMT_U8P) => "U8(Planar)",
            Ok(F::AV_SAMPLE_FMT_S16P) => "I16(Planar)",
            Ok(F::AV_SAMPLE_FMT_S32P) => "I32(Planar)",
            Ok(F::AV_SAMPLE_FMT_S64P) => "I64(Planar)",
            Ok(F::AV_SAMPLE_FMT_FLTP) => "F32(Planar)",
            Ok(F::AV_SAMPLE_FMT_DBLP) => "F64(Planar)",
            _ => return write!(f, "sample format {}", self.0),
        };
        f.write_str(name)
    }
}

impl SampleFormat {
    pub const S16: Self = Self(sys::AVSampleFormat::AV_SAMPLE_FMT_S16 as c_int);
    pub const F32: Self = Self(sys::AVSampleFormat::AV_SAMPLE_FMT_FLT as c_int);
    pub const F32_PLANAR: Self = Self(sys::AVSampleFormat::AV_SAMPLE_FMT_FLTP as c_int);

    pub(crate) fn from_raw(value: c_int) -> Self {
        Self(value)
    }

    pub(crate) fn raw(self) -> c_int {
        self.0
    }

    pub(crate) fn to_sys(self, step: Step) -> Result<sys::AVSampleFormat> {
        use sys::AVSampleFormat as F;
        [
            F::AV_SAMPLE_FMT_U8,
            F::AV_SAMPLE_FMT_S16,
            F::AV_SAMPLE_FMT_S32,
            F::AV_SAMPLE_FMT_FLT,
            F::AV_SAMPLE_FMT_DBL,
            F::AV_SAMPLE_FMT_U8P,
            F::AV_SAMPLE_FMT_S16P,
            F::AV_SAMPLE_FMT_S32P,
            F::AV_SAMPLE_FMT_FLTP,
            F::AV_SAMPLE_FMT_DBLP,
            F::AV_SAMPLE_FMT_S64,
            F::AV_SAMPLE_FMT_S64P,
        ]
        .into_iter()
        .find(|format| *format as c_int == self.0)
        .ok_or(Error::UnsupportedSampleFormat { step })
    }

    pub fn bytes(self) -> usize {
        use sys::AVSampleFormat as F;
        match self.to_sys(Step::AllocateFrame) {
            Ok(F::AV_SAMPLE_FMT_U8 | F::AV_SAMPLE_FMT_U8P) => 1,
            Ok(F::AV_SAMPLE_FMT_S16 | F::AV_SAMPLE_FMT_S16P) => 2,
            Ok(
                F::AV_SAMPLE_FMT_S32
                | F::AV_SAMPLE_FMT_S32P
                | F::AV_SAMPLE_FMT_FLT
                | F::AV_SAMPLE_FMT_FLTP,
            ) => 4,
            Ok(
                F::AV_SAMPLE_FMT_DBL
                | F::AV_SAMPLE_FMT_DBLP
                | F::AV_SAMPLE_FMT_S64
                | F::AV_SAMPLE_FMT_S64P,
            ) => 8,
            _ => 0,
        }
    }

    pub fn is_planar(self) -> bool {
        use sys::AVSampleFormat as F;
        matches!(
            self.to_sys(Step::AllocateFrame),
            Ok(F::AV_SAMPLE_FMT_U8P
                | F::AV_SAMPLE_FMT_S16P
                | F::AV_SAMPLE_FMT_S32P
                | F::AV_SAMPLE_FMT_FLTP
                | F::AV_SAMPLE_FMT_DBLP
                | F::AV_SAMPLE_FMT_S64P)
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChannelLayout {
    Native { channels: u16, mask: u64 },
    Unspecified { channels: u16 },
}

impl ChannelLayout {
    pub fn default_for(channels: u16) -> Self {
        let mut layout = empty_layout();
        // SAFETY: `layout` is a blank layout FFmpeg fills without allocating.
        unsafe { sys::av_channel_layout_default(&mut layout, c_int::from(channels)) };
        Self::from_sys(&layout).unwrap_or(Self::Unspecified { channels })
    }

    pub fn from_mask(mask: u64) -> Option<Self> {
        let mut layout = empty_layout();
        // SAFETY: `layout` is a blank layout FFmpeg fills without allocating.
        let code = unsafe { sys::av_channel_layout_from_mask(&mut layout, mask) };
        if code < 0 {
            return None;
        }
        Self::from_sys(&layout).filter(|layout| !layout.is_unspecified())
    }

    pub fn channels(self) -> u16 {
        match self {
            Self::Native { channels, .. } | Self::Unspecified { channels } => channels,
        }
    }

    pub fn is_unspecified(self) -> bool {
        matches!(self, Self::Unspecified { .. })
    }

    pub(crate) fn from_sys(layout: &sys::AVChannelLayout) -> Option<Self> {
        let channels = u16::try_from(layout.nb_channels).ok()?;
        // SAFETY: `order` is a C int enum; reading as c_int tolerates values this
        // build does not name, and `u.mask` is a plain u64 valid for any bits.
        let order = unsafe { std::ptr::from_ref(&layout.order).cast::<c_int>().read() };
        if order == sys::AVChannelOrder::AV_CHANNEL_ORDER_NATIVE as c_int {
            Some(Self::Native {
                channels,
                // SAFETY: native-order layouts store their speaker mask in `u.mask`.
                mask: unsafe { layout.u.mask },
            })
        } else if order == sys::AVChannelOrder::AV_CHANNEL_ORDER_UNSPEC as c_int {
            Some(Self::Unspecified { channels })
        } else {
            None
        }
    }

    pub(crate) fn to_sys(self) -> sys::AVChannelLayout {
        let mut layout = empty_layout();
        match self {
            Self::Native { channels, mask } => {
                layout.order = sys::AVChannelOrder::AV_CHANNEL_ORDER_NATIVE;
                layout.nb_channels = c_int::from(channels);
                layout.u.mask = mask;
            }
            Self::Unspecified { channels } => {
                layout.nb_channels = c_int::from(channels);
            }
        }
        layout
    }
}

fn empty_layout() -> sys::AVChannelLayout {
    sys::AVChannelLayout {
        order: sys::AVChannelOrder::AV_CHANNEL_ORDER_UNSPEC,
        nb_channels: 0,
        u: sys::AVChannelLayout__bindgen_ty_1 { mask: 0 },
        opaque: std::ptr::null_mut(),
    }
}

pub struct AudioFrame(NonNull<sys::AVFrame>);

// SAFETY: a frame owns its allocation and its sample buffers are atomically
// reference counted, so any thread may use or free it.
unsafe impl Send for AudioFrame {}
// SAFETY: every `&self` method only reads, and FFmpeg takes a shared frame as
// const and adds an atomic reference.
unsafe impl Sync for AudioFrame {}

impl AudioFrame {
    pub fn empty() -> Result<Self> {
        // SAFETY: av_frame_alloc returns a blank frame or null.
        NonNull::new(unsafe { sys::av_frame_alloc() })
            .map(Self)
            .ok_or(Error::OutOfMemory {
                step: Step::AllocateFrame,
            })
    }

    pub fn allocate(
        format: SampleFormat,
        layout: ChannelLayout,
        rate: u32,
        samples: usize,
    ) -> Result<Self> {
        let step = Step::AllocateFrame;
        let frame = Self::empty()?;
        let raw = frame.0.as_ptr();
        // SAFETY: `raw` is a blank frame this function owns; its layout holds
        // no allocation, so plain assignment cannot leak.
        let code = unsafe {
            (*raw).format = format.raw();
            (*raw).ch_layout = layout.to_sys();
            (*raw).sample_rate = c_int::try_from(rate).map_err(|_| Error::OutOfRange { step })?;
            (*raw).nb_samples = c_int::try_from(samples).map_err(|_| Error::OutOfRange { step })?;
            sys::av_frame_get_buffer(raw, 0)
        };
        Error::check(step, code)?;
        Ok(frame)
    }

    fn raw(&self) -> &sys::AVFrame {
        // SAFETY: `self` owns a live frame.
        unsafe { self.0.as_ref() }
    }

    pub fn samples(&self) -> usize {
        usize::try_from(self.raw().nb_samples).unwrap_or(0)
    }

    pub fn format(&self) -> SampleFormat {
        SampleFormat::from_raw(self.raw().format)
    }

    pub fn layout(&self) -> Option<ChannelLayout> {
        ChannelLayout::from_sys(&self.raw().ch_layout)
    }

    pub fn rate(&self) -> u32 {
        u32::try_from(self.raw().sample_rate).unwrap_or(0)
    }

    pub fn channels(&self) -> u16 {
        u16::try_from(self.raw().ch_layout.nb_channels).unwrap_or(0)
    }

    pub fn pts(&self) -> Option<i64> {
        let pts = self.raw().pts;
        (pts != sys::AV_NOPTS_VALUE).then_some(pts)
    }

    pub fn set_pts(&mut self, pts: Option<i64>) {
        // SAFETY: `self` owns a live frame.
        unsafe { self.0.as_mut() }.pts = pts.unwrap_or(sys::AV_NOPTS_VALUE);
    }

    pub fn planes(&self) -> usize {
        let raw = self.raw();
        if raw.extended_data.is_null() || raw.linesize[0] == 0 {
            return 0;
        }
        if self.format().is_planar() {
            usize::try_from(raw.ch_layout.nb_channels).unwrap_or(0)
        } else {
            1
        }
    }

    fn plane_bytes(&self) -> usize {
        let per_sample = self.format().bytes();
        let channels = if self.format().is_planar() {
            1
        } else {
            usize::try_from(self.raw().ch_layout.nb_channels).unwrap_or(0)
        };
        self.samples() * per_sample * channels
    }

    pub fn plane_f32(&self, index: usize) -> Result<&[f32]> {
        let ptr = self.plane_ptr_for(index, SampleFormat::F32_PLANAR)?;
        // SAFETY: FFmpeg aligns and sizes each planar f32 buffer for `samples()` values.
        Ok(unsafe { slice::from_raw_parts(ptr.cast(), self.samples()) })
    }

    pub fn plane_f32_mut(&mut self, index: usize) -> Result<&mut [f32]> {
        let ptr = self.plane_ptr_for(index, SampleFormat::F32_PLANAR)?;
        let samples = self.samples();
        // SAFETY: as in `plane_f32`; `&mut self` makes the borrow exclusive.
        Ok(unsafe { slice::from_raw_parts_mut(ptr.cast(), samples) })
    }

    pub fn packed_f32(&self) -> Result<&[f32]> {
        let ptr = self.plane_ptr_for(0, SampleFormat::F32)?;
        let len = self.samples() * usize::from(self.channels());
        // SAFETY: FFmpeg aligns and sizes packed f32 buffers for `samples() * channels()` values.
        Ok(unsafe { slice::from_raw_parts(ptr.cast(), len) })
    }

    pub fn packed_f32_mut(&mut self) -> Result<&mut [f32]> {
        let ptr = self.plane_ptr_for(0, SampleFormat::F32)?;
        let len = self.samples() * usize::from(self.channels());
        // SAFETY: as in `packed_f32`; `&mut self` makes the borrow exclusive.
        Ok(unsafe { slice::from_raw_parts_mut(ptr.cast(), len) })
    }

    pub fn packed_bytes(&self) -> Result<&[u8]> {
        if self.planes() != 1 || self.format().is_planar() {
            return Err(Error::WrongFrameShape);
        }
        let ptr = self.plane_ptr(0)?;
        // SAFETY: a packed frame's first plane holds every channel's samples.
        Ok(unsafe { slice::from_raw_parts(ptr, self.plane_bytes()) })
    }

    pub fn packed_bytes_mut(&mut self) -> Result<&mut [u8]> {
        if self.planes() != 1 || self.format().is_planar() {
            return Err(Error::WrongFrameShape);
        }
        let ptr = self.plane_ptr(0)?;
        let length = self.plane_bytes();
        // SAFETY: as in `packed_bytes`; `&mut self` makes the borrow exclusive.
        Ok(unsafe { slice::from_raw_parts_mut(ptr, length) })
    }

    fn plane_ptr_for(&self, index: usize, format: SampleFormat) -> Result<*mut u8> {
        if self.format() != format {
            return Err(Error::WrongFrameShape);
        }
        self.plane_ptr(index)
    }

    fn plane_ptr(&self, index: usize) -> Result<*mut u8> {
        if index >= self.planes() {
            return Err(Error::WrongFrameShape);
        }
        // SAFETY: `index < planes()` implies `extended_data` has at least `index + 1` entries.
        Ok(unsafe { *self.raw().extended_data.add(index) })
    }

    pub(crate) fn as_ptr(&self) -> *const sys::AVFrame {
        self.0.as_ptr()
    }

    pub(crate) fn as_mut_ptr(&mut self) -> *mut sys::AVFrame {
        self.0.as_ptr()
    }
}

impl Drop for AudioFrame {
    fn drop(&mut self) {
        let mut frame = self.0.as_ptr();
        // SAFETY: `self` owns the frame and nothing uses it after this.
        unsafe { sys::av_frame_free(&mut frame) };
    }
}
