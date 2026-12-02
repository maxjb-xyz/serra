//! End-to-end check of the MP4 muxer against real encoder output. ffmpeg stands in for the
//! Windows hardware encoders: it produces an H.264 Annex B stream (like the MF H.264 MFT) and AAC
//! frames (like the MF AAC encoder). We run them through the replay ring and the muxer exactly as
//! the Windows backend does, then ask ffprobe/ffmpeg whether the result is a valid, fully
//! decodable MP4. Skips itself when ffmpeg isn't installed.

use serra_capture::media::{
    write_mp4, AudioFormat, EncodedPacket, PacketRing, StreamKind, VideoFormat, TICKS_PER_SEC,
};
use std::process::Command;

fn have(tool: &str) -> bool {
    Command::new(tool).arg("-version").output().is_ok()
}

fn run(cmd: &mut Command) -> String {
    let out = cmd.output().expect("spawn tool");
    assert!(
        out.status.success(),
        "{:?} failed: {}",
        cmd,
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// Splits an Annex B stream into access units at access unit delimiters (NAL type 9).
fn access_units(stream: &[u8]) -> Vec<Vec<u8>> {
    let mut starts = Vec::new();
    let mut i = 0;
    while i + 4 <= stream.len() {
        let (is_start, len) = if stream[i..].starts_with(&[0, 0, 0, 1]) {
            (true, 4)
        } else if stream[i..].starts_with(&[0, 0, 1]) {
            (true, 3)
        } else {
            (false, 1)
        };
        if is_start && stream.get(i + len).is_some_and(|b| b & 0x1f == 9) {
            starts.push(i);
        }
        i += len;
    }
    starts.push(stream.len());
    starts
        .windows(2)
        .map(|w| stream[w[0]..w[1]].to_vec())
        .collect()
}

fn has_idr(unit: &[u8]) -> bool {
    unit.windows(4)
        .any(|w| w[..3] == [0, 0, 1] && w[3] & 0x1f == 5)
}

/// Strips ADTS headers, returning raw AAC frames like the MF encoder emits.
fn adts_frames(stream: &[u8]) -> Vec<Vec<u8>> {
    let mut frames = Vec::new();
    let mut i = 0;
    while i + 7 <= stream.len() {
        assert_eq!(stream[i], 0xFF, "lost ADTS sync");
        let protection_absent = stream[i + 1] & 1 == 1;
        let header = if protection_absent { 7 } else { 9 };
        let len = (usize::from(stream[i + 3] & 0x03) << 11)
            | (usize::from(stream[i + 4]) << 3)
            | (usize::from(stream[i + 5]) >> 5);
        frames.push(stream[i + header..i + len].to_vec());
        i += len;
    }
    frames
}

#[test]
fn ring_and_muxer_produce_a_decodable_mp4() {
    if !have("ffmpeg") || !have("ffprobe") {
        eprintln!("ffmpeg not installed; skipping");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let h264 = dir.path().join("video.h264");
    let aac = dir.path().join("audio.aac");
    // 12 s at 60 fps, a keyframe every second, no B-frames: the same shape as Serra's MFT setup.
    run(Command::new("ffmpeg")
        .args([
            "-loglevel",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "testsrc2=size=1280x720:rate=60",
            "-t",
            "12",
            "-c:v",
            "libx264",
            "-pix_fmt",
            "yuv420p",
            "-bf",
            "0",
            "-g",
            "60",
            "-x264-params",
            "aud=1:repeat-headers=1",
            "-f",
            "h264",
        ])
        .arg(&h264));
    run(Command::new("ffmpeg")
        .args([
            "-loglevel",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=440:sample_rate=48000",
            "-ac",
            "2",
            "-t",
            "12",
            "-c:a",
            "aac",
            "-b:a",
            "160k",
            "-f",
            "adts",
        ])
        .arg(&aac));

    // QPC-like clock that doesn't start at zero, with audio starting a bit before video.
    let base = 987_654_321_i64;
    let frame = TICKS_PER_SEC / 60;
    let aac_frame = 1024 * TICKS_PER_SEC / 48_000;
    let mut ring = PacketRing::new(10, 64 * 1024 * 1024);
    let video = access_units(&std::fs::read(&h264).unwrap());
    let audio = adts_frames(&std::fs::read(&aac).unwrap());
    assert!(video.len() >= 700, "only {} video units", video.len());
    let (mut v, mut a) = (0usize, 0usize);
    // Interleave by timestamp, as the two encoder threads would.
    while v < video.len() || a < audio.len() {
        let vt = base + v as i64 * frame;
        let at = base - TICKS_PER_SEC / 10 + a as i64 * aac_frame;
        if v < video.len() && (a >= audio.len() || vt <= at) {
            ring.push(EncodedPacket {
                kind: StreamKind::Video,
                pts: vt,
                duration: frame,
                keyframe: has_idr(&video[v]),
                data: video[v].clone(),
            });
            v += 1;
        } else {
            ring.push(EncodedPacket {
                kind: StreamKind::Audio,
                pts: at,
                duration: aac_frame,
                keyframe: true,
                data: audio[a].clone(),
            });
            a += 1;
        }
    }

    let clip = ring.snapshot(10).expect("buffer has video");
    let out = dir.path().join("clip.mp4");
    let duration_ms = write_mp4(
        &out,
        VideoFormat {
            width: 1280,
            height: 720,
        },
        Some(AudioFormat {
            sample_rate: 48_000,
            channels: 2,
        }),
        &clip,
    )
    .unwrap();
    assert!(
        (9_000..=11_100).contains(&duration_ms),
        "duration {duration_ms} ms"
    );

    let probe = run(Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-show_entries",
            "stream=codec_name,width,height,avg_frame_rate,sample_rate,channels:format=duration",
            "-of",
            "default=noprint_wrappers=1",
        ])
        .arg(&out));
    assert!(probe.contains("codec_name=h264"), "{probe}");
    assert!(probe.contains("codec_name=aac"), "{probe}");
    assert!(
        probe.contains("width=1280") && probe.contains("height=720"),
        "{probe}"
    );
    let fps = probe
        .lines()
        .filter_map(|l| l.strip_prefix("avg_frame_rate="))
        .find_map(|r| {
            let (n, d) = r.split_once('/')?;
            let d: f64 = d.parse().ok()?;
            (d > 0.0).then(|| n.parse::<f64>().ok().map(|n| n / d))?
        })
        .unwrap_or(0.0);
    assert!((fps - 60.0).abs() < 0.1, "frame rate {fps}: {probe}");
    assert!(
        probe.contains("sample_rate=48000") && probe.contains("channels=2"),
        "{probe}"
    );

    // A full decode must be error-free.
    let decode = Command::new("ffmpeg")
        .args(["-v", "error", "-xerror", "-i"])
        .arg(&out)
        .args(["-f", "null", "-"])
        .output()
        .unwrap();
    let errors = String::from_utf8_lossy(&decode.stderr);
    assert!(
        decode.status.success() && errors.trim().is_empty(),
        "decode errors: {errors}"
    );

    // Audio and video should start together (within one video frame).
    let starts = run(Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-show_entries",
            "stream=codec_type,start_time",
            "-of",
            "csv=p=0",
        ])
        .arg(&out));
    let times: Vec<f64> = starts
        .lines()
        .filter_map(|l| l.split(',').nth(1)?.parse().ok())
        .collect();
    assert_eq!(times.len(), 2, "{starts}");
    assert!(
        (times[0] - times[1]).abs() < 0.02,
        "streams start apart: {starts}"
    );
}
