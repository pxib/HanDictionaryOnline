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
mod pitch;
mod quiz;
mod reference;
mod sentences;
mod style;
mod tatoeba;

use egui_software_backend::{BufferMutRef, ColorFieldOrder, EguiSoftwareRender};
use std::{
    num::NonZeroU32,
    sync::Arc,
    time::{Duration, Instant},
};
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
    frame_ready: Instant,
    view: Option<View>,
}

struct View {
    window: Arc<Window>,
    surface: softbuffer::Surface<Arc<Window>, Arc<Window>>,
    renderer: EguiSoftwareRender,
    input: egui_winit::State,
    app: app::App,
    last_meshes: Vec<egui::ClippedPrimitive>,
    last_scale: f32,
}

fn same_meshes(old: &[egui::ClippedPrimitive], new: &[egui::ClippedPrimitive]) -> bool {
    use egui::epaint::Primitive;
    old.len() == new.len()
        && old.iter().zip(new).all(|(a, b)| {
            a.clip_rect == b.clip_rect
                && matches!(
                    (&a.primitive, &b.primitive),
                    (Primitive::Mesh(left), Primitive::Mesh(right)) if left == right
                )
        })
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
        // Pointer motion often leaves everything visually unchanged. Reuse
        // the actual last buffer only, and always process new texture data.
        let unchanged = pixels.age() == 1
            && output.textures_delta.is_empty()
            && self.last_scale == output.pixels_per_point
            && same_meshes(&self.last_meshes, &meshes);
        if !unchanged {
            self.last_scale = output.pixels_per_point;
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
            self.last_meshes = meshes;
            output.textures_delta.clear();
            // Softbuffer's high byte is reserved.
            for pixel in pixels.iter_mut() {
                *pixel &= 0x00ff_ffff;
            }
        }
        self.window.pre_present_notify();
        let _ = pixels.present();
    }
}

#[test]
fn frame_reuse_requires_matching_geometry_texture_and_clip() {
    use egui::{
        ClippedPrimitive, Rect, TextureId,
        epaint::{Mesh, Primitive},
    };
    let frame = [ClippedPrimitive {
        primitive: Primitive::Mesh(Mesh::default()),
        clip_rect: Rect::EVERYTHING,
    }];
    assert!(same_meshes(&frame, &frame));
    assert!(!same_meshes(&frame, &[]));
    let mut changed = frame.clone();
    changed[0].clip_rect = Rect::NOTHING;
    assert!(!same_meshes(&frame, &changed));
    changed[0].clip_rect = Rect::EVERYTHING;
    changed[0].primitive = Primitive::Mesh(Mesh::with_texture(TextureId::Managed(1)));
    assert!(!same_meshes(&frame, &changed));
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
            last_scale: 0.,
            last_meshes: Vec::new(),
            // App paints an opaque background. Draw directly into softbuffer
            // instead of retaining a second canvas and rasterized layers.
            renderer: EguiSoftwareRender::new(ColorFieldOrder::Bgra).with_caching(false),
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
            WindowEvent::RedrawRequested => {
                self.frame_ready = Instant::now() + Duration::from_nanos(1_000_000_000 / 60);
                view.draw();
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
        view: None,
    })
}
