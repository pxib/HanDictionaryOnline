#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
mod app;
mod audio;
mod conjugation;
mod data;
mod dictionary;
mod handwriting;
mod kanji;
mod learning;
mod mora;
mod paint;
mod pitch;
mod quiz;
mod reference;
mod sentences;
mod style;
mod tatoeba;

use egui_software_backend::BufferMutRef;
use std::{
    num::NonZeroU32,
    sync::Arc,
    time::{Duration, Instant},
};
use winit::{
    application::ApplicationHandler,
    dpi::LogicalSize,
    event::{ElementState, KeyEvent, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy},
    keyboard::{Key, NamedKey},
    window::{Fullscreen, Window, WindowId},
};

struct Desktop {
    proxy: EventLoopProxy<Instant>,
    next: Option<Instant>,
    frame_ready: Instant,
    interval: Duration,
    view: Option<View>,
}

fn frame_interval(millihertz: Option<u32>) -> Duration {
    // Some display drivers report 0 or 1 Hz for an unspecified rate.
    let rate = millihertz.filter(|&hz| hz > 1_000).unwrap_or(60_000);
    Duration::from_secs_f64(1000. / f64::from(rate))
}

fn refresh_interval(window: &Window) -> Duration {
    frame_interval(
        window
            .current_monitor()
            .and_then(|m| m.refresh_rate_millihertz()),
    )
}

fn next_frame(deadline: Instant, now: Instant, interval: Duration) -> Instant {
    // Absorb small timer overruns without accumulating drift. After idle or a
    // slow draw, start a fresh interval instead of issuing catch-up frames.
    if now >= deadline && now - deadline <= interval / 4 {
        deadline + interval
    } else {
        now + interval
    }
}

#[test]
fn redraw_pacing_tracks_refresh_without_timer_drift_or_catch_up() {
    for unknown in [None, Some(0), Some(1000)] {
        assert_eq!(frame_interval(unknown), frame_interval(Some(60_000)));
    }
    assert_eq!(
        frame_interval(Some(59_940)),
        Duration::from_nanos(16_683_350)
    );
    let period = frame_interval(Some(144_000));
    assert_eq!(period, Duration::from_nanos(6_944_444));
    let start = Instant::now();
    let mut deadline = start;
    for _ in 0..144 {
        deadline = next_frame(deadline, deadline + Duration::from_micros(300), period);
    }
    assert_eq!(deadline, start + period * 144);
    for now in [
        deadline - period,
        deadline + period,
        deadline + Duration::from_secs(60),
    ] {
        assert_eq!(next_frame(deadline, now, period), now + period);
    }
}

struct View {
    window: Arc<Window>,
    surface: softbuffer::Surface<Arc<Window>, Arc<Window>>,
    painter: paint::Painter,
    input: egui_winit::State,
    app: app::App,
}

impl View {
    fn draw(&mut self, interval: Duration) {
        let size = self.window.inner_size();
        let (Some(width), Some(height)) =
            (NonZeroU32::new(size.width), NonZeroU32::new(size.height))
        else {
            return;
        };
        if self.surface.resize(width, height).is_err() {
            return;
        }
        let Ok(mut pixels) = self.surface.buffer_mut() else {
            return;
        };
        let mut input = self.input.take_egui_input(&self.window);
        input.predicted_dt = interval.as_secs_f32();
        let ctx = self.input.egui_ctx().clone();
        let mut output = ctx.run_ui(input, |ui| self.app.ui(ui));
        self.input
            .handle_platform_output(&self.window, output.platform_output);
        let meshes = ctx.tessellate(output.shapes, output.pixels_per_point);
        let previous = pixels.age() == 1;
        self.painter.paint(
            &mut BufferMutRef::new(
                bytemuck::cast_slice_mut(&mut pixels),
                size.width as usize,
                size.height as usize,
            ),
            previous,
            meshes,
            &output.textures_delta,
            output.pixels_per_point,
            self.app.banner_id(),
        );
        output.textures_delta.clear();
        self.window.pre_present_notify();
        let _ = pixels.present();
    }
}

impl ApplicationHandler<Instant> for Desktop {
    fn resumed(&mut self, events: &ActiveEventLoop) {
        if self.view.is_some() {
            return;
        }
        let attrs = Window::default_attributes()
            .with_title("Kotoba  •  Japanese Dictionary")
            .with_inner_size(LogicalSize::new(1180., 780.))
            .with_min_inner_size(LogicalSize::new(760., 540.));
        let window = Arc::new(events.create_window(attrs).expect("create window"));
        let display = softbuffer::Context::new(window.clone()).expect("software display");
        let surface = softbuffer::Surface::new(&display, window.clone()).expect("software surface");
        let ctx = egui::Context::default();
        let proxy = self.proxy.clone();
        ctx.set_request_repaint_callback(move |info| {
            if let Some(time) = Instant::now().checked_add(info.delay) {
                let _ = proxy.send_event(time);
            }
        });
        let input = egui_winit::State::new(
            ctx.clone(),
            egui::ViewportId::ROOT,
            &window,
            Some(window.scale_factor() as f32),
            None,
            None,
        );
        let app = app::App::new(&ctx, data::storage_path());
        self.interval = refresh_interval(&window);
        window.request_redraw();
        self.view = Some(View {
            window,
            surface,
            painter: Default::default(),
            input,
            app,
        });
    }
    fn window_event(&mut self, events: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        let Some(view) = &mut self.view else {
            return;
        };
        let response = view.input.on_window_event(&view.window, &event);
        if matches!(
            event,
            WindowEvent::Moved(_)
                | WindowEvent::ScaleFactorChanged { .. }
                | WindowEvent::Focused(true)
                | WindowEvent::Resized(_)
        ) {
            let interval = refresh_interval(&view.window);
            if self.interval != interval {
                self.interval = interval;
                self.frame_ready = Instant::now();
            }
        }
        match event {
            WindowEvent::CloseRequested => events.exit(),
            WindowEvent::KeyboardInput {
                event:
                    KeyEvent {
                        logical_key: Key::Named(NamedKey::F11),
                        state: ElementState::Pressed,
                        repeat: false,
                        ..
                    },
                is_synthetic: false,
                ..
            } => {
                let fullscreen = view
                    .window
                    .fullscreen()
                    .is_none()
                    .then_some(Fullscreen::Borderless(None));
                view.window.set_fullscreen(fullscreen);
                view.window.request_redraw();
            }
            WindowEvent::RedrawRequested => {
                self.frame_ready = next_frame(self.frame_ready, Instant::now(), self.interval);
                view.draw(self.interval);
            }
            _ if response.repaint => self.next = Some(Instant::now()),
            _ => {}
        }
    }
    fn user_event(&mut self, _: &ActiveEventLoop, time: Instant) {
        self.next = Some(self.next.map_or(time, |next| next.min(time)));
    }
    fn about_to_wait(&mut self, events: &ActiveEventLoop) {
        if let Some(next) = self.next {
            // Coalesce egui animations and bursts of input without polling at idle.
            let next = next.max(self.frame_ready);
            if next > Instant::now() {
                events.set_control_flow(ControlFlow::WaitUntil(next));
                return;
            }
            self.next = None;
            if let Some(view) = &self.view {
                view.window.request_redraw();
            }
        }
        events.set_control_flow(ControlFlow::Wait);
    }
}
fn main() -> Result<(), winit::error::EventLoopError> {
    let events = EventLoop::<Instant>::with_user_event().build()?;
    let proxy = events.create_proxy();
    events.run_app(&mut Desktop {
        proxy,
        next: None,
        frame_ready: Instant::now(),
        interval: frame_interval(None),
        view: None,
    })
}
