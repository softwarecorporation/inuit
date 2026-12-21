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

use core::ffi::c_void;
use core::ptr::NonNull;

use inuit_scene::{op, DrawRecord};
use inuit_text::{MaskPage, RgbaPage};
use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2_foundation::{NSString, NSUInteger};
use objc2_metal::*;

/// The shader, in Metal's shading language.
const SHADER: &str = r#"
#include <metal_stdlib>
using namespace metal;

// A drawing record, as the vertex descriptor lays it out: 64 bytes.
struct RecordIn {
    uint op [[attribute(0)]];
    uint color [[attribute(1)]];
    float4 rect [[attribute(2)]];
    float4 clip [[attribute(3)]];
    float4 detail [[attribute(4)]];
    uint extra [[attribute(5)]];
    float border [[attribute(6)]];
};

// What the vertex function passes on for each pixel of a quad.
struct VertexOut {
    float4 position [[position]];
    float4 rect [[user(locn0)]];
    float4 clip [[user(locn1)]];
    float4 detail [[user(locn2)]];
    uint op [[user(locn3)]];
    uint color [[user(locn4)]];
    uint extra [[user(locn5)]];
    float border [[user(locn6)]];
};

vertex VertexOut inuit_vertex(
    uint corner [[vertex_id]],
    const RecordIn record [[stage_in]],
    constant float2& viewport [[buffer(1)]]
) {
    float2 edge = float2(corner & 1u, (corner >> 1u) & 1u);
    float2 point;
    if (record.op == 1u) {
        // A rectangle is drawn half a pixel larger on every side, so that its
        // antialiased edge is not cut off.
        point = record.rect.xy - 0.5 + edge * (record.rect.zw + 1.0);
    } else {
        point = record.rect.xy + edge * record.rect.zw;
    }
    VertexOut out;
    out.position = float4(point.x / viewport.x * 2.0 - 1.0, 1.0 - point.y / viewport.y * 2.0, 0.0, 1.0);
    out.rect = record.rect;
    out.clip = record.clip;
    out.detail = record.detail;
    out.op = record.op;
    out.color = record.color;
    out.extra = record.extra;
    out.border = record.border;
    return out;
}

float rounded(float2 point, float4 rect, float4 radii) {
    float2 half_size = rect.zw * 0.5;
    float2 middle = rect.xy + half_size;
    float radius = point.x < middle.x ? (point.y < middle.y ? radii.x : radii.w)
                                      : (point.y < middle.y ? radii.y : radii.z);
    radius = clamp(radius, 0.0, min(half_size.x, half_size.y));
    float2 q = abs(point - middle) - (half_size - radius);
    return length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - radius;
}

float coverage_of(float distance) {
    return clamp(0.5 - distance, 0.0, 1.0);
}

float4 rgba(uint color) {
    return float4((color >> 24) & 0xffu, (color >> 16) & 0xffu, (color >> 8) & 0xffu, color & 0xffu) / 255.0;
}

fragment float4 inuit_fragment(
    VertexOut in [[stage_in]],
    texture2d<float> masks [[texture(0)]],
    texture2d<float> pictures [[texture(1)]],
    sampler nearest [[sampler(0)]]
) {
    float2 pixel = in.position.xy;
    if (pixel.x < in.clip.x || pixel.y < in.clip.y ||
        pixel.x >= in.clip.x + in.clip.z || pixel.y >= in.clip.y + in.clip.w) {
        discard_fragment();
    }
    if (in.op == 1u) {
        float4 fill_colour = rgba(in.color);
        float distance = rounded(pixel, in.rect, in.detail);
        float fill = coverage_of(distance);
        if (in.border <= 0.0) {
            return float4(fill_colour.rgb, fill_colour.a * fill);
        }
        float4 edge_colour = rgba(in.extra);
        float inner = fill_colour.a * (fill - coverage_of(distance + in.border));
        float ring = edge_colour.a * (fill - coverage_of(distance + in.border));
        float alpha = ring + inner * (1.0 - ring);
        float3 rgb = edge_colour.rgb * ring + fill_colour.rgb * inner * (1.0 - ring);
        return alpha > 0.0 ? float4(rgb / alpha, alpha) : float4(0.0);
    }
    if (in.op == 2u) {
        float2 size = float2(masks.get_width(), masks.get_height());
        float2 texel = in.detail.xy + floor(pixel) - in.rect.xy;
        float mask = masks.sample(nearest, (texel + 0.5) / size).r;
        float4 colour = rgba(in.color);
        return float4(colour.rgb, colour.a * mask);
    }
    float2 size = float2(pictures.get_width(), pictures.get_height());
    float2 within = (pixel - in.rect.xy) / in.rect.zw * in.detail.zw;
    float4 colour = pictures.sample(nearest, (in.detail.xy + floor(within) + 0.5) / size);
    return float4(colour.rgb, colour.a * coverage_of(rounded(pixel, in.rect, float4(in.border))));
}
"#;

/// How far apart the pictures of Metal and of the processor may be.
pub const TOLERANCE: u8 = 4;

/// Draws records with Metal.
pub struct Renderer {
    device: Retained<ProtocolObject<dyn MTLDevice>>,
    queue: Retained<ProtocolObject<dyn MTLCommandQueue>>,
    pipeline: Retained<ProtocolObject<dyn MTLRenderPipelineState>>,
    sampler: Retained<ProtocolObject<dyn MTLSamplerState>>,
    /// The size of the screen, for the vertex function.
    viewport: Retained<ProtocolObject<dyn MTLBuffer>>,
}

/// A picture drawn with Metal.
pub struct Picture {
    pub width: u32,
    pub height: u32,
    /// Blue, green, red and an unused byte for each pixel, a row at a time.
    pub pixels: Vec<u8>,
}

/// The parts of a screen a backend draws.
pub struct Source<'a> {
    pub records: &'a [DrawRecord],
    pub masks: &'a [MaskPage<'a>],
    pub pictures: &'a [RgbaPage<'a>],
}

/// What Metal says about a failure.
fn message(error: &objc2_foundation::NSError) -> String {
    error.localizedDescription().to_string()
}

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
        let library = device
            .newLibraryWithSource_options_error(&NSString::from_str(SHADER), Some(&MTLCompileOptions::new()))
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
        Ok(Self { device, queue, pipeline, sampler, viewport })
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
        let commands = self.encode(source, target, width, height)?;
        commands.commit();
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
        if !source.records.is_empty() {
            self.encode_records(source, &encoder, width, height)?;
        }
        encoder.endEncoding();
        Ok(commands)
    }

    /// Puts the records, the pages and the size of the screen on the graphics
    /// processor, and draws the records in order.
    fn encode_records(&self, source: &Source<'_>, encoder: &ProtocolObject<dyn MTLRenderCommandEncoder>, width: u32, height: u32) -> Result<(), String> {
        // SAFETY: a record is plain data with no pointer in it.
        let bytes = unsafe { core::slice::from_raw_parts(source.records.as_ptr() as *const u8, source.records.len() * core::mem::size_of::<DrawRecord>()) };
        let pointer = NonNull::new(bytes.as_ptr() as *mut c_void).ok_or("the records are not in memory")?;
        // SAFETY: `pointer` is valid for the length given, and Metal copies out of it before the call returns.
        let records = unsafe { self.device.newBufferWithBytes_length_options(pointer, bytes.len() as NSUInteger, MTLResourceOptions::StorageModeShared) }
            .ok_or("Metal made no buffer for the records")?;
        // SAFETY: the buffer was made with 8 bytes, the room of two floats. A
        // caller does not write it while a frame that reads it is in flight.
        unsafe {
            let viewport = core::slice::from_raw_parts_mut(self.viewport.contents().as_ptr() as *mut f32, 2);
            viewport[0] = width as f32;
            viewport[1] = height as f32;
        }
        let masks = self.pages(source.masks, MTLPixelFormat::R8Unorm)?;
        let pictures = self.pages(source.pictures, MTLPixelFormat::RGBA8Unorm)?;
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

    /// Makes one texture for each page of a kind and fills it with the page.
    fn pages(&self, pages: &[impl Page], format: MTLPixelFormat) -> Result<Vec<Retained<ProtocolObject<dyn MTLTexture>>>, String> {
        let mut textures = Vec::with_capacity(pages.len());
        for page in pages {
            let descriptor = MTLTextureDescriptor::new();
            descriptor.setTextureType(MTLTextureType::Type2D);
            descriptor.setPixelFormat(format);
            // SAFETY: a width and a height are accepted for a two-dimensional texture.
            unsafe {
                descriptor.setWidth(page.width() as NSUInteger);
                descriptor.setHeight(page.height() as NSUInteger);
            }
            descriptor.setUsage(MTLTextureUsage::ShaderRead);
            let texture = self.device.newTextureWithDescriptor(&descriptor).ok_or("Metal made no texture for a page")?;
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
            textures.push(texture);
        }
        Ok(textures)
    }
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
