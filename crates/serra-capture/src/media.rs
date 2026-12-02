//! Platform-neutral replay-buffer media: an encoded-packet ring buffer, H.264 Annex B to AVCC
//! conversion, and an MP4 muxer. The Windows backend feeds this with hardware-encoded H.264 and
//! AAC packets; everything here is unit-tested on any OS.

use anyhow::{anyhow, Context, Result};
use std::collections::VecDeque;
use std::fs::File;
use std::io::{BufWriter, Seek, Write};
use std::path::Path;

/// 100-nanosecond ticks per second (the unit of Windows QPC-relative timestamps).
pub const TICKS_PER_SEC: i64 = 10_000_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StreamKind {
    Video,
    Audio,
}

/// One compressed access unit. `pts` and `duration` are in 100 ns ticks on a clock shared by
/// both streams (QPC on Windows).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EncodedPacket {
    pub kind: StreamKind,
    pub pts: i64,
    pub duration: i64,
    pub keyframe: bool,
    /// Video: H.264 Annex B access unit. Audio: one raw AAC frame (no ADTS header).
    pub data: Vec<u8>,
}

/// Rolling buffer of encoded packets, bounded by time and by bytes. Video is only ever trimmed
/// at keyframes, so the oldest retained video packet is always decodable.
#[derive(Debug)]
pub struct PacketRing {
    max_ticks: i64,
    max_bytes: usize,
    video: VecDeque<EncodedPacket>,
    audio: VecDeque<EncodedPacket>,
    bytes: usize,
}

impl PacketRing {
    pub fn new(length_secs: u32, max_bytes: usize) -> Self {
        Self {
            max_ticks: i64::from(length_secs) * TICKS_PER_SEC,
            max_bytes,
            video: VecDeque::new(),
            audio: VecDeque::new(),
            bytes: 0,
        }
    }

    pub fn push(&mut self, packet: EncodedPacket) {
        self.bytes += packet.data.len();
        match packet.kind {
            StreamKind::Video => self.video.push_back(packet),
            StreamKind::Audio => self.audio.push_back(packet),
        }
        self.trim();
    }

    fn latest_pts(&self) -> Option<i64> {
        let video = self.video.back().map(|p| p.pts + p.duration);
        let audio = self.audio.back().map(|p| p.pts + p.duration);
        video.max(audio)
    }

    fn trim(&mut self) {
        let Some(latest) = self.latest_pts() else {
            return;
        };
        // Keep one extra GOP of slack: cut at the newest keyframe that still leaves at least
        // `max_ticks` of video, so a save always gets the full requested length.
        let cutoff = latest - self.max_ticks;
        while let Some(next_key) = self.second_keyframe_index() {
            let over_time = self.video[next_key].pts <= cutoff;
            let over_bytes = self.bytes > self.max_bytes;
            if !(over_time || over_bytes) {
                break;
            }
            for _ in 0..next_key {
                if let Some(dropped) = self.video.pop_front() {
                    self.bytes -= dropped.data.len();
                }
            }
        }
        // Drop leading non-keyframes (only possible before the first keyframe ever arrives).
        while self.video.front().is_some_and(|p| !p.keyframe) && self.has_keyframe() {
            if let Some(dropped) = self.video.pop_front() {
                self.bytes -= dropped.data.len();
            }
        }
        let audio_floor = self.video.front().map_or(cutoff, |p| p.pts.min(cutoff));
        while self
            .audio
            .front()
            .is_some_and(|p| p.pts + p.duration <= audio_floor)
        {
            if let Some(dropped) = self.audio.pop_front() {
                self.bytes -= dropped.data.len();
            }
        }
    }

    fn has_keyframe(&self) -> bool {
        self.video.iter().any(|p| p.keyframe)
    }

    /// Index of the first keyframe after the front of the video queue.
    fn second_keyframe_index(&self) -> Option<usize> {
        self.video
            .iter()
            .enumerate()
            .skip(1)
            .find(|(_, p)| p.keyframe)
            .map(|(i, _)| i)
    }

    pub fn bytes(&self) -> usize {
        self.bytes
    }

    /// Seconds of decodable video currently held.
    pub fn buffered_ticks(&self) -> i64 {
        match (self.video.front(), self.video.back()) {
            (Some(first), Some(last)) => last.pts + last.duration - first.pts,
            _ => 0,
        }
    }

    /// The packets for a clip of (up to) `length_secs`, starting at a video keyframe, with audio
    /// trimmed to the same start. Returns `None` until a keyframe has been buffered.
    pub fn snapshot(&self, length_secs: u32) -> Option<ClipPackets> {
        let latest = self.video.back().map(|p| p.pts + p.duration)?;
        let wanted_start = latest - i64::from(length_secs) * TICKS_PER_SEC;
        let start_index = self
            .video
            .iter()
            .enumerate()
            .filter(|(_, p)| p.keyframe)
            .min_by_key(|(_, p)| (p.pts - wanted_start).abs())
            .map(|(i, _)| i)?;
        let video: Vec<_> = self.video.iter().skip(start_index).cloned().collect();
        let start = video.first()?.pts;
        let audio = self
            .audio
            .iter()
            .filter(|p| p.pts >= start && p.pts < latest)
            .cloned()
            .collect();
        Some(ClipPackets { video, audio })
    }

    pub fn clear(&mut self) {
        self.video.clear();
        self.audio.clear();
        self.bytes = 0;
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClipPackets {
    pub video: Vec<EncodedPacket>,
    pub audio: Vec<EncodedPacket>,
}

impl ClipPackets {
    pub fn duration_ticks(&self) -> i64 {
        match (self.video.first(), self.video.last()) {
            (Some(first), Some(last)) => last.pts + last.duration - first.pts,
            _ => 0,
        }
    }
}

/// An H.264 access unit split into the parts an MP4 needs.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AvccAccessUnit {
    /// Slice/SEI NAL units, each prefixed with a 4-byte big-endian length.
    pub sample: Vec<u8>,
    pub sps: Option<Vec<u8>>,
    pub pps: Option<Vec<u8>>,
}

/// Splits an Annex B byte stream (00 00 01 / 00 00 00 01 start codes) into NAL units.
pub fn annexb_nal_units(data: &[u8]) -> Vec<&[u8]> {
    let mut starts = Vec::new();
    let mut i = 0;
    while i + 3 <= data.len() {
        if data[i] == 0 && data[i + 1] == 0 && data[i + 2] == 1 {
            starts.push((i, i + 3));
            i += 3;
        } else {
            i += 1;
        }
    }
    let mut units = Vec::with_capacity(starts.len());
    for (n, &(_, payload_start)) in starts.iter().enumerate() {
        let mut end = starts.get(n + 1).map_or(data.len(), |&(code, _)| code);
        // A 4-byte start code's leading zero belongs to the next code, not this NAL.
        while end > payload_start && data[end - 1] == 0 {
            end -= 1;
        }
        if end > payload_start {
            units.push(&data[payload_start..end]);
        }
    }
    units
}

/// Converts one Annex B access unit to an AVCC sample, pulling out SPS/PPS (which live in the
/// MP4 sample description instead) and dropping access unit delimiters.
pub fn annexb_to_avcc(data: &[u8]) -> AvccAccessUnit {
    let mut unit = AvccAccessUnit::default();
    for nal in annexb_nal_units(data) {
        match nal[0] & 0x1f {
            7 => unit.sps = Some(nal.to_vec()),
            8 => unit.pps = Some(nal.to_vec()),
            9 => {}
            _ => {
                unit.sample
                    .extend_from_slice(&(nal.len() as u32).to_be_bytes());
                unit.sample.extend_from_slice(nal);
            }
        }
    }
    unit
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VideoFormat {
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AudioFormat {
    pub sample_rate: u32,
    pub channels: u16,
}

const VIDEO_TIMESCALE: u32 = 90_000;

fn ticks_to(ticks: i64, timescale: u32) -> u64 {
    (ticks.max(0) as i128 * i128::from(timescale) / i128::from(TICKS_PER_SEC)) as u64
}

/// Writes a clip's packets as an MP4 (H.264 + optional AAC) and returns its duration in ms.
pub fn write_mp4(
    path: &Path,
    video: VideoFormat,
    audio: Option<AudioFormat>,
    clip: &ClipPackets,
) -> Result<u64> {
    let file = File::create(path).with_context(|| format!("create {}", path.display()))?;
    let mut writer = BufWriter::new(file);
    let duration = mux_mp4(&mut writer, video, audio, clip)?;
    writer.flush()?;
    Ok(duration)
}

/// Muxes into any seekable writer (tests use an in-memory cursor).
pub fn mux_mp4<W: Write + Seek>(
    writer: W,
    video: VideoFormat,
    audio: Option<AudioFormat>,
    clip: &ClipPackets,
) -> Result<u64> {
    let first = clip
        .video
        .first()
        .ok_or_else(|| anyhow!("no video has been buffered yet"))?;
    let start = first.pts;
    let units: Vec<_> = clip.video.iter().map(|p| annexb_to_avcc(&p.data)).collect();
    let sps = units
        .iter()
        .find_map(|u| u.sps.clone())
        .ok_or_else(|| anyhow!("encoder output has no SPS"))?;
    let pps = units
        .iter()
        .find_map(|u| u.pps.clone())
        .ok_or_else(|| anyhow!("encoder output has no PPS"))?;
    if sps.len() < 4 {
        return Err(anyhow!("encoder SPS is truncated"));
    }

    let config = mp4::Mp4Config {
        major_brand: "isom".parse().expect("valid fourcc"),
        minor_version: 512,
        compatible_brands: ["isom", "iso2", "avc1", "mp41"]
            .iter()
            .map(|b| b.parse().expect("valid fourcc"))
            .collect(),
        timescale: 1000,
    };
    let mut mp4 = mp4::Mp4Writer::write_start(writer, &config)?;
    mp4.add_track(&mp4::TrackConfig {
        track_type: mp4::TrackType::Video,
        timescale: VIDEO_TIMESCALE,
        language: "und".into(),
        media_conf: mp4::MediaConfig::AvcConfig(mp4::AvcConfig {
            width: u16::try_from(video.width).context("video too wide for MP4")?,
            height: u16::try_from(video.height).context("video too tall for MP4")?,
            seq_param_set: sps,
            pic_param_set: pps,
        }),
    })?;
    let audio_track = match audio {
        Some(format) if !clip.audio.is_empty() => {
            mp4.add_track(&mp4::TrackConfig {
                track_type: mp4::TrackType::Audio,
                timescale: format.sample_rate,
                language: "und".into(),
                media_conf: mp4::MediaConfig::AacConfig(mp4::AacConfig {
                    bitrate: 160_000,
                    profile: mp4::AudioObjectType::AacLowComplexity,
                    freq_index: freq_index(format.sample_rate)?,
                    chan_conf: if format.channels == 1 {
                        mp4::ChannelConfig::Mono
                    } else {
                        mp4::ChannelConfig::Stereo
                    },
                }),
            })?;
            Some((2, format))
        }
        _ => None,
    };

    // Video: durations from presentation deltas so variable frame rate stays in sync.
    for (index, (packet, unit)) in clip.video.iter().zip(&units).enumerate() {
        let next = clip.video.get(index + 1).map(|p| p.pts);
        let end = next.unwrap_or(packet.pts + packet.duration.max(1));
        let start_t = ticks_to(packet.pts - start, VIDEO_TIMESCALE);
        let end_t = ticks_to(end - start, VIDEO_TIMESCALE).max(start_t + 1);
        mp4.write_sample(
            1,
            &mp4::Mp4Sample {
                start_time: start_t,
                duration: u32::try_from(end_t - start_t).unwrap_or(u32::MAX),
                rendering_offset: 0,
                is_sync: packet.keyframe,
                bytes: mp4::Bytes::copy_from_slice(&unit.sample),
            },
        )?;
    }
    if let Some((track, format)) = audio_track {
        for packet in &clip.audio {
            mp4.write_sample(
                track,
                &mp4::Mp4Sample {
                    start_time: ticks_to(packet.pts - start, format.sample_rate),
                    // AAC-LC frames are always 1024 samples.
                    duration: 1024,
                    rendering_offset: 0,
                    is_sync: true,
                    bytes: mp4::Bytes::copy_from_slice(&packet.data),
                },
            )?;
        }
    }
    mp4.write_end()?;
    Ok(ticks_to(clip.duration_ticks(), 1000))
}

fn freq_index(rate: u32) -> Result<mp4::SampleFreqIndex> {
    Ok(match rate {
        48_000 => mp4::SampleFreqIndex::Freq48000,
        44_100 => mp4::SampleFreqIndex::Freq44100,
        32_000 => mp4::SampleFreqIndex::Freq32000,
        other => return Err(anyhow!("unsupported AAC sample rate {other}")),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    const SPS: &[u8] = &[0x67, 0x64, 0x00, 0x28, 0xac, 0xd9];
    const PPS: &[u8] = &[0x68, 0xeb, 0xe3, 0xcb];

    fn access_unit(keyframe: bool) -> Vec<u8> {
        let mut data = vec![0, 0, 0, 1, 0x09, 0xf0];
        if keyframe {
            data.extend([0, 0, 0, 1]);
            data.extend(SPS);
            data.extend([0, 0, 1]);
            data.extend(PPS);
            data.extend([0, 0, 0, 1, 0x65, 0x88, 0x84, 0x80]);
        } else {
            data.extend([0, 0, 1, 0x41, 0x9a, 0x02]);
        }
        data
    }

    fn video(pts_ms: i64, keyframe: bool) -> EncodedPacket {
        EncodedPacket {
            kind: StreamKind::Video,
            pts: pts_ms * 10_000,
            duration: 166_667,
            keyframe,
            data: access_unit(keyframe),
        }
    }

    fn audio(pts_ms: i64) -> EncodedPacket {
        EncodedPacket {
            kind: StreamKind::Audio,
            pts: pts_ms * 10_000,
            duration: 213_333,
            keyframe: true,
            data: vec![0x21, 0x10, 0x04],
        }
    }

    /// 60 fps video with a keyframe every second, plus 48 kHz AAC frames.
    fn fill(ring: &mut PacketRing, seconds: i64) {
        let mut audio_ms = 0.0_f64;
        for frame in 0..seconds * 60 {
            let pts_ms = frame * 1000 / 60;
            ring.push(video(pts_ms, frame % 60 == 0));
            while audio_ms <= pts_ms as f64 {
                ring.push(audio(audio_ms as i64));
                audio_ms += 1024.0 / 48.0;
            }
        }
    }

    #[test]
    fn splits_annexb_with_both_start_code_lengths() {
        let data = access_unit(true);
        let units = annexb_nal_units(&data);
        assert_eq!(units.len(), 4);
        assert_eq!(units[1], SPS);
        assert_eq!(units[2], PPS);
        assert_eq!(units[3][0] & 0x1f, 5);
    }

    #[test]
    fn avcc_conversion_extracts_parameter_sets_and_length_prefixes() {
        let unit = annexb_to_avcc(&access_unit(true));
        assert_eq!(unit.sps.as_deref(), Some(SPS));
        assert_eq!(unit.pps.as_deref(), Some(PPS));
        assert_eq!(unit.sample, vec![0, 0, 0, 4, 0x65, 0x88, 0x84, 0x80]);
        let delta = annexb_to_avcc(&access_unit(false));
        assert!(delta.sps.is_none());
        assert_eq!(delta.sample, vec![0, 0, 0, 3, 0x41, 0x9a, 0x02]);
    }

    #[test]
    fn ring_keeps_the_requested_length_and_starts_on_a_keyframe() {
        let mut ring = PacketRing::new(10, usize::MAX);
        fill(&mut ring, 30);
        let held = ring.buffered_ticks();
        assert!(held >= 10 * TICKS_PER_SEC, "held {held}");
        assert!(held <= 12 * TICKS_PER_SEC, "held {held}");
        let clip = ring.snapshot(10).unwrap();
        assert!(clip.video[0].keyframe);
        let seconds = clip.duration_ticks() as f64 / TICKS_PER_SEC as f64;
        assert!((9.5..=11.0).contains(&seconds), "clip is {seconds}s");
        assert!(clip.audio.first().unwrap().pts >= clip.video[0].pts);
    }

    #[test]
    fn ring_respects_the_byte_cap() {
        let per_gop = access_unit(true).len() + 59 * access_unit(false).len();
        let mut ring = PacketRing::new(60, per_gop * 3);
        fill(&mut ring, 20);
        assert!(ring.buffered_ticks() <= 4 * TICKS_PER_SEC);
        assert!(ring.snapshot(60).unwrap().video[0].keyframe);
    }

    #[test]
    fn snapshot_is_none_without_video() {
        let ring = PacketRing::new(30, usize::MAX);
        assert!(ring.snapshot(30).is_none());
    }

    #[test]
    fn muxes_a_readable_mp4_with_both_tracks() {
        let mut ring = PacketRing::new(5, usize::MAX);
        fill(&mut ring, 6);
        let clip = ring.snapshot(5).unwrap();
        let mut out = Cursor::new(Vec::new());
        let duration_ms = mux_mp4(
            &mut out,
            VideoFormat {
                width: 1920,
                height: 1080,
            },
            Some(AudioFormat {
                sample_rate: 48_000,
                channels: 2,
            }),
            &clip,
        )
        .unwrap();
        assert!((4_500..=6_000).contains(&duration_ms), "{duration_ms}");
        let bytes = out.into_inner();
        let size = bytes.len() as u64;
        let reader = mp4::Mp4Reader::read_header(Cursor::new(bytes), size).unwrap();
        assert_eq!(reader.tracks().len(), 2);
        let video = reader.tracks().get(&1).unwrap();
        assert_eq!(video.width(), 1920);
        assert_eq!(video.sample_count() as usize, clip.video.len());
        let audio = reader.tracks().get(&2).unwrap();
        assert_eq!(audio.sample_count() as usize, clip.audio.len());
    }
}
