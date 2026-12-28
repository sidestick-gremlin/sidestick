//! The raw recorder's Windows part (`sidestick record`): one device's HID input reports, every one, as Windows hands
//! them to each reader, changed or not. Read only: opened for reading alongside DirectInput and VPC's software (each
//! reader gets every report), never written to, no feature report asked. vJoy's devices are refused.
//!
//! - Windows keeps a few reports per reader; raised to [`BUFFERS`] so a short stall of ours loses none.
//! - Read overlapped, a wait of [`WAIT`] at most: a device that sends nothing (a still stick that only reports on a
//!   change) never blocks the end.
//! - A report's time is when we got it: reports that waited in the buffer come together. The report count is the
//!   truth; the summary's median interval says the rate.

use std::io::Write;
use std::path::Path;
use std::time::{Duration, Instant};

use windows::Win32::Devices::HumanInterfaceDevice::{
    HIDP_CAPS, HIDP_STATUS_SUCCESS, HIDP_VALUE_CAPS, HidD_FreePreparsedData, HidD_GetPreparsedData,
    HidD_SetNumInputBuffers, HidP_GetCaps, HidP_GetUsageValue, HidP_GetUsages, HidP_GetValueCaps,
    HidP_Input, PHIDP_PREPARSED_DATA,
};
use windows::Win32::Foundation::{
    CloseHandle, ERROR_IO_PENDING, GENERIC_READ, HANDLE, WAIT_OBJECT_0,
};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAG_OVERLAPPED, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING, ReadFile,
};
use windows::Win32::System::IO::{CancelIo, GetOverlappedResult, OVERLAPPED};
use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};
use windows::core::PCWSTR;

use crate::record::{AxisCap, Report, Summary, header, row, usage_name};
use crate::{VJOY_PID, VJOY_VID};

/// Reports Windows keeps for us between two reads: half a second at 1 kHz.
const BUFFERS: u32 = 512;
/// The longest wait for one report before looking at the clock and the stop again.
const WAIT: u32 = 100;
/// HID's Button page.
const BUTTONS: u16 = 9;

#[derive(Debug)]
struct Handle(HANDLE);

impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

#[derive(Debug)]
struct Parsed(PHIDP_PREPARSED_DATA);

impl Drop for Parsed {
    fn drop(&mut self) {
        unsafe {
            let _ = HidD_FreePreparsedData(self.0);
        }
    }
}

/// Records `path`'s input reports into `out` for `seconds` (or until `stop`), then says how it went.
pub fn record(
    device: &str,
    path: &str,
    seconds: f64,
    out: &Path,
    stop: &dyn Fn() -> bool,
) -> Result<Summary, String> {
    let mut reader = Reader::open(path)?;
    let mut file = std::io::BufWriter::new(
        std::fs::File::create(out).map_err(|e| format!("{}: {e}", out.display()))?,
    );
    let io = |e: std::io::Error| format!("{}: {e}", out.display());
    file.write_all(header(device, Some(path), &reader.axes).as_bytes())
        .map_err(io)?;
    let until = Duration::from_secs_f64(seconds);
    let read = reader.read(&mut file, Some(until), stop, &mut |_| {})?;
    file.flush().map_err(io)?;
    Ok(Summary::of(
        &read.times,
        read.unchanged,
        reader.started.elapsed().as_secs_f64(),
    ))
}

/// One device opened for reading its input reports, read in parts (the probe's steps write one file).
#[derive(Debug)]
pub struct Reader {
    handle: Handle,
    preparsed: Parsed,
    /// Each value field of its input reports.
    pub axes: Vec<AxisCap>,
    event: Handle,
    buffer: Vec<u8>,
    /// When it was opened: every report's time counts from here, part after part.
    pub started: Instant,
    /// Reports read so far, all parts together (each line's number).
    pub count: u64,
    last: Option<Vec<u8>>,
}

/// What one part read: each report's time, and how many repeated the one before.
#[derive(Debug)]
pub struct Read {
    pub times: Vec<Duration>,
    pub unchanged: u64,
}

impl Reader {
    /// Opens `path` for reading, beside whatever else reads it. vJoy's devices are refused.
    pub fn open(path: &str) -> Result<Reader, String> {
        let lower = path.to_ascii_lowercase();
        if lower.contains(&format!("vid_{VJOY_VID:04x}&pid_{VJOY_PID:04x}")) {
            return Err("that's a vJoy device: an output, never read here".into());
        }
        let wide: Vec<u16> = path.encode_utf16().chain([0]).collect();
        let handle = unsafe {
            CreateFileW(
                PCWSTR(wide.as_ptr()),
                GENERIC_READ.0,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                None,
                OPEN_EXISTING,
                FILE_FLAG_OVERLAPPED,
                None,
            )
        }
        .map_err(|e| {
            format!(
                "can't open it for reading ({e}): hidden by HidHide from this exe, or unplugged?"
            )
        })?;
        let handle = Handle(handle);
        unsafe {
            if !HidD_SetNumInputBuffers(handle.0, BUFFERS) {
                eprintln!(
                    "(Windows kept its own buffer size: a long stall of ours could lose reports)"
                );
            }
        }
        let mut preparsed = PHIDP_PREPARSED_DATA::default();
        if !unsafe { HidD_GetPreparsedData(handle.0, &mut preparsed) } {
            return Err("Windows didn't describe its reports".into());
        }
        let preparsed = Parsed(preparsed);
        let mut caps = HIDP_CAPS::default();
        if unsafe { HidP_GetCaps(preparsed.0, &mut caps) } != HIDP_STATUS_SUCCESS {
            return Err("Windows didn't describe its reports".into());
        }
        let axes = axis_caps(&preparsed, caps.NumberInputValueCaps);
        let event = unsafe { CreateEventW(None, true, false, PCWSTR::null()) }
            .map_err(|e| format!("CreateEvent: {e}"))?;
        let len = usize::from(caps.InputReportByteLength);
        Ok(Reader {
            handle,
            preparsed,
            axes,
            event: Handle(event),
            buffer: vec![0u8; len.max(1)],
            started: Instant::now(),
            count: 0,
            last: None,
        })
    }

    /// Reads every report into `out`, one line each, until `until` after the reader opened (None: no end) or `stop`;
    /// `seen` gets each report as it comes.
    pub fn read(
        &mut self,
        out: &mut dyn Write,
        until: Option<Duration>,
        stop: &dyn Fn() -> bool,
        seen: &mut dyn FnMut(&Report),
    ) -> Result<Read, String> {
        let over = |started: Instant| until.is_some_and(|u| started.elapsed() >= u) || stop();
        let len = self.buffer.len();
        let mut read = Read {
            times: Vec::new(),
            unchanged: 0,
        };
        'reading: while !over(self.started) {
            let mut overlapped = OVERLAPPED {
                hEvent: self.event.0,
                ..Default::default()
            };
            let r = unsafe {
                ReadFile(
                    self.handle.0,
                    Some(&mut self.buffer),
                    None,
                    Some(&mut overlapped),
                )
            };
            if let Err(e) = r
                && e.code() != ERROR_IO_PENDING.to_hresult()
            {
                return Err(format!("reading stopped: {e} (unplugged?)"));
            }
            // Wait for it, looking at the clock and the stop meanwhile.
            loop {
                if unsafe { WaitForSingleObject(self.event.0, WAIT) } == WAIT_OBJECT_0 {
                    break;
                }
                if over(self.started) {
                    // Waited for once cancelled: the read still owns `overlapped` (on this stack) and the event
                    // until it ends, and a late end would land in the next read.
                    // A driver that never ends a cancelled read would hang this wait: accepted, only `record` and the
                    // probe read here, never the engine nor its shutdown.
                    unsafe {
                        let _ = CancelIo(self.handle.0);
                        let mut got = 0u32;
                        let _ = GetOverlappedResult(self.handle.0, &overlapped, &mut got, true);
                    }
                    break 'reading;
                }
            }
            let mut got = 0u32;
            if let Err(e) =
                unsafe { GetOverlappedResult(self.handle.0, &overlapped, &mut got, false) }
            {
                return Err(format!("reading stopped: {e} (unplugged?)"));
            }
            let at = self.started.elapsed();
            let bytes = self.buffer[..(got as usize).min(len)].to_vec();
            if self.last.as_ref() == Some(&bytes) {
                read.unchanged += 1;
            }
            let report = parse(
                &self.preparsed,
                &self.axes,
                &mut self.buffer[..len],
                at,
                bytes.clone(),
            );
            out.write_all(row(self.count, &report, &self.axes).as_bytes())
                .map_err(|e| format!("writing: {e}"))?;
            seen(&report);
            self.count += 1;
            read.times.push(at);
            self.last = Some(bytes);
        }
        Ok(read)
    }
}

/// The value fields of the input reports, one per usage (a range of usages spread out).
fn axis_caps(preparsed: &Parsed, count: u16) -> Vec<AxisCap> {
    let mut values = vec![HIDP_VALUE_CAPS::default(); usize::from(count)];
    let mut n = count;
    if count == 0
        || unsafe { HidP_GetValueCaps(HidP_Input, values.as_mut_ptr(), &mut n, preparsed.0) }
            != HIDP_STATUS_SUCCESS
    {
        return Vec::new();
    }
    let mut out = Vec::new();
    for v in &values[..usize::from(n)] {
        let usages: Vec<u16> = unsafe {
            match v.IsRange {
                true => (v.Anonymous.Range.UsageMin..=v.Anonymous.Range.UsageMax).collect(),
                false => vec![v.Anonymous.NotRange.Usage],
            }
        };
        for usage in usages {
            out.push(AxisCap {
                name: usage_name(v.UsagePage, usage),
                page: v.UsagePage,
                usage,
                report_id: v.ReportID,
                min: v.LogicalMin,
                max: v.LogicalMax,
                bits: v.BitSize,
            });
        }
    }
    out
}

/// One report read: each axis's raw value (none when it lives in another report), the buttons down.
fn parse(
    preparsed: &Parsed,
    axes: &[AxisCap],
    report: &mut [u8],
    at: Duration,
    bytes: Vec<u8>,
) -> Report {
    let report_id = report.first().copied().unwrap_or(0);
    let raw = axes
        .iter()
        .map(|a| {
            let mut value = 0u32;
            let status = unsafe {
                HidP_GetUsageValue(
                    HidP_Input,
                    a.page,
                    None,
                    a.usage,
                    &mut value,
                    preparsed.0,
                    report,
                )
            };
            (status == HIDP_STATUS_SUCCESS).then_some(value)
        })
        .collect();
    let mut list = [0u16; 256];
    let mut n = list.len() as u32;
    let status = unsafe {
        HidP_GetUsages(
            HidP_Input,
            BUTTONS,
            None,
            list.as_mut_ptr(),
            &mut n,
            preparsed.0,
            report,
        )
    };
    let mut buttons = match status == HIDP_STATUS_SUCCESS {
        true => list[..n as usize].to_vec(),
        false => Vec::new(),
    };
    buttons.sort_unstable();
    Report {
        at,
        report_id,
        raw,
        buttons,
        bytes,
    }
}
