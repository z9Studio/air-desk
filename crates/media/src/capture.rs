use vexel_core::CoreError;
use vexel_proto::MonitorInfo;
use xcap::Monitor;

/// Raw captured desktop frame in BGRA pixel order (ready for GPUI `RenderImage` upload).
#[derive(Debug, Clone)]
pub struct CapturedFrame {
    pub width: u32,
    pub height: u32,
    pub origin_x: i32,
    pub origin_y: i32,
    pub bgra: Vec<u8>,
}

/// Abstract screen capture source (OS monitor or headless synthetic frame generator).
pub trait ScreenCapturer: Send {
    fn dimensions(&self) -> (u32, u32);
    fn logical_dimensions(&self) -> (u32, u32) {
        self.dimensions()
    }
    fn origin(&self) -> (i32, i32);
    fn monitors(&self) -> Vec<MonitorInfo> {
        Vec::new()
    }
    fn switch_monitor(&mut self, _index: u8) -> Result<(), CoreError> {
        Ok(())
    }
    fn capture_bgra(&mut self) -> Result<CapturedFrame, CoreError>;
}

/// Cross-platform monitor capturer powered by `xcap` (`ScreenCaptureKit` / DXGI / `PipeWire` / X11).
pub struct XcapCapturer {
    monitor: Monitor,
    origin_x: i32,
    origin_y: i32,
    width: u32,
    height: u32,
}

impl XcapCapturer {
    /// Lists all active OS displays with geometry metadata.
    #[must_use]
    pub fn list_monitors() -> Vec<MonitorInfo> {
        let Ok(monitors) = Monitor::all() else {
            return Vec::new();
        };
        monitors
            .into_iter()
            .enumerate()
            .filter_map(|(i, m)| {
                let index = u8::try_from(i).ok()?;
                let name = m.name().unwrap_or_else(|_| format!("Display {}", i + 1));
                let width = m.width().unwrap_or(1920);
                let height = m.height().unwrap_or(1080);
                let is_primary = m.is_primary().unwrap_or(i == 0);
                Some(MonitorInfo {
                    index,
                    name,
                    width,
                    height,
                    is_primary,
                })
            })
            .collect()
    }

    /// Opens the display at `index` (falling back to primary/first display).
    pub fn by_index(index: usize) -> Result<Self, CoreError> {
        let monitors = Monitor::all().map_err(|err| CoreError::Media(err.to_string()))?;
        let monitor = monitors
            .get(index)
            .cloned()
            .or_else(|| monitors.into_iter().next())
            .ok_or_else(|| CoreError::Media("no active monitor found".to_owned()))?;
        Ok(Self::from_monitor(monitor))
    }

    /// Opens the primary monitor (or first available display).
    pub fn primary() -> Result<Self, CoreError> {
        let monitors = Monitor::all().map_err(|err| CoreError::Media(err.to_string()))?;
        let monitor = monitors
            .iter()
            .find(|m| m.is_primary().unwrap_or(false))
            .cloned()
            .or_else(|| monitors.into_iter().next())
            .ok_or_else(|| CoreError::Media("no active monitor found".to_owned()))?;
        Ok(Self::from_monitor(monitor))
    }

    fn from_monitor(monitor: Monitor) -> Self {
        let origin_x = monitor.x().unwrap_or(0);
        let origin_y = monitor.y().unwrap_or(0);
        let width = monitor.width().unwrap_or(1920);
        let height = monitor.height().unwrap_or(1080);
        Self {
            monitor,
            origin_x,
            origin_y,
            width,
            height,
        }
    }
}

impl ScreenCapturer for XcapCapturer {
    fn dimensions(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    fn origin(&self) -> (i32, i32) {
        (self.origin_x, self.origin_y)
    }

    fn monitors(&self) -> Vec<MonitorInfo> {
        Self::list_monitors()
    }

    fn switch_monitor(&mut self, index: u8) -> Result<(), CoreError> {
        let next = Self::by_index(usize::from(index))?;
        *self = next;
        Ok(())
    }

    fn capture_bgra(&mut self) -> Result<CapturedFrame, CoreError> {
        let rgba = self
            .monitor
            .capture_image()
            .map_err(|err| CoreError::Media(format!("screen capture failed: {err}")))?;
        let width = rgba.width();
        let height = rgba.height();

        let mut bgra = rgba.into_raw();
        rgba_to_bgra_in_place(&mut bgra);

        Ok(CapturedFrame {
            width,
            height,
            origin_x: self.origin_x,
            origin_y: self.origin_y,
            bgra,
        })
    }
}

/// Converts RGBA bytes into GPUI-native BGRA bytes in place.
pub fn rgba_to_bgra_in_place(bytes: &mut [u8]) {
    let (pixels, _) = bytes.as_chunks_mut::<4>();
    for px in pixels {
        px.swap(0, 2);
    }
}

/// Deterministic animated BGRA capturer for headless tests and offline loopback verification.
pub struct SyntheticCapturer {
    width: u32,
    height: u32,
    tick: u32,
}

impl SyntheticCapturer {
    /// Creates a synthetic capturer with the given dimensions.
    #[must_use]
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            tick: 0,
        }
    }
}

impl ScreenCapturer for SyntheticCapturer {
    fn dimensions(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    fn origin(&self) -> (i32, i32) {
        (0, 0)
    }

    fn capture_bgra(&mut self) -> Result<CapturedFrame, CoreError> {
        self.tick = self.tick.wrapping_add(1);
        let len = (self.width as usize)
            .saturating_mul(self.height as usize)
            .saturating_mul(4);
        let mut bgra = vec![24u8; len];
        let bar_x = (self.tick.saturating_mul(17)) % self.width.max(1);

        for y in 0..self.height {
            for x in 0..self.width {
                let idx = ((y * self.width + x) * 4) as usize;
                let near_bar = x.abs_diff(bar_x) < 28;
                if near_bar {
                    bgra[idx] = 246;
                    bgra[idx + 1] = 130;
                    bgra[idx + 2] = 59;
                    bgra[idx + 3] = 255;
                } else {
                    bgra[idx] = ((x + y) & 0x1F) as u8;
                    bgra[idx + 1] = 18;
                    bgra[idx + 2] = 20;
                    bgra[idx + 3] = 255;
                }
            }
        }

        Ok(CapturedFrame {
            width: self.width,
            height: self.height,
            origin_x: 0,
            origin_y: 0,
            bgra,
        })
    }
}
