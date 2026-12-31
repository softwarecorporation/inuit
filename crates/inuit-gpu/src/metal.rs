//! The Metal backend.
//!
//! The vertex function makes a quad for each record. Fragment functions
//! fill a rounded rectangle or copy a pixel of a mask or a picture.
//! `rounded` and `coverage_of` here are the same
//! two functions as `distance` and `coverage` in `inuit-soft`, so the pictures
//! agree.
//!
//! Metal is called through bindings to the Metal framework and nothing above
//! it: no graphics library and no scene graph sits between.

use core::cell::RefCell;
use core::ffi::c_void;
use core::ptr::NonNull;
use core::sync::atomic::{AtomicBool, Ordering};

use inuit_scene::{op, DrawRecord, Map};
use inuit_text::{MaskPage, RgbaPage};
use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2_foundation::{NSString, NSUInteger};
use objc2_metal::*;

pub use crate::{Picture, Source, TOLERANCE};

#[path = "damage.rs"]
mod damage;
use damage::Region;

type Texture = Retained<ProtocolObject<dyn MTLTexture>>;
type Commands = Retained<ProtocolObject<dyn MTLCommandBuffer>>;

// Matches Mapping in paint.metal. Only the vertex stage needs the forward map.
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Mapping {
    local: Map,
    screen: Map,
    transformed: u32,
    padding: u32,
}

struct Screen {
    texture: Texture,
    records: Vec<DrawRecord>,
    commands: Commands,
}

/// Draws records with Metal.
pub struct Renderer {
    device: Retained<ProtocolObject<dyn MTLDevice>>,
    queue: Retained<ProtocolObject<dyn MTLCommandQueue>>,
    pipeline: Retained<ProtocolObject<dyn MTLRenderPipelineState>>,
    plain: Retained<ProtocolObject<dyn MTLRenderPipelineState>>,
    picture: Retained<ProtocolObject<dyn MTLRenderPipelineState>>,
    layer_picture: Retained<ProtocolObject<dyn MTLRenderPipelineState>>,
    layer: Retained<ProtocolObject<dyn MTLRenderPipelineState>>,
    composite: Retained<ProtocolObject<dyn MTLRenderPipelineState>>,
    blur: Retained<ProtocolObject<dyn MTLRenderPipelineState>>,
    replace: Retained<ProtocolObject<dyn MTLRenderPipelineState>>,
    screen: RefCell<Option<Screen>>,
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

/// The colour of a record that paints the whole target in one plain colour: a
/// rectangle with square corners, no border and a colour that is not
/// translucent, covering the whole target inside its clip. `None` for any
/// other record. Clearing the target to that colour draws the same pixels as
/// the record does.
fn covers(record: Option<&DrawRecord>, width: u32, height: u32) -> Option<u32> {
    let record = record?;
    let [x, y, w, h] = record.rect;
    let [cx, cy, cw, ch] = record.clip;
    let whole = x <= 0.0 && y <= 0.0 && x + w >= width as f32 && y + h >= height as f32 && cx <= 0.0 && cy <= 0.0 && cx + cw >= width as f32 && cy + ch >= height as f32;
    (record.operation() == op::RECT && record.clip_index() == 0 && record.detail == [0.0; 4] && record.border <= 0.0 && record.color & 0xff == 0xff && whole).then_some(record.color)
}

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
        let plain = library.newFunctionWithName(&NSString::from_str("inuit_plain")).ok_or("missing plain fragment function")?;
        descriptor.setFragmentFunction(Some(&plain));
        let plain = device.newRenderPipelineStateWithDescriptor_error(&descriptor)
            .map_err(|error| format!("the plain pipeline could not be made: {}", message(&error)))?;
        let picture_fragment = library.newFunctionWithName(&NSString::from_str("inuit_picture")).ok_or("missing picture fragment function")?;
        descriptor.setFragmentFunction(Some(&picture_fragment));
        let picture = device.newRenderPipelineStateWithDescriptor_error(&descriptor)
            .map_err(|error| format!("the picture pipeline could not be made: {}", message(&error)))?;
        // Only the intermediate layer needs real coverage in its fourth byte.
        attachment.setSourceAlphaBlendFactor(MTLBlendFactor::One);
        let layer_picture = device.newRenderPipelineStateWithDescriptor_error(&descriptor)
            .map_err(|error| format!("the layer picture pipeline could not be made: {}", message(&error)))?;
        descriptor.setFragmentFunction(Some(&fragment));
        let layer = device.newRenderPipelineStateWithDescriptor_error(&descriptor)
            .map_err(|error| format!("the layer pipeline could not be made: {}", message(&error)))?;
        attachment.setSourceRGBBlendFactor(MTLBlendFactor::One);
        let composite = device.newRenderPipelineStateWithDescriptor_error(&descriptor)
            .map_err(|error| format!("the group pipeline could not be made: {}", message(&error)))?;
        attachment.setBlendingEnabled(false);
        descriptor.setFragmentFunction(Some(&picture_fragment));
        let replace = device.newRenderPipelineStateWithDescriptor_error(&descriptor)
            .map_err(|error| format!("the copy pipeline could not be made: {}", message(&error)))?;
        let fullscreen = library.newFunctionWithName(&NSString::from_str("inuit_fullscreen")).ok_or("missing fullscreen vertex function")?;
        let box_filter = library.newFunctionWithName(&NSString::from_str("inuit_box")).ok_or("missing box filter function")?;
        descriptor.setVertexDescriptor(None);
        descriptor.setVertexFunction(Some(&fullscreen));
        descriptor.setFragmentFunction(Some(&box_filter));
        let blur = device.newRenderPipelineStateWithDescriptor_error(&descriptor)
            .map_err(|error| format!("the blur pipeline could not be made: {}", message(&error)))?;
        Ok(Self { device, queue, pipeline, plain, picture, layer_picture, layer, composite, blur, replace, screen: RefCell::default(), records: RefCell::default(), masks: RefCell::default(), pictures: RefCell::default() })
    }

    /// Draws a screen and gives its picture.
    pub fn render(&self, source: &Source<'_>, width: u32, height: u32) -> Result<Picture, String> {
        self.readback(source, width, height, true)
    }

    fn readback(&self, source: &Source<'_>, width: u32, height: u32, retain: bool) -> Result<Picture, String> {
        let length = width as usize * height as usize * 4;
        if width == 0 || height == 0 {
            self.screen.take();
            return Ok(Picture { width, height, pixels: vec![0u8; length] });
        }
        let texture = self.texture(width, height)?;
        let commands = self.encode(source, &texture, width, height, retain)?;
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
        let commands = self.encode(source, target, width, height, true)?;
        commands.presentDrawable(drawable);
        commands.commit();
        Ok(commands)
    }

    /// Gives a screen to the graphics processor and does not wait for it.
    /// Returns the commands, which a caller can wait for when it needs to know
    /// that the screen is drawn.
    pub fn commit(&self, source: &Source<'_>, target: &ProtocolObject<dyn MTLTexture>, width: u32, height: u32) -> Result<Retained<ProtocolObject<dyn MTLCommandBuffer>>, String> {
        let commands = self.encode(source, target, width, height, false)?;
        commands.commit();
        Ok(commands)
    }

    /// The graphics processor this renderer draws with.
    pub fn device(&self) -> &ProtocolObject<dyn MTLDevice> {
        &self.device
    }

    fn encode(&self, source: &Source<'_>, target: &ProtocolObject<dyn MTLTexture>, width: u32, height: u32, retain: bool) -> Result<Commands, String> {
        crate::validate_effects(source.records)?;
        let commands = self.queue.commandBuffer().ok_or("Metal made no command buffer")?;
        let mut previous = self.screen.take().filter(|s| retain && s.texture.width() == width as usize
            && s.texture.height() == height as usize && s.commands.status() == MTLCommandBufferStatus::Completed);
        let (masks, masks_changed) = self.textures(&self.masks, source.masks, source.marks, MTLPixelFormat::R8Unorm)?;
        let (pictures, pictures_changed) = self.textures(&self.pictures, source.pictures, &[], MTLPixelFormat::RGBA8Unorm)?;
        let screen = Region::screen(width, height);
        // Selecting individual records for a scissor could drop a group boundary.
        let grouped = |records: &[DrawRecord]| records.iter().any(|r| r.operation() == op::BEGIN);
        let damage = previous.as_ref().filter(|s| !masks_changed && !pictures_changed && !grouped(source.records) && !grouped(&s.records))
            .and_then(|s| damage::changes(&s.records, source.records, screen));
        let backing = if let Some(s) = previous.as_ref() {
            Some(s.texture.clone())
        } else if retain {
            // Low memory can leave room only for the drawable. Draw directly
            // into it this time and start again without a previous picture.
            self.texture(width, height).ok()
        } else {
            None
        };
        let viewport = [width as f32, height as f32];
        if damage.as_ref().is_none_or(|regions| !regions.is_empty()) {
            // A frame drawn whole is cleared to the colour of its first record
            // when that record paints the whole target in one plain colour, and
            // the record is not drawn: the pixels are the same, and the
            // graphics processor touches every tile once less.
            let cover = damage.is_none().then(|| covers(source.records.first(), width, height)).flatten();
            self.encode_records(source.records, backing.as_deref().unwrap_or(target), &commands, &masks, &pictures, damage.as_deref(), viewport, cover)?;
        }
        if let Some(texture) = backing {
            // CAMetalLayer drawables are framebuffer-only. A blit to one is
            // illegal; one unblended image quad copies all four channels.
            let encoder = Self::pass(&commands, target, MTLLoadAction::DontCare, None)?;
            self.bind(&encoder, &viewport, &Mapping::default());
            self.replace_screen(&encoder, viewport, Some(&texture));
            encoder.endEncoding();
            let mut records = previous.take().map(|s| s.records).unwrap_or_default();
            records.clear();
            records.extend_from_slice(source.records);
            self.screen.replace(Some(Screen { texture, records, commands: commands.clone() }));
        }
        Ok(commands)
    }

    fn pass(commands: &ProtocolObject<dyn MTLCommandBuffer>, target: &ProtocolObject<dyn MTLTexture>, load: MTLLoadAction, cover: Option<u32>) -> Result<Retained<ProtocolObject<dyn MTLRenderCommandEncoder>>, String> {
        let pass = MTLRenderPassDescriptor::new();
        let attachment = unsafe { pass.colorAttachments().objectAtIndexedSubscript(0) };
        attachment.setTexture(Some(target));
        attachment.setLoadAction(load);
        attachment.setClearColor(match cover {
            Some(color) => {
                let channel = |shift: u32| f64::from((color >> shift) & 0xff) / 255.0;
                MTLClearColor { red: channel(24), green: channel(16), blue: channel(8), alpha: channel(0) }
            }
            None => MTLClearColor { red: 0.0, green: 0.0, blue: 0.0, alpha: 0.0 },
        });
        attachment.setStoreAction(MTLStoreAction::Store);
        commands.renderCommandEncoderWithDescriptor(&pass).ok_or_else(|| "Metal made no render encoder".into())
    }

    fn bind(&self, encoder: &ProtocolObject<dyn MTLRenderCommandEncoder>, viewport: &[f32; 2], mapping: &Mapping) {
        // SAFETY: Metal copies the viewport and both maps before returning.
        unsafe {
            encoder.setVertexBytes_length_atIndex(NonNull::from(viewport).cast(), 8, 1);
            encoder.setVertexBytes_length_atIndex(NonNull::from(mapping).cast(), size_of::<Mapping>(), 3);
            encoder.setFragmentBytes_length_atIndex(NonNull::from(mapping).cast(), size_of::<Mapping>(), 3);
        }
        encoder.setCullMode(MTLCullMode::None);
    }

    fn replace_screen(&self, encoder: &ProtocolObject<dyn MTLRenderCommandEncoder>, [w, h]: [f32; 2], image: Option<&ProtocolObject<dyn MTLTexture>>) {
        let rect = [0., 0., w, h];
        let mut quad = DrawRecord::fill(rect, rect, 0);
        if image.is_some() {
            quad.op = op::IMAGE;
            quad.detail = rect;
        }
        encoder.setRenderPipelineState(&self.replace);
        // SAFETY: Metal copies one complete record for the single instance.
        // Neither the clear nor the copy reads the effects binding.
        unsafe {
            encoder.setVertexBytes_length_atIndex(NonNull::from(&quad).cast(), size_of::<DrawRecord>(), 0);
            encoder.setVertexBytes_length_atIndex(NonNull::from(&quad).cast(), size_of::<DrawRecord>(), 2);
            encoder.setFragmentBytes_length_atIndex(NonNull::from(&quad).cast(), size_of::<DrawRecord>(), 2);
            encoder.setFragmentTexture_atIndex(None, 0);
            encoder.setFragmentTexture_atIndex(image, 1);
            encoder.drawPrimitives_vertexStart_vertexCount(MTLPrimitiveType::TriangleStrip, 0, 4);
        }
    }

    fn blur_layer(&self, commands: &ProtocolObject<dyn MTLCommandBuffer>, layer: &Texture, scratch: &Texture, begin: &DrawRecord, transformed: bool) -> Result<(), String> {
        let (w, h) = (layer.width() as u32, layer.height() as u32);
        let [left, top, right, bottom] = if transformed { [0, 0, w, h] } else { crate::blur_bounds(begin.rect, w, h) };
        // Each horizontal pass writes scratch; each vertical pass restores
        // the layer. Only the final composite applies the group's clips.
        for _ in 0..3 {
            for (source, target, axis) in [(layer, scratch, 0), (scratch, layer, 1)] {
                let encoder = Self::pass(commands, target, MTLLoadAction::DontCare, None)?;
                encoder.setRenderPipelineState(&self.blur);
                let params = [begin.extra, axis, left, top, right, bottom];
                // SAFETY: Metal copies the six uints. The fullscreen quad uses
                // no vertex buffer and reads only the previous pass's texture.
                unsafe {
                    encoder.setFragmentBytes_length_atIndex(NonNull::from(&params).cast(), core::mem::size_of_val(&params), 0);
                    encoder.setFragmentTexture_atIndex(Some(source), 0);
                    encoder.drawPrimitives_vertexStart_vertexCount(MTLPrimitiveType::TriangleStrip, 0, 4);
                }
                encoder.endEncoding();
            }
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn encode_records(&self, scene: &[DrawRecord], target: &ProtocolObject<dyn MTLTexture>, commands: &ProtocolObject<dyn MTLCommandBuffer>, masks: &[Texture], pictures: &[Texture], damage: Option<&[Region]>, viewport: [f32; 2], cover: Option<u32>) -> Result<(), String> {
        let (draws, effects) = inuit_scene::split_effects(scene);
        // Only layers can transform a draw. Without a table, root draws
        // cannot reference rounded clips, gradients or shadows either.
        let root = if effects.is_empty() { &self.plain } else { &self.pipeline };
        let mut selected = Vec::new();
        let mut ends = Vec::new();
        let records = if let Some(regions) = damage {
            for region in regions {
                selected.extend(draws.iter().filter(|r| region.meets(r)).copied());
                ends.push(selected.len());
            }
            // The indices in every region still refer to the original table.
            selected.extend_from_slice(effects);
            &selected[..]
        } else {
            ends.push(draws.len());
            scene
        };
        let effects_offset = if effects.is_empty() { 0 } else { (records.len() - effects.len()) * size_of::<DrawRecord>() };
        // SAFETY: a record is plain data with no pointer in it.
        let bytes = unsafe { core::slice::from_raw_parts(records.as_ptr().cast(), core::mem::size_of_val(records)) };
        let buffer = self.put_records(bytes, commands)?;
        let bind_records = |encoder: &ProtocolObject<dyn MTLRenderCommandEncoder>| {
            // SAFETY: this buffer contains every run followed by the validated
            // table. Vertices read effects and fragments read clip chains.
            unsafe {
                encoder.setVertexBuffer_offset_atIndex(Some(&buffer), 0, 0);
                encoder.setVertexBuffer_offset_atIndex(Some(&buffer), effects_offset, 2);
                encoder.setFragmentBuffer_offset_atIndex(Some(&buffer), effects_offset, 2);
            }
        };
        let load = if damage.is_some() { MTLLoadAction::Load } else { MTLLoadAction::Clear };
        let mut encoder = Self::pass(commands, target, load, cover)?;
        let mut mapping = Mapping::default();
        self.bind(&encoder, &viewport, &mapping);
        // Siblings reuse the same texture after the parent has sampled it.
        let mut layers = Vec::new();
        let mut begins = Vec::new();
        let mut scratch = None;
        let mut first = usize::from(cover.is_some());
        for (i, end) in ends.into_iter().enumerate() {
            if let Some(regions) = damage {
                encoder.setScissorRect(regions[i].scissor());
                self.replace_screen(&encoder, viewport, None);
            }
            bind_records(&encoder);
            loop {
                let (draw, picture) = if begins.is_empty() { (root, &self.picture) } else { (&self.layer, &self.layer_picture) };
                first = Self::runs(&encoder, &records[..end], first, masks, pictures, (draw, picture));
                if first == end {
                    break;
                }
                encoder.endEncoding();
                if records[first].operation() == op::BEGIN {
                    if layers.len() == begins.len() {
                        layers.push(self.texture(viewport[0] as u32, viewport[1] as u32)?);
                    }
                    encoder = Self::pass(commands, &layers[begins.len()], MTLLoadAction::Clear, None)?;
                    begins.push((first, mapping));
                    if records[first].color == 2 {
                        // Kind 2 is absolute, even inside another transform.
                        let local = Map::from_begin(&records[first]);
                        let screen = local.inverse().ok_or("invalid group mapping")?;
                        mapping = Mapping { local, screen, transformed: 1, padding: 0 };
                    }
                    self.bind(&encoder, &viewport, &mapping);
                    bind_records(&encoder);
                } else {
                    let (begin, saved) = begins.pop().ok_or("unmatched group end")?;
                    let (parents, children) = layers.split_at(begins.len());
                    if records[begin].extra != 0 {
                        let temp = match &scratch {
                            Some(texture) => texture,
                            None => scratch.insert(self.texture(viewport[0] as u32, viewport[1] as u32)?),
                        };
                        self.blur_layer(commands, &children[0], temp, &records[begin], mapping.transformed != 0)?;
                    }
                    // The begin's clips belong to the parent, not the finished layer.
                    mapping = saved;
                    let parent = parents.last().map_or(target, |layer| &**layer);
                    encoder = Self::pass(commands, parent, MTLLoadAction::Load, None)?;
                    self.bind(&encoder, &viewport, &mapping);
                    bind_records(&encoder);
                    encoder.setRenderPipelineState(&self.composite);
                    // SAFETY: the matching begin supplies the quad and its clips.
                    // The child pass has ended and its texture is not the parent.
                    unsafe {
                        encoder.setFragmentTexture_atIndex(Some(&children[0]), 1);
                        encoder.drawPrimitives_vertexStart_vertexCount_instanceCount_baseInstance(MTLPrimitiveType::TriangleStrip, 0, 4, 1, begin as NSUInteger);
                    }
                }
                first += 1;
            }
        }
        encoder.endEncoding();
        Ok(())
    }

    fn runs(encoder: &ProtocolObject<dyn MTLRenderCommandEncoder>, records: &[DrawRecord], mut first: usize, masks: &[Texture], pictures: &[Texture],
            (draw, picture): (&ProtocolObject<dyn MTLRenderPipelineState>, &ProtocolObject<dyn MTLRenderPipelineState>)) -> usize {
        // Records are drawn in order. A run of neighbouring records that use
        // the same page is drawn with one call.
        let mut painting_picture = None;
        while first < records.len() {
            let head = &records[first];
            let operation = head.operation();
            if matches!(operation, op::BEGIN | op::END) {
                break;
            }
            let image = operation == op::IMAGE;
            if painting_picture != Some(image) {
                encoder.setRenderPipelineState(if image { picture } else { draw });
                painting_picture = Some(image);
            }
            let same = |record: &DrawRecord| record.operation() == operation && (operation == op::RECT || record.extra == head.extra);
            let count = records[first..].iter().take_while(|record| same(record)).count();
            match operation {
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
        first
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
                if let Some(shown) = shown.take().filter(|c| c.status() != MTLCommandBufferStatus::NotEnqueued) {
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
    fn textures(&self, kept: &RefCell<Vec<Option<Kept>>>, pages: &[impl Page], marks: &[u64], format: MTLPixelFormat) -> Result<(Vec<Texture>, bool), String> {
        let mut kept = kept.borrow_mut();
        let mut changed = kept.len() != pages.len();
        kept.resize_with(pages.len(), || None);
        let mut textures = Vec::with_capacity(pages.len());
        for (at, (page, slot)) in pages.iter().zip(kept.iter_mut()).enumerate() {
            let mark = marks.get(at).copied().filter(|mark| *mark != 0).unwrap_or_else(|| mark(page.bytes()));
            if slot.as_ref().is_none_or(|kept| kept.mark != mark || kept.width != page.width() || kept.height != page.height()) {
                changed = true;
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
        Ok((textures, changed))
    }
}

/// The mark of a page's bytes when nothing else tells whether it changed: a
/// hash of them. Pages of the same size almost never share one, and a wrong
/// match would show a stale picture.
fn mark(bytes: &[u8]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    let (words, tail) = bytes.as_chunks::<8>();
    for word in words {
        hash ^= u64::from_le_bytes(*word);
        hash = hash.wrapping_mul(0x1000_0000_01b3);
    }
    if !tail.is_empty() {
        let mut part = [0u8; 8];
        part[..tail.len()].copy_from_slice(tail);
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
    fn nested_opacity_scales_premultiplied_overlap_once_per_group() {
        if MTLCreateSystemDefaultDevice().is_none() {
            return;
        }
        let _device = DEVICE.lock().unwrap();
        let renderer = Renderer::new().unwrap();
        let viewport = [0., 0., 2., 1.];
        let begin = DrawRecord { op: op::BEGIN, border: 0.5, ..DrawRecord::fill(viewport, viewport, 1) };
        let outer = DrawRecord { clip: [0., 0., 1., 1.], ..begin };
        let end = DrawRecord { op: op::END, ..DrawRecord::fill([0.; 4], [0.; 4], 0) };
        let red = DrawRecord::fill(viewport, viewport, 0xff00_0080);
        let records = [outer, begin, red, red, end, end];
        let source = Source { records: &records, masks: &[], pictures: &[], marks: &[] };
        let picture = renderer.render(&source, 2, 1).unwrap();
        // Two half-alpha reds give 192, then each group halves RGB and alpha.
        assert_eq!(picture.pixels, [0, 0, 48, 48, 0, 0, 0, 0]);
    }

    #[test]
    fn group_opacity_rounds_the_product_before_adding_half() {
        if MTLCreateSystemDefaultDevice().is_none() {
            return;
        }
        let _device = DEVICE.lock().unwrap();
        let renderer = Renderer::new().unwrap();
        let pixel = [0., 0., 1., 1.];
        let blue = DrawRecord::fill(pixel, pixel, 0x0000_ffff);
        let red = DrawRecord::fill(pixel, pixel, 0xff00_0013);
        // At the middle opacity, fusing 19 * opacity + 0.5 loses the red byte.
        for (bits, value) in [(0x3cd7_9434, 0), (0x3cd7_9435, 1), (0x3cd7_9436, 1)] {
            let begin = DrawRecord { op: op::BEGIN, border: f32::from_bits(bits), ..DrawRecord::fill(pixel, pixel, 1) };
            let records = [blue, begin, red, DrawRecord::end()];
            let source = Source { records: &records, masks: &[], pictures: &[], marks: &[] };
            let picture = renderer.render(&source, 1, 1).unwrap();
            assert_eq!(picture.pixels, [255 - value, 0, value, 255], "opacity {bits:#x}");
        }
    }

    #[test]
    fn blur_rounds_each_axis_and_counts_offscreen_pixels_as_zero() {
        if MTLCreateSystemDefaultDevice().is_none() {
            return;
        }
        let _device = DEVICE.lock().unwrap();
        let renderer = Renderer::new().unwrap();
        let viewport = [0., 0., 4., 3.];
        let begin = DrawRecord { op: op::BEGIN, extra: 1, border: 1., ..DrawRecord::fill(viewport, viewport, 1) };
        let corner = DrawRecord::fill([0., 0., 1., 1.], viewport, 0xff00_00ff);
        let records = [begin, corner, DrawRecord::end()];
        let source = Source { records: &records, masks: &[], pictures: &[], marks: &[] };
        let picture = renderer.render(&source, 4, 3).unwrap();
        let expected = [6, 7, 4, 1, 7, 9, 5, 2, 4, 5, 3, 1];
        for (pixel, value) in picture.pixels.chunks_exact(4).zip(expected) {
            assert_eq!(pixel, [0, 0, value, value]);
        }
    }

    #[test]
    #[ignore = "release measurement on a Mac with Metal"]
    fn companion_caret() {
        let _device = DEVICE.lock().unwrap();
        let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
        let mut host = inuit::Host::new(font.to_vec(), 0).unwrap();
        host.set_folder(concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/companion"));
        let ir = inuit_crepus::lower_for_inuit(include_str!("../../../examples/companion/CompanionScreen.inui")).unwrap();
        let context = include_bytes!("../../../examples/companion/context.json");
        let frame = host.frame(ir.as_bytes(), context, 390., 844., 2.).unwrap();
        let mut visible = frame.records.to_vec();
        visible.push(DrawRecord::fill([96., 320., 2., 36.], [0., 0., 780., 1688.], 0xffffffff));
        let regions = damage::changes(frame.records, &visible, Region::screen(780, 1688)).unwrap();
        let count = visible.iter().filter(|r| regions[0].meets(r)).count();
        eprintln!("caret on: {count}/{} scene records", visible.len());
        assert!(count > 0 && count < visible.len());
        let direct = Renderer::new().unwrap();
        let retained = Renderer::new().unwrap();
        let target = direct.texture(780, 1688).unwrap();
        for records in [frame.records, &visible, frame.records] {
            let source = Source { records, masks: &frame.pages, marks: &frame.marks, pictures: &frame.images };
            let full = direct.readback(&source, 780, 1688, false).unwrap();
            let partial = retained.render(&source, 780, 1688).unwrap();
            assert!(full.pixels == partial.pixels, "caret differed from direct full render");
        }
        // Alternate full and partial batches. Include submission and GPU
        // completion, but neither display pacing nor a CPU readback.
        for _ in 0..5 {
            for (renderer, retain) in [(&direct, false), (&retained, true)] {
                let mut times = Vec::new();
                let mut gpu = Vec::new();
                for i in 0..110 {
                    let records = if i % 2 == 0 { frame.records } else { &visible };
                    let source = Source { records, masks: &frame.pages, marks: &frame.marks, pictures: &frame.images };
                    let start = std::time::Instant::now();
                    let commands = renderer.encode(&source, &target, 780, 1688, retain).unwrap();
                    commands.commit();
                    commands.waitUntilCompleted();
                    let elapsed = start.elapsed();
                    assert!(commands.error().is_none());
                    if i >= 10 {
                        times.push(elapsed);
                        gpu.push(std::time::Duration::from_secs_f64(commands.GPUEndTime() - commands.GPUStartTime()));
                    }
                }
                times.sort_unstable();
                gpu.sort_unstable();
                eprintln!("retain={retain} median {:?}, GPU {:?}", times[50], gpu[50]);
            }
        }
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
        let (first, _) = renderer.textures(&kept, &ACROSS, &marks, MTLPixelFormat::RGBA8Unorm).unwrap();
        let (second, _) = renderer.textures(&kept, &DOWN, &marks, MTLPixelFormat::RGBA8Unorm).unwrap();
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
