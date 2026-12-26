//! Software rendering into the window's existing back buffer.
use egui::{
    ClippedPrimitive, Rect, TextureId, TexturesDelta,
    epaint::{Mesh, Primitive},
};
use egui_software_backend::{BufferMutRef, ColorFieldOrder, EguiSoftwareRender};

pub(crate) struct Painter {
    renderer: EguiSoftwareRender,
    banner: Banner,
    last_meshes: Vec<ClippedPrimitive>,
    last_scale: f32,
}

impl Default for Painter {
    fn default() -> Self {
        Self {
            // Draw directly into softbuffer without a second canvas or rasterized layers.
            renderer: EguiSoftwareRender::new(ColorFieldOrder::Bgra).with_caching(false),
            banner: Banner::default(),
            last_meshes: Vec::new(),
            last_scale: 0.,
        }
    }
}

impl Painter {
    pub(crate) fn paint(
        &mut self,
        buffer: &mut BufferMutRef<'_>,
        previous: bool,
        mut meshes: Vec<ClippedPrimitive>,
        textures: &TexturesDelta,
        scale: f32,
        banner_id: Option<TextureId>,
    ) {
        let damage = if previous && textures.is_empty() && self.last_scale == scale {
            color_damage(&self.last_meshes, &meshes)
        } else {
            None
        };
        if damage == Some(Rect::NOTHING) {
            return;
        }
        self.last_scale = scale;
        let mut rows = 0..buffer.height;
        // Clipping a sampled image shifts the rasterizer's interpolation
        // origin. Use the whole image if a hover overlaps the artwork.
        let partial = damage.map(|r| r.expand(2. / scale)).filter(|clip| {
            !meshes.iter().any(|job| {
                matches!(&job.primitive, Primitive::Mesh(mesh)
                    if mesh.texture_id != TextureId::default()
                        && clip.intersects(mesh.calc_bounds().intersect(job.clip_rect)))
            })
        });
        if let Some(clip) = partial {
            for job in &mut meshes {
                job.clip_rect = job.clip_rect.intersect(clip);
            }
            self.renderer.render(buffer, &meshes, textures, scale);
            for (job, original) in meshes.iter_mut().zip(&self.last_meshes) {
                job.clip_rect = original.clip_rect;
            }
            rows = ((clip.top() * scale).floor() as usize).min(buffer.height)
                ..((clip.bottom() * scale).ceil() as usize).min(buffer.height);
        } else {
            self.banner.render(
                &mut self.renderer,
                banner_id,
                buffer,
                &meshes,
                textures,
                scale,
            );
        }
        self.last_meshes = meshes;

        // Softbuffer's high byte is reserved.
        let stride = buffer.width;
        let pixels: &mut [u32] = bytemuck::cast_slice_mut(buffer.data);
        for pixel in &mut pixels[rows.start * stride..rows.end * stride] {
            *pixel &= 0x00ff_ffff;
        }
    }
}

// Most hover frames only change vertex colors. Repaint the complete triangles
// that reference those vertices, including all layers behind and above them.
// None means the previous frame cannot be safely reused.
fn color_damage(old: &[ClippedPrimitive], new: &[ClippedPrimitive]) -> Option<Rect> {
    if old.len() != new.len() {
        return None;
    }
    let mut damage = Rect::NOTHING;
    for (a, b) in old.iter().zip(new) {
        let (Primitive::Mesh(left), Primitive::Mesh(right)) = (&a.primitive, &b.primitive) else {
            return None;
        };
        if a.clip_rect != b.clip_rect
            || left.texture_id != right.texture_id
            || left.indices != right.indices
            || left.vertices.len() != right.vertices.len()
        {
            return None;
        }
        if left.vertices == right.vertices {
            continue;
        }
        for triangle in right.indices.as_chunks::<3>().0 {
            let mut changed = false;
            for &index in triangle {
                let l = left.vertices[index as usize];
                let r = right.vertices[index as usize];
                if l.pos != r.pos || l.uv != r.uv {
                    return None;
                }
                changed |= l.color != r.color;
            }
            if changed {
                for &index in triangle {
                    damage.extend_with(right.vertices[index as usize].pos);
                }
            }
        }
    }
    Some(damage)
}

// The dictionary paints Fuji on a solid background, before the controls and
// overlays. Keep just that patch at device resolution, never a second frame.
#[derive(Default)]
struct Banner(Option<Patch>);

struct Patch {
    mesh: Mesh,
    clip: Rect,
    scale: f32,
    width: usize,
    pixels: Vec<[u8; 4]>,
}

impl Banner {
    fn render(
        &mut self,
        renderer: &mut EguiSoftwareRender,
        id: Option<TextureId>,
        buffer: &mut BufferMutRef<'_>,
        jobs: &[ClippedPrimitive],
        textures: &TexturesDelta,
        scale: f32,
    ) {
        let image = id.and_then(|id| {
            jobs.iter().enumerate().find_map(|(index, job)| {
                if let Primitive::Mesh(mesh) = &job.primitive
                    && mesh.texture_id == id
                    && mesh.vertices.len() == 4
                    && mesh.indices.len() == 6
                {
                    Some((index, mesh, job.clip_rect))
                } else {
                    None
                }
            })
        });
        let Some((index, mesh, clip)) = image else {
            self.0 = None;
            renderer.render(buffer, jobs, textures, scale);
            return;
        };
        // Never split a texture upload/free across render calls.
        if !textures.is_empty() {
            if textures.set.iter().any(|(tex, _)| *tex == mesh.texture_id)
                || textures.free.contains(&mesh.texture_id)
            {
                self.0 = None;
            }
            renderer.render(buffer, jobs, textures, scale);
            return;
        }

        let rect = mesh.calc_bounds().intersect(clip);
        let x = (rect.left() * scale).floor() as usize;
        let y = (rect.top() * scale).floor() as usize;
        let right = buffer.width.min((rect.right() * scale).ceil() as usize);
        let bottom = buffer.height.min((rect.bottom() * scale).ceil() as usize);
        let width = right.saturating_sub(x);
        let len = width.saturating_mul(bottom.saturating_sub(y));
        // At most one full-size 2x banner (plus fractional-pixel edges).
        if len == 0 || len > 1333 * 445 {
            self.0 = None;
            renderer.render(buffer, jobs, textures, scale);
            return;
        }
        if let Some(patch) = &self.0
            && patch.scale == scale
            && patch.width == width
            && patch.clip == clip
            && patch.mesh == *mesh
            && patch.pixels.len() == len
        {
            renderer.render(buffer, &jobs[..index], textures, scale);
            for (row, src) in patch.pixels.chunks_exact(width).enumerate() {
                buffer.get_mut_span(x, right, y + row).copy_from_slice(src);
            }
        } else {
            renderer.render(buffer, &jobs[..=index], textures, scale);
            // Release the old patch before allocating for another scale.
            self.0 = None;
            let mut pixels = Vec::with_capacity(len);
            for row in y..bottom {
                pixels.extend_from_slice(buffer.get_mut_span(x, right, row));
            }
            self.0 = Some(Patch {
                mesh: mesh.clone(),
                clip,
                scale,
                width,
                pixels,
            });
        }
        renderer.render(buffer, &jobs[index + 1..], textures, scale);
    }
}

#[test]
fn frame_reuse_requires_matching_geometry_texture_and_clip() {
    let frame = [ClippedPrimitive {
        primitive: Primitive::Mesh(Mesh::default()),
        clip_rect: Rect::EVERYTHING,
    }];
    assert_eq!(color_damage(&frame, &frame), Some(Rect::NOTHING));
    assert_eq!(color_damage(&frame, &[]), None);
    let mut changed = frame.clone();
    changed[0].clip_rect = Rect::NOTHING;
    assert_eq!(color_damage(&frame, &changed), None);
    changed[0].clip_rect = Rect::EVERYTHING;
    changed[0].primitive = Primitive::Mesh(Mesh::with_texture(TextureId::Managed(1)));
    assert_eq!(color_damage(&frame, &changed), None);
}

#[test]
fn color_damage_includes_entire_triangles_and_rejects_movement() {
    use egui::{Color32, pos2};
    let rect = Rect::from_min_max(pos2(10., 5.), pos2(30., 35.));
    let mut mesh = Mesh::default();
    mesh.add_colored_rect(rect, Color32::WHITE);
    let original = [ClippedPrimitive {
        primitive: Primitive::Mesh(mesh.clone()),
        clip_rect: Rect::EVERYTHING,
    }];
    let compare = |mesh| {
        color_damage(
            &original,
            &[ClippedPrimitive {
                primitive: Primitive::Mesh(mesh),
                clip_rect: Rect::EVERYTHING,
            }],
        )
    };
    mesh.vertices[0].color = Color32::RED;
    assert_eq!(compare(mesh.clone()), Some(rect));
    mesh.vertices[0].pos.x += 1.;
    assert_eq!(compare(mesh), None);
}
