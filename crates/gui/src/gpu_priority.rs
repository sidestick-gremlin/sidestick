//! The window's GPU priority: while one of our windows has the focus, our drawing goes before the game's in the GPU's
//! queue; once the focus goes back to the game, it
//! waits its turn again. In a first flight the game held 85-95 % of the GPU and every redraw of ours waited
//! seconds behind it. Windows' scheduler class for the whole process (`D3DKMTSetProcessSchedulingPriorityClass`):
//! "high" is the highest a program may ask without admin rights ("realtime" needs them, and we never ask it).

use windows_sys::Wdk::Graphics::Direct3D::{
    D3DKMT_SCHEDULINGPRIORITYCLASS, D3DKMT_SCHEDULINGPRIORITYCLASS_HIGH,
    D3DKMT_SCHEDULINGPRIORITYCLASS_NORMAL, D3DKMTGetProcessSchedulingPriorityClass,
    D3DKMTSetProcessSchedulingPriorityClass,
};
use windows_sys::Win32::System::Threading::GetCurrentProcess;

/// Our GPU priority follows the focus: asked on each change only. Off (`[gui] gpu_priority = false`, to
/// rule it out after a GPU crash): never asked of Windows at all, not even as a window ends.
#[derive(Debug)]
pub struct GpuPriority {
    off: bool,
    /// Off said once in the session log, at the window's first frame.
    said_off: bool,
    /// What Windows holds as far as we know: `None` until this window first asks (a window opened
    /// behind the game after one that closed while focused must still ask for normal).
    high: Option<bool>,
    /// Windows refused "high" once: not asked again this session (said once in the session log).
    refused_high: bool,
    /// Windows refused going back to "normal": said once, then asked again each frame until it takes (never stay high
    /// with the game in front).
    said_stuck: bool,
}

impl GpuPriority {
    /// `on`: `[gui] gpu_priority`.
    pub fn new(on: bool) -> Self {
        Self {
            off: !on,
            said_off: false,
            high: None,
            refused_high: false,
            said_stuck: false,
        }
    }

    /// Called each frame with whether one of our windows has the focus; returns a line for the session log when
    /// something worth saying happened.
    pub fn follow(&mut self, focused: bool) -> Option<String> {
        if self.off {
            return (!std::mem::replace(&mut self.said_off, true)).then(|| {
                "gpu priority: off (settings: gpu_priority = false), never asked".to_string()
            });
        }
        if self.high == Some(focused) || (focused && self.refused_high) {
            return None;
        }
        let class = if focused {
            D3DKMT_SCHEDULINGPRIORITYCLASS_HIGH
        } else {
            D3DKMT_SCHEDULINGPRIORITYCLASS_NORMAL
        };
        // SAFETY: our own process's pseudo-handle and a plain value.
        let status = unsafe { D3DKMTSetProcessSchedulingPriorityClass(GetCurrentProcess(), class) };
        if status < 0 {
            if focused {
                self.refused_high = true;
                return Some(format!(
                    "gpu priority: Windows refused high (0x{:08X}): the window draws at normal priority",
                    status as u32
                ));
            }
            // Still high: asked again next frame.
            if std::mem::replace(&mut self.said_stuck, true) {
                return None;
            }
            return Some(format!(
                "gpu priority: Windows refused normal (0x{:08X}): still high, asked again each frame",
                status as u32
            ));
        }
        self.said_stuck = false;
        self.high = Some(focused);
        // Read back, so the session log says what Windows holds, not what we asked.
        let mut now: D3DKMT_SCHEDULINGPRIORITYCLASS = -1;
        // SAFETY: as above, `now` a valid out pointer.
        unsafe { D3DKMTGetProcessSchedulingPriorityClass(GetCurrentProcess(), &mut now) };
        Some(format!(
            "gpu priority: {} ({})",
            name(now),
            if focused {
                "our window has the focus"
            } else {
                "focus elsewhere"
            }
        ))
    }
}

impl Drop for GpuPriority {
    /// A window ends (to the tray, or a crash): back to normal, since no window of ours has the focus now. The next window
    /// asks again at its first frame.
    fn drop(&mut self) {
        if !self.off && self.high != Some(false) {
            // SAFETY: as in `follow`.
            unsafe {
                D3DKMTSetProcessSchedulingPriorityClass(
                    GetCurrentProcess(),
                    D3DKMT_SCHEDULINGPRIORITYCLASS_NORMAL,
                )
            };
        }
    }
}

fn name(class: D3DKMT_SCHEDULINGPRIORITYCLASS) -> &'static str {
    match class {
        0 => "idle",
        1 => "below normal",
        2 => "normal",
        3 => "above normal",
        4 => "high",
        5 => "realtime",
        _ => "unknown",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn off_says_so_once_and_never_asks_windows() {
        let mut p = GpuPriority::new(false);
        let first = p.follow(true);
        assert!(first.is_some_and(|l| l.contains("off")));
        assert_eq!(p.follow(false), None);
        assert_eq!(p.follow(true), None);
        // Never asked: nothing to put back as it ends either.
        assert_eq!(p.high, None);
    }
}
