//! Metal-Backend: eine Pipeline, ein Instanzpuffer, drei Bilder im Umlauf.
use super::{draw::*, text::*};
use objc2::{rc::Retained, runtime::ProtocolObject};
use objc2_foundation::{ns_string, NSString};
use objc2_metal::*;
use objc2_quartz_core::{CAMetalDrawable, CAMetalLayer};
use std::{collections::HashMap, ptr::NonNull, sync::{atomic::{AtomicU32, Ordering}, Arc}};

pub type Device = Retained<ProtocolObject<dyn MTLDevice>>;
pub type Texture = Retained<ProtocolObject<dyn MTLTexture>>;
pub struct SendTex(pub Texture);
unsafe impl Send for SendTex {}
pub struct SendDev(pub Device);
unsafe impl Send for SendDev {}
unsafe impl Sync for SendDev {}

pub fn make_tex(dev: &ProtocolObject<dyn MTLDevice>, fmt: MTLPixelFormat, w: usize, h: usize, usage: MTLTextureUsage) -> Texture {
    unsafe {
        let d = MTLTextureDescriptor::texture2DDescriptorWithPixelFormat_width_height_mipmapped(fmt, w, h, false);
        d.setUsage(usage); d.setStorageMode(MTLStorageMode::Shared); dev.newTextureWithDescriptor(&d).expect("Textur")
    }
}
pub fn upload(t: &ProtocolObject<dyn MTLTexture>, x: usize, y: usize, w: usize, h: usize, bpr: usize, px: &[u8]) {
    let r = MTLRegion { origin: MTLOrigin { x, y, z: 0 }, size: MTLSize { width: w, height: h, depth: 1 } };
    unsafe { t.replaceRegion_mipmapLevel_withBytes_bytesPerRow(r, 0, NonNull::new(px.as_ptr() as *mut _).unwrap(), bpr); }
}
/// Textur aus RGBA-Punkten.
pub fn rgba_tex(dev: &Device, w: usize, h: usize, px: &[u8]) -> Texture { let t = make_tex(dev, MTLPixelFormat::RGBA8Unorm, w, h, MTLTextureUsage::ShaderRead); upload(&t, 0, 0, w, h, w * 4, px); t }
struct Buf { b: Retained<ProtocolObject<dyn MTLBuffer>>, cap: usize }
pub struct Gpu {
    pub dev: Device, queue: Retained<ProtocolObject<dyn MTLCommandQueue>>, pso: Retained<ProtocolObject<dyn MTLRenderPipelineState>>,
    atlas: Texture, catlas: Texture, white: Texture, pub tex: HashMap<Tex, Texture>,
}
/// Je Fenster eigene Instanzpuffer, damit sich verschieden getaktete Fenster nie in die Quere kommen.
pub struct Surface { bufs: Vec<Buf>, frame: usize, inflight: Arc<AtomicU32> }
/// Nur für Selbsttests: (Anzeigezeitpunkt, gezeichnete Mausposition) je wirklich gezeigtem Bild.
#[cfg(any(debug_assertions, feature = "probe"))] pub static SHOWN: std::sync::Mutex<Vec<(f64, f32)>> = std::sync::Mutex::new(vec![]);
#[cfg(any(debug_assertions, feature = "probe"))] pub static AT: AtomicU32 = AtomicU32::new(0);
impl Surface {
    pub fn new(g: &Gpu) -> Surface { Surface { bufs: (0..3).map(|_| Gpu::buf(&g.dev, 1024)).collect(), frame: 0, inflight: Arc::new(AtomicU32::new(0)) } }
    /// Kann gerade ein weiteres Bild begonnen werden, ohne zu blockieren?
    pub fn ready(&self) -> bool { self.inflight.load(Ordering::Acquire) < 3 }
}
impl Gpu {
    pub fn new() -> Gpu {
        let dev = MTLCreateSystemDefaultDevice().expect("Kein Metal-Gerät");
        let queue = dev.newCommandQueue().unwrap();
        let lib = dev.newLibraryWithSource_options_error(&NSString::from_str(include_str!("shader.metal")), None).unwrap_or_else(|e| panic!("Shader: {e}"));
        let d = MTLRenderPipelineDescriptor::new();
        d.setVertexFunction(lib.newFunctionWithName(ns_string!("vs")).as_deref()); d.setFragmentFunction(lib.newFunctionWithName(ns_string!("fs")).as_deref());
        unsafe {
            let a = d.colorAttachments().objectAtIndexedSubscript(0); a.setPixelFormat(MTLPixelFormat::BGRA8Unorm); a.setBlendingEnabled(true);
            a.setSourceRGBBlendFactor(MTLBlendFactor::One); a.setSourceAlphaBlendFactor(MTLBlendFactor::One);
            a.setDestinationRGBBlendFactor(MTLBlendFactor::OneMinusSourceAlpha); a.setDestinationAlphaBlendFactor(MTLBlendFactor::OneMinusSourceAlpha);
        }
        let pso = dev.newRenderPipelineStateWithDescriptor_error(&d).unwrap_or_else(|e| panic!("Pipeline: {e}"));
        let atlas = make_tex(&dev, MTLPixelFormat::R8Unorm, ATLAS, ATLAS, MTLTextureUsage::ShaderRead);
        let catlas = make_tex(&dev, MTLPixelFormat::RGBA8Unorm, CATLAS, CATLAS, MTLTextureUsage::ShaderRead);
        let white = make_tex(&dev, MTLPixelFormat::RGBA8Unorm, 1, 1, MTLTextureUsage::ShaderRead); upload(&white, 0, 0, 1, 1, 4, &[255; 4]);
        Gpu { dev, queue, pso, atlas, catlas, white, tex: HashMap::new() }
    }
    fn buf(dev: &ProtocolObject<dyn MTLDevice>, cap: usize) -> Buf { Buf { b: dev.newBufferWithLength_options(cap * size_of::<Inst>(), MTLResourceOptions::StorageModeShared).unwrap(), cap } }
    fn sync_atlas(&self, f: &mut Fonts) {
        if let Some((a, b)) = f.dirty.take() { upload(&self.atlas, 0, a, ATLAS, b - a, ATLAS, &f.px[a * ATLAS..b * ATLAS]); }
        if std::mem::take(&mut f.cdirty) { upload(&self.catlas, 0, 0, CATLAS, CATLAS, CATLAS * 4, &f.cpx); }
    }
    fn encode(&self, sf: &mut Surface, d: &Draw, f: &mut Fonts, target: &ProtocolObject<dyn MTLTexture>, size: (f32, f32), scale: f32, bg: [f32; 4]) -> Retained<ProtocolObject<dyn MTLCommandBuffer>> {
        self.sync_atlas(f); sf.frame = (sf.frame + 1) % 3;
        if sf.bufs[sf.frame].cap < d.insts.len() { sf.bufs[sf.frame] = Self::buf(&self.dev, d.insts.len().next_power_of_two()); }
        let b = &sf.bufs[sf.frame].b;
        unsafe { std::ptr::copy_nonoverlapping(d.insts.as_ptr(), b.contents().as_ptr() as *mut Inst, d.insts.len()); }
        let cb = self.queue.commandBuffer().unwrap(); let rp = MTLRenderPassDescriptor::new();
        unsafe {
            let a = rp.colorAttachments().objectAtIndexedSubscript(0); a.setTexture(Some(target)); a.setLoadAction(MTLLoadAction::Clear); a.setStoreAction(MTLStoreAction::Store);
            a.setClearColor(MTLClearColor { red: bg[0].into(), green: bg[1].into(), blue: bg[2].into(), alpha: bg[3].into() });
            let e = cb.renderCommandEncoderWithDescriptor(&rp).unwrap(); e.setRenderPipelineState(&self.pso);
            e.setVertexBuffer_offset_atIndex(Some(b), 0, 0); e.setFragmentBuffer_offset_atIndex(Some(b), 0, 0);
            let u = [size.0, size.1, scale, 0f32]; let up = NonNull::new(u.as_ptr() as *mut _).unwrap();
            e.setVertexBytes_length_atIndex(up, 16, 1); e.setFragmentBytes_length_atIndex(up, 16, 1); e.setFragmentTexture_atIndex(Some(&self.atlas), 0);
            for bt in &d.batches {
                if bt.n == 0 { continue; }
                let t = match bt.tex { 0 => &self.white, COLOR_ATLAS_TEX => &self.catlas, k => self.tex.get(&k).unwrap_or(&self.white) };
                e.setFragmentTexture_atIndex(Some(t), 1);
                e.drawPrimitives_vertexStart_vertexCount_instanceCount_baseInstance(MTLPrimitiveType::TriangleStrip, 0, 4, bt.n as usize, bt.start as usize);
            }
            e.endEncoding();
        }
        cb
    }
    pub fn present(&self, sf: &mut Surface, layer: &CAMetalLayer, d: &Draw, f: &mut Fonts, size: (f32, f32), scale: f32, bg: [f32; 4], sync: bool) -> bool {
        let Some(dr) = layer.nextDrawable() else { return false };
        #[cfg(any(debug_assertions, feature = "probe"))] { let x = f32::from_bits(AT.load(Ordering::Relaxed)); if x > 0.0 { let h = block2::RcBlock::new(move |d: *mut objc2::runtime::AnyObject| { let t: f64 = unsafe { objc2::msg_send![d, presentedTime] }; SHOWN.lock().unwrap().push((t, x)); }); let _: () = unsafe { objc2::msg_send![&*dr, addPresentedHandler: &*h] }; } }
        let t = dr.texture(); let cb = self.encode(sf, d, f, &t, size, scale, bg);
        sf.inflight.fetch_add(1, Ordering::AcqRel); let c = sf.inflight.clone();
        let h = block2::RcBlock::new(move |_: NonNull<ProtocolObject<dyn MTLCommandBuffer>>| { c.fetch_sub(1, Ordering::AcqRel); });
        unsafe { cb.addCompletedHandler(block2::RcBlock::as_ptr(&h)); }
        if sync { cb.commit(); cb.waitUntilScheduled(); dr.present(); } else { cb.presentDrawable(ProtocolObject::from_ref(&*dr)); cb.commit(); }
        true
    }
    /// Nur für Selbsttests: Rechenzeit der Grafikkarte je Bild in ms (Mittel, Höchstwert).
    #[cfg(any(debug_assertions, feature = "probe"))] pub fn gpu_ms(&self, d: &Draw, f: &mut Fonts, size: (f32, f32), scale: f32, n: usize) -> (f64, f64) {
        let t = make_tex(&self.dev, MTLPixelFormat::BGRA8Unorm, (size.0 * scale) as usize, (size.1 * scale) as usize, MTLTextureUsage::RenderTarget); let mut s = Surface::new(self); let (mut sum, mut top) = (0.0, 0.0f64);
        for _ in 0..n { let cb = self.encode(&mut s, d, f, &t, size, scale, [0.0; 4]); cb.commit(); cb.waitUntilCompleted(); let ms = (cb.GPUEndTime() - cb.GPUStartTime()) * 1e3; sum += ms; top = top.max(ms); std::thread::sleep(std::time::Duration::from_millis(6)); } (sum / n as f64, top)
    }
    /// Rendert in einen Speicherbereich (BGRA) – Grundlage der Bildtests.
    pub fn offscreen(&self, d: &Draw, f: &mut Fonts, size: (f32, f32), scale: f32, bg: [f32; 4]) -> (usize, usize, Vec<u8>) {
        let (w, h) = ((size.0 * scale) as usize, (size.1 * scale) as usize);
        let t = make_tex(&self.dev, MTLPixelFormat::BGRA8Unorm, w, h, MTLTextureUsage::RenderTarget);
        let cb = self.encode(&mut Surface::new(self), d, f, &t, size, scale, bg); cb.commit(); cb.waitUntilCompleted();
        let mut px = vec![0u8; w * h * 4]; let r = MTLRegion { origin: MTLOrigin { x: 0, y: 0, z: 0 }, size: MTLSize { width: w, height: h, depth: 1 } };
        unsafe { t.getBytes_bytesPerRow_fromRegion_mipmapLevel(NonNull::new(px.as_mut_ptr() as *mut _).unwrap(), w * 4, r, 0); }
        (w, h, px)
    }
}
