//! One-shot Windows screen selection. The overlay owns the frozen desktop
//! until release or cancellation. Only the selected pixels go to the OCR UI.
use super::*;
use windows_sys::Win32::{
    Graphics::{
        Dwm::{DWMWA_TRANSITIONS_FORCEDISABLED, DwmFlush, DwmSetWindowAttribute},
        Gdi::*,
    },
    UI::WindowsAndMessaging::*,
};
use winit::{
    dpi::{PhysicalPosition, PhysicalSize},
    event::MouseButton,
    raw_window_handle::{HasWindowHandle, RawWindowHandle},
    window::{CursorIcon, WindowLevel},
};

const FAILED: &str = "Screen capture unavailable. Try pasting an image.";
type Point = (usize, usize);
type Selection = Result<egui::ColorImage, &'static str>;

pub fn restore_without_focus(window: &Window, minimized: bool) {
    if let Ok(handle) = window.window_handle()
        && let RawWindowHandle::Win32(native) = handle.as_raw()
    {
        let mode = if minimized { SW_SHOWMINNOACTIVE } else { SW_SHOWNA };
        // The live winit window owns this handle. Preserve foreground focus.
        unsafe {
            ShowWindow(native.hwnd.get() as _, mode);
        }
    }
}

struct Snapshot {
    origin: PhysicalPosition<i32>,
    width: usize,
    height: usize,
    pixels: Vec<u32>,
}

impl Snapshot {
    fn desktop() -> Result<Self, &'static str> {
        use std::ptr::null_mut;
        // SAFETY: capture into a top-down, tightly packed 32-bit DIB of exactly
        // width * height pixels. Restore the selected bitmap before GetDIBits,
        // then release all GDI resources on both success and failure.
        unsafe {
            let x = GetSystemMetrics(SM_XVIRTUALSCREEN);
            let y = GetSystemMetrics(SM_YVIRTUALSCREEN);
            let w = GetSystemMetrics(SM_CXVIRTUALSCREEN);
            let h = GetSystemMetrics(SM_CYVIRTUALSCREEN);
            if w <= 0 || h <= 0 || i64::from(w) * i64::from(h) > 48_000_000 {
                return Err(FAILED);
            }
            let mut pixels = vec![0u32; w as usize * h as usize];
            let mut info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w,
                    biHeight: -h,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB,
                    ..Default::default()
                },
                ..Default::default()
            };
            DwmFlush();
            let screen = GetDC(null_mut());
            if screen.is_null() {
                return Err(FAILED);
            }
            let memory = CreateCompatibleDC(screen);
            let bitmap = CreateCompatibleBitmap(screen, w, h);
            let mut success = false;
            if !memory.is_null() && !bitmap.is_null() {
                let previous = SelectObject(memory, bitmap);
                if !previous.is_null() {
                    let copied = BitBlt(memory, 0, 0, w, h, screen, x, y, SRCCOPY | CAPTUREBLT);
                    SelectObject(memory, previous);
                    success = copied != 0
                        && GetDIBits(
                            memory,
                            bitmap,
                            0,
                            h as u32,
                            pixels.as_mut_ptr().cast(),
                            &mut info,
                            DIB_RGB_COLORS,
                        ) == h;
                }
            }
            if !bitmap.is_null() {
                DeleteObject(bitmap);
            }
            if !memory.is_null() {
                DeleteDC(memory);
            }
            ReleaseDC(null_mut(), screen);
            if !success {
                return Err(FAILED);
            }
            Ok(Self {
                origin: PhysicalPosition::new(x, y),
                width: w as usize,
                height: h as usize,
                pixels,
            })
        }
    }

    fn region(&self, a: Point, b: Point) -> Selection {
        let (x, y) = (a.0.min(b.0), a.1.min(b.1));
        let (w, h) = (a.0.abs_diff(b.0), a.1.abs_diff(b.1));
        if w < 4 || h < 4 || w * h > ocr::MAX_PIXELS {
            return Err("Select a smaller block of readable text.");
        }
        let mut pixels = Vec::with_capacity(w * h);
        for row in y..y + h {
            let start = row * self.width + x;
            pixels.extend(self.pixels[start..start + w].iter().map(|p| {
                let [b, g, r, _] = p.to_le_bytes();
                egui::Color32::from_rgb(r, g, b)
            }));
        }
        Ok(egui::ColorImage::new([w, h], pixels))
    }
}

pub struct Overlay {
    pub window: Arc<Window>,
    surface: softbuffer::Surface<Arc<Window>, Arc<Window>>,
    screen: Snapshot,
    cursor: Option<Point>,
    anchor: Option<Point>,
    opened: Instant,
    hint_exit: Option<Instant>,
    closing: Option<Instant>,
}

impl Overlay {
    pub fn start(events: &ActiveEventLoop) -> Result<Self, &'static str> {
        let screen = Snapshot::desktop()?;
        let size = PhysicalSize::new(screen.width as u32, screen.height as u32);
        let attrs = Window::default_attributes()
            .with_title("Kotoba • Drag to select text • Esc to cancel")
            .with_decorations(false)
            .with_resizable(false)
            .with_window_level(WindowLevel::AlwaysOnTop)
            .with_position(screen.origin)
            .with_inner_size(size)
            .with_visible(false);
        let window = Arc::new(events.create_window(attrs).map_err(|_| FAILED)?);
        if let Ok(handle) = window.window_handle()
            && let RawWindowHandle::Win32(native) = handle.as_raw()
        {
            // Disable the system zoom for this overlay only.
            let disabled = 1i32;
            unsafe {
                DwmSetWindowAttribute(
                    native.hwnd.get() as _,
                    DWMWA_TRANSITIONS_FORCEDISABLED as u32,
                    std::ptr::from_ref(&disabled).cast(),
                    size_of::<i32>() as u32,
                );
            }
        }
        let display = softbuffer::Context::new(window.clone()).map_err(|_| FAILED)?;
        let mut surface = softbuffer::Surface::new(&display, window.clone()).map_err(|_| FAILED)?;
        surface
            .resize(
                NonZeroU32::new(size.width).unwrap(),
                NonZeroU32::new(size.height).unwrap(),
            )
            .map_err(|_| FAILED)?;
        window.set_cursor(CursorIcon::Crosshair);
        let mut overlay = Self {
            window,
            surface,
            screen,
            cursor: None,
            anchor: None,
            opened: Instant::now(),
            hint_exit: None,
            closing: None,
        };
        // Show the frozen desktop before starting the dimming transition.
        overlay.paint().map_err(|_| FAILED)?;
        overlay.window.set_visible(true);
        overlay.window.focus_window();
        overlay.window.request_redraw();
        Ok(overlay)
    }

    fn finish(&mut self) {
        let _ = self.window.set_cursor_hittest(false);
        self.hint_exit.get_or_insert_with(Instant::now);
        self.anchor = None;
        self.closing = Some(Instant::now());
        self.window.request_redraw();
    }

    // Report the selection immediately while the overlay fades independently.
    pub fn event(&mut self, event: WindowEvent) -> Option<Option<Selection>> {
        if self.closing.is_some() && !matches!(event, WindowEvent::RedrawRequested) {
            return None;
        }
        match event {
            WindowEvent::CloseRequested
            | WindowEvent::Focused(false)
            | WindowEvent::KeyboardInput {
                event:
                    KeyEvent {
                        logical_key: Key::Named(NamedKey::Escape),
                        ..
                    },
                ..
            }
            | WindowEvent::MouseInput {
                button: MouseButton::Right,
                ..
            } => {
                self.finish();
                return Some(None);
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.cursor = Some((
                    (position.x as usize).min(self.screen.width),
                    (position.y as usize).min(self.screen.height),
                ));
                if self.anchor.is_some() {
                    self.window.request_redraw()
                }
            }
            WindowEvent::MouseInput {
                button: MouseButton::Left,
                state,
                ..
            } => {
                if state == ElementState::Pressed {
                    self.anchor = self.cursor;
                    if self.anchor.is_some() {
                        self.hint_exit.get_or_insert_with(Instant::now);
                    }
                    self.window.request_redraw();
                } else if let (Some(a), Some(b)) = (self.anchor.take(), self.cursor) {
                    self.finish();
                    return Some(Some(self.screen.region(a, b)));
                }
            }
            WindowEvent::RedrawRequested => {
                if self.paint().is_err() {
                    let active = self.closing.is_none();
                    self.closing = Some(Instant::now() - Duration::from_secs(1));
                    return active.then_some(Some(Err(FAILED)));
                }
            }
            _ => {}
        }
        None
    }

    pub fn closing(&self) -> bool {
        self.closing.is_some()
    }

    pub fn finished(&self) -> bool {
        self.closing.is_some() && self.dim_amount() == 0. && self.hint_position() == 0.
    }

    fn hint_position(&self) -> f64 {
        let end = self.hint_exit.unwrap_or_else(Instant::now);
        let entry = (end.duration_since(self.opened).as_secs_f64() / 0.3).min(1.);
        let mut position = 1. - (1. - entry).powi(3);
        if self.hint_exit.is_some() {
            let exit = (end.elapsed().as_secs_f64() / 0.3).min(1.);
            position *= (1. - exit).powi(3);
        }
        position
    }

    fn dim_amount(&self) -> f32 {
        const FADE: f32 = 0.14;
        if let Some(start) = &self.closing {
            let initial = (start.duration_since(self.opened).as_secs_f32() / FADE).min(1.);
            return (initial - start.elapsed().as_secs_f32() / FADE).max(0.);
        }
        (self.opened.elapsed().as_secs_f32() / FADE).min(1.)
    }

    fn paint(&mut self) -> Result<(), softbuffer::SoftBufferError> {
        let progress = self.dim_amount();
        let mut buffer = self.surface.buffer_mut()?;
        if progress < 1. {
            let scale = (256. - 128. * progress) as u32;
            for (dst, &pixel) in buffer.iter_mut().zip(&self.screen.pixels) {
                let rb = ((pixel & 0xff00ff) * scale >> 8) & 0xff00ff;
                let green = ((pixel & 0xff00) * scale >> 8) & 0xff00;
                *dst = rb | green;
            }
            self.window.request_redraw();
        } else {
            for (dst, &pixel) in buffer.iter_mut().zip(&self.screen.pixels) {
                *dst = (pixel & 0x00fefefe) >> 1;
            }
        }
        if let (Some(a), Some(b)) = (self.anchor, self.cursor) {
            let (left, right) = (a.0.min(b.0), a.0.max(b.0));
            let (top, bottom) = (a.1.min(b.1), a.1.max(b.1));
            for y in top..bottom {
                for x in left..right {
                    let i = y * self.screen.width + x;
                    buffer[i] = if y == top || y + 1 == bottom || x == left || x + 1 == right {
                        u32::from_be_bytes([0, style::RED.r(), style::RED.g(), style::RED.b()])
                    } else {
                        self.screen.pixels[i] & 0x00ffffff
                    };
                }
            }
        }
        self.window.pre_present_notify();
        buffer.present()?;
        if let Some(start) = self.closing {
            // Reveal the live desktop underneath the frozen snapshot.
            if let Ok(handle) = self.window.window_handle()
                && let RawWindowHandle::Win32(native) = handle.as_raw()
            {
                let hwnd = native.hwnd.get() as _;
                let alpha = (255. * (1. - start.elapsed().as_secs_f32() / 0.14).max(0.)) as u8;
                unsafe {
                    let flags = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
                    if flags & WS_EX_LAYERED == 0 {
                        SetWindowLongW(
                            hwnd,
                            GWL_EXSTYLE,
                            (flags | WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE) as i32,
                        );
                    }
                    SetLayeredWindowAttributes(hwnd, 0, alpha, LWA_ALPHA);
                }
            }
            if !self.finished() {
                self.window.request_redraw();
            }
        }
        let position = self.hint_position();
        if position > 0. {
            self.draw_hint(position);
            if position < 1. {
                self.window.request_redraw();
            }
        }
        Ok(())
    }

    fn draw_hint(&self, position: f64) {
        let Ok(handle) = self.window.window_handle() else {
            return;
        };
        let RawWindowHandle::Win32(native) = handle.as_raw() else {
            return;
        };
        let hwnd = native.hwnd.get() as _;
        let scale = self.window.scale_factor();
        let px = |n: f64| (n * scale).round() as i32;
        let center = self.screen.width as i32 / 2;
        let offset = px(68. * (position - 1.));
        let color = |c: egui::Color32| u32::from_le_bytes([c.r(), c.g(), c.b(), 0]);
        // Paint only on the overlay, leaving the original OCR pixels intact.
        unsafe {
            let dc = GetDC(hwnd);
            if dc.is_null() {
                return;
            }
            let font = CreateFontW(
                -px(16.),
                0,
                0,
                0,
                600,
                0,
                0,
                0,
                1,
                0,
                0,
                5,
                0,
                windows_sys::core::w!("Segoe UI"),
            );
            let previous = SelectObject(dc, font);
            let old_brush = SelectObject(dc, GetStockObject(DC_BRUSH));
            let pen = SelectObject(dc, GetStockObject(NULL_PEN));
            let panel = |left, top, right, bottom, radius, fill| {
                SetDCBrushColor(dc, color(fill));
                RoundRect(
                    dc,
                    center + px(left),
                    offset + px(top),
                    center + px(right),
                    offset + px(bottom),
                    px(radius),
                    px(radius),
                );
            };
            panel(-190., 20., 190., 68., 16., style::LINE);
            panel(-189., 21., 189., 67., 16., style::WHITE);
            panel(-178., 30., -123., 58., 12., style::PALE);
            SetBkMode(dc, TRANSPARENT as i32);
            SetTextAlign(dc, TA_CENTER);
            let label = |x, text: &str, ink| {
                let units: Vec<u16> = text.encode_utf16().collect();
                SetTextColor(dc, color(ink));
                TextOutW(
                    dc,
                    center + px(x),
                    offset + px(33.),
                    units.as_ptr(),
                    units.len() as i32,
                );
            };
            label(-150., "OCR", style::RED);
            label(-41., "Drag to select text", style::INK);
            label(111., "Esc to cancel", style::MUTED);
            SelectObject(dc, pen);
            SelectObject(dc, old_brush);
            SelectObject(dc, previous);

            DeleteObject(font);
            ReleaseDC(hwnd, dc);
        }
    }
}

#[test]
fn reverse_drag_uses_physical_pixels_and_original_colors() {
    let screen = Snapshot {
        origin: PhysicalPosition::new(-20, 0),
        width: 8,
        height: 6,
        pixels: (0..48).map(|n| 0x00aabb00 + n).collect(),
    };
    let image = screen.region((7, 6), (2, 1)).unwrap();
    assert_eq!(image.size, [5, 5]);
    assert_eq!(image.pixels[0], egui::Color32::from_rgb(170, 187, 10));
    assert_eq!(image.pixels[24], egui::Color32::from_rgb(170, 187, 46));
    assert!(screen.region((2, 2), (2, 2)).is_err());
}
