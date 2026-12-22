#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
mod app;
mod audio;
mod conjugation;
mod data;
mod dictionary;
mod handwriting;
mod learning;
mod pitch;
mod quiz;
mod reference;
mod sentences;
mod style;
mod tatoeba;

use egui_software_backend::{BufferMutRef, ColorFieldOrder, EguiSoftwareRender};
use std::{num::NonZeroU32, sync::Arc, time::Instant};
use winit::{
    application::ApplicationHandler,
    dpi::LogicalSize,
    event::WindowEvent,
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy},
    window::{Window, WindowId},
};

struct Desktop {
    proxy: EventLoopProxy<Instant>,
    next: Option<Instant>,
    view: Option<View>,
}

struct View {
    window: Arc<Window>,
    surface: softbuffer::Surface<Arc<Window>, Arc<Window>>,
    renderer: EguiSoftwareRender,
    input: egui_winit::State,
    app: app::App,
}
impl View {
    fn draw(&mut self) {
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
        let input = self.input.take_egui_input(&self.window);
        let ctx = self.input.egui_ctx().clone();
        let mut output = ctx.run_ui(input, |ui| self.app.ui(ui));
        self.input
            .handle_platform_output(&self.window, output.platform_output);
        let meshes = ctx.tessellate(output.shapes, output.pixels_per_point);
        self.renderer.render(
            &mut BufferMutRef::new(
                bytemuck::cast_slice_mut(&mut pixels),
                size.width as usize,
                size.height as usize,
            ),
            &meshes,
            &output.textures_delta,
            output.pixels_per_point,
        );
        output.textures_delta.clear();
        // Softbuffer's high byte is reserved.
        for pixel in pixels.iter_mut() {
            *pixel &= 0x00ff_ffff;
        }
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
        window.request_redraw();
        self.view = Some(View {
            window,
            surface,
            renderer: EguiSoftwareRender::new(ColorFieldOrder::Bgra),
            input,
            app,
        });
    }
    fn window_event(&mut self, events: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        let Some(view) = &mut self.view else {
            return;
        };
        let response = view.input.on_window_event(&view.window, &event);
        match event {
            WindowEvent::CloseRequested => events.exit(),
            WindowEvent::RedrawRequested => view.draw(),
            _ if response.repaint => view.window.request_redraw(),
            _ => {}
        }
    }
    fn user_event(&mut self, _: &ActiveEventLoop, time: Instant) {
        self.next = Some(self.next.map_or(time, |next| next.min(time)));
    }
    fn about_to_wait(&mut self, events: &ActiveEventLoop) {
        if let Some(next) = self.next {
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
        view: None,
    })
}
