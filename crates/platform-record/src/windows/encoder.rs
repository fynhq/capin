use std::path::Path;

use core_record::{
    FRAME_RATE, PREFERRED_VIDEO_CODECS, VIDEO_QUALITY, VideoCodec, bgra_to_nv12, nv12_len,
    peak_bitrate, video_bitrate,
};
use windows::Win32::Media::MediaFoundation::{
    CODECAPI_AVEncCommonMaxBitRate, CODECAPI_AVEncCommonQuality,
    CODECAPI_AVEncCommonRateControlMode, IMFAttributes, IMFMediaType, IMFSinkWriter,
    MF_MT_AVG_BITRATE, MF_MT_FRAME_RATE, MF_MT_FRAME_SIZE, MF_MT_INTERLACE_MODE, MF_MT_MAJOR_TYPE,
    MF_MT_PIXEL_ASPECT_RATIO, MF_MT_SUBTYPE, MF_MT_TRANSFER_FUNCTION, MF_MT_VIDEO_NOMINAL_RANGE,
    MF_MT_VIDEO_PRIMARIES, MF_MT_YUV_MATRIX, MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, MF_VERSION,
    MFCreateAttributes, MFCreateMediaType, MFCreateMemoryBuffer, MFCreateSample,
    MFCreateSinkWriterFromURL, MFMediaType_Video, MFNominalRange_16_235, MFSTARTUP_FULL, MFStartup,
    MFVideoFormat_H264, MFVideoFormat_HEVC, MFVideoFormat_NV12, MFVideoInterlace_Progressive,
    MFVideoPrimaries_BT709, MFVideoTransFunc_709, MFVideoTransferMatrix_BT709,
    eAVEncCommonRateControlMode_Quality,
};
use windows::core::{GUID, HSTRING};

pub(super) struct Encoder {
    writer: SendWriter,
    stream: u32,
    width: u32,
    height: u32,
    nv12: Vec<u8>,
    frame_ticks: i64,
}

struct SendWriter(IMFSinkWriter);

// SAFETY: Media Foundation sink writers are free-threaded; the encoder only runs on the capture thread.
unsafe impl Send for SendWriter {}

pub(super) fn create(
    width: u32,
    height: u32,
    output: &Path,
) -> Result<(Encoder, VideoCodec, bool), String> {
    ensure_media_foundation()?;
    let mut last_error = String::new();
    for codec in PREFERRED_VIDEO_CODECS {
        for quality in [true, false] {
            match open(width, height, output, codec, quality) {
                Ok((encoder, quality_active)) => return Ok((encoder, codec, quality_active)),
                Err(error) => last_error = format!("{codec}: {error}"),
            }
            let _ = std::fs::remove_file(output);
        }
    }
    Err(last_error)
}

impl Encoder {
    pub(super) fn send(&mut self, frame: &[u8], pts: i64) -> Result<(), String> {
        if !bgra_to_nv12(frame, self.width, self.height, true, &mut self.nv12) {
            return Err("the video frame does not match the recording size".to_owned());
        }
        let length = self.nv12.len() as u32;
        let buffer = unsafe { MFCreateMemoryBuffer(length) }.map_err(stringify)?;
        let mut destination = std::ptr::null_mut();
        unsafe {
            buffer
                .Lock(&mut destination, None, None)
                .map_err(stringify)?;
            std::ptr::copy_nonoverlapping(self.nv12.as_ptr(), destination, length as usize);
            buffer.Unlock().map_err(stringify)?;
            buffer.SetCurrentLength(length).map_err(stringify)?;
        }
        let sample = unsafe { MFCreateSample() }.map_err(stringify)?;
        unsafe {
            sample.AddBuffer(&buffer).map_err(stringify)?;
            sample.SetSampleTime(pts).map_err(stringify)?;
            sample
                .SetSampleDuration(self.frame_ticks)
                .map_err(stringify)?;
            self.writer
                .0
                .WriteSample(self.stream, &sample)
                .map_err(stringify)?;
        }
        Ok(())
    }

    pub(super) fn finish(self) -> Result<(), String> {
        unsafe { self.writer.0.Finalize() }.map_err(stringify)
    }
}

fn open(
    width: u32,
    height: u32,
    output: &Path,
    codec: VideoCodec,
    quality: bool,
) -> Result<(Encoder, bool), String> {
    let _ = std::fs::remove_file(output);
    let attributes = create_attributes(1)?;
    unsafe {
        attributes
            .SetUINT32(&MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, 1)
            .map_err(stringify)?;
    }
    let path = HSTRING::from(output.as_os_str().to_string_lossy().as_ref());
    let writer =
        unsafe { MFCreateSinkWriterFromURL(&path, None, &attributes) }.map_err(stringify)?;

    let subtype = match codec {
        VideoCodec::Hevc => MFVideoFormat_HEVC,
        VideoCodec::H264 => MFVideoFormat_H264,
    };
    let output_type = video_type(width, height, &subtype, Some(video_bitrate(width, height)))?;
    let stream = unsafe { writer.AddStream(&output_type) }.map_err(stringify)?;
    let input_type = video_type(width, height, &MFVideoFormat_NV12, None)?;

    let parameters = if quality {
        Some(encoder_parameters(width, height)?)
    } else {
        None
    };
    let result = match &parameters {
        Some(parameters) => unsafe { writer.SetInputMediaType(stream, &input_type, parameters) },
        None => unsafe { writer.SetInputMediaType(stream, &input_type, None) },
    };
    let mut quality_active = quality;
    if let Err(error) = result {
        if parameters.is_none() {
            return Err(error.to_string());
        }
        unsafe { writer.SetInputMediaType(stream, &input_type, None) }.map_err(stringify)?;
        quality_active = false;
    }

    unsafe { writer.BeginWriting() }.map_err(stringify)?;
    Ok((
        Encoder {
            writer: SendWriter(writer),
            stream,
            width,
            height,
            nv12: vec![0; nv12_len(width, height)],
            frame_ticks: 10_000_000 / i64::from(FRAME_RATE),
        },
        quality_active,
    ))
}

fn video_type(
    width: u32,
    height: u32,
    subtype: &GUID,
    bitrate: Option<u32>,
) -> Result<IMFMediaType, String> {
    let media_type = unsafe { MFCreateMediaType() }.map_err(stringify)?;
    unsafe {
        media_type
            .SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)
            .map_err(stringify)?;
        media_type
            .SetGUID(&MF_MT_SUBTYPE, subtype)
            .map_err(stringify)?;
        media_type
            .SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)
            .map_err(stringify)?;
        media_type
            .SetUINT64(&MF_MT_FRAME_SIZE, pack(width, height))
            .map_err(stringify)?;
        media_type
            .SetUINT64(&MF_MT_FRAME_RATE, pack(FRAME_RATE, 1))
            .map_err(stringify)?;
        media_type
            .SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pack(1, 1))
            .map_err(stringify)?;
        media_type
            .SetUINT32(&MF_MT_YUV_MATRIX, MFVideoTransferMatrix_BT709.0 as u32)
            .map_err(stringify)?;
        media_type
            .SetUINT32(&MF_MT_VIDEO_PRIMARIES, MFVideoPrimaries_BT709.0 as u32)
            .map_err(stringify)?;
        media_type
            .SetUINT32(&MF_MT_TRANSFER_FUNCTION, MFVideoTransFunc_709.0 as u32)
            .map_err(stringify)?;
        media_type
            .SetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE, MFNominalRange_16_235.0 as u32)
            .map_err(stringify)?;
        if let Some(bitrate) = bitrate {
            media_type
                .SetUINT32(&MF_MT_AVG_BITRATE, bitrate)
                .map_err(stringify)?;
        }
    }
    Ok(media_type)
}

fn encoder_parameters(width: u32, height: u32) -> Result<IMFAttributes, String> {
    let attributes = create_attributes(3)?;
    unsafe {
        attributes
            .SetUINT32(
                &CODECAPI_AVEncCommonRateControlMode,
                eAVEncCommonRateControlMode_Quality.0 as u32,
            )
            .map_err(stringify)?;
        attributes
            .SetUINT32(&CODECAPI_AVEncCommonQuality, VIDEO_QUALITY)
            .map_err(stringify)?;
        attributes
            .SetUINT32(&CODECAPI_AVEncCommonMaxBitRate, peak_bitrate(width, height))
            .map_err(stringify)?;
    }
    Ok(attributes)
}

fn create_attributes(capacity: u32) -> Result<IMFAttributes, String> {
    let mut attributes = None;
    unsafe { MFCreateAttributes(&mut attributes, capacity) }.map_err(stringify)?;
    attributes.ok_or_else(|| "failed to allocate media foundation attributes".to_owned())
}

fn ensure_media_foundation() -> Result<(), String> {
    static STARTED: std::sync::OnceLock<Result<(), String>> = std::sync::OnceLock::new();
    STARTED
        .get_or_init(|| unsafe { MFStartup(MF_VERSION, MFSTARTUP_FULL) }.map_err(stringify))
        .clone()
}

fn pack(high: u32, low: u32) -> u64 {
    (u64::from(high) << 32) | u64::from(low)
}

fn stringify(error: windows::core::Error) -> String {
    error.to_string()
}
