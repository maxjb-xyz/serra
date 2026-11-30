use super::*;
use serde::de::DeserializeOwned;
use tempfile::tempdir;

fn round_trip<T>(value: &T)
where
    T: Serialize + DeserializeOwned + PartialEq + std::fmt::Debug,
{
    let json = serde_json::to_string(value).unwrap();
    assert_eq!(&serde_json::from_str::<T>(&json).unwrap(), value);
}

fn sample_clip(path: PathBuf, created_at: u64) -> Clip {
    Clip {
        id: ClipId::new(format!("clip-{created_at}")),
        title: "Ace".to_owned(),
        game: Some("Valorant".to_owned()),
        scene: Some("Playing".to_owned()),
        created_at,
        duration_ms: 30_000,
        size_bytes: 4_096,
        path,
        trigger: ClipTrigger::Hotkey,
    }
}

#[test]
fn unit_enums_use_pascal_case_and_round_trip() {
    for encoder in [
        Encoder::Nvenc,
        Encoder::Amf,
        Encoder::Qsv,
        Encoder::Software,
    ] {
        round_trip(&encoder);
    }
    for format in [ExportFormat::Mp4, ExportFormat::Webm] {
        round_trip(&format);
    }
    for trigger in [
        ClipTrigger::Hotkey,
        ClipTrigger::AudioPeak,
        ClipTrigger::SceneChange,
        ClipTrigger::Manual,
    ] {
        round_trip(&trigger);
    }
    assert_eq!(serde_json::to_string(&Encoder::Nvenc).unwrap(), "\"Nvenc\"");
    assert_eq!(
        serde_json::to_string(&ExportFormat::Webm).unwrap(),
        "\"Webm\""
    );
    assert_eq!(
        serde_json::to_string(&ClipTrigger::AudioPeak).unwrap(),
        "\"AudioPeak\""
    );
}

#[test]
fn clip_wire_format_is_camel_case_and_round_trips() {
    let clip = sample_clip(PathBuf::from("C:/Clips/ace.mp4"), 1_700_000_000_000);
    let value = serde_json::to_value(&clip).unwrap();
    assert_eq!(value["createdAt"], 1_700_000_000_000_u64);
    assert_eq!(value["durationMs"], 30_000);
    assert_eq!(value["sizeBytes"], 4_096);
    assert!(value.get("created_at").is_none());
    round_trip(&clip);
}

#[test]
fn buffer_state_wire_format_is_camel_case_and_round_trips() {
    let state = BufferState {
        armed: true,
        length_secs: 60,
        encoder: Encoder::Qsv,
        filled_secs: 29,
        hotkey: "Ctrl+Shift+F10".to_owned(),
        save_path: PathBuf::from("C:/Clips"),
    };
    let value = serde_json::to_value(&state).unwrap();
    assert_eq!(value["lengthSecs"], 60);
    assert_eq!(value["filledSecs"], 29);
    assert_eq!(value["savePath"], "C:/Clips");
    round_trip(&state);
}

#[test]
fn mock_buffer_supports_save_rename_export_and_delete() {
    let mut backend = MockCaptureBackend::default();
    backend.start_buffer(45, Encoder::Software).unwrap();
    assert!(backend.buffer_state().armed);
    assert_eq!(backend.buffer_state().filled_secs, 0);
    backend.advance_buffer(12);
    assert_eq!(backend.buffer_state().filled_secs, 12);
    let clip = backend.save_clip(ClipTrigger::Manual).unwrap();
    assert_eq!(
        backend.list_clips(Path::new("ignored")).unwrap(),
        vec![clip.clone()]
    );
    backend.rename_clip(&clip.id, "Renamed".to_owned()).unwrap();
    assert_eq!(
        backend.list_clips(Path::new("ignored")).unwrap()[0].title,
        "Renamed"
    );
    assert_eq!(
        backend
            .export_clip(&clip.id, ExportFormat::Webm, Path::new("exports"))
            .unwrap(),
        PathBuf::from("exports/mock-0001.webm")
    );
    backend.delete_clip(&clip.id).unwrap();
    assert!(backend.list_clips(Path::new("ignored")).unwrap().is_empty());
    backend.stop_buffer().unwrap();
    assert!(!backend.buffer_state().armed);
}

#[test]
fn frame_ring_throttles_and_reports_actual_duration() {
    use crate::avi::{FrameRing, VideoFrame};
    use std::time::Duration;

    let mut ring = FrameRing::new(2);
    for milliseconds in [0, 100, 200, 1_000, 2_500] {
        ring.push(VideoFrame {
            width: 1,
            height: 1,
            elapsed: Duration::from_millis(milliseconds),
            bgra: vec![0, 0, 0, 255],
        });
    }
    assert_eq!(ring.frames().len(), 2);
    assert_eq!(ring.duration(), Duration::from_millis(1_500));
}

#[test]
fn avi_writer_emits_real_frames_headers_and_index() {
    use crate::avi::{write_avi, VideoFrame};
    use std::collections::VecDeque;
    use std::time::Duration;

    let directory = tempdir().unwrap();
    let path = directory.path().join("two-frames.avi");
    let frames = VecDeque::from([
        VideoFrame {
            width: 2,
            height: 1,
            elapsed: Duration::ZERO,
            bgra: vec![1, 2, 3, 255, 4, 5, 6, 255],
        },
        VideoFrame {
            width: 2,
            height: 1,
            elapsed: Duration::from_millis(200),
            bgra: vec![7, 8, 9, 255, 10, 11, 12, 255],
        },
    ]);
    assert_eq!(
        write_avi(&path, &frames).unwrap(),
        Duration::from_millis(200)
    );
    let bytes = fs::read(path).unwrap();
    assert_eq!(&bytes[0..4], b"RIFF");
    assert_eq!(
        u32::from_le_bytes(bytes[4..8].try_into().unwrap()) as usize + 8,
        bytes.len()
    );
    assert_eq!(&bytes[8..12], b"AVI ");
    assert!(bytes.windows(4).any(|value| value == b"strf"));
    assert!(bytes.windows(4).any(|value| value == b"idx1"));
    assert_eq!(
        bytes.windows(4).filter(|value| *value == b"00db").count(),
        4
    );
    assert!(bytes.windows(8).any(|value| value == frames[0].bgra));
    let avih = bytes.windows(4).position(|value| value == b"avih").unwrap();
    assert_eq!(
        u32::from_le_bytes(bytes[avih + 24..avih + 28].try_into().unwrap()),
        2
    );
}

#[test]
fn filters_match_game_scene_and_inclusive_date_range() {
    let mut backend = MockCaptureBackend::default();
    backend.start_buffer(30, Encoder::Software).unwrap();
    let first = backend.save_clip(ClipTrigger::Manual).unwrap();
    let second = backend.save_clip(ClipTrigger::AudioPeak).unwrap();
    backend.set_clip_context(
        &first.id,
        Some("Valorant".to_owned()),
        Some("Playing".to_owned()),
    );
    backend.set_clip_context(
        &second.id,
        Some("Apex".to_owned()),
        Some("Queue".to_owned()),
    );
    let clips = backend.list_clips(Path::new("ignored")).unwrap();
    assert_eq!(filter_by_game(&clips, "Valorant")[0].id, first.id);
    assert_eq!(filter_by_scene(&clips, "Queue")[0].id, second.id);
    assert_eq!(
        filter_by_date_range(&clips, first.created_at, first.created_at)[0].id,
        first.id
    );
}

#[test]
fn metadata_sidecars_scan_from_a_real_directory() {
    let directory = tempdir().unwrap();
    let video = directory.path().join("ace.mp4");
    fs::write(&video, b"test video bytes").unwrap();
    let clip = sample_clip(video, 1_700_000_000_123);
    let sidecar = write_clip_metadata(&clip).unwrap();
    assert_eq!(read_clip_metadata(&sidecar).unwrap(), clip);
    assert_eq!(scan_library(directory.path()).unwrap(), vec![clip]);
}
