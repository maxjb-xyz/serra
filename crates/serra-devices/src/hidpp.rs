//! Logitech HID++ 2.0.
//!
//! Logitech's gaming mice (the whole G502 family included) speak HID++ 2.0 on a vendor HID
//! collection. A device exposes numbered *features*; the root feature (index 0) maps a feature
//! id to the index used to call it. We use:
//!
//! | feature | id     | used for                          |
//! |---------|--------|-----------------------------------|
//! | Root    | 0x0000 | feature lookup, ping              |
//! | Name    | 0x0005 | marketing name                    |
//! | DPI     | 0x2201 | sensor DPI list / get / set       |
//! | Rate    | 0x8060 | report (polling) rate             |
//! | Battery | 0x1004 | unified battery (newer devices)   |
//! | Battery | 0x1000 | battery level status (older)      |
//! | Voltage | 0x1001 | battery voltage (G502 Lightspeed) |
//!
//! Everything goes out as 20-byte "long" reports (id 0x11): on Windows the short and long
//! reports live in separate HID collections and every HID++ 2.0 device accepts long requests,
//! so one collection is enough. The protocol layer here is transport-agnostic and unit-tested
//! against a simulated G502.

use crate::{Error, Result};
use std::collections::HashMap;
use std::time::{Duration, Instant};

pub const LOGITECH_VENDOR_ID: u16 = 0x046d;
/// Vendor collection carrying long HID++ reports.
pub const HIDPP_USAGE_PAGE: u16 = 0xff00;
pub const HIDPP_LONG_USAGE: u16 = 0x0002;
pub const REPORT_LONG: u8 = 0x11;
pub const REPORT_LEN: usize = 20;
/// Device index for a device connected directly (USB cable or its own dongle in direct mode).
pub const DIRECT_INDEX: u8 = 0xff;
/// Our software id; responses echo it, notifications carry 0.
const SOFTWARE_ID: u8 = 0x0a;
const TIMEOUT: Duration = Duration::from_millis(600);

pub const FEATURE_ROOT: u16 = 0x0000;
pub const FEATURE_NAME: u16 = 0x0005;
pub const FEATURE_BATTERY_STATUS: u16 = 0x1000;
pub const FEATURE_BATTERY_VOLTAGE: u16 = 0x1001;
pub const FEATURE_UNIFIED_BATTERY: u16 = 0x1004;
pub const FEATURE_ADJUSTABLE_DPI: u16 = 0x2201;
pub const FEATURE_REPORT_RATE: u16 = 0x8060;

/// Product ids of Logitech receivers, where devices sit at indices 1..=6.
pub const RECEIVER_PRODUCT_IDS: &[u16] = &[
    0xc52b, 0xc532, // Unifying
    0xc539, 0xc53a, 0xc53d, 0xc53f, 0xc541, 0xc545, 0xc547, // Lightspeed
];

/// G502 family product ids (wired or direct), used to give a good name before the device
/// answers and to prioritise these in tests. Any HID++ 2.0 mouse works regardless.
pub const G502_FAMILY: &[(u16, &str)] = &[
    (0xc07d, "G502 Proteus Core"),
    (0xc08b, "G502 HERO"),
    (0xc08d, "G502 Lightspeed"),
    (0xc098, "G502 X"),
    (0xc099, "G502 X Lightspeed"),
    (0xc095, "G502 X Plus"),
    (0xc332, "G502 Proteus Spectrum"),
];

/// Moves 20-byte HID++ reports to and from one device collection.
pub trait Transport {
    fn write(&mut self, report: &[u8; REPORT_LEN]) -> Result<()>;
    /// Reads one report, or `None` after `timeout`.
    fn read(&mut self, timeout: Duration) -> Result<Option<[u8; REPORT_LEN]>>;
}

/// Battery reading.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Battery {
    pub percent: u8,
    pub charging: bool,
}

/// One HID++ 2.0 device on a transport.
pub struct HidppDevice<T: Transport> {
    transport: T,
    index: u8,
    features: HashMap<u16, Option<u8>>,
}

impl<T: Transport> HidppDevice<T> {
    pub fn new(transport: T, index: u8) -> Self {
        Self {
            transport,
            index,
            features: HashMap::new(),
        }
    }

    pub fn index(&self) -> u8 {
        self.index
    }

    /// Sends one request and waits for its response, skipping unrelated notifications.
    pub fn call(&mut self, feature_index: u8, function: u8, params: &[u8]) -> Result<[u8; 16]> {
        let mut report = [0u8; REPORT_LEN];
        report[0] = REPORT_LONG;
        report[1] = self.index;
        report[2] = feature_index;
        report[3] = (function << 4) | SOFTWARE_ID;
        let len = params.len().min(16);
        report[4..4 + len].copy_from_slice(&params[..len]);
        self.transport.write(&report)?;

        let deadline = Instant::now() + TIMEOUT;
        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err(Error::Hid("HID++ request timed out".into()));
            }
            let Some(reply) = self.transport.read(remaining)? else {
                return Err(Error::Hid("HID++ request timed out".into()));
            };
            if reply[1] != self.index {
                continue;
            }
            // HID++ 2.0 error: [.., 0xff, feature, fn|sw, code]
            if reply[2] == 0xff && reply[3] == feature_index && reply[4] == report[3] {
                return Err(hidpp_error(reply[5]));
            }
            // HID++ 1.0 error (e.g. no device at this receiver index).
            if reply[2] == 0x8f && reply[3] == feature_index {
                return Err(Error::Hid(format!("HID++ 1.0 error {:#04x}", reply[5])));
            }
            if reply[2] == feature_index && reply[3] == report[3] {
                let mut out = [0u8; 16];
                out.copy_from_slice(&reply[4..20]);
                return Ok(out);
            }
        }
    }

    /// Whether a device answers at this index, and its protocol major version.
    pub fn ping(&mut self) -> Result<u8> {
        // Root function 1 (GetProtocolVersion); byte 2 is an echoed ping value.
        let reply = self.call(0, 1, &[0, 0, 0x5a])?;
        Ok(reply[0])
    }

    /// Index of a feature, cached; `None` if the device doesn't have it.
    pub fn feature(&mut self, id: u16) -> Result<Option<u8>> {
        if let Some(cached) = self.features.get(&id) {
            return Ok(*cached);
        }
        let reply = self.call(0, 0, &id.to_be_bytes())?;
        let index = (reply[0] != 0).then_some(reply[0]);
        self.features.insert(id, index);
        Ok(index)
    }

    fn require(&mut self, id: u16, what: &str) -> Result<u8> {
        self.feature(id)?
            .ok_or_else(|| Error::Unsupported(format!("this device has no {what} control")))
    }

    /// The device's own name (e.g. "G502 HERO Gaming Mouse").
    pub fn name(&mut self) -> Result<Option<String>> {
        let Some(index) = self.feature(FEATURE_NAME)? else {
            return Ok(None);
        };
        let length = usize::from(self.call(index, 0, &[])?[0]);
        let mut name = Vec::with_capacity(length);
        while name.len() < length {
            let chunk = self.call(index, 1, &[name.len() as u8])?;
            let take = (length - name.len()).min(16);
            name.extend_from_slice(&chunk[..take]);
            if take == 0 {
                break;
            }
        }
        Ok(Some(
            String::from_utf8_lossy(&name)
                .trim_end_matches('\0')
                .trim()
                .to_owned(),
        ))
    }

    /// Every DPI the sensor accepts, expanded from the device's list/range encoding.
    pub fn dpi_list(&mut self) -> Result<Vec<u32>> {
        let index = self.require(FEATURE_ADJUSTABLE_DPI, "DPI")?;
        let reply = self.call(index, 1, &[0])?;
        // [sensor, then big-endian u16s until 0]. A value with its top three bits set is a step:
        // the previous and next values are the ends of a range with that step.
        let words: Vec<u16> = reply[1..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| u16::from_be_bytes(*pair))
            .take_while(|word| *word != 0)
            .collect();
        let mut out = Vec::new();
        let mut i = 0;
        while i < words.len() {
            let word = words[i];
            if word >= 0xe000 {
                let step = u32::from(word & 0x1fff).max(1);
                let (Some(&low), Some(&high)) = (out.last(), words.get(i + 1)) else {
                    break;
                };
                let mut value = low + step;
                while value <= u32::from(high) {
                    out.push(value);
                    value += step;
                }
                if out.last() != Some(&u32::from(high)) {
                    out.push(u32::from(high));
                }
                i += 2;
            } else {
                out.push(u32::from(word));
                i += 1;
            }
        }
        Ok(out)
    }

    pub fn dpi(&mut self) -> Result<u32> {
        let index = self.require(FEATURE_ADJUSTABLE_DPI, "DPI")?;
        let reply = self.call(index, 2, &[0])?;
        Ok(u32::from(u16::from_be_bytes([reply[1], reply[2]])))
    }

    /// Sets the sensor DPI, snapping to the nearest supported value.
    pub fn set_dpi(&mut self, dpi: u32) -> Result<u32> {
        let index = self.require(FEATURE_ADJUSTABLE_DPI, "DPI")?;
        let supported = self.dpi_list()?;
        let target = nearest(&supported, dpi)
            .ok_or_else(|| Error::Unsupported("the device reported no DPI values".into()))?;
        let bytes = (target as u16).to_be_bytes();
        self.call(index, 3, &[0, bytes[0], bytes[1]])?;
        Ok(target)
    }

    /// Supported polling rates in Hz, highest first.
    pub fn report_rates(&mut self) -> Result<Vec<u32>> {
        let index = self.require(FEATURE_REPORT_RATE, "polling-rate")?;
        let mask = self.call(index, 0, &[])?[0];
        // Bit n set = (n + 1) ms supported.
        let mut rates: Vec<u32> = (0..8)
            .filter(|bit| mask & (1 << bit) != 0)
            .map(|bit| 1000 / (bit + 1))
            .collect();
        rates.sort_unstable_by(|a, b| b.cmp(a));
        Ok(rates)
    }

    pub fn report_rate(&mut self) -> Result<u32> {
        let index = self.require(FEATURE_REPORT_RATE, "polling-rate")?;
        let ms = u32::from(self.call(index, 1, &[])?[0]).max(1);
        Ok(1000 / ms)
    }

    /// Sets the polling rate, snapping to the nearest supported rate.
    pub fn set_report_rate(&mut self, hz: u32) -> Result<u32> {
        let index = self.require(FEATURE_REPORT_RATE, "polling-rate")?;
        let target = nearest(&self.report_rates()?, hz)
            .ok_or_else(|| Error::Unsupported("the device reported no polling rates".into()))?;
        self.call(index, 2, &[(1000 / target) as u8])?;
        Ok(target)
    }

    /// Battery level, from whichever battery feature the device has. `None` for wired-only mice.
    pub fn battery(&mut self) -> Result<Option<Battery>> {
        if let Some(index) = self.feature(FEATURE_UNIFIED_BATTERY)? {
            // GetStatus: [percent, level flags, charging status, external power]
            let reply = self.call(index, 1, &[])?;
            return Ok(Some(Battery {
                percent: reply[0].min(100),
                charging: matches!(reply[2], 1 | 2),
            }));
        }
        if let Some(index) = self.feature(FEATURE_BATTERY_STATUS)? {
            // GetBatteryLevelStatus: [level %, next level %, status]
            let reply = self.call(index, 0, &[])?;
            return Ok(Some(Battery {
                percent: reply[0].min(100),
                charging: matches!(reply[2], 1..=3),
            }));
        }
        if let Some(index) = self.feature(FEATURE_BATTERY_VOLTAGE)? {
            // GetBatteryVoltage: [mV hi, mV lo, flags]; bit 7 of flags = charging.
            let reply = self.call(index, 0, &[])?;
            let millivolts = u16::from_be_bytes([reply[0], reply[1]]);
            return Ok(Some(Battery {
                percent: percent_from_millivolts(millivolts),
                charging: reply[2] & 0x80 != 0,
            }));
        }
        Ok(None)
    }
}

/// Li-ion discharge curve used by Logitech's own software for voltage-only devices.
pub fn percent_from_millivolts(mv: u16) -> u8 {
    const CURVE: &[(u16, u8)] = &[
        (4186, 100),
        (4067, 90),
        (3989, 80),
        (3922, 70),
        (3859, 60),
        (3811, 50),
        (3778, 40),
        (3751, 30),
        (3717, 20),
        (3671, 10),
        (3646, 5),
        (3579, 2),
        (3500, 0),
    ];
    if mv >= CURVE[0].0 {
        return 100;
    }
    for pair in CURVE.windows(2) {
        let ((hi_mv, hi_pct), (lo_mv, lo_pct)) = (pair[0], pair[1]);
        if mv >= lo_mv {
            let span = f32::from(hi_mv - lo_mv);
            let t = f32::from(mv - lo_mv) / span;
            return (f32::from(lo_pct) + t * f32::from(hi_pct - lo_pct)).round() as u8;
        }
    }
    0
}

fn nearest(values: &[u32], wanted: u32) -> Option<u32> {
    values
        .iter()
        .copied()
        .min_by_key(|value| value.abs_diff(wanted))
}

fn hidpp_error(code: u8) -> Error {
    let reason = match code {
        1 => "unknown",
        2 => "invalid argument",
        3 => "out of range",
        4 => "hardware error",
        5 => "Logitech internal",
        6 => "invalid feature index",
        7 => "invalid function",
        8 => "busy",
        9 => "unsupported",
        _ => "error",
    };
    match code {
        2 | 3 => Error::InvalidValue(format!("device rejected the value ({reason})")),
        9 => Error::Unsupported("the device doesn't support this".into()),
        _ => Error::Hid(format!("HID++ {reason} (code {code})")),
    }
}

#[cfg(test)]
pub(crate) mod sim {
    //! A simulated HID++ 2.0 mouse, modelled on a G502 HERO / Lightspeed.

    use super::*;
    use std::collections::VecDeque;

    pub struct SimMouse {
        pub index: u8,
        pub features: Vec<u16>,
        pub name: String,
        /// Raw DPI list as the device encodes it.
        pub dpi_words: Vec<u16>,
        pub dpi: u16,
        pub rate_mask: u8,
        pub rate_ms: u8,
        pub millivolts: Option<u16>,
        pub queue: VecDeque<[u8; REPORT_LEN]>,
        /// Inject a notification before every reply, as real devices do.
        pub noisy: bool,
    }

    impl SimMouse {
        pub fn g502_hero() -> Self {
            Self {
                index: DIRECT_INDEX,
                features: vec![
                    FEATURE_ROOT,
                    0x0001,
                    FEATURE_NAME,
                    FEATURE_ADJUSTABLE_DPI,
                    FEATURE_REPORT_RATE,
                ],
                name: "G502 HERO Gaming Mouse".into(),
                // 100, then 100..=25600 in steps of 50 (as a G502 HERO reports it)
                dpi_words: vec![100, 0xe000 | 50, 25_600],
                dpi: 1_600,
                rate_mask: 0b1000_1011, // 1, 2, 4, 8 ms
                rate_ms: 1,
                millivolts: None,
                queue: VecDeque::new(),
                noisy: true,
            }
        }

        pub fn g502_lightspeed() -> Self {
            let mut mouse = Self::g502_hero();
            mouse.index = 1;
            mouse.name = "G502 LIGHTSPEED Wireless Gaming Mouse".into();
            mouse.features.push(FEATURE_BATTERY_VOLTAGE);
            mouse.millivolts = Some(3_900);
            mouse
        }

        fn reply(&mut self, request: &[u8; REPORT_LEN], payload: &[u8]) {
            let mut out = [0u8; REPORT_LEN];
            out[0] = REPORT_LONG;
            out[1] = self.index;
            out[2] = request[2];
            out[3] = request[3];
            out[4..4 + payload.len()].copy_from_slice(payload);
            self.queue.push_back(out);
        }

        fn error(&mut self, request: &[u8; REPORT_LEN], code: u8) {
            let mut out = [0u8; REPORT_LEN];
            out[0] = REPORT_LONG;
            out[1] = self.index;
            out[2] = 0xff;
            out[3] = request[2];
            out[4] = request[3];
            out[5] = code;
            self.queue.push_back(out);
        }
    }

    impl Transport for SimMouse {
        fn write(&mut self, request: &[u8; REPORT_LEN]) -> Result<()> {
            if self.noisy {
                // A button notification (software id 0) the client must skip.
                let mut note = [0u8; REPORT_LEN];
                note[0] = REPORT_LONG;
                note[1] = self.index;
                note[2] = 3;
                note[3] = 0x00;
                self.queue.push_back(note);
            }
            if request[1] != self.index {
                let mut out = [0u8; REPORT_LEN];
                out[0] = 0x10;
                out[1] = request[1];
                out[2] = 0x8f;
                out[3] = request[2];
                out[5] = 0x08; // unknown device
                self.queue.push_back(out);
                return Ok(());
            }
            let feature = request[2] as usize;
            let function = request[3] >> 4;
            let Some(&id) = self.features.get(feature) else {
                self.error(request, 6);
                return Ok(());
            };
            match (id, function) {
                (FEATURE_ROOT, 0) => {
                    let wanted = u16::from_be_bytes([request[4], request[5]]);
                    let index = self.features.iter().position(|f| *f == wanted).unwrap_or(0);
                    self.reply(request, &[index as u8]);
                }
                (FEATURE_ROOT, 1) => self.reply(request, &[4, 2, request[6]]),
                (FEATURE_NAME, 0) => {
                    let len = self.name.len() as u8;
                    self.reply(request, &[len]);
                }
                (FEATURE_NAME, 1) => {
                    let start = usize::from(request[4]);
                    let bytes = self.name.as_bytes();
                    let end = (start + 16).min(bytes.len());
                    let chunk = bytes[start..end].to_vec();
                    self.reply(request, &chunk);
                }
                (FEATURE_ADJUSTABLE_DPI, 1) => {
                    let mut payload = vec![0u8];
                    for word in &self.dpi_words {
                        payload.extend_from_slice(&word.to_be_bytes());
                    }
                    self.reply(request, &payload);
                }
                (FEATURE_ADJUSTABLE_DPI, 2) => {
                    let mut payload = vec![0u8];
                    payload.extend_from_slice(&self.dpi.to_be_bytes());
                    self.reply(request, &payload);
                }
                (FEATURE_ADJUSTABLE_DPI, 3) => {
                    let value = u16::from_be_bytes([request[5], request[6]]);
                    if !(100..=25_600).contains(&value) || !value.is_multiple_of(50) && value != 100
                    {
                        self.error(request, 2);
                    } else {
                        self.dpi = value;
                        self.reply(request, &[0]);
                    }
                }
                (FEATURE_REPORT_RATE, 0) => {
                    let mask = self.rate_mask;
                    self.reply(request, &[mask]);
                }
                (FEATURE_REPORT_RATE, 1) => {
                    let ms = self.rate_ms;
                    self.reply(request, &[ms]);
                }
                (FEATURE_REPORT_RATE, 2) => {
                    self.rate_ms = request[4];
                    self.reply(request, &[]);
                }
                (FEATURE_BATTERY_VOLTAGE, 0) => {
                    let mv = self.millivolts.unwrap_or(0).to_be_bytes();
                    self.reply(request, &[mv[0], mv[1], 0]);
                }
                _ => self.error(request, 7),
            }
            Ok(())
        }

        fn read(&mut self, _timeout: Duration) -> Result<Option<[u8; REPORT_LEN]>> {
            Ok(self.queue.pop_front())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::sim::SimMouse;
    use super::*;

    #[test]
    fn reads_name_dpi_and_polling_from_a_g502() {
        let mut mouse = HidppDevice::new(SimMouse::g502_hero(), DIRECT_INDEX);
        assert_eq!(mouse.ping().unwrap(), 4);
        assert_eq!(
            mouse.name().unwrap().as_deref(),
            Some("G502 HERO Gaming Mouse")
        );
        let dpis = mouse.dpi_list().unwrap();
        assert_eq!(dpis.first(), Some(&100));
        assert_eq!(dpis.last(), Some(&25_600));
        assert!(dpis.contains(&1_600) && dpis.contains(&150));
        assert_eq!(mouse.dpi().unwrap(), 1_600);
        assert_eq!(mouse.report_rates().unwrap(), vec![1000, 500, 250, 125]);
        assert_eq!(mouse.report_rate().unwrap(), 1000);
        assert_eq!(mouse.battery().unwrap(), None);
    }

    #[test]
    fn writes_snap_to_supported_values() {
        let mut mouse = HidppDevice::new(SimMouse::g502_hero(), DIRECT_INDEX);
        assert_eq!(mouse.set_dpi(812).unwrap(), 800);
        assert_eq!(mouse.dpi().unwrap(), 800);
        assert_eq!(mouse.set_report_rate(600).unwrap(), 500);
        assert_eq!(mouse.report_rate().unwrap(), 500);
    }

    #[test]
    fn wireless_battery_comes_from_voltage() {
        let mut mouse = HidppDevice::new(SimMouse::g502_lightspeed(), 1);
        let battery = mouse.battery().unwrap().unwrap();
        assert!((60..=75).contains(&battery.percent), "{}", battery.percent);
        assert!(!battery.charging);
    }

    #[test]
    fn empty_receiver_slots_and_missing_features_are_clean_errors() {
        let mut nobody = HidppDevice::new(SimMouse::g502_lightspeed(), 2);
        assert!(nobody.ping().is_err());
        let mut mouse = HidppDevice::new(SimMouse::g502_hero(), DIRECT_INDEX);
        assert!(mouse.feature(FEATURE_UNIFIED_BATTERY).unwrap().is_none());
        let mut no_dpi = SimMouse::g502_hero();
        no_dpi.features.retain(|f| *f != FEATURE_ADJUSTABLE_DPI);
        let mut no_dpi = HidppDevice::new(no_dpi, DIRECT_INDEX);
        assert!(matches!(no_dpi.set_dpi(800), Err(Error::Unsupported(_))));
    }

    #[test]
    fn voltage_curve_is_monotonic_and_bounded() {
        assert_eq!(percent_from_millivolts(4_300), 100);
        assert_eq!(percent_from_millivolts(3_400), 0);
        let mut last = 0;
        for mv in (3_400..=4_300).step_by(10) {
            let pct = percent_from_millivolts(mv);
            assert!(pct >= last);
            last = pct;
        }
    }
}
