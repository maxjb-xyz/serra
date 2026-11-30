use anyhow::{anyhow, Context, Result};
use std::collections::VecDeque;
use std::io::{Seek, SeekFrom, Write};
use std::path::Path;
use std::time::Duration;

pub(crate) const BUFFER_FPS: u32 = 2;
pub(crate) const MAX_BUFFER_BYTES: usize = 512 * 1024 * 1024;

#[derive(Clone, Debug)]
pub(crate) struct VideoFrame {
    pub width: u32,
    pub height: u32,
    pub elapsed: Duration,
    pub bgra: Vec<u8>,
}

#[derive(Debug)]
pub(crate) struct FrameRing {
    frames: VecDeque<VideoFrame>,
    length: Duration,
    bytes: usize,
}

impl FrameRing {
    pub fn new(length_secs: u32) -> Self {
        Self {
            frames: VecDeque::new(),
            length: Duration::from_secs(u64::from(length_secs)),
            bytes: 0,
        }
    }

    pub fn push(&mut self, frame: VideoFrame) {
        let minimum_gap = Duration::from_millis(1_000 / u64::from(BUFFER_FPS));
        if self
            .frames
            .back()
            .is_some_and(|last| frame.elapsed.saturating_sub(last.elapsed) < minimum_gap)
        {
            return;
        }
        if self
            .frames
            .back()
            .is_some_and(|last| last.width != frame.width || last.height != frame.height)
        {
            self.frames.clear();
            self.bytes = 0;
        }
        self.bytes = self.bytes.saturating_add(frame.bgra.len());
        self.frames.push_back(frame);
        while self.frames.front().is_some_and(|first| {
            self.frames
                .back()
                .is_some_and(|last| last.elapsed.saturating_sub(first.elapsed) > self.length)
                || self.bytes > MAX_BUFFER_BYTES
        }) {
            if let Some(removed) = self.frames.pop_front() {
                self.bytes -= removed.bgra.len();
            }
        }
    }

    pub fn duration(&self) -> Duration {
        match (self.frames.front(), self.frames.back()) {
            (Some(first), Some(last)) => last.elapsed.saturating_sub(first.elapsed),
            _ => Duration::ZERO,
        }
    }

    pub fn frames(&self) -> &VecDeque<VideoFrame> {
        &self.frames
    }
}

fn write_u16(out: &mut impl Write, value: u16) -> Result<()> {
    Ok(out.write_all(&value.to_le_bytes())?)
}
fn write_u32(out: &mut impl Write, value: u32) -> Result<()> {
    Ok(out.write_all(&value.to_le_bytes())?)
}
fn write_i32(out: &mut impl Write, value: i32) -> Result<()> {
    Ok(out.write_all(&value.to_le_bytes())?)
}

pub(crate) fn write_avi(path: &Path, frames: &VecDeque<VideoFrame>) -> Result<Duration> {
    let first = frames
        .front()
        .ok_or_else(|| anyhow!("the replay buffer has no captured frames"))?;
    if first.width == 0 || first.height == 0 {
        return Err(anyhow!("captured frame dimensions are empty"));
    }
    let frame_bytes = first
        .width
        .checked_mul(first.height)
        .and_then(|n| n.checked_mul(4))
        .ok_or_else(|| anyhow!("frame dimensions overflow"))?;
    if frames.iter().any(|f| {
        f.width != first.width || f.height != first.height || f.bgra.len() != frame_bytes as usize
    }) {
        return Err(anyhow!("buffered frames have inconsistent dimensions"));
    }
    let duration = match frames.back() {
        Some(last) => last.elapsed.saturating_sub(first.elapsed),
        None => Duration::ZERO,
    };
    let fps = if duration.is_zero() {
        BUFFER_FPS
    } else {
        ((frames.len() - 1) as f64 / duration.as_secs_f64())
            .round()
            .clamp(1.0, 60.0) as u32
    };
    let count = u32::try_from(frames.len()).context("too many AVI frames")?;
    let mut file = std::fs::File::create(path)?;
    file.write_all(b"RIFF")?;
    write_u32(&mut file, 0)?;
    file.write_all(b"AVI ")?;
    file.write_all(b"LIST")?;
    write_u32(&mut file, 192)?;
    file.write_all(b"hdrl")?;
    file.write_all(b"avih")?;
    write_u32(&mut file, 56)?;
    write_u32(&mut file, 1_000_000 / fps)?;
    write_u32(&mut file, frame_bytes.saturating_mul(fps))?;
    write_u32(&mut file, 0)?;
    write_u32(&mut file, 0x10)?;
    write_u32(&mut file, count)?;
    write_u32(&mut file, 0)?;
    write_u32(&mut file, 1)?;
    write_u32(&mut file, frame_bytes)?;
    write_u32(&mut file, first.width)?;
    write_u32(&mut file, first.height)?;
    for _ in 0..4 {
        write_u32(&mut file, 0)?;
    }
    file.write_all(b"LIST")?;
    write_u32(&mut file, 116)?;
    file.write_all(b"strl")?;
    file.write_all(b"strh")?;
    write_u32(&mut file, 56)?;
    file.write_all(b"vidsDIB ")?;
    write_u32(&mut file, 0)?;
    write_u16(&mut file, 0)?;
    write_u16(&mut file, 0)?;
    write_u32(&mut file, 0)?;
    write_u32(&mut file, 1)?;
    write_u32(&mut file, fps)?;
    write_u32(&mut file, 0)?;
    write_u32(&mut file, count)?;
    write_u32(&mut file, frame_bytes)?;
    write_u32(&mut file, u32::MAX)?;
    write_u32(&mut file, 0)?;
    write_u16(&mut file, 0)?;
    write_u16(&mut file, 0)?;
    write_u16(
        &mut file,
        u16::try_from(first.width).context("AVI width exceeds stream rectangle")?,
    )?;
    write_u16(
        &mut file,
        u16::try_from(first.height).context("AVI height exceeds stream rectangle")?,
    )?;
    file.write_all(b"strf")?;
    write_u32(&mut file, 40)?;
    write_u32(&mut file, 40)?;
    write_i32(&mut file, i32::try_from(first.width)?)?;
    // Negative height declares top-down BGRA, matching WGC's memory orientation.
    write_i32(&mut file, -i32::try_from(first.height)?)?;
    write_u16(&mut file, 1)?;
    write_u16(&mut file, 32)?;
    write_u32(&mut file, 0)?;
    write_u32(&mut file, frame_bytes)?;
    write_i32(&mut file, 0)?;
    write_i32(&mut file, 0)?;
    write_u32(&mut file, 0)?;
    write_u32(&mut file, 0)?;
    file.write_all(b"LIST")?;
    let movi_size_pos = file.stream_position()?;
    write_u32(&mut file, 0)?;
    file.write_all(b"movi")?;
    let mut index = Vec::with_capacity(frames.len());
    let mut offset = 4_u32;
    for frame in frames {
        file.write_all(b"00db")?;
        write_u32(&mut file, frame_bytes)?;
        file.write_all(&frame.bgra)?;
        index.push((offset, frame_bytes));
        offset = offset
            .checked_add(8 + frame_bytes)
            .context("AVI exceeds 4 GiB")?;
    }
    let idx_start = file.stream_position()?;
    file.write_all(b"idx1")?;
    write_u32(
        &mut file,
        count.checked_mul(16).context("AVI index overflow")?,
    )?;
    for (offset, size) in index {
        file.write_all(b"00db")?;
        write_u32(&mut file, 0x10)?;
        write_u32(&mut file, offset)?;
        write_u32(&mut file, size)?;
    }
    let end = file.stream_position()?;
    file.seek(SeekFrom::Start(movi_size_pos))?;
    write_u32(
        &mut file,
        u32::try_from(idx_start - movi_size_pos - 4).context("AVI movi list exceeds 4 GiB")?,
    )?;
    file.seek(SeekFrom::Start(4))?;
    write_u32(
        &mut file,
        u32::try_from(end - 8).context("AVI exceeds 4 GiB")?,
    )?;
    Ok(duration)
}
