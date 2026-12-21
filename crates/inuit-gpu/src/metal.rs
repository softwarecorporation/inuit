//! The Metal backend.
//!
//! One shader draws every record. Its vertex function makes a quad for each
//! record and its fragment function fills a rounded rectangle or copies a
//! pixel of a mask or a picture. `rounded` and `coverage_of` here are the same
//! two functions as `distance` and `coverage` in `inuit-soft`, so the pictures
//! agree.
//!
//! Metal is called through bindings to the Metal framework and nothing above
//! it: no graphics library and no scene graph sits between.

use core::cell::RefCell;
use core::ffi::c_void;
use core::ptr::NonNull;
use core::sync::atomic::{AtomicBool, Ordering};

use inuit_scene::{op, DrawRecord};
use inuit_text::{MaskPage, RgbaPage};
use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2_foundation::{NSString, NSUInteger};
use objc2_metal::*;

pub use crate::{Picture, Source, TOLERANCE};

/// Draws records with Metal.
pub struct Renderer {
    device: Retained<ProtocolObject<dyn MTLDevice>>,
    queue: Retained<ProtocolObject<dyn MTLCommandQueue>>,
    pipeline: Retained<ProtocolObject<dyn MTLRenderPipelineState>>,
    sampler: Retained<ProtocolObject<dyn MTLSamplerState>>,
    /// The size of the screen, for the vertex function.
    viewport: Retained<ProtocolObject<dyn MTLBuffer>>,
    /// Room for the records of a frame. Three buffers go around, so that the
    /// records of one frame are not written while the graphics processor still
    /// reads them.
    records: RefCell<Records>,
    /// The texture of each page of masks and of each picture, kept for as long
    /// as the page does not change.
    masks: RefCell<Vec<Option<Kept>>>,
    pictures: RefCell<Vec<Option<Kept>>>,
}

/// A page's texture, and the mark of the bytes it holds, with the shape the
/// texture was made for.
struct Kept {
    mark: u64,
    width: u32,
    height: u32,
    texture: Retained<ProtocolObject<dyn MTLTexture>>,
}

/// The buffers that hold the records of the last three frames, each with the
/// commands that read it until they finish.
#[derive(Default)]
struct Records {
    buffers: Vec<Option<(Retained<ProtocolObject<dyn MTLBuffer>>, Option<Retained<ProtocolObject<dyn MTLCommandBuffer>>>)>>,
    next: usize,
}

/// The smallest buffer for records.
const RECORDS_ROOM: usize = 64 * 1024;

/// What Metal says about a failure.
fn message(error: &objc2_foundation::NSError) -> String {
    error.localizedDescription().to_string()
}

/// A test asks that one texture of a page fails, so that a frame cannot get
/// one, as a device short of memory would leave it. A real device refuses an
/// impossible texture by raising an assertion, which no test survives.
static FAILING_TEXTURE: AtomicBool = AtomicBool::new(false);

/// Bytes in a row of a buffer that Metal copies into: it asks for rows in
/// multiples of 256 bytes.
fn row_stride(width: u32) -> usize {
    let bytes = width as usize * 4;
    bytes.div_ceil(256) * 256
}

impl Renderer {
    /// A renderer on the first Metal device of the machine.
    pub fn new() -> Result<Self, String> {
        let device = MTLCreateSystemDefaultDevice().ok_or("this machine has no Metal device")?;
        let queue = device.newCommandQueue().ok_or("Metal made no command queue")?;
        #[cfg(inuit_metallib)]
        let library = device
            .newLibraryWithData_error(&dispatch2::DispatchData::from_static_bytes(include_bytes!(
                concat!(env!("OUT_DIR"), "/paint.metallib")
            )))
            .map_err(|error| format!("the shader library could not be opened: {}", message(&error)))?;
        #[cfg(not(inuit_metallib))]
        let library = device
            .newLibraryWithSource_options_error(&NSString::from_str(include_str!("paint.metal")), Some(&MTLCompileOptions::new()))
            .map_err(|error| format!("the shader could not be compiled: {}", message(&error)))?;
        let vertex = library.newFunctionWithName(&NSString::from_str("inuit_vertex")).ok_or("the shader has no vertex function")?;
        let fragment = library.newFunctionWithName(&NSString::from_str("inuit_fragment")).ok_or("the shader has no fragment function")?;
        let descriptor = MTLRenderPipelineDescriptor::new();
        descriptor.setVertexFunction(Some(&vertex));
        descriptor.setFragmentFunction(Some(&fragment));
        descriptor.setVertexDescriptor(Some(&vertex_descriptor()));
        let attachment = unsafe { descriptor.colorAttachments().objectAtIndexedSubscript(0) };
        attachment.setPixelFormat(MTLPixelFormat::BGRA8Unorm);
        attachment.setBlendingEnabled(true);
        attachment.setRgbBlendOperation(MTLBlendOperation::Add);
        attachment.setSourceRGBBlendFactor(MTLBlendFactor::SourceAlpha);
        attachment.setDestinationRGBBlendFactor(MTLBlendFactor::OneMinusSourceAlpha);
        attachment.setAlphaBlendOperation(MTLBlendOperation::Add);
        attachment.setSourceAlphaBlendFactor(MTLBlendFactor::SourceAlpha);
        attachment.setDestinationAlphaBlendFactor(MTLBlendFactor::OneMinusSourceAlpha);
        let pipeline = device
            .newRenderPipelineStateWithDescriptor_error(&descriptor)
            .map_err(|error| format!("the drawing pipeline could not be made: {}", message(&error)))?;
        let sampler = MTLSamplerDescriptor::new();
        sampler.setMinFilter(MTLSamplerMinMagFilter::Nearest);
        sampler.setMagFilter(MTLSamplerMinMagFilter::Nearest);
        sampler.setSAddressMode(MTLSamplerAddressMode::ClampToEdge);
        sampler.setTAddressMode(MTLSamplerAddressMode::ClampToEdge);
        let sampler = device.newSamplerStateWithDescriptor(&sampler).ok_or("Metal made no sampler")?;
        let viewport = device.newBufferWithLength_options(8, MTLResourceOptions::StorageModeShared).ok_or("Metal made no buffer")?;
        Ok(Self { device, queue, pipeline, sampler, viewport, records: RefCell::default(), masks: RefCell::default(), pictures: RefCell::default() })
    }

    /// Draws a screen and gives its picture.
    pub fn render(&self, source: &Source<'_>, width: u32, height: u32) -> Result<Picture, String> {
        let length = width as usize * height as usize * 4;
        if source.records.is_empty() {
            return Ok(Picture { width, height, pixels: vec![0u8; length] });
        }
        let texture = self.texture(width, height)?;
        let commands = self.encode(source, &texture, width, height)?;
        let stride = row_stride(width);
        let copied = stride * height as usize;
        let buffer = self.device.newBufferWithLength_options(copied as NSUInteger, MTLResourceOptions::StorageModeShared).ok_or("Metal made no buffer")?;
        let blit = commands.blitCommandEncoder().ok_or("Metal made no blit encoder")?;
        // SAFETY: the buffer has room for `height` rows of `stride` bytes.
        unsafe {
            blit.copyFromTexture_sourceSlice_sourceLevel_sourceOrigin_sourceSize_toBuffer_destinationOffset_destinationBytesPerRow_destinationBytesPerImage(
                &texture,
                0,
                0,
                MTLOrigin { x: 0, y: 0, z: 0 },
                MTLSize { width: width as NSUInteger, height: height as NSUInteger, depth: 1 },
                &buffer,
                0,
                stride as NSUInteger,
                0,
            );
        }
        blit.endEncoding();
        commands.commit();
        commands.waitUntilCompleted();
        if let Some(error) = commands.error() {
            return Err(format!("Metal could not draw the screen: {}", message(&error)));
        }
        let mut pixels = vec![0u8; length];
        // SAFETY: the buffer holds `copied` bytes and the command has finished.
        let bytes = unsafe { core::slice::from_raw_parts(buffer.contents().as_ptr() as *const u8, copied) };
        for row in 0..height as usize {
            let from = row * stride;
            let to = row * width as usize * 4;
            pixels[to..to + width as usize * 4].copy_from_slice(&bytes[from..from + width as usize * 4]);
        }
        Ok(Picture { width, height, pixels })
    }

    /// A texture of the size of a screen that can be drawn into.
    pub fn texture(&self, width: u32, height: u32) -> Result<Retained<ProtocolObject<dyn MTLTexture>>, String> {
        let descriptor = MTLTextureDescriptor::new();
        descriptor.setTextureType(MTLTextureType::Type2D);
        descriptor.setPixelFormat(MTLPixelFormat::BGRA8Unorm);
        // SAFETY: a width and a height above zero are accepted for a two-dimensional texture.
        unsafe {
            descriptor.setWidth(width as NSUInteger);
            descriptor.setHeight(height as NSUInteger);
        }
        descriptor.setUsage(MTLTextureUsage::RenderTarget | MTLTextureUsage::ShaderRead);
        self.device.newTextureWithDescriptor(&descriptor).ok_or_else(|| "Metal made no texture".to_string())
    }

    /// Draws a screen into a texture and waits until it is drawn.
    pub fn draw(&self, source: &Source<'_>, target: &ProtocolObject<dyn MTLTexture>, width: u32, height: u32) -> Result<(), String> {
        let commands = self.commit(source, target, width, height)?;
        commands.waitUntilCompleted();
        if let Some(error) = commands.error() {
            return Err(format!("Metal could not draw the screen: {}", message(&error)));
        }
        Ok(())
    }

    /// Draws a screen into the texture of a drawable and hands the drawable
    /// to the screen. The commands are committed and not waited for, so the
    /// processor can go on with the next frame while the graphics processor
    /// draws this one. The command buffer is given back, so that a caller can
    /// wait for it before it changes anything a later frame shares with it.
    ///
    /// `drawable` must stay alive until its commands finish, which Metal
    /// arranges for a drawable that was presented by a command buffer.
    pub fn present(&self, source: &Source<'_>, target: &ProtocolObject<dyn MTLTexture>, drawable: &ProtocolObject<dyn MTLDrawable>, width: u32, height: u32) -> Result<Retained<ProtocolObject<dyn MTLCommandBuffer>>, String> {
        let commands = self.encode(source, target, width, height)?;
        commands.presentDrawable(drawable);
        commands.commit();
        Ok(commands)
    }

    /// Gives a screen to the graphics processor and does not wait for it.
    /// Returns the commands, which a caller can wait for when it needs to know
    /// that the screen is drawn.
    pub fn commit(&self, source: &Source<'_>, target: &ProtocolObject<dyn MTLTexture>, width: u32, height: u32) -> Result<Retained<ProtocolObject<dyn MTLCommandBuffer>>, String> {
        let commands = self.encode(source, target, width, height)?;
        commands.commit();
        Ok(commands)
    }

    /// The graphics processor this renderer draws with.
    pub fn device(&self) -> &ProtocolObject<dyn MTLDevice> {
        &self.device
    }

    /// The command buffer that draws a screen into a texture, not yet
    /// committed. A screen with no records is cleared and nothing more.
    fn encode(&self, source: &Source<'_>, target: &ProtocolObject<dyn MTLTexture>, width: u32, height: u32) -> Result<Retained<ProtocolObject<dyn MTLCommandBuffer>>, String> {
        let commands = self.queue.commandBuffer().ok_or("Metal made no command buffer")?;
        let pass = MTLRenderPassDescriptor::new();
        let attachment = unsafe { pass.colorAttachments().objectAtIndexedSubscript(0) };
        attachment.setTexture(Some(target));
        attachment.setLoadAction(MTLLoadAction::Clear);
        attachment.setClearColor(MTLClearColor { red: 0.0, green: 0.0, blue: 0.0, alpha: 0.0 });
        attachment.setStoreAction(MTLStoreAction::Store);
        let encoder = commands.renderCommandEncoderWithDescriptor(&pass).ok_or("Metal made no render encoder")?;
        let outcome = if source.records.is_empty() { Ok(()) } else { self.encode_records(source, &encoder, width, height, &commands) };
        // A frame that failed ends its encoding too, so no encoder is left
        // open on the commands that are dropped.
        encoder.endEncoding();
        outcome?;
        Ok(commands)
    }

    /// Puts the records, the pages and the size of the screen on the graphics
    /// processor, and draws the records in order.
    fn encode_records(&self, source: &Source<'_>, encoder: &ProtocolObject<dyn MTLRenderCommandEncoder>, width: u32, height: u32, commands: &ProtocolObject<dyn MTLCommandBuffer>) -> Result<(), String> {
        // SAFETY: a record is plain data with no pointer in it.
        let bytes = unsafe { core::slice::from_raw_parts(source.records.as_ptr() as *const u8, source.records.len() * core::mem::size_of::<DrawRecord>()) };
        // The pages get their textures before the frame is put in the ring: a
        // page that cannot have one fails the frame while its commands are
        // still nothing the next frame would wait for.
        let masks = self.textures(&self.masks, source.masks, source.marks, MTLPixelFormat::R8Unorm)?;
        let pictures = self.textures(&self.pictures, source.pictures, &[], MTLPixelFormat::RGBA8Unorm)?;
        let records = self.put_records(bytes, commands)?;
        // SAFETY: the buffer was made with 8 bytes, the room of two floats. A
        // caller does not write it while a frame that reads it is in flight.
        unsafe {
            let viewport = core::slice::from_raw_parts_mut(self.viewport.contents().as_ptr() as *mut f32, 2);
            viewport[0] = width as f32;
            viewport[1] = height as f32;
        }
        encoder.setRenderPipelineState(&self.pipeline);
        // SAFETY: the buffer is alive for the call and the index is in range.
        unsafe { encoder.setVertexBuffer_offset_atIndex(Some(&records), 0, 0) };
        // SAFETY: both buffers are alive for the call and the indices are in range.
        unsafe {
            encoder.setVertexBuffer_offset_atIndex(Some(&self.viewport), 0, 1);
            encoder.setFragmentSamplerState_atIndex(Some(&self.sampler), 0);
        }
        encoder.setCullMode(MTLCullMode::None);
        // Records are drawn in order. A run of neighbouring records that use
        // the same page is drawn with one call.
        let mut first = 0usize;
        while first < source.records.len() {
            let head = &source.records[first];
            let same = |record: &DrawRecord| record.op == head.op && (record.op == op::RECT || record.extra == head.extra);
            let count = source.records[first..].iter().take_while(|record| same(record)).count();
            match head.op {
                op::BLIT => {
                    if let Some(page) = masks.get(head.extra as usize) {
                        // SAFETY: the page is alive for the call and the index is in range.
                        unsafe {
                            encoder.setFragmentTexture_atIndex(Some(page), 0);
                            encoder.setFragmentTexture_atIndex(None, 1);
                            encoder.drawPrimitives_vertexStart_vertexCount_instanceCount_baseInstance(MTLPrimitiveType::TriangleStrip, 0, 4, count as NSUInteger, first as NSUInteger);
                        }
                    }
                }
                op::IMAGE => {
                    if let Some(page) = pictures.get(head.extra as usize) {
                        // SAFETY: the page is alive for the call and the index is in range.
                        unsafe {
                            encoder.setFragmentTexture_atIndex(None, 0);
                            encoder.setFragmentTexture_atIndex(Some(page), 1);
                            encoder.drawPrimitives_vertexStart_vertexCount_instanceCount_baseInstance(MTLPrimitiveType::TriangleStrip, 0, 4, count as NSUInteger, first as NSUInteger);
                        }
                    }
                }
                _ => {
                    // SAFETY: the indices are in range.
                    unsafe {
                        encoder.setFragmentTexture_atIndex(None, 0);
                        encoder.setFragmentTexture_atIndex(None, 1);
                        encoder.drawPrimitives_vertexStart_vertexCount_instanceCount_baseInstance(MTLPrimitiveType::TriangleStrip, 0, 4, count as NSUInteger, first as NSUInteger);
                    }
                }
            }
            first += count;
        }
        Ok(())
    }

    /// Puts the records of a frame into the next buffer of the three, after
    /// waiting for the frame that used it, and keeps the commands that will
    /// read it with the buffer.
    fn put_records(&self, bytes: &[u8], commands: &ProtocolObject<dyn MTLCommandBuffer>) -> Result<Retained<ProtocolObject<dyn MTLBuffer>>, String> {
        let mut records = self.records.borrow_mut();
        if records.buffers.len() < 3 {
            records.buffers.resize_with(3, || None);
        }
        records.next = (records.next + 1) % records.buffers.len();
        // SAFETY: the index is below the length of the list.
        let next = records.next;
        let slot = unsafe { records.buffers.get_unchecked_mut(next) };
        let (buffer, length) = match slot {
            Some((buffer, shown)) => {
                // The frame before may still be reading this buffer.
                if let Some(shown) = shown.take() {
                    shown.waitUntilCompleted();
                }
                let length = buffer.length() as usize;
                (Retained::clone(buffer), length)
            }
            None => (self.device.newBufferWithLength_options(RECORDS_ROOM as NSUInteger, MTLResourceOptions::StorageModeShared).ok_or("Metal made no buffer for the records")?, RECORDS_ROOM),
        };
        let buffer = if length < bytes.len() {
            let grown = bytes.len().next_power_of_two().max(RECORDS_ROOM);
            self.device.newBufferWithLength_options(grown as NSUInteger, MTLResourceOptions::StorageModeShared).ok_or("Metal made no buffer for the records")?
        } else {
            buffer
        };
        // SAFETY: the buffer holds more than `bytes.len()` bytes, its storage is
        // shared with the processor, and nothing reads it until the commands
        // are committed.
        unsafe {
            core::ptr::copy_nonoverlapping(bytes.as_ptr(), buffer.contents().as_ptr() as *mut u8, bytes.len());
        }
        *slot = Some((Retained::clone(&buffer), Some(commands.into())));
        Ok(buffer)
    }

    /// Asks the device for the texture of a descriptor. A test can make one
    /// asking fail, to see what a frame whose page cannot have a texture
    /// leaves behind.
    fn new_texture(&self, descriptor: &MTLTextureDescriptor) -> Option<Retained<ProtocolObject<dyn MTLTexture>>> {
        if FAILING_TEXTURE.swap(false, Ordering::Relaxed) {
            return None;
        }
        self.device.newTextureWithDescriptor(descriptor)
    }

    /// The texture of each page of a kind. A page whose bytes did not change
    /// keeps the texture it had.
    fn textures(&self, kept: &RefCell<Vec<Option<Kept>>>, pages: &[impl Page], marks: &[u64], format: MTLPixelFormat) -> Result<Vec<Retained<ProtocolObject<dyn MTLTexture>>>, String> {
        let mut kept = kept.borrow_mut();
        kept.resize_with(pages.len(), || None);
        let mut textures = Vec::with_capacity(pages.len());
        for (at, (page, slot)) in pages.iter().zip(kept.iter_mut()).enumerate() {
            let mark = marks.get(at).copied().filter(|mark| *mark != 0).unwrap_or_else(|| mark(page.bytes()));
            if slot.as_ref().is_none_or(|kept| kept.mark != mark || kept.width != page.width() || kept.height != page.height()) {
                let descriptor = MTLTextureDescriptor::new();
                descriptor.setTextureType(MTLTextureType::Type2D);
                descriptor.setPixelFormat(format);
                // SAFETY: a width and a height are accepted for a two-dimensional texture.
                unsafe {
                    descriptor.setWidth(page.width() as NSUInteger);
                    descriptor.setHeight(page.height() as NSUInteger);
                }
                descriptor.setUsage(MTLTextureUsage::ShaderRead);
                let texture = self.new_texture(&descriptor).ok_or("Metal made no texture for a page")?;
                if page.width() > 0 && page.height() > 0 {
                    // SAFETY: the page holds one row of `stride` bytes for each of its rows.
                    unsafe {
                        texture.replaceRegion_mipmapLevel_withBytes_bytesPerRow(
                            MTLRegion { origin: MTLOrigin { x: 0, y: 0, z: 0 }, size: MTLSize { width: page.width() as NSUInteger, height: page.height() as NSUInteger, depth: 1 } },
                            0,
                            NonNull::new(page.bytes().as_ptr() as *mut c_void).ok_or("a page is not in memory")?,
                            page.stride() as NSUInteger,
                        );
                    }
                }
                *slot = Some(Kept { mark, width: page.width(), height: page.height(), texture });
            }
            let Some(kept) = slot.as_ref() else {
                return Err("a page has no texture".into());
            };
            textures.push(Retained::clone(&kept.texture));
        }
        Ok(textures)
    }
}

/// The mark of a page's bytes when nothing else tells whether it changed: a
/// hash of them. Pages of the same size almost never share one, and a wrong
/// match would show a stale picture.
fn mark(bytes: &[u8]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for word in bytes.chunks(8) {
        let mut part = [0u8; 8];
        part[..word.len()].copy_from_slice(word);
        hash ^= u64::from_le_bytes(part);
        hash = hash.wrapping_mul(0x1000_0000_01b3);
    }
    hash ^ bytes.len() as u64
}

/// What a page of masks and a page of a picture have in common.
trait Page {
    fn width(&self) -> u32;
    fn height(&self) -> u32;
    fn stride(&self) -> u64;
    fn bytes(&self) -> &[u8];
}

impl Page for MaskPage<'_> {
    fn width(&self) -> u32 {
        self.width
    }
    fn height(&self) -> u32 {
        self.height
    }
    fn stride(&self) -> u64 {
        self.width as u64
    }
    fn bytes(&self) -> &[u8] {
        self.pixels
    }
}

impl Page for RgbaPage<'_> {
    fn width(&self) -> u32 {
        self.width
    }
    fn height(&self) -> u32 {
        self.height
    }
    fn stride(&self) -> u64 {
        self.width as u64 * 4
    }
    fn bytes(&self) -> &[u8] {
        self.pixels
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The tests that ask for a failing texture run one at a time, as the
    /// parity tests do, so that one cannot take the other's ask.
    static DEVICE: std::sync::Mutex<()> = std::sync::Mutex::new(());

    /// A renderer, or none when this machine has no Metal device.
    fn renderer() -> Option<Renderer> {
        Renderer::new().ok()
    }

    #[test]
    fn a_frame_whose_page_has_no_texture_leaves_no_commands_to_wait_for() {
        static PAGELESS: [DrawRecord; 1] = [DrawRecord {
            op: op::BLIT,
            color: 0xffff_ffff,
            rect: [0.0, 0.0, 8.0, 8.0],
            clip: [0.0, 0.0, 8.0, 8.0],
            detail: [0.0, 0.0, 1.0, 1.0],
            extra: 0,
            border: 0.0,
        }];
        static NO_PAGE: [MaskPage<'static>; 1] = [MaskPage { width: 8, height: 8, pixels: &[] }];
        let Some(renderer) = renderer() else {
            eprintln!("Skipping Metal: no Metal device");
            return;
        };
        let _device = DEVICE.lock().unwrap();
        // The device cannot give the page its texture.
        FAILING_TEXTURE.store(true, Ordering::Relaxed);
        let pageless = Source { records: &PAGELESS, masks: &NO_PAGE, pictures: &[], marks: &[] };
        assert!(renderer.render(&pageless, 16, 16).is_err(), "a page without a texture fails the frame");
        assert!(!FAILING_TEXTURE.load(Ordering::Relaxed), "the asking failed once");
        // The failed frame kept no commands in the ring, which the next frame
        // would otherwise wait for though they were never committed.
        let records = renderer.records.borrow();
        assert!(
            records.buffers.iter().flatten().all(|(_, commands)| commands.is_none()),
            "the failed frame left its commands in the ring"
        );
        drop(records);
        // And the next frame is drawn.
        let plain = Source { records: &[DrawRecord { op: op::RECT, color: 0x0000_ffff, ..PAGELESS[0] }], masks: &[], pictures: &[], marks: &[] };
        renderer.render(&plain, 16, 16).expect("the next frame is drawn");
    }

    #[test]
    fn a_picture_of_a_new_shape_loses_its_old_texture() {
        // The same bytes and the same mark, first across, then down.
        static ACROSS: [RgbaPage<'static>; 1] = [RgbaPage { width: 2, height: 1, pixels: &[255, 0, 0, 255, 0, 0, 255, 255] }];
        static DOWN: [RgbaPage<'static>; 1] = [RgbaPage { width: 1, height: 2, pixels: &[255, 0, 0, 255, 0, 0, 255, 255] }];
        let Some(renderer) = renderer() else {
            eprintln!("Skipping Metal: no Metal device");
            return;
        };
        let _device = DEVICE.lock().unwrap();
        let marks = [7u64];
        let kept = RefCell::default();
        let first = renderer.textures(&kept, &ACROSS, &marks, MTLPixelFormat::RGBA8Unorm).unwrap();
        let second = renderer.textures(&kept, &DOWN, &marks, MTLPixelFormat::RGBA8Unorm).unwrap();
        assert_eq!(first[0].width(), 2);
        assert_eq!(first[0].height(), 1);
        assert_eq!(second[0].width(), 1, "a texture of a new shape is made again, not kept by its mark");
        assert_eq!(second[0].height(), 2);
    }
}

/// Tells Metal where each field of a record is. A record is 64 bytes, and the
/// fields follow one another without gaps.
fn vertex_descriptor() -> Retained<MTLVertexDescriptor> {
    let descriptor = MTLVertexDescriptor::new();
    // Every record has the seven fields below, one after another.
    let layout = unsafe { descriptor.layouts().objectAtIndexedSubscript(0) };
    // SAFETY: the layout belongs to the descriptor.
    unsafe { layout.setStride(64) };
    layout.setStepFunction(MTLVertexStepFunction::PerInstance);
    // SAFETY: the layout belongs to the descriptor.
    unsafe { layout.setStepRate(1) };
    let attributes = descriptor.attributes();
    let fields: [(NSUInteger, MTLVertexFormat, NSUInteger); 7] = [
        (0, MTLVertexFormat::UInt, 0),
        (1, MTLVertexFormat::UInt, 4),
        (2, MTLVertexFormat::Float4, 8),
        (3, MTLVertexFormat::Float4, 24),
        (4, MTLVertexFormat::Float4, 40),
        (5, MTLVertexFormat::UInt, 56),
        (6, MTLVertexFormat::Float, 60),
    ];
    for (index, format, offset) in fields {
        // SAFETY: the index is below the 31 attributes a descriptor has.
        let attribute = unsafe { attributes.objectAtIndexedSubscript(index) };
        attribute.setFormat(format);
        // SAFETY: a buffer index below 31 is accepted, and the descriptor has that layout.
        unsafe { attribute.setBufferIndex(0) };
        // SAFETY: the attribute belongs to the descriptor.
        unsafe { attribute.setOffset(offset) };
    }
    descriptor
}
