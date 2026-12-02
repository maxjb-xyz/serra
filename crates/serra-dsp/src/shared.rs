//! The shared-memory contract between Serra (the app) and Serra's APO (inside audiodg.exe).
//!
//! The APO can't be told which app a stream belongs to: Windows gives an APO no process id. So
//! each APO instance claims a slot here and publishes a live peak meter. Serra polls the same
//! meters Windows exposes per audio session, correlates the two, and once it knows which app an
//! instance is carrying, writes that channel's settings (EQ, gain, limiter) into the slot.
//!
//! Rules that keep the real-time side safe:
//! - Every field is an atomic, so either process can crash mid-write without corrupting the
//!   other's view in a way that matters, and Rust's aliasing rules hold across processes.
//! - Parameters are published with a sequence lock. The APO never waits: if a write is in
//!   progress it keeps last block's settings and tries again next block.
//! - Parameters carry the id of the instance they were computed for, so a slot that was freed
//!   and re-claimed never inherits someone else's EQ.

use crate::{BandParams, FilterKind, StripParams, MAX_BANDS};
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};

/// Name of the file mapping (in the global namespace, so audiodg and the app share it).
pub const SECTION_NAME: &str = "Global\\SerraAudioEngine-v1";
pub const MAGIC: u32 = u32::from_le_bytes(*b"SRRA");
pub const VERSION: u32 = 1;
pub const MAX_INSTANCES: usize = 128;
/// A live slot whose heartbeat is older than this is considered abandoned (audiodg restarted).
pub const STALE_AFTER_MS: u64 = 5_000;

const FREE: u32 = 0;
const CLAIMING: u32 = 1;
const LIVE: u32 = 2;

#[repr(C)]
pub struct SharedRegion {
    pub magic: AtomicU32,
    pub version: AtomicU32,
    /// Last time (ms, `GetTickCount64` clock) Serra touched the region. The APO passes audio
    /// through untouched when Serra isn't running, so a closed app never leaves stale EQ behind.
    pub host_heartbeat_ms: AtomicU64,
    pub slots: [InstanceSlot; MAX_INSTANCES],
}

#[repr(C)]
pub struct InstanceSlot {
    state: AtomicU32,
    sample_rate: AtomicU32,
    id: AtomicU64,
    endpoint_hash: AtomicU64,
    created_ms: AtomicU64,
    heartbeat_ms: AtomicU64,
    peak_bits: AtomicU32,
    channels: AtomicU32,
    params: ParamBlock,
}

#[repr(C)]
struct ParamBlock {
    seq: AtomicU32,
    band_count: AtomicU32,
    target_id: AtomicU64,
    gain: AtomicU32,
    muted: AtomicU32,
    limiter_db: AtomicU32,
    limiter_on: AtomicU32,
    /// kind, freq, gain, q per band (f32 bits).
    bands: [[AtomicU32; 4]; MAX_BANDS],
}

/// What Serra sees of a live APO instance.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct InstanceInfo {
    pub slot: usize,
    pub id: u64,
    pub endpoint_hash: u64,
    pub sample_rate: u32,
    pub channels: u32,
    pub created_ms: u64,
    pub peak: f32,
}

/// FNV-1a, used to tag instances with the endpoint id string without storing the string.
pub fn endpoint_hash(endpoint_id: &str) -> u64 {
    endpoint_id
        .to_ascii_lowercase()
        .bytes()
        .fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
        })
}

fn kind_to_u32(kind: FilterKind) -> u32 {
    match kind {
        FilterKind::Peaking => 0,
        FilterKind::LowShelf => 1,
        FilterKind::HighShelf => 2,
        FilterKind::LowPass => 3,
        FilterKind::HighPass => 4,
    }
}

fn kind_from_u32(value: u32) -> FilterKind {
    match value {
        1 => FilterKind::LowShelf,
        2 => FilterKind::HighShelf,
        3 => FilterKind::LowPass,
        4 => FilterKind::HighPass,
        _ => FilterKind::Peaking,
    }
}

fn store_f32(cell: &AtomicU32, value: f32) {
    cell.store(value.to_bits(), Ordering::Relaxed);
}

fn load_f32(cell: &AtomicU32) -> f32 {
    f32::from_bits(cell.load(Ordering::Relaxed))
}

impl SharedRegion {
    /// Heap-allocates a zeroed region (tests and the non-Windows mock use this; on Windows the
    /// region lives in a file mapping, which the OS zero-fills).
    pub fn new_boxed() -> Box<Self> {
        // SAFETY-free construction: every field is an atomic integer whose zero value is valid.
        let region = Box::new(Self {
            magic: AtomicU32::new(0),
            version: AtomicU32::new(0),
            host_heartbeat_ms: AtomicU64::new(0),
            slots: std::array::from_fn(|_| InstanceSlot::default()),
        });
        region.init();
        region
    }

    /// Stamps the header. Safe to call from both sides; idempotent.
    pub fn init(&self) {
        self.version.store(VERSION, Ordering::Relaxed);
        self.magic.store(MAGIC, Ordering::Release);
    }

    pub fn is_valid(&self) -> bool {
        self.magic.load(Ordering::Acquire) == MAGIC
            && self.version.load(Ordering::Relaxed) == VERSION
    }

    // ───────────── APO side ─────────────

    /// Claims a slot for a new APO instance. Reuses free slots first, then abandoned ones.
    pub fn claim(
        &self,
        id: u64,
        endpoint_hash: u64,
        sample_rate: u32,
        channels: u32,
        now_ms: u64,
    ) -> Option<usize> {
        let index = self
            .slots
            .iter()
            .position(|slot| {
                slot.state
                    .compare_exchange(FREE, CLAIMING, Ordering::AcqRel, Ordering::Relaxed)
                    .is_ok()
            })
            .or_else(|| {
                self.slots.iter().position(|slot| {
                    now_ms.saturating_sub(slot.heartbeat_ms.load(Ordering::Relaxed))
                        > STALE_AFTER_MS
                        && slot
                            .state
                            .compare_exchange(LIVE, CLAIMING, Ordering::AcqRel, Ordering::Relaxed)
                            .is_ok()
                })
            })?;
        let slot = &self.slots[index];
        slot.id.store(id, Ordering::Relaxed);
        slot.endpoint_hash.store(endpoint_hash, Ordering::Relaxed);
        slot.sample_rate.store(sample_rate, Ordering::Relaxed);
        slot.channels.store(channels, Ordering::Relaxed);
        slot.created_ms.store(now_ms, Ordering::Relaxed);
        slot.heartbeat_ms.store(now_ms, Ordering::Relaxed);
        store_f32(&slot.peak_bits, 0.0);
        slot.state.store(LIVE, Ordering::Release);
        Some(index)
    }

    /// Publishes the instance's current peak and proves it's alive. Called once per block.
    pub fn publish_meter(&self, slot: usize, id: u64, peak: f32, now_ms: u64) {
        let Some(slot) = self.slots.get(slot) else {
            return;
        };
        if slot.id.load(Ordering::Relaxed) != id {
            return;
        }
        store_f32(&slot.peak_bits, peak);
        slot.heartbeat_ms.store(now_ms, Ordering::Relaxed);
    }

    /// Reads settings meant for this instance. `None` means "nothing for you": either Serra
    /// isn't running, hasn't matched this stream yet, or is mid-write. Callers keep last block's
    /// settings on `None` only in the mid-write case, which [`ParamRead`] distinguishes.
    pub fn read_params(&self, slot: usize, id: u64, now_ms: u64) -> ParamRead {
        if now_ms.saturating_sub(self.host_heartbeat_ms.load(Ordering::Relaxed)) > STALE_AFTER_MS {
            return ParamRead::HostAbsent;
        }
        let Some(slot) = self.slots.get(slot) else {
            return ParamRead::HostAbsent;
        };
        let block = &slot.params;
        let before = block.seq.load(Ordering::Acquire);
        if before & 1 == 1 {
            return ParamRead::Busy;
        }
        if block.target_id.load(Ordering::Relaxed) != id {
            return ParamRead::Unassigned;
        }
        let mut params = StripParams {
            gain: load_f32(&block.gain),
            muted: block.muted.load(Ordering::Relaxed) != 0,
            band_count: (block.band_count.load(Ordering::Relaxed) as usize).min(MAX_BANDS),
            limiter_ceiling_db: (block.limiter_on.load(Ordering::Relaxed) != 0)
                .then(|| load_f32(&block.limiter_db)),
            ..StripParams::default()
        };
        for (band, cells) in params.bands.iter_mut().zip(block.bands.iter()) {
            *band = BandParams {
                kind: kind_from_u32(cells[0].load(Ordering::Relaxed)),
                freq_hz: load_f32(&cells[1]),
                gain_db: load_f32(&cells[2]),
                q: load_f32(&cells[3]),
            };
        }
        std::sync::atomic::fence(Ordering::Acquire);
        if block.seq.load(Ordering::Relaxed) != before {
            return ParamRead::Busy;
        }
        if !params.gain.is_finite() {
            params.gain = 1.0;
        }
        ParamRead::Params(params)
    }

    /// Frees the slot when the APO instance is destroyed.
    pub fn release(&self, slot: usize, id: u64) {
        let Some(slot) = self.slots.get(slot) else {
            return;
        };
        if slot.id.load(Ordering::Relaxed) == id {
            slot.id.store(0, Ordering::Relaxed);
            slot.state.store(FREE, Ordering::Release);
        }
    }

    // ───────────── Serra side ─────────────

    pub fn host_heartbeat(&self, now_ms: u64) {
        self.host_heartbeat_ms.store(now_ms, Ordering::Relaxed);
    }

    /// Live, non-stale instances.
    pub fn instances(&self, now_ms: u64) -> Vec<InstanceInfo> {
        self.slots
            .iter()
            .enumerate()
            .filter(|(_, slot)| slot.state.load(Ordering::Acquire) == LIVE)
            .filter(|(_, slot)| {
                now_ms.saturating_sub(slot.heartbeat_ms.load(Ordering::Relaxed)) <= STALE_AFTER_MS
            })
            .map(|(index, slot)| InstanceInfo {
                slot: index,
                id: slot.id.load(Ordering::Relaxed),
                endpoint_hash: slot.endpoint_hash.load(Ordering::Relaxed),
                sample_rate: slot.sample_rate.load(Ordering::Relaxed),
                channels: slot.channels.load(Ordering::Relaxed),
                created_ms: slot.created_ms.load(Ordering::Relaxed),
                peak: load_f32(&slot.peak_bits),
            })
            .collect()
    }

    /// Publishes settings for one instance (`params = None` returns it to pass-through).
    /// Only one writer (Serra) exists, so the sequence lock needs no CAS.
    pub fn write_params(&self, slot: usize, id: u64, params: Option<&StripParams>) {
        let Some(slot) = self.slots.get(slot) else {
            return;
        };
        let block = &slot.params;
        let seq = block.seq.load(Ordering::Relaxed);
        block.seq.store(seq.wrapping_add(1) | 1, Ordering::Relaxed);
        std::sync::atomic::fence(Ordering::Release);
        match params {
            Some(params) => {
                block.target_id.store(id, Ordering::Relaxed);
                store_f32(&block.gain, params.gain);
                block
                    .muted
                    .store(u32::from(params.muted), Ordering::Relaxed);
                block
                    .band_count
                    .store(params.band_count.min(MAX_BANDS) as u32, Ordering::Relaxed);
                block.limiter_on.store(
                    u32::from(params.limiter_ceiling_db.is_some()),
                    Ordering::Relaxed,
                );
                store_f32(&block.limiter_db, params.limiter_ceiling_db.unwrap_or(0.0));
                for (cells, band) in block.bands.iter().zip(params.bands.iter()) {
                    cells[0].store(kind_to_u32(band.kind), Ordering::Relaxed);
                    store_f32(&cells[1], band.freq_hz);
                    store_f32(&cells[2], band.gain_db);
                    store_f32(&cells[3], band.q);
                }
            }
            None => block.target_id.store(0, Ordering::Relaxed),
        }
        block
            .seq
            .store((seq.wrapping_add(1) | 1).wrapping_add(1), Ordering::Release);
    }
}

/// Result of [`SharedRegion::read_params`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ParamRead {
    /// Apply these.
    Params(StripParams),
    /// Serra is writing right now; keep the current settings.
    Busy,
    /// Serra is running but hasn't matched this stream; pass audio through.
    Unassigned,
    /// Serra isn't running; pass audio through.
    HostAbsent,
}

impl Default for InstanceSlot {
    fn default() -> Self {
        Self {
            state: AtomicU32::new(FREE),
            sample_rate: AtomicU32::new(0),
            id: AtomicU64::new(0),
            endpoint_hash: AtomicU64::new(0),
            created_ms: AtomicU64::new(0),
            heartbeat_ms: AtomicU64::new(0),
            peak_bits: AtomicU32::new(0),
            channels: AtomicU32::new(0),
            params: ParamBlock {
                seq: AtomicU32::new(0),
                band_count: AtomicU32::new(0),
                target_id: AtomicU64::new(0),
                gain: AtomicU32::new(0),
                muted: AtomicU32::new(0),
                limiter_db: AtomicU32::new(0),
                limiter_on: AtomicU32::new(0),
                bands: std::array::from_fn(|_| std::array::from_fn(|_| AtomicU32::new(0))),
            },
        }
    }
}

/// Size the file mapping must have.
pub const REGION_BYTES: usize = std::mem::size_of::<SharedRegion>();

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn instances_claim_publish_and_release() {
        let region = SharedRegion::new_boxed();
        assert!(region.is_valid());
        let a = region.claim(11, 7, 48_000, 2, 1_000).unwrap();
        let b = region.claim(22, 7, 44_100, 6, 1_000).unwrap();
        assert_ne!(a, b);
        region.publish_meter(a, 11, 0.5, 1_010);
        let seen = region.instances(1_020);
        assert_eq!(seen.len(), 2);
        assert_eq!(seen.iter().find(|i| i.id == 11).unwrap().peak, 0.5);
        region.release(a, 11);
        assert_eq!(region.instances(1_020).len(), 1);
        // A stale publish from a released id doesn't resurrect anything.
        region.publish_meter(a, 11, 0.9, 1_030);
        assert_eq!(region.instances(1_030).len(), 1);
    }

    #[test]
    fn abandoned_slots_are_reclaimed_when_full() {
        let region = SharedRegion::new_boxed();
        for id in 1..=MAX_INSTANCES as u64 {
            region.claim(id, 0, 48_000, 2, 0).unwrap();
        }
        assert!(region.claim(999, 0, 48_000, 2, 1_000).is_none());
        let slot = region
            .claim(999, 0, 48_000, 2, STALE_AFTER_MS + 10)
            .unwrap();
        assert_eq!(region.instances(STALE_AFTER_MS + 10).len(), 1);
        assert_eq!(region.instances(STALE_AFTER_MS + 10)[0].slot, slot);
    }

    #[test]
    fn params_round_trip_only_to_their_instance_and_only_while_serra_runs() {
        let region = SharedRegion::new_boxed();
        let slot = region.claim(5, 0, 48_000, 2, 100).unwrap();
        region.host_heartbeat(100);
        assert_eq!(region.read_params(slot, 5, 100), ParamRead::Unassigned);

        let mut params = StripParams {
            gain: 0.5,
            limiter_ceiling_db: Some(-1.0),
            band_count: 2,
            ..StripParams::default()
        };
        params.bands[0] = BandParams::peaking(120.0, -2.0, 0.8);
        params.bands[1] = BandParams {
            kind: FilterKind::HighShelf,
            freq_hz: 8_000.0,
            gain_db: 3.0,
            q: 0.7,
        };
        region.write_params(slot, 5, Some(&params));
        match region.read_params(slot, 5, 150) {
            ParamRead::Params(read) => {
                assert_eq!(read.gain, 0.5);
                assert_eq!(read.limiter_ceiling_db, Some(-1.0));
                assert_eq!(read.band_count, 2);
                assert_eq!(read.bands[..2], params.bands[..2]);
            }
            other => panic!("{other:?}"),
        }
        // A different instance re-using the slot doesn't get these settings.
        assert_eq!(region.read_params(slot, 6, 150), ParamRead::Unassigned);
        // Serra gone: pass through.
        assert_eq!(
            region.read_params(slot, 5, 100 + STALE_AFTER_MS + 1),
            ParamRead::HostAbsent
        );
        region.write_params(slot, 5, None);
        assert_eq!(region.read_params(slot, 5, 150), ParamRead::Unassigned);
    }

    #[test]
    fn concurrent_reader_never_sees_a_torn_write() {
        use std::sync::Arc;
        let region: Arc<SharedRegion> = Arc::from(SharedRegion::new_boxed());
        let slot = region.claim(1, 0, 48_000, 2, 0).unwrap();
        region.host_heartbeat(0);
        let writer = {
            let region = Arc::clone(&region);
            std::thread::spawn(move || {
                for i in 0..20_000 {
                    let v = (i % 10) as f32;
                    let mut params = StripParams {
                        gain: v,
                        band_count: MAX_BANDS,
                        ..StripParams::default()
                    };
                    for band in &mut params.bands {
                        band.gain_db = v;
                    }
                    region.write_params(slot, 1, Some(&params));
                }
            })
        };
        let mut checked = 0;
        while !writer.is_finished() {
            if let ParamRead::Params(read) = region.read_params(slot, 1, 0) {
                assert!(read.bands.iter().all(|band| band.gain_db == read.gain));
                checked += 1;
            }
        }
        writer.join().unwrap();
        assert!(checked > 0);
    }

    #[test]
    fn layout_is_stable() {
        // The APO and the app are built separately; the layout must not drift silently.
        const { assert!(REGION_BYTES.is_multiple_of(8) && REGION_BYTES < 64 * 1024) };
        assert_eq!(
            endpoint_hash("{0.0.0.00000000}.{ABC}"),
            endpoint_hash("{0.0.0.00000000}.{abc}")
        );
    }
}
