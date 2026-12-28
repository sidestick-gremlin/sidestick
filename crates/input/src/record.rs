//! The raw recorder's pure part (`sidestick record`): every HID input report of one device, as it comes, to a CSV. What a
//! report becomes (its axes normalized as DirectInput does, the buttons down, its bytes in hex), the file's lines and the
//! summary that tells whether the recording can be trusted. The reading itself is Windows' (`hid_record`).

use std::time::Duration;

/// One value field of the input reports, as the device describes it (HID's "value caps").
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AxisCap {
    /// Its column: `X`, `Ry`, `Slider`… or `page:usage` for one we don't name.
    pub name: String,
    pub page: u16,
    pub usage: u16,
    /// The report it lives in (0: the device has one report only).
    pub report_id: u8,
    pub min: i32,
    pub max: i32,
    pub bits: u16,
}

impl AxisCap {
    /// Its logical range as the device means it: a max below its min means an unsigned field over its full width
    /// (a descriptor that says 0 … -1 for a 16-bit axis).
    pub fn range(&self) -> (i64, i64) {
        match self.max < self.min {
            true => (0, (1i64 << self.bits.min(32)) - 1),
            false => (i64::from(self.min), i64::from(self.max)),
        }
    }

    /// A raw value on -1 … 1, as DirectInput reads it with our range (its logical range stretched).
    pub fn normalize(&self, raw: u32) -> f64 {
        let (lo, hi) = self.range();
        // A signed field (min below 0): the raw bits are two's complement over its width.
        let value = match lo < 0 && self.bits > 0 && self.bits < 32 {
            true => {
                let shift = 32 - u32::from(self.bits);
                i64::from(((raw << shift) as i32) >> shift)
            }
            false => i64::from(raw),
        };
        if hi <= lo {
            return 0.0;
        }
        let t = (value - lo) as f64 / (hi - lo) as f64;
        (t * 2.0 - 1.0).clamp(-1.0, 1.0)
    }
}

/// The name of a Generic Desktop usage (page 1) we know, else `page:usage` in hex.
pub fn usage_name(page: u16, usage: u16) -> String {
    let known = match (page, usage) {
        (1, 0x30) => "X",
        (1, 0x31) => "Y",
        (1, 0x32) => "Z",
        (1, 0x33) => "Rx",
        (1, 0x34) => "Ry",
        (1, 0x35) => "Rz",
        (1, 0x36) => "Slider",
        (1, 0x37) => "Dial",
        (1, 0x38) => "Wheel",
        (1, 0x39) => "Hat",
        _ => "",
    };
    match known {
        "" => format!("{page:X}:{usage:X}"),
        k => k.to_string(),
    }
}

/// One report as read: when it came, its report ID, each axis's raw value (`None`: not in this report), the buttons
/// down, its bytes.
#[derive(Debug, Clone, PartialEq)]
pub struct Report {
    pub at: Duration,
    pub report_id: u8,
    pub raw: Vec<Option<u32>>,
    pub buttons: Vec<u16>,
    pub bytes: Vec<u8>,
}

/// The file's header lines: the device, each axis's caps (so the raw values can be read again), the columns.
pub fn header(device: &str, path: Option<&str>, caps: &[AxisCap]) -> String {
    let mut out = format!("# SideStick record: {device}\n");
    if let Some(path) = path {
        out += &format!("# path: {path}\n");
    }
    for c in caps {
        let (lo, hi) = c.range();
        out += &format!(
            "# axis {}: page {:#X} usage {:#X}, report {}, {} bits, logical {lo} .. {hi}\n",
            c.name, c.page, c.usage, c.report_id, c.bits
        );
    }
    out += "# us: when the report came (its arrival, not the device's own time); n: its number; raw values, then each \
            on -1 .. 1; buttons down; the bytes\n";
    out += "us,n,report";
    for c in caps {
        out += &format!(",{}", c.name);
    }
    for c in caps {
        out += &format!(",{}_norm", c.name);
    }
    out += ",buttons,hex\n";
    out
}

/// One report's line. An axis not in this report: an empty cell, never a zero.
pub fn row(n: u64, r: &Report, caps: &[AxisCap]) -> String {
    let mut out = format!("{},{n},{}", r.at.as_micros(), r.report_id);
    for raw in &r.raw {
        out.push(',');
        if let Some(v) = raw {
            out += &v.to_string();
        }
    }
    for (raw, cap) in r.raw.iter().zip(caps) {
        out.push(',');
        if let Some(v) = raw {
            out += &format!("{:.5}", cap.normalize(*v));
        }
    }
    let buttons: Vec<String> = r.buttons.iter().map(u16::to_string).collect();
    out += &format!(",{},", buttons.join(" "));
    for b in &r.bytes {
        out += &format!("{b:02x}");
    }
    out.push('\n');
    out
}

/// What a recording shows of itself: how many reports, how fast, its longest gap, how many repeated the one before.
#[derive(Debug, Clone, PartialEq)]
pub struct Summary {
    pub reports: u64,
    pub seconds: f64,
    /// The median time between two reports (arrival: reports that waited in the buffer come together).
    pub median_interval: Option<Duration>,
    pub longest_gap: Option<Duration>,
    /// Reports whose bytes were the same as the one before (a device that reports at its rate, changed or not).
    pub unchanged: u64,
}

impl Summary {
    pub fn of(times: &[Duration], unchanged: u64, seconds: f64) -> Self {
        let mut gaps: Vec<Duration> = times
            .windows(2)
            .map(|w| w[1].saturating_sub(w[0]))
            .collect();
        let longest_gap = gaps.iter().max().copied();
        gaps.sort();
        Self {
            reports: times.len() as u64,
            seconds,
            median_interval: gaps.get(gaps.len() / 2).copied(),
            longest_gap,
            unchanged,
        }
    }

    /// Reports per second over the whole recording.
    pub fn rate(&self) -> f64 {
        match self.seconds > 0.0 {
            true => self.reports as f64 / self.seconds,
            false => 0.0,
        }
    }

    /// The lines the command ends with (the CLI's English).
    pub fn lines(&self) -> String {
        let ms = |d: Option<Duration>| {
            d.map_or("-".to_string(), |d| {
                format!("{:.2} ms", d.as_secs_f64() * 1000.0)
            })
        };
        let share = match self.reports {
            0 => 0.0,
            n => self.unchanged as f64 * 100.0 / n as f64,
        };
        format!(
            "{} reports in {:.1} s: {:.0} a second, median interval {}, longest gap {}, {:.0} % the same as the one before",
            self.reports,
            self.seconds,
            self.rate(),
            ms(self.median_interval),
            ms(self.longest_gap),
            share
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cap(min: i32, max: i32, bits: u16) -> AxisCap {
        AxisCap {
            name: "Ry".into(),
            page: 1,
            usage: 0x34,
            report_id: 1,
            min,
            max,
            bits,
        }
    }

    #[test]
    fn a_value_is_normalized_over_its_logical_range() {
        let c = cap(0, 4095, 12);
        assert_eq!(c.normalize(0), -1.0);
        assert_eq!(c.normalize(4095), 1.0);
        assert!(c.normalize(2048).abs() < 0.001);
        // A max below its min: unsigned, the field's full width.
        let full = cap(0, -1, 16);
        assert_eq!(full.range(), (0, 65535));
        assert_eq!(full.normalize(65535), 1.0);
        // Signed: -2048 .. 2047 on 12 bits, the raw bits in two's complement.
        let signed = cap(-2048, 2047, 12);
        assert_eq!(signed.normalize(0x800), -1.0);
        assert_eq!(signed.normalize(0x7FF), 1.0);
        assert!(signed.normalize(0).abs() < 0.001);
    }

    #[test]
    fn an_axis_not_in_the_report_is_an_empty_cell() {
        let caps = vec![
            cap(0, 4095, 12),
            AxisCap {
                name: "X".into(),
                usage: 0x30,
                ..cap(0, 4095, 12)
            },
        ];
        let r = Report {
            at: Duration::from_micros(1500),
            report_id: 1,
            raw: vec![Some(4095), None],
            buttons: vec![1, 25],
            bytes: vec![0x01, 0xff, 0x0f],
        };
        assert_eq!(row(7, &r, &caps), "1500,7,1,4095,,1.00000,,1 25,01ff0f\n");
        let h = header("WarBRD", Some(r"\\?\hid#vid_3344"), &caps);
        assert!(
            h.contains("# axis Ry: page 0x1 usage 0x34, report 1, 12 bits, logical 0 .. 4095"),
            "{h}"
        );
        assert!(
            h.ends_with("us,n,report,Ry,X,Ry_norm,X_norm,buttons,hex\n"),
            "{h}"
        );
    }

    #[test]
    fn the_summary_tells_the_rate_and_the_longest_gap() {
        let ms = Duration::from_millis;
        let times = [ms(0), ms(1), ms(2), ms(3), ms(13), ms(14)];
        let s = Summary::of(&times, 2, 0.014);
        assert_eq!(s.reports, 6);
        assert_eq!(s.median_interval, Some(ms(1)));
        assert_eq!(s.longest_gap, Some(ms(10)));
        assert!(s.lines().contains("longest gap 10.00 ms"), "{}", s.lines());
        assert!(s.lines().contains("33 % the same"), "{}", s.lines());
        assert_eq!(Summary::of(&[], 0, 0.0).median_interval, None);
        assert_eq!(usage_name(1, 0x34), "Ry");
        assert_eq!(usage_name(2, 0xC5), "2:C5");
    }
}
