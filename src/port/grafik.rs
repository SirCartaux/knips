//! Grafik über wgpu: DirectX 12 unter Windows, Vulkan oder OpenGL unter Linux. Aufbau wie das Metal-Gegenstück.
use super::{draw::*, text::*};
use std::{collections::HashMap, sync::{Arc, Mutex}};
use wgpu::*;

/// Gerät samt allem, was zum Anlegen einer Bildtextur nötig ist. Lässt sich über Threads teilen.
#[derive(Clone)] pub struct Device { pub d: wgpu::Device, pub q: Queue, bild: BindGroupLayout }
#[derive(Clone)] pub struct Texture { pub t: wgpu::Texture, bind: BindGroup }
pub struct SendTex(pub Texture);
pub struct SendDev(pub Device);
fn tex(dev: &wgpu::Device, f: TextureFormat, w: usize, h: usize, usage: TextureUsages) -> wgpu::Texture { dev.create_texture(&TextureDescriptor { label: None, size: Extent3d { width: w as u32, height: h as u32, depth_or_array_layers: 1 }, mip_level_count: 1, sample_count: 1, dimension: TextureDimension::D2, format: f, usage, view_formats: &[], texture_binding_view_dimension: None }) }
pub fn upload(q: &Queue, t: &wgpu::Texture, y: usize, w: usize, h: usize, bpr: usize, px: &[u8]) { q.write_texture(TexelCopyTextureInfo { texture: t, mip_level: 0, origin: Origin3d { x: 0, y: y as u32, z: 0 }, aspect: TextureAspect::All }, px, TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(bpr as u32), rows_per_image: None }, Extent3d { width: w as u32, height: h as u32, depth_or_array_layers: 1 }); }
impl Device {
    fn bind(&self, t: wgpu::Texture) -> Texture { let v = t.create_view(&Default::default()); let bind = self.d.create_bind_group(&BindGroupDescriptor { label: None, layout: &self.bild, entries: &[BindGroupEntry { binding: 0, resource: BindingResource::TextureView(&v) }] }); Texture { t, bind } }
    pub fn max_tex(&self) -> usize { self.d.limits().max_texture_dimension_2d as usize }
}
/// Textur aus RGBA-Punkten.
pub fn rgba_tex(dev: &Device, w: usize, h: usize, px: &[u8]) -> Texture { let t = tex(&dev.d, TextureFormat::Rgba8Unorm, w, h, TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST); upload(&dev.q, &t, 0, w, h, w * 4, px); dev.bind(t) }
/// Ersetzt den Inhalt einer Textur gleicher Größe.
pub fn refill(dev: &Device, t: &Texture, px: &[u8]) { let (w, h) = (t.t.width() as usize, t.t.height() as usize); upload(&dev.q, &t.t, 0, w, h, w * 4, px); }

struct Frame { buf: Buffer, cap: u64, uni: Buffer, bind: BindGroup }
pub struct Gpu { pub dev: Device, inst: Instance, ad: Adapter, module: ShaderModule, layout: PipelineLayout, pipes: Mutex<HashMap<TextureFormat, Arc<RenderPipeline>>>, l0: BindGroupLayout, smp: Sampler, atlas: wgpu::Texture, catlas: Texture, white: Texture, pub tex: HashMap<Tex, Texture> }
/// Zeichenfläche eines Fensters.
pub struct Surface { s: wgpu::Surface<'static>, conf: SurfaceConfiguration, fr: Frame, pub clear: bool }

impl Gpu {
    pub fn new() -> Gpu {
        let disp = crate::platform::win::display();
        let mut opt = BackendOptions::from_env_or_default(); opt.dx12.presentation_system = Dx12SwapchainKind::DxgiFromVisual; // nur so sind durchsichtige Fenster möglich
        let desc = |b: Backends, d: Option<winit::event_loop::OwnedDisplayHandle>| InstanceDescriptor { backends: Backends::from_env().unwrap_or(b), flags: InstanceFlags::from_env_or_default(), memory_budget_thresholds: Default::default(), backend_options: opt.clone(), display: d.map(|d| Box::new(d) as _) };
        let sets: &[Backends] = if cfg!(windows) { &[Backends::DX12] } else if cfg!(target_os = "macos") { &[Backends::METAL] } else { &[Backends::VULKAN.union(Backends::GL)] };
        for b in sets {
            let inst = Instance::new(desc(*b, disp.clone())); let mut l = pollster::block_on(inst.enumerate_adapters(*b));
            // Echte Grafikkarte vor Software, eingebaute vor zusätzlicher (spart Strom), Vulkan vor OpenGL.
            l.sort_by_key(|a| { let i = a.get_info(); (match i.device_type { DeviceType::IntegratedGpu => 0, DeviceType::DiscreteGpu => 1, DeviceType::VirtualGpu => 2, DeviceType::Other => 3, DeviceType::Cpu => 4 }, i.backend == Backend::Gl) });
            for ad in l { let lim = ad.limits(); if let Ok((d, q)) = pollster::block_on(ad.request_device(&DeviceDescriptor { label: None, required_features: Features::empty(), required_limits: Limits { max_texture_dimension_2d: lim.max_texture_dimension_2d, max_buffer_size: lim.max_buffer_size, ..Limits::downlevel_defaults().using_resolution(lim) }, default_queue: Default::default(), experimental_features: Default::default(), memory_hints: MemoryHints::MemoryUsage, trace: Trace::Off })) { if std::env::var_os("KNIPS_STATS").is_some() { let i = ad.get_info(); eprintln!("Grafik: {} ({:?}, {:?})", i.name, i.backend, i.device_type); } return Gpu::with(inst, ad, d, q); } }
        }
        crate::platform::alarm("Knips braucht DirectX 12, Vulkan oder OpenGL 3.3. Bitte aktualisiere den Grafiktreiber."); std::process::exit(1)
    }
    fn with(inst: Instance, ad: Adapter, d: wgpu::Device, q: Queue) -> Gpu {
        let module = d.create_shader_module(ShaderModuleDescriptor { label: None, source: ShaderSource::Wgsl(include_str!("shader.wgsl").into()) });
        let te = |binding| BindGroupLayoutEntry { binding, visibility: ShaderStages::FRAGMENT, ty: BindingType::Texture { sample_type: TextureSampleType::Float { filterable: true }, view_dimension: TextureViewDimension::D2, multisampled: false }, count: None };
        let l0 = d.create_bind_group_layout(&BindGroupLayoutDescriptor { label: None, entries: &[BindGroupLayoutEntry { binding: 0, visibility: ShaderStages::VERTEX_FRAGMENT, ty: BindingType::Buffer { ty: BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None }, count: None }, BindGroupLayoutEntry { binding: 1, visibility: ShaderStages::FRAGMENT, ty: BindingType::Sampler(SamplerBindingType::Filtering), count: None }, te(2)] });
        let bild = d.create_bind_group_layout(&BindGroupLayoutDescriptor { label: None, entries: &[te(0)] }); let layout = d.create_pipeline_layout(&PipelineLayoutDescriptor { label: None, bind_group_layouts: &[Some(&l0), Some(&bild)], immediate_size: 0 });
        let smp = d.create_sampler(&SamplerDescriptor { mag_filter: FilterMode::Linear, min_filter: FilterMode::Linear, ..Default::default() }); let us = TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST; let atlas = tex(&d, TextureFormat::R8Unorm, ATLAS, ATLAS, us); let ca = tex(&d, TextureFormat::Rgba8Unorm, CATLAS, CATLAS, us);
        let dev = Device { d, q, bild }; let white = rgba_tex(&dev, 1, 1, &[255; 4]); let catlas = dev.bind(ca);
        Gpu { dev, inst, ad, module, layout, pipes: Mutex::default(), l0, smp, atlas, catlas, white, tex: HashMap::new() }
    }
    fn pipe(&self, f: TextureFormat) -> Arc<RenderPipeline> {
        self.pipes.lock().unwrap().entry(f).or_insert_with(|| {
            let at: Vec<VertexAttribute> = (0..8).map(|i| VertexAttribute { format: VertexFormat::Float32x4, offset: u64::from(i) * 16, shader_location: i }).collect(); let b = BlendComponent { src_factor: BlendFactor::One, dst_factor: BlendFactor::OneMinusSrcAlpha, operation: BlendOperation::Add };
            Arc::new(self.dev.d.create_render_pipeline(&RenderPipelineDescriptor { label: None, layout: Some(&self.layout), vertex: VertexState { module: &self.module, entry_point: Some("vs"), compilation_options: Default::default(), buffers: &[Some(VertexBufferLayout { array_stride: size_of::<Inst>() as u64, step_mode: VertexStepMode::Instance, attributes: &at })] }, primitive: PrimitiveState { topology: PrimitiveTopology::TriangleStrip, ..Default::default() }, depth_stencil: None, multisample: Default::default(), fragment: Some(FragmentState { module: &self.module, entry_point: Some("fs"), compilation_options: Default::default(), targets: &[Some(ColorTargetState { format: f, blend: Some(BlendState { color: b, alpha: b }), write_mask: ColorWrites::ALL })] }), multiview_mask: None, cache: None }))
        }).clone()
    }
    fn vbuf(&self, cap: u64) -> Buffer { self.dev.d.create_buffer(&BufferDescriptor { label: None, size: cap, usage: BufferUsages::VERTEX | BufferUsages::COPY_DST, mapped_at_creation: false }) }
    fn frame(&self) -> Frame {
        let uni = self.dev.d.create_buffer(&BufferDescriptor { label: None, size: 16, usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST, mapped_at_creation: false }); let v = self.atlas.create_view(&Default::default());
        let bind = self.dev.d.create_bind_group(&BindGroupDescriptor { label: None, layout: &self.l0, entries: &[BindGroupEntry { binding: 0, resource: uni.as_entire_binding() }, BindGroupEntry { binding: 1, resource: BindingResource::Sampler(&self.smp) }, BindGroupEntry { binding: 2, resource: BindingResource::TextureView(&v) }] }); let cap = 1024 * size_of::<Inst>() as u64; Frame { buf: self.vbuf(cap), cap, uni, bind }
    }
    /// Legt die Zeichenfläche an. `clear`: das Fenster soll durchscheinen. `None`, wenn die Grafikkarte hier nichts anzeigen kann.
    pub fn surface(&self, w: Arc<winit::window::Window>, clear: bool) -> Option<Surface> {
        let s = self.inst.create_surface(w.clone()).ok()?; let c = s.get_capabilities(&self.ad); let f = c.formats.iter().copied().find(|f| matches!(f, TextureFormat::Bgra8Unorm | TextureFormat::Rgba8Unorm))?; let z = w.inner_size();
        let alpha = if clear { [CompositeAlphaMode::PreMultiplied, CompositeAlphaMode::Inherit].into_iter().find(|m| c.alpha_modes.contains(m))? } else { [CompositeAlphaMode::Opaque, CompositeAlphaMode::Auto].into_iter().find(|m| c.alpha_modes.contains(m)).unwrap_or(c.alpha_modes[0]) };
        // Der Takt kommt aus der Ereignisschleife; Warten auf den Bildwechsel würde die übrigen Fenster aufhalten.
        let mode = [PresentMode::Mailbox, PresentMode::Immediate].into_iter().find(|m| c.present_modes.contains(m)).unwrap_or(PresentMode::Fifo);
        let conf = SurfaceConfiguration { usage: TextureUsages::RENDER_ATTACHMENT, format: f, color_space: Default::default(), width: z.width.max(1), height: z.height.max(1), present_mode: mode, desired_maximum_frame_latency: 1, alpha_mode: alpha, view_formats: vec![] }; s.configure(&self.dev.d, &conf); Some(Surface { s, conf, fr: self.frame(), clear })
    }
    fn sync_atlas(&self, f: &mut Fonts) {
        if let Some((a, b)) = f.dirty.take() { upload(&self.dev.q, &self.atlas, a, ATLAS, b - a, ATLAS, &f.px[a * ATLAS..b * ATLAS]); }
        if std::mem::take(&mut f.cdirty) { upload(&self.dev.q, &self.catlas.t, 0, CATLAS, CATLAS, CATLAS * 4, &f.cpx); }
    }
    fn encode(&self, fr: &mut Frame, d: &Draw, f: &mut Fonts, target: &wgpu::Texture, size: (f32, f32), scale: f32, bg: [f32; 4]) -> CommandEncoder {
        self.sync_atlas(f); let b: &[u8] = unsafe { std::slice::from_raw_parts(d.insts.as_ptr().cast(), size_of_val(&d.insts[..])) }; if b.len() as u64 > fr.cap { fr.cap = (b.len() as u64).next_power_of_two(); fr.buf = self.vbuf(fr.cap); } if !b.is_empty() { self.dev.q.write_buffer(&fr.buf, 0, b); }
        let u: Vec<u8> = [size.0, size.1, scale, 0.0].iter().flat_map(|v: &f32| v.to_le_bytes()).collect(); self.dev.q.write_buffer(&fr.uni, 0, &u); let v = target.create_view(&Default::default()); let mut e = self.dev.d.create_command_encoder(&Default::default());
        { let mut p = e.begin_render_pass(&RenderPassDescriptor { label: None, color_attachments: &[Some(RenderPassColorAttachment { view: &v, depth_slice: None, resolve_target: None, ops: Operations { load: LoadOp::Clear(Color { r: bg[0].into(), g: bg[1].into(), b: bg[2].into(), a: bg[3].into() }), store: StoreOp::Store } })], depth_stencil_attachment: None, timestamp_writes: None, occlusion_query_set: None, multiview_mask: None });
          p.set_pipeline(&self.pipe(target.format())); p.set_bind_group(0, &fr.bind, &[]); p.set_vertex_buffer(0, fr.buf.slice(..));
          for bt in &d.batches { if bt.n == 0 { continue; } let t = match bt.tex { 0 => &self.white, COLOR_ATLAS_TEX => &self.catlas, k => self.tex.get(&k).unwrap_or(&self.white) }; p.set_bind_group(1, &t.bind, &[]); p.draw(0..4, bt.start..bt.start + bt.n); } }
        e
    }
    /// Zeichnet ins Fenster. false = gerade nicht möglich (verdeckt, Größe im Wandel).
    pub fn present(&self, sf: &mut Surface, px: (u32, u32), d: &Draw, f: &mut Fonts, size: (f32, f32), scale: f32, bg: [f32; 4]) -> bool {
        if px.0 == 0 || px.1 == 0 { return false; } if (sf.conf.width, sf.conf.height) != px { sf.conf.width = px.0; sf.conf.height = px.1; sf.s.configure(&self.dev.d, &sf.conf); }
        for _ in 0..2 { let t = match sf.s.get_current_texture() { CurrentSurfaceTexture::Success(t) | CurrentSurfaceTexture::Suboptimal(t) => t, CurrentSurfaceTexture::Outdated | CurrentSurfaceTexture::Lost => { sf.s.configure(&self.dev.d, &sf.conf); continue; } _ => return false }; let e = self.encode(&mut sf.fr, d, f, &t.texture, size, scale, bg); self.dev.q.submit([e.finish()]); self.dev.q.present(t); return true; } false
    }
    /// Rendert in einen Speicherbereich (BGRA, vormultipliziert).
    pub fn offscreen(&self, d: &Draw, f: &mut Fonts, size: (f32, f32), scale: f32, bg: [f32; 4]) -> (usize, usize, Vec<u8>) {
        let (w, h) = (((size.0 * scale) as usize).max(1), ((size.1 * scale) as usize).max(1)); let t = tex(&self.dev.d, TextureFormat::Bgra8Unorm, w, h, TextureUsages::RENDER_ATTACHMENT | TextureUsages::COPY_SRC); let mut e = self.encode(&mut self.frame(), d, f, &t, size, scale, bg);
        let bpr = (w * 4).next_multiple_of(256); let b = self.dev.d.create_buffer(&BufferDescriptor { label: None, size: (bpr * h) as u64, usage: BufferUsages::MAP_READ | BufferUsages::COPY_DST, mapped_at_creation: false });
        e.copy_texture_to_buffer(TexelCopyTextureInfo { texture: &t, mip_level: 0, origin: Origin3d::ZERO, aspect: TextureAspect::All }, TexelCopyBufferInfo { buffer: &b, layout: TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(bpr as u32), rows_per_image: None } }, Extent3d { width: w as u32, height: h as u32, depth_or_array_layers: 1 }); self.dev.q.submit([e.finish()]);
        b.map_async(MapMode::Read, .., |_| {}); let _ = self.dev.d.poll(PollType::wait_indefinitely()); let Ok(m) = b.get_mapped_range(..) else { return (w, h, vec![0; w * h * 4]) }; let mut o = Vec::with_capacity(w * h * 4); for r in m.chunks_exact(bpr) { o.extend_from_slice(&r[..w * 4]); } (w, h, o)
    }
}
