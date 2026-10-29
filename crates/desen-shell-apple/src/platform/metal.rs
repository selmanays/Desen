//! Native Metal execution. No language, file parsing or core calls cross here.
//! The bridge uses the existing audited Objective-C send/ownership machinery.
use super::ffi::Object;
use super::foundation::NSString;
use super::objc::{ClassRef, Encode, Id, Message, autoreleasepool, sel, send, to_bool};
use desen_frame::{Frame, IDENTITY, ImagePart, PartKind, Rect, Resource, Size, Transform};
use desen_render_gpu::{
    BlurAxes, BlurAxis, BlurLayout, BlurLayoutError, Device, Encoder, Op, Plan, QuadParams as Params,
    SampleDomain, Target, blend_code, clip_quad, filter_matrices, image_quad, multiply,
    projective_gaussian_params, solid_quad,
};
use desen_render_gpu::{Glyphs, Primitive, PrimitiveBounds, prepare_primitive, validate_glyph};
use std::collections::BTreeMap;
use std::ffi::c_void;
use std::rc::Rc;

#[link(name = "Metal", kind = "framework")]
unsafe extern "C" {
    fn MTLCreateSystemDefaultDevice() -> *mut Object;
}
#[repr(C)]
#[derive(Clone, Copy)]
struct MetalSize {
    width: usize,
    height: usize,
    depth: usize,
}
#[repr(C)]
#[derive(Clone, Copy)]
struct MetalRegion {
    origin: MetalSize,
    size: MetalSize,
}
// SAFETY: MTLTypes.h defines both structs as consecutive NSUInteger fields;
// this bridge targets 64-bit Apple ABIs. Neither struct is returned here.
unsafe impl Encode for MetalSize {
    const ENCODING: &'static str = "{?=QQQ}";
    const STRET: bool = true;
}
// SAFETY: MTLRegion is {MTLOrigin,MTLSize}, each three NSUInteger fields.
unsafe impl Encode for MetalRegion {
    const ENCODING: &'static str = "{?={?=QQQ}{?=QQQ}}";
    const STRET: bool = true;
}
struct ComputeResources<'a> {
    source: Option<&'a Texture>,
    buffer: Option<&'a Id<Object>>,
    samples: Option<&'a SampleBuffer>,
}
#[derive(Debug)]
pub enum Error {
    Objc(super::objc::Error),
    Unavailable(&'static str),
    CommandFailed,
    Compilation { stage: &'static str, description: Option<String> },
    UnsupportedFrame(&'static str),
    InvalidFrame,
    BufferSize,
}
impl From<super::objc::Error> for Error {
    fn from(e: super::objc::Error) -> Self {
        Self::Objc(e)
    }
}
impl From<BlurLayoutError> for Error {
    fn from(error: BlurLayoutError) -> Self {
        match error {
            BlurLayoutError::Projective => Self::UnsupportedFrame("projective layer Gaussian sampling"),
            BlurLayoutError::Backdrop => Self::UnsupportedFrame("GPU backdrop execution"),
            BlurLayoutError::Range | BlurLayoutError::Allocation => Self::BufferSize,
            BlurLayoutError::Invalid => Self::InvalidFrame,
        }
    }
}
fn owned(raw: *mut Object, what: &'static str) -> Result<Id<Object>, Error> {
    // SAFETY: every caller passes nil or a +1 object from a Create/new call.
    unsafe { Id::from_owned(raw) }.ok_or(Error::Unavailable(what))
}
fn retained(raw: *mut Object, what: &'static str) -> Result<Id<Object>, Error> {
    // SAFETY: every caller passes nil or a live +0 object returned by Metal.
    unsafe { Id::retain(raw) }.ok_or(Error::Unavailable(what))
}
#[derive(Clone, Copy)]
struct Region {
    x: u32,
    y: u32,
    width: u32,
    height: u32,
}
// Both slots come directly from the declared Metal compiler methods.
// NSError is +0 and remains live inside create()'s autorelease pool.
fn compiled(raw: *mut Object, error: *mut Object, stage: &'static str) -> Result<Id<Object>, Error> {
    if !raw.is_null() {
        return owned(raw, stage);
    }
    let description = if error.is_null() {
        None
    } else {
        let error = retained(error, "Metal compiler NSError")?;
        // SAFETY: a real NSError's localizedDescription takes no arguments
        // and returns a live +0 NSString, retained before UTF-16 copying.
        let text: *mut Object = unsafe { send(error.as_ptr(), sel!(c"localizedDescription"), ()) };
        // SAFETY: the declared NSError property returns nil or NSString.
        unsafe { NSString::retained(text) }.map(|text| text.to_string_lossy())
    };
    Err(Error::Compilation { stage, description })
}

struct Texture {
    object: Id<Object>,
    // R32Float carries replacement coverage above the stored color alpha.
    // Ordinary paint has no replacement excess, preserving normal Over exactly.
    knockout: Option<Id<Object>>,
    size: Size,
}
impl Clone for Texture {
    fn clone(&self) -> Self {
        Self { object: self.object.clone(), knockout: self.knockout.clone(), size: self.size }
    }
}

// Execution chunks bound target storage independently of the Frame size.
// The real dependency halo is added by BlurLayout; this is not authored data.
const TILE_SIDE: u32 = 256;

struct SampleBuffer {
    object: Id<Object>,
    color_bytes: usize,
    size: Size,
}
#[derive(Default)]
struct EffectTextures {
    gaussian: Option<Texture>,
    backdrop: Option<Texture>,
    primitive: Option<Texture>,
    samples: Option<SampleBuffer>,
}
struct SampleOwner<'a> {
    buffer: Option<&'a SampleBuffer>,
    target: Option<u32>,
}
impl SampleOwner<'_> {
    fn resolve(
        &mut self,
        device: &MetalDevice,
        command: &Id<Object>,
        targets: &BTreeMap<u32, Texture>,
        regions: &[Region],
    ) -> Result<(), Error> {
        let Some(owner) = self.target.take() else {
            return Ok(());
        };
        let samples = self.buffer.ok_or(Error::InvalidFrame)?;
        let target = targets.get(&owner).ok_or(Error::InvalidFrame)?;
        for region in regions {
            device.dispatch_with_buffer(
                command,
                &device.samples_resolve,
                target,
                ComputeResources { source: None, buffer: None, samples: Some(samples) },
                Params::default(),
                *region,
            )?;
        }
        Ok(())
    }
    fn select(
        &mut self,
        device: &MetalDevice,
        command: &Id<Object>,
        targets: &BTreeMap<u32, Texture>,
        target: u32,
        regions: &[Region],
    ) -> Result<(), Error> {
        if self.target == Some(target) {
            return Ok(());
        }
        self.resolve(device, command, targets, regions)?;
        let samples = self.buffer.ok_or(Error::InvalidFrame)?;
        let texture = targets.get(&target).ok_or(Error::InvalidFrame)?;
        if samples.size != texture.size {
            return Err(Error::InvalidFrame);
        }
        for region in regions {
            device.dispatch_with_buffer(
                command,
                &device.samples_begin,
                texture,
                ComputeResources { source: None, buffer: None, samples: Some(samples) },
                Params::default(),
                *region,
            )?;
        }
        self.target = Some(target);
        Ok(())
    }
}
struct PrimitivePass<'a> {
    space: (Transform, [f32; 2]),
    effects: &'a EffectTextures,
    regions: &'a [Region],
    samples: Option<&'a SampleBuffer>,
}
#[derive(Clone, Copy)]
struct Sampling {
    axes: BlurAxes,
    origin: [f32; 2],
}
#[derive(Clone, Copy)]
struct GaussianPass {
    axis: BlurAxis,
    projective: Option<Transform>,
    origin: [f32; 2],
}
struct TileInputs<'a, 'frame> {
    plan: &'a Plan<'frame>,
    layout: &'a BlurLayout,
    textures: &'a BTreeMap<u64, Texture>,
    glyphs: &'a Glyphs,
    effects: &'a EffectTextures,
    releases_at: &'a BTreeMap<usize, Vec<u32>>,
}

pub struct MetalDevice {
    device: Id<Object>,
    queue: Id<Object>,
    clear: Id<Object>,
    clip: Id<Object>,
    opacity: Id<Object>,
    mask: Id<Object>,
    composite: Id<Object>,
    filter: Id<Object>,
    gaussian: Id<Object>,
    backdrop: Id<Object>,
    reach: Id<Object>,
    primitive_mask: Id<Object>,
    primitive_shadow: Id<Object>,
    samples_begin: Id<Object>,
    samples_resolve: Id<Object>,
    samples_solid: Id<Object>,
    samples_image: Id<Object>,
    samples_primitive: Id<Object>,
    glyphs: Glyphs,
    textures: BTreeMap<u64, Texture>,
    output: Option<Texture>,
    scratch: Vec<Texture>,
    size: Size,
    pixels: Option<Vec<u8>>,
    effects: EffectTextures,
    #[cfg(feature = "native-tests")]
    texture_observation: std::cell::Cell<(u64, u64)>,
}
impl MetalDevice {
    pub fn new() -> Result<Self, Error> {
        autoreleasepool(Self::create)
    }
    fn create() -> Result<Self, Error> {
        // SAFETY: Metal's Create function returns +1 or nil, no arguments.
        let device = owned(unsafe { MTLCreateSystemDefaultDevice() }, "MTLCreateSystemDefaultDevice")?;
        // SAFETY: MTLDevice property is an NSUInteger enum; RGBA8 read/write
        // textures require tier1, checked before compiling/dispatching.
        let tier: usize = unsafe { send(device.as_ptr(), sel!(c"readWriteTextureSupport"), ()) };
        if tier == 0 {
            return Err(Error::Unavailable("Metal read/write textures"));
        }
        // SAFETY: newCommandQueue returns +1, no arguments.
        let queue = owned(unsafe { send(device.as_ptr(), sel!(c"newCommandQueue"), ()) }, "newCommandQueue")?;
        let source = NSString::new(desen_render_gpu::QUAD_METAL_SOURCE)?;
        let mut error: *mut Object = std::ptr::null_mut();
        // SAFETY: the source is a live NSString, options=nil, NSError** points
        // to a writable live object slot. The new method returns +1 or nil.
        let library = compiled(
            unsafe {
                send(
                    device.as_ptr(),
                    sel!(c"newLibraryWithSource:options:error:"),
                    (source.as_object(), std::ptr::null_mut::<Object>(), (&raw mut error).cast_const()),
                )
            },
            error,
            "Metal shader library",
        )?;
        let make = |name: &str| -> Result<Id<Object>, Error> {
            let name = NSString::new(name)?;
            // SAFETY: library and NSString are live; the new method returns +1.
            let function = owned(
                unsafe { send(library.as_ptr(), sel!(c"newFunctionWithName:"), (name.as_object(),)) },
                "Metal function",
            )?;
            let mut error: *mut Object = std::ptr::null_mut();
            // SAFETY: the function is live and error slot is writable; +1 result.
            compiled(
                unsafe {
                    send(
                        device.as_ptr(),
                        sel!(c"newComputePipelineStateWithFunction:error:"),
                        (function.as_ptr(), (&raw mut error).cast_const()),
                    )
                },
                error,
                "Metal compute pipeline",
            )
        };
        let clear = make("clear_target")?;
        let (clip, opacity, mask, composite) =
            (make("clip_layer")?, make("opacity_layer")?, make("mask_layer")?, make("composite_layer")?);
        let filter = make("filter_layer")?;
        let gaussian = make("gaussian_layer")?;
        let backdrop = make("backdrop_layer")?;
        let primitive_mask = make("primitive_mask")?;
        let primitive_shadow = make("primitive_shadow")?;
        let reach = make("projective_reach")?;
        let samples_begin = make("samples_begin")?;
        let samples_resolve = make("samples_resolve")?;
        let samples_solid = make("samples_solid")?;
        let samples_image = make("samples_image")?;
        let samples_primitive = make("samples_primitive")?;
        Ok(Self {
            device,
            queue,
            clear,
            clip,
            opacity,
            mask,
            composite,
            filter,
            gaussian,
            backdrop,
            reach,
            primitive_mask,
            primitive_shadow,
            samples_begin,
            samples_resolve,
            samples_solid,
            samples_image,
            samples_primitive,
            glyphs: Glyphs::new(),
            textures: BTreeMap::new(),
            output: None,
            scratch: Vec::new(),
            size: Size::default(),
            pixels: None,
            effects: EffectTextures::default(),
            #[cfg(feature = "native-tests")]
            texture_observation: std::cell::Cell::new((0, 0)),
        })
    }
    fn texture(&self, size: Size) -> Result<Texture, Error> {
        self.texture_format(size, 70)
    }
    fn texture_format(&self, size: Size, format: usize) -> Result<Texture, Error> {
        let object = self.texture_object(size, format)?;
        // MTLPixelFormatR32Float=55, an actual retained metadata plane, not
        // an authored setting or substituted image alpha.
        let knockout = self.texture_object(size, 55)?;
        Ok(Texture { object, knockout: Some(knockout), size })
    }
    fn texture_object(&self, size: Size, format: usize) -> Result<Id<Object>, Error> {
        if size.width == 0 || size.height == 0 {
            return Err(Error::InvalidFrame);
        }
        let class = ClassRef::get(c"MTLTextureDescriptor")?;
        // SAFETY: the factory takes the actual requested MTLPixelFormat, NSUInteger
        // dimensions and BOOL, returning a live autoreleased descriptor.
        let descriptor = retained(
            unsafe {
                send(
                    class.as_object(),
                    sel!(c"texture2DDescriptorWithPixelFormat:width:height:mipmapped:"),
                    (format, size.width as usize, size.height as usize, to_bool(false)),
                )
            },
            "MTLTextureDescriptor",
        )?;
        // SAFETY: setters take NSUInteger enums. ShaderRead|ShaderWrite=3,
        // StorageModeShared=0 permits replaceRegion/getBytes with CPU access.
        unsafe {
            send::<_, ()>(descriptor.as_ptr(), sel!(c"setUsage:"), (3usize,));
            send::<_, ()>(descriptor.as_ptr(), sel!(c"setStorageMode:"), (0usize,));
        }
        // SAFETY: live descriptor, new method returns +1 or nil.
        let object = owned(
            unsafe { send(self.device.as_ptr(), sel!(c"newTextureWithDescriptor:"), (descriptor.as_ptr(),)) },
            "Metal texture",
        )?;
        #[cfg(feature = "native-tests")]
        {
            // SAFETY: width and height are NSUInteger properties of the
            // successfully retained MTLTexture, with no arguments.
            let (width, height): (usize, usize) = unsafe {
                (send(object.as_ptr(), sel!(c"width"), ()), send(object.as_ptr(), sel!(c"height"), ()))
            };
            let area = (width as u64).checked_mul(height as u64).ok_or(Error::BufferSize)?;
            let (largest, allocations) = self.texture_observation.get();
            self.texture_observation
                .set((largest.max(area), allocations.checked_add(1).ok_or(Error::BufferSize)?));
        }
        Ok(object)
    }
    fn upload(&self, image: &desen_frame::ImageResource) -> Result<Texture, Error> {
        let size = Size { width: image.width, height: image.height };
        let bytes = (size.width as usize)
            .checked_mul(size.height as usize)
            .and_then(|n| n.checked_mul(4))
            .ok_or(Error::InvalidFrame)?;
        if image.pixels.len() != bytes {
            return Err(Error::InvalidFrame);
        }
        // Immutable image/media pixels are ordinary paint, never a captured
        // backdrop. Their replacement excess is structurally zero; the
        // image kernel does not read a source metadata plane.
        let texture = Texture { object: self.texture_object(size, 70)?, knockout: None, size };
        let region = MetalRegion {
            origin: MetalSize { width: 0, height: 0, depth: 0 },
            size: MetalSize { width: size.width as usize, height: size.height as usize, depth: 1 },
        };
        // SAFETY: shared RGBA8 dimensions match the initialized source
        // slice and row stride; replaceRegion copies before returning.
        unsafe {
            send::<_, ()>(
                texture.object.as_ptr(),
                sel!(c"replaceRegion:mipmapLevel:withBytes:bytesPerRow:"),
                (region, 0usize, image.pixels.as_ptr().cast::<c_void>(), size.width as usize * 4),
            );
        }
        Ok(texture)
    }
    fn dispatch(
        &self,
        command: &Id<Object>,
        pipeline: &Id<Object>,
        target: &Texture,
        source: Option<&Texture>,
        params: Params,
        region: Region,
    ) -> Result<(), Error> {
        self.dispatch_with_buffer(
            command,
            pipeline,
            target,
            ComputeResources { source, buffer: None, samples: None },
            params,
            region,
        )
    }
    fn dispatch_with_buffer(
        &self,
        command: &Id<Object>,
        pipeline: &Id<Object>,
        target: &Texture,
        resources: ComputeResources<'_>,
        mut params: Params,
        region: Region,
    ) -> Result<(), Error> {
        let ComputeResources { source, buffer, samples } = resources;
        if region.width == 0 || region.height == 0 {
            return Ok(());
        }
        let target_knockout = target.knockout.as_ref().ok_or(Error::InvalidFrame)?;
        params.size = [target.size.width, target.size.height, region.x, region.y];
        // SAFETY: commandBuffer getter returns a live +0 encoder; retain it
        // until endEncoding, before another encoder is opened on this buffer.
        let encoder = retained(
            unsafe { send(command.as_ptr(), sel!(c"computeCommandEncoder"), ()) },
            "computeCommandEncoder",
        )?;
        // SAFETY: exact declared Metal method signatures; setBytes copies the
        // repr(C) Params (matching Metal float4/uint4 layout) during this call.
        unsafe {
            send::<_, ()>(encoder.as_ptr(), sel!(c"setComputePipelineState:"), (pipeline.as_ptr(),));
            send::<_, ()>(encoder.as_ptr(), sel!(c"setTexture:atIndex:"), (target.object.as_ptr(), 0usize));
            send::<_, ()>(encoder.as_ptr(), sel!(c"setTexture:atIndex:"), (target_knockout.as_ptr(), 2usize));
            if let Some(source) = source {
                send::<_, ()>(
                    encoder.as_ptr(),
                    sel!(c"setTexture:atIndex:"),
                    (source.object.as_ptr(), 1usize),
                );
                if let Some(knockout) = &source.knockout {
                    send::<_, ()>(
                        encoder.as_ptr(),
                        sel!(c"setTexture:atIndex:"),
                        (knockout.as_ptr(), 3usize),
                    );
                }
            }
            if let Some(buffer) = buffer {
                send::<_, ()>(
                    encoder.as_ptr(),
                    sel!(c"setBuffer:offset:atIndex:"),
                    (buffer.as_ptr(), 0usize, 1usize),
                );
            }
            if let Some(samples) = samples {
                // Both regions belong to one checked live Metal allocation.
                // float4 colors occupy [0,color_bytes); scalar excess follows.
                send::<_, ()>(
                    encoder.as_ptr(),
                    sel!(c"setBuffer:offset:atIndex:"),
                    (samples.object.as_ptr(), 0usize, 2usize),
                );
                send::<_, ()>(
                    encoder.as_ptr(),
                    sel!(c"setBuffer:offset:atIndex:"),
                    (samples.object.as_ptr(), samples.color_bytes, 3usize),
                );
            }
            send::<_, ()>(
                encoder.as_ptr(),
                sel!(c"setBytes:length:atIndex:"),
                ((&raw const params).cast::<c_void>(), std::mem::size_of::<Params>(), 0usize),
            );
            // One thread per actual damaged device pixel; no authored size
            // is replaced by a window constant. 8x8 is a dispatch group only.
            send::<_, ()>(
                encoder.as_ptr(),
                sel!(c"dispatchThreads:threadsPerThreadgroup:"),
                (
                    MetalSize { width: region.width as usize, height: region.height as usize, depth: 1 },
                    MetalSize { width: 8, height: 8, depth: 1 },
                ),
            );
            send::<_, ()>(encoder.as_ptr(), sel!(c"endEncoding"), ());
        }
        Ok(())
    }
    fn dispatch_filters(
        &self,
        command: &Id<Object>,
        target: &Texture,
        filters: &[desen_frame::Filter],
        regions: &[Region],
    ) -> Result<(), Error> {
        if filters.is_empty() || regions.is_empty() {
            return Ok(());
        }
        let matrices = filter_matrices(filters).map_err(|error| match error {
            desen_render_gpu::FilterError::NonFinite => Error::InvalidFrame,
            desen_render_gpu::FilterError::Allocation => Error::BufferSize,
        })?;
        let count = u32::try_from(matrices.len()).map_err(|_| Error::BufferSize)?;
        let length = matrices
            .len()
            .checked_mul(std::mem::size_of::<desen_render_gpu::FilterMatrix>())
            .ok_or(Error::BufferSize)?;
        // SAFETY: Metal copies exactly the initialized, repr(C,align(16))
        // matrix slice into a new shared MTLBuffer. ResourceOptions=0 is
        // StorageModeShared. A real buffer avoids setBytes' 4 KiB limit.
        let buffer = owned(
            unsafe {
                send(
                    self.device.as_ptr(),
                    sel!(c"newBufferWithBytes:length:options:"),
                    (matrices.as_ptr().cast::<c_void>(), length, 0usize),
                )
            },
            "Metal filter matrix buffer",
        )?;
        let params = Params { options: [count, 0, 0, 0], ..Params::default() };
        for region in regions {
            self.dispatch_with_buffer(
                command,
                &self.filter,
                target,
                ComputeResources { source: None, buffer: Some(&buffer), samples: None },
                params,
                *region,
            )?;
        }
        // The command buffer's retained references keep this MTLBuffer live
        // through GPU completion, just like the textures bound above.
        Ok(())
    }
    fn axis_reach(&self, matrix: Transform, axis: BlurAxis, domain: SampleDomain) -> Result<[u32; 2], Error> {
        if domain.size.width == 0 || domain.size.height == 0 {
            return Ok([0; 2]);
        }
        let kernel = desen_render_gpu::Gaussian::new(axis.sigma).map_err(|_| Error::BufferSize)?;
        // Match convolution's real native capacity before dispatching taps.
        // SAFETY: MTLDevice.maxBufferLength is an NSUInteger property.
        let maximum: usize = unsafe { send(self.device.as_ptr(), sel!(c"maxBufferLength"), ()) };
        if kernel.byte_len().map_err(|_| Error::BufferSize)? > maximum {
            return Err(Error::BufferSize);
        }
        let mut params = projective_gaussian_params(matrix, axis, domain.origin.map(|value| value as f32))?;
        params.size = [domain.size.width, domain.size.height, 0, 0];
        let initial = [0_u32; 3];
        // SAFETY: the shared buffer copies exactly three initialized uints;
        // atomic_uint has uint32 size/alignment in the Metal shader.
        let buffer = owned(
            unsafe {
                send(
                    self.device.as_ptr(),
                    sel!(c"newBufferWithBytes:length:options:"),
                    (initial.as_ptr().cast::<c_void>(), std::mem::size_of_val(&initial), 0usize),
                )
            },
            "Metal projective reach buffer",
        )?;
        // SAFETY: queue getter returns a live +0 retained-reference command.
        let command = retained(
            unsafe { send(self.queue.as_ptr(), sel!(c"commandBuffer"), ()) },
            "Metal reach commandBuffer",
        )?;
        // SAFETY: the live command returns a +0 compute encoder.
        let encoder = retained(
            unsafe { send(command.as_ptr(), sel!(c"computeCommandEncoder"), ()) },
            "Metal reach encoder",
        )?;
        // SAFETY: these are the declared pipeline/byte/buffer/dispatch methods.
        // Params matches the shader ABI, buffer is shared and large enough,
        // and actual SampleDomain dimensions determine every dispatched pixel.
        unsafe {
            send::<_, ()>(encoder.as_ptr(), sel!(c"setComputePipelineState:"), (self.reach.as_ptr(),));
            send::<_, ()>(
                encoder.as_ptr(),
                sel!(c"setBytes:length:atIndex:"),
                ((&raw const params).cast::<c_void>(), std::mem::size_of::<Params>(), 0usize),
            );
            send::<_, ()>(
                encoder.as_ptr(),
                sel!(c"setBuffer:offset:atIndex:"),
                (buffer.as_ptr(), 0usize, 1usize),
            );
            send::<_, ()>(
                encoder.as_ptr(),
                sel!(c"dispatchThreads:threadsPerThreadgroup:"),
                (
                    MetalSize {
                        width: domain.size.width as usize,
                        height: domain.size.height as usize,
                        depth: 1,
                    },
                    MetalSize { width: 8, height: 8, depth: 1 },
                ),
            );
            send::<_, ()>(encoder.as_ptr(), sel!(c"endEncoding"), ());
            send::<_, ()>(command.as_ptr(), sel!(c"commit"), ());
            send::<_, ()>(command.as_ptr(), sel!(c"waitUntilCompleted"), ());
        }
        // SAFETY: status is NSUInteger; Completed=4, after the real wait.
        let status: usize = unsafe { send(command.as_ptr(), sel!(c"status"), ()) };
        if status != 4 {
            return Err(Error::CommandFailed);
        }
        // SAFETY: contents returns this live shared buffer's byte pointer;
        // its three uint32 values are initialized and GPU writes completed.
        let values: *const u32 =
            unsafe { send::<_, *mut c_void>(buffer.as_ptr(), sel!(c"contents"), ()) }.cast();
        if values.is_null() {
            return Err(Error::Unavailable("completed Metal reach bytes"));
        }
        // SAFETY: the checked live allocation contains exactly these three
        // aligned initialized uints and remains retained through copying.
        let values = unsafe { std::slice::from_raw_parts(values, 3) };
        if values[2] != 0 {
            return Err(Error::BufferSize);
        }
        Ok([values[0], values[1]])
    }
    fn sample_reach(&self, axes: BlurAxes, domain: SampleDomain) -> Result<[u32; 2], Error> {
        let matrix = axes.projective.ok_or(Error::InvalidFrame)?;
        let second = self.axis_reach(matrix, axes.axes[1], domain)?;
        let first = self.axis_reach(matrix, axes.axes[0], domain.expanded(second)?)?;
        Ok([
            first[0].checked_add(second[0]).ok_or(Error::BufferSize)?,
            first[1].checked_add(second[1]).ok_or(Error::BufferSize)?,
        ])
    }
    fn gaussian_pass(
        &self,
        command: &Id<Object>,
        target: &Texture,
        source: &Texture,
        pass: GaussianPass,
    ) -> Result<(), Error> {
        let GaussianPass { axis, projective, origin } = pass;
        let kernel = desen_render_gpu::Gaussian::new(axis.sigma).map_err(|_| Error::InvalidFrame)?;
        let length = kernel.byte_len().map_err(|_| Error::BufferSize)?;
        // Actual MTLDevice capacity is checked before host allocation.
        // SAFETY: the live MTLDevice property returns an NSUInteger with no arguments.
        let maximum: usize = unsafe { send(self.device.as_ptr(), sel!(c"maxBufferLength"), ()) };
        if length > maximum {
            return Err(Error::BufferSize);
        }
        let weights = kernel.weights().map_err(|_| Error::BufferSize)?;
        // SAFETY: Metal copies the initialized float weights into a new shared buffer;
        // its byte length was checked against real device capacity before allocation.
        let buffer = owned(
            unsafe {
                send(
                    self.device.as_ptr(),
                    sel!(c"newBufferWithBytes:length:options:"),
                    (weights.as_ptr().cast::<c_void>(), length, 0usize),
                )
            },
            "Metal Gaussian weights",
        )?;
        let params = if let Some(matrix) = projective {
            projective_gaussian_params(matrix, axis, origin)?
        } else {
            Params {
                options: [kernel.radius(), 0, 0, 0],
                source: [axis.direction[0], axis.direction[1], 0.0, 0.0],
                ..Params::default()
            }
        };
        let region = Region { x: 0, y: 0, width: target.size.width, height: target.size.height };
        self.dispatch_with_buffer(
            command,
            &self.gaussian,
            target,
            ComputeResources { source: Some(source), buffer: Some(&buffer), samples: None },
            params,
            region,
        )
    }
    fn convolve_axes(
        &self,
        command: &Id<Object>,
        target: &Texture,
        sampling: Sampling,
        effects: &EffectTextures,
    ) -> Result<(), Error> {
        let axes = sampling.axes;
        if axes.axes.iter().all(|axis| axis.sigma == 0.0) {
            return Ok(());
        }
        // RGBA32Float=125 in the installed SDK. Both encoders retain their
        // actual weights/texture references through command completion.
        let horizontal = effects.gaussian.as_ref().ok_or(Error::InvalidFrame)?;
        if horizontal.size != target.size {
            return Err(Error::InvalidFrame);
        }
        let pass = |axis| GaussianPass { axis, projective: axes.projective, origin: sampling.origin };
        self.gaussian_pass(command, horizontal, target, pass(axes.axes[0]))?;
        self.gaussian_pass(command, target, horizontal, pass(axes.axes[1]))
    }
    fn paint_backdrop(
        &self,
        command: &Id<Object>,
        target: &Texture,
        sources: &[&Texture],
        params: Params,
        sampling: Sampling,
        effects: &EffectTextures,
    ) -> Result<(), Error> {
        let region = Region { x: 0, y: 0, width: target.size.width, height: target.size.height };
        let snapshot = effects.backdrop.as_ref().ok_or(Error::InvalidFrame)?;
        if snapshot.size != target.size {
            return Err(Error::InvalidFrame);
        }
        self.dispatch(command, &self.clear, snapshot, None, Params::default(), region)?;
        // Real active ancestors form the already-painted backdrop. Reading
        // only a transparent isolated parent would erase its lower ancestors.
        for source in sources {
            if source.size != target.size {
                return Err(Error::InvalidFrame);
            }
            self.dispatch(
                command,
                &self.composite,
                snapshot,
                Some(source),
                Params { color: [1.0, 0.0, 0.0, 0.0], ..Params::default() },
                region,
            )?;
        }
        self.convolve_axes(command, snapshot, sampling, effects)?;
        self.dispatch(command, &self.backdrop, target, Some(snapshot), params, region)
    }
    pub fn readback(&self) -> Result<Vec<u8>, Error> {
        if self.size.width == 0 || self.size.height == 0 {
            return Ok(Vec::new());
        }
        let source = self.pixels.as_ref().ok_or(Error::Unavailable("completed GPU output"))?;
        let mut copy = Vec::new();
        copy.try_reserve_exact(source.len()).map_err(|_| Error::BufferSize)?;
        copy.extend_from_slice(source);
        Ok(copy)
    }
    fn texture_region_bytes(texture: &Texture, read: Region) -> Result<Vec<u8>, Error> {
        if read.x.checked_add(read.width).is_none_or(|x| x > texture.size.width)
            || read.y.checked_add(read.height).is_none_or(|y| y > texture.size.height)
        {
            return Err(Error::BufferSize);
        }
        let size = Size { width: read.width, height: read.height };
        let bytes = (size.width as usize)
            .checked_mul(size.height as usize)
            .and_then(|n| n.checked_mul(4))
            .ok_or(Error::BufferSize)?;
        let mut pixels = Vec::new();
        pixels.try_reserve_exact(bytes).map_err(|_| Error::BufferSize)?;
        pixels.resize(bytes, 0);
        let region = MetalRegion {
            origin: MetalSize { width: read.x as usize, height: read.y as usize, depth: 0 },
            size: MetalSize { width: size.width as usize, height: size.height as usize, depth: 1 },
        };
        // SAFETY: callers waited for actual GPU completion. Texture is the
        // same shared RGBA8 allocation sized above; getBytes writes exactly it.
        unsafe {
            send::<_, ()>(
                texture.object.as_ptr(),
                sel!(c"getBytes:bytesPerRow:fromRegion:mipmapLevel:"),
                (pixels.as_mut_ptr().cast::<c_void>(), size.width as usize * 4, region, 0usize),
            );
        }
        Ok(pixels)
    }
}

fn damage(size: Size, rects: &[Rect], full: bool) -> Result<Vec<Region>, Error> {
    if size.width == 0 || size.height == 0 {
        return Ok(Vec::new());
    }
    if full {
        return Ok(vec![Region { x: 0, y: 0, width: size.width, height: size.height }]);
    }
    let mut union: Option<[u32; 4]> = None;
    for r in rects {
        if ![r.x, r.y, r.width, r.height].iter().all(|v| v.is_finite()) {
            return Err(Error::InvalidFrame);
        }
        if r.width <= 0.0 || r.height <= 0.0 {
            continue;
        }
        let clamp = |v: f64, side: u32| v.clamp(0.0, f64::from(side)) as u32;
        let a = [
            clamp(f64::from(r.x).floor(), size.width),
            clamp(f64::from(r.y).floor(), size.height),
            clamp((f64::from(r.x) + f64::from(r.width)).ceil(), size.width),
            clamp((f64::from(r.y) + f64::from(r.height)).ceil(), size.height),
        ];
        if a[2] <= a[0] || a[3] <= a[1] {
            continue;
        }
        union = Some(match union {
            None => a,
            Some(b) => [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])],
        });
    }
    Ok(union
        .map(|r| vec![Region { x: r[0], y: r[1], width: r[2] - r[0], height: r[3] - r[1] }])
        .unwrap_or_default())
}
fn image_part(
    id: u64,
    resource: u64,
    vertices: &[desen_render_gpu::ImageVertex; 6],
    source: Rect,
    sampling: desen_frame::Sampling,
    addressing: desen_frame::ImageAddress,
) -> ImagePart {
    let _ = id;
    ImagePart {
        image: resource,
        source,
        dest: Rect::new(
            vertices[0].position[0],
            vertices[0].position[1],
            vertices[1].position[0] - vertices[0].position[0],
            vertices[2].position[1] - vertices[0].position[1],
        ),
        sampling,
        addressing,
    }
}
fn preflight(plan: &Plan<'_>, glyphs: &Glyphs) -> Result<(), Error> {
    let size = plan
        .ops
        .iter()
        .find_map(|op| match op {
            Op::BeginFrame { size, .. } => Some(*size),
            _ => None,
        })
        .ok_or(Error::InvalidFrame)?;
    let width = i32::try_from(size.width).map_err(|_| Error::BufferSize)?;
    let height = i32::try_from(size.height).map_err(|_| Error::BufferSize)?;
    let bounds = PrimitiveBounds::new(0, 0, width, height);
    let mut stack = vec![(0u64, Target(0), IDENTITY)];
    for op in &plan.ops {
        match op {
            Op::Upload(Resource::Image(_))
            | Op::Upload(Resource::Media(_))
            | Op::Release(_)
            | Op::EndFrame => {}
            Op::BeginFrame { damage, .. } => {
                if damage.iter().any(|r| ![r.x, r.y, r.width, r.height].iter().all(|v| v.is_finite())) {
                    return Err(Error::InvalidFrame);
                }
            }
            Op::BeginLayer { id, transform, target, parent, isolated } => {
                let (_, actual_parent, matrix) = *stack.last().ok_or(Error::InvalidFrame)?;
                if *parent != actual_parent || target.0 >= plan.targets || (!*isolated && target != parent) {
                    return Err(Error::InvalidFrame);
                }
                stack.push((*id, *target, multiply(matrix, *transform).map_err(|_| Error::InvalidFrame)?));
            }
            Op::EndLayer { id, target } => {
                if stack.len() <= 1 {
                    return Err(Error::InvalidFrame);
                }
                let (actual_id, actual_target, _) = stack.pop().ok_or(Error::InvalidFrame)?;
                if *id != actual_id || *target != actual_target {
                    return Err(Error::InvalidFrame);
                }
            }
            Op::Draw { target, part } => {
                if *target != stack.last().ok_or(Error::InvalidFrame)?.1 {
                    return Err(Error::InvalidFrame);
                }
                let matrix = stack.last().ok_or(Error::InvalidFrame)?.2;
                if !matches!(&part.kind,PartKind::Rect(rect) if solid_quad(rect,matrix).is_ok()) {
                    let _ =
                        prepare_primitive(part, matrix, bounds, glyphs).map_err(|_| Error::InvalidFrame)?;
                }
            }
            Op::Image { target, id, resource, vertices, source, sampling, addressing } => {
                if *target != stack.last().ok_or(Error::InvalidFrame)?.1 {
                    return Err(Error::InvalidFrame);
                }
                image_quad(
                    &image_part(*id, *resource, vertices, *source, *sampling, *addressing),
                    stack.last().ok_or(Error::InvalidFrame)?.2,
                )
                .map_err(|_| Error::InvalidFrame)?;
            }
            Op::Clip { target, clip } => {
                if *target != stack.last().ok_or(Error::InvalidFrame)?.1 {
                    return Err(Error::InvalidFrame);
                }
                clip_quad(clip, stack.last().ok_or(Error::InvalidFrame)?.2)
                    .map_err(|_| Error::InvalidFrame)?;
            }
            Op::AlphaMask { target, mask } => {
                if target == mask || target.0 >= plan.targets || mask.0 >= plan.targets {
                    return Err(Error::InvalidFrame);
                }
            }
            Op::Opacity { target, opacity } => {
                if target.0 >= plan.targets || !opacity.is_finite() {
                    return Err(Error::InvalidFrame);
                }
            }
            Op::Composite { source, target, opacity, .. } => {
                if source == target
                    || source.0 >= plan.targets
                    || target.0 >= plan.targets
                    || !opacity.is_finite()
                {
                    return Err(Error::InvalidFrame);
                }
            }
            Op::Filters { target, filters } => {
                if target.0 >= plan.targets || filters.iter().any(|filter| !filter.amount.is_finite()) {
                    return Err(Error::InvalidFrame);
                }
            }
            Op::Blur { target, radius } => {
                if *target != stack.last().ok_or(Error::InvalidFrame)?.1
                    || target.0 >= plan.targets
                    || !radius.is_finite()
                    || *radius < 0.0
                {
                    return Err(Error::InvalidFrame);
                }
            }
            Op::Upload(Resource::Glyph(glyph)) => {
                if !validate_glyph(glyph) {
                    return Err(Error::InvalidFrame);
                }
            }
            Op::Backdrop { source, target, effect } => {
                let (_, actual_target, matrix) = *stack.last().ok_or(Error::InvalidFrame)?;
                let parent = stack
                    .get(stack.len().checked_sub(2).ok_or(Error::InvalidFrame)?)
                    .ok_or(Error::InvalidFrame)?
                    .1;
                if source == target
                    || *source != parent
                    || *target != actual_target
                    || source.0 >= plan.targets
                    || target.0 >= plan.targets
                    || !effect.blur.is_finite()
                    || effect.blur < 0.0
                    || !effect.saturation.is_finite()
                    || effect.saturation < 0.0
                {
                    return Err(Error::InvalidFrame);
                }
                clip_quad(&desen_frame::Clip { rect: effect.rect, radii: effect.radii }, matrix)
                    .map_err(|_| Error::InvalidFrame)?;
            }
        }
    }
    if stack.len() != 1 {
        return Err(Error::InvalidFrame);
    }
    Ok(())
}

/// Last use is derived from the actual plan, including a mask consumed
/// after its EndLayer. Scratch textures return to the pool only then.
fn target_releases(plan: &Plan<'_>) -> BTreeMap<usize, Vec<u32>> {
    let mut last = BTreeMap::new();
    for (index, op) in plan.ops.iter().enumerate() {
        let mut use_target = |target: Target| {
            if target.0 != 0 {
                last.insert(target.0, index);
            }
        };
        match op {
            Op::BeginLayer { target, parent, .. } => {
                use_target(*target);
                use_target(*parent);
            }
            Op::Draw { target, .. }
            | Op::Image { target, .. }
            | Op::Clip { target, .. }
            | Op::Filters { target, .. }
            | Op::Blur { target, .. }
            | Op::Opacity { target, .. }
            | Op::EndLayer { target, .. } => use_target(*target),
            Op::AlphaMask { target, mask } => {
                use_target(*target);
                use_target(*mask);
            }
            Op::Composite { source, target, .. } | Op::Backdrop { source, target, .. } => {
                use_target(*source);
                use_target(*target);
            }
            _ => {}
        }
    }
    let mut release: BTreeMap<usize, Vec<u32>> = BTreeMap::new();
    for (target, index) in last {
        release.entry(index).or_default().push(target);
    }
    release
}

impl MetalDevice {
    fn reusable_texture(
        &self,
        previous: Option<Texture>,
        size: Size,
        format: usize,
    ) -> Result<Texture, Error> {
        match previous {
            Some(texture) if texture.size == size => Ok(texture),
            _ => self.texture_format(size, format),
        }
    }
    fn reusable_samples(&self, previous: Option<SampleBuffer>, size: Size) -> Result<SampleBuffer, Error> {
        if let Some(buffer) = previous
            && buffer.size == size
        {
            return Ok(buffer);
        }
        let count = (size.width as usize)
            .checked_mul(size.height as usize)
            .and_then(|n| n.checked_mul(16))
            .ok_or(Error::BufferSize)?;
        u32::try_from(count).map_err(|_| Error::BufferSize)?;
        let color_bytes = count.checked_mul(std::mem::size_of::<[f32; 4]>()).ok_or(Error::BufferSize)?;
        let length = color_bytes
            .checked_add(count.checked_mul(std::mem::size_of::<f32>()).ok_or(Error::BufferSize)?)
            .ok_or(Error::BufferSize)?;
        // SAFETY: the NSUInteger property is the actual native capacity.
        let maximum: usize = unsafe { send(self.device.as_ptr(), sel!(c"maxBufferLength"), ()) };
        if length > maximum {
            return Err(Error::BufferSize);
        }
        // SAFETY: Metal owns this checked shared allocation. samples_begin
        // writes every color/excess sample from the real target before use.
        let object = owned(
            unsafe { send(self.device.as_ptr(), sel!(c"newBufferWithLength:options:"), (length, 0usize)) },
            "Metal ordered paint samples",
        )?;
        Ok(SampleBuffer { object, color_bytes, size })
    }
    fn render_tile(
        &mut self,
        inputs: &TileInputs<'_, '_>,
        output: &Texture,
        tile: Region,
    ) -> Result<(), Error> {
        let TileInputs { plan, layout, textures, glyphs, effects, releases_at } = *inputs;
        let storage = output.size;
        let regions = [Region { x: 0, y: 0, width: storage.width, height: storage.height }];
        // SAFETY: commandBuffer is a live +0 object from the owned queue.
        // Metal's default retained-references buffer keeps textures/pipelines
        // alive through completion; local Id owners also outlive the wait.
        let command = retained(
            unsafe { send(self.queue.as_ptr(), sel!(c"commandBuffer"), ()) },
            "Metal commandBuffer",
        )?;
        for region in &regions {
            self.dispatch(&command, &self.clear, output, None, Params::default(), *region)?;
        }
        let mut stack: Vec<Transform> =
            vec![[1.0, 0.0, -(tile.x as f32), 0.0, 1.0, -(tile.y as f32), 0.0, 0.0, 1.0]];
        let mut target_stack = vec![Target(0)];
        let mut targets = BTreeMap::from([(0u32, output.clone())]);
        let mut spare: Vec<Texture> =
            self.scratch.iter().filter(|texture| texture.size == storage).cloned().collect();
        let mut scratch_peak = 0usize;
        let mut samples = SampleOwner { buffer: effects.samples.as_ref(), target: None };
        for (index, op) in plan.ops.iter().enumerate() {
            // Same-target draws keep one ordered sample owner. Effects and
            // isolated target changes require actual resolved device pixels.
            let barrier = match op {
                Op::Draw { .. }
                | Op::Image { .. }
                | Op::BeginFrame { .. }
                | Op::EndFrame
                | Op::Upload(_)
                | Op::Release(_) => false,
                Op::BeginLayer { target, parent, .. } => target != parent,
                Op::EndLayer { target, .. } => {
                    target_stack.iter().rev().nth(1).is_some_and(|parent| parent != target)
                }
                _ => true,
            };
            if barrier {
                samples.resolve(self, &command, &targets, &regions)?;
            }
            match op {
                Op::BeginLayer { transform, target, parent, isolated, .. } => {
                    let matrix = *stack.last().ok_or(Error::InvalidFrame)?;
                    stack.push(multiply(matrix, *transform).map_err(|_| Error::InvalidFrame)?);
                    target_stack.push(*target);
                    if *isolated && target != parent {
                        let texture = match spare.pop() {
                            Some(texture) => texture,
                            None => self.texture(storage)?,
                        };
                        for region in &regions {
                            self.dispatch(&command, &self.clear, &texture, None, Params::default(), *region)?;
                        }
                        targets.insert(target.0, texture);
                        scratch_peak = scratch_peak.max(targets.len() - 1);
                    }
                }
                Op::EndLayer { .. } => {
                    stack.pop();
                    target_stack.pop();
                }
                Op::Draw { target, part } => {
                    let target_id = target.0;
                    let global = multiply(
                        [1.0, 0.0, tile.x as f32, 0.0, 1.0, tile.y as f32, 0.0, 0.0, 1.0],
                        *stack.last().ok_or(Error::InvalidFrame)?,
                    )
                    .map_err(|_| Error::InvalidFrame)?;
                    let matrix = layout
                        .transform(*stack.last().ok_or(Error::InvalidFrame)?)
                        .map_err(|_| Error::InvalidFrame)?;
                    let target = targets.get(&target_id).ok_or(Error::InvalidFrame)?;
                    if let PartKind::Rect(rect) = &part.kind
                        && let Ok(params) = solid_quad(rect, matrix)
                    {
                        if let Some(params) = params {
                            samples.select(self, &command, &targets, target_id, &regions)?;
                            for region in &regions {
                                self.dispatch_with_buffer(
                                    &command,
                                    &self.samples_solid,
                                    target,
                                    ComputeResources {
                                        source: None,
                                        buffer: None,
                                        samples: effects.samples.as_ref(),
                                    },
                                    params,
                                    *region,
                                )?;
                            }
                        }
                    } else {
                        let width = i32::try_from(storage.width).map_err(|_| Error::BufferSize)?;
                        let height = i32::try_from(storage.height).map_err(|_| Error::BufferSize)?;
                        let prepared = prepare_primitive(
                            part,
                            matrix,
                            PrimitiveBounds::new(0, 0, width, height),
                            glyphs,
                        )
                        .map_err(|_| Error::InvalidFrame)?;
                        for primitive in prepared {
                            if primitive.shadow {
                                samples.resolve(self, &command, &targets, &regions)?;
                            } else {
                                samples.select(self, &command, &targets, target_id, &regions)?;
                            }
                            self.paint_primitive(
                                &command,
                                target,
                                &primitive,
                                PrimitivePass {
                                    space: (
                                        global,
                                        [
                                            tile.x as f32 - layout.origin[0] as f32,
                                            tile.y as f32 - layout.origin[1] as f32,
                                        ],
                                    ),
                                    effects,
                                    regions: &regions,
                                    samples: if primitive.shadow { None } else { effects.samples.as_ref() },
                                },
                            )?;
                        }
                    }
                }
                Op::Image { target, id, resource, vertices, source, sampling, addressing, .. } => {
                    let image = image_part(*id, *resource, vertices, *source, *sampling, *addressing);
                    let texture =
                        textures.get(resource).ok_or(Error::Unavailable("ready image/media GPU texture"))?;
                    if let Some(params) = image_quad(
                        &image,
                        layout
                            .transform(*stack.last().ok_or(Error::InvalidFrame)?)
                            .map_err(|_| Error::InvalidFrame)?,
                    )
                    .map_err(|_| Error::InvalidFrame)?
                    {
                        let target_id = target.0;
                        samples.select(self, &command, &targets, target_id, &regions)?;
                        let target = targets.get(&target_id).ok_or(Error::InvalidFrame)?;
                        for region in &regions {
                            self.dispatch_with_buffer(
                                &command,
                                &self.samples_image,
                                target,
                                ComputeResources {
                                    source: Some(texture),
                                    buffer: None,
                                    samples: effects.samples.as_ref(),
                                },
                                params,
                                *region,
                            )?;
                        }
                    }
                }
                Op::Clip { target, clip } => {
                    let params = clip_quad(
                        clip,
                        layout
                            .transform(*stack.last().ok_or(Error::InvalidFrame)?)
                            .map_err(|_| Error::InvalidFrame)?,
                    )
                    .map_err(|_| Error::InvalidFrame)?;
                    let target = targets.get(&target.0).ok_or(Error::InvalidFrame)?;
                    for region in &regions {
                        self.dispatch(&command, &self.clip, target, None, params, *region)?;
                    }
                }
                Op::Opacity { target, opacity } => {
                    let target = targets.get(&target.0).ok_or(Error::InvalidFrame)?;
                    let params = Params { color: [*opacity, 0.0, 0.0, 0.0], ..Params::default() };
                    for region in &regions {
                        self.dispatch(&command, &self.opacity, target, None, params, *region)?;
                    }
                }
                Op::AlphaMask { target, mask } => {
                    let target = targets.get(&target.0).ok_or(Error::InvalidFrame)?;
                    let mask = targets.get(&mask.0).ok_or(Error::InvalidFrame)?;
                    for region in &regions {
                        self.dispatch(&command, &self.mask, target, Some(mask), Params::default(), *region)?;
                    }
                }
                Op::Filters { target, filters } => {
                    let target = targets.get(&target.0).ok_or(Error::InvalidFrame)?;
                    self.dispatch_filters(&command, target, filters, &regions)?;
                }
                Op::Backdrop { source, target, effect } => {
                    let source = targets.get(&source.0).ok_or(Error::InvalidFrame)?;
                    let target = targets.get(&target.0).ok_or(Error::InvalidFrame)?;
                    let matrix = layout
                        .transform(*stack.last().ok_or(Error::InvalidFrame)?)
                        .map_err(|_| Error::InvalidFrame)?;
                    let mut params =
                        clip_quad(&desen_frame::Clip { rect: effect.rect, radii: effect.radii }, matrix)
                            .map_err(|_| Error::InvalidFrame)?;
                    params.color = [effect.saturation, 0.0, 0.0, 0.0];
                    let mut ancestors = Vec::new();
                    ancestors.try_reserve_exact(target_stack.len()).map_err(|_| Error::BufferSize)?;
                    let mut previous = None;
                    for owner in target_stack.iter().take(target_stack.len().saturating_sub(1)) {
                        if previous != Some(*owner) {
                            ancestors.push(targets.get(&owner.0).ok_or(Error::InvalidFrame)?);
                            previous = Some(*owner);
                        }
                    }
                    if ancestors.last().is_none_or(|parent| parent.object.as_ptr() != source.object.as_ptr())
                    {
                        return Err(Error::InvalidFrame);
                    }
                    self.paint_backdrop(
                        &command,
                        target,
                        &ancestors,
                        params,
                        Sampling {
                            axes: *layout.kernels.get(&index).ok_or(Error::InvalidFrame)?,
                            origin: [
                                tile.x as f32 - layout.origin[0] as f32,
                                tile.y as f32 - layout.origin[1] as f32,
                            ],
                        },
                        effects,
                    )?;
                }
                Op::Blur { target, .. } => {
                    let target = targets.get(&target.0).ok_or(Error::InvalidFrame)?;
                    self.convolve_axes(
                        &command,
                        target,
                        Sampling {
                            axes: *layout.kernels.get(&index).ok_or(Error::InvalidFrame)?,
                            origin: [
                                tile.x as f32 - layout.origin[0] as f32,
                                tile.y as f32 - layout.origin[1] as f32,
                            ],
                        },
                        effects,
                    )?;
                }
                Op::Composite { source, target, opacity, blend } => {
                    let target = targets.get(&target.0).ok_or(Error::InvalidFrame)?;
                    let source = targets.get(&source.0).ok_or(Error::InvalidFrame)?;
                    let params = Params {
                        color: [*opacity, 0.0, 0.0, 0.0],
                        options: [blend_code(*blend), 0, 0, 0],
                        ..Params::default()
                    };
                    for region in &regions {
                        self.dispatch(&command, &self.composite, target, Some(source), params, *region)?;
                    }
                }
                _ => {}
            }
            if let Some(released) = releases_at.get(&index) {
                if samples.target.is_some_and(|owner| released.contains(&owner)) {
                    samples.resolve(self, &command, &targets, &regions)?;
                }
                for id in released {
                    if let Some(texture) = targets.remove(id) {
                        spare.push(texture);
                    }
                }
            }
        }
        samples.resolve(self, &command, &targets, &regions)?;
        // SAFETY: all encoders ended; commit/wait take no arguments. Only
        // after waitUntilCompleted returns may shared texture bytes be read
        // or dropped. status is the declared NSUInteger enum (Completed=4).
        unsafe {
            send::<_, ()>(command.as_ptr(), sel!(c"commit"), ());
            send::<_, ()>(command.as_ptr(), sel!(c"waitUntilCompleted"), ());
        }
        // SAFETY: the completed live command buffer returns NSUInteger status.
        let status: usize = unsafe { send(command.as_ptr(), sel!(c"status"), ()) };
        if status != 4 {
            return Err(Error::CommandFailed);
        }
        spare.truncate(scratch_peak);
        self.scratch = spare;
        Ok(())
    }
    fn submit_commands(&mut self, plan: &Plan<'_>) -> Result<(), Error> {
        // Validate the whole Frame before any GPU or presentation mutation.
        let mut glyphs = self.glyphs.clone();
        for op in &plan.ops {
            if let Op::Upload(Resource::Glyph(glyph)) = op {
                glyphs.insert(glyph.id, Rc::new(glyph.clone()));
            }
        }
        preflight(plan, &glyphs)?;
        let layout = BlurLayout::prepare_with(plan, |axes, domain| self.sample_reach(axes, domain))?;
        let (size, rects, full) = plan
            .ops
            .iter()
            .find_map(|op| match op {
                Op::BeginFrame { size, damage, full } => Some((*size, *damage, *full)),
                _ => None,
            })
            .ok_or(Error::InvalidFrame)?;
        let mut textures = self.textures.clone();
        let mut releases = Vec::new();
        for op in &plan.ops {
            match op {
                Op::Upload(Resource::Image(image)) => {
                    textures.insert(image.id, self.upload(image)?);
                }
                Op::Upload(Resource::Media(_)) => {}
                Op::Release(id) => releases.push(*id),
                _ => {}
            }
        }
        if size.width == 0 || size.height == 0 {
            for id in releases {
                textures.remove(&id);
                glyphs.remove(&id);
            }
            self.textures = textures;
            self.glyphs = glyphs;
            self.output = None;
            self.pixels = None;
            self.scratch.clear();
            self.effects = EffectTextures::default();
            self.size = size;
            return Ok(());
        }
        let bytes = (size.width as usize)
            .checked_mul(size.height as usize)
            .and_then(|pixels| pixels.checked_mul(4))
            .ok_or(Error::BufferSize)?;
        let full = full || self.size != size || self.pixels.as_ref().is_none_or(|p| p.len() != bytes);
        let dirty = damage(size, rects, full)?;
        let mut pixels = self.pixels.take().filter(|p| p.len() == bytes).unwrap_or_default();
        pixels.try_reserve_exact(bytes.saturating_sub(pixels.len())).map_err(|_| Error::BufferSize)?;
        pixels.resize(bytes, 0);
        let storage = Size {
            width: size
                .width
                .min(TILE_SIDE)
                .checked_add(layout.origin[0].checked_mul(2).ok_or(Error::BufferSize)?)
                .ok_or(Error::BufferSize)?,
            height: size
                .height
                .min(TILE_SIDE)
                .checked_add(layout.origin[1].checked_mul(2).ok_or(Error::BufferSize)?)
                .ok_or(Error::BufferSize)?,
        };
        let output = match self.output.take() {
            Some(texture) if texture.size == storage => texture,
            _ => self.texture(storage)?,
        };
        let previous = std::mem::take(&mut self.effects);
        let effects = EffectTextures {
            gaussian: if layout.kernels.values().any(|axes| axes.axes.iter().any(|axis| axis.sigma != 0.0)) {
                Some(self.reusable_texture(previous.gaussian, storage, 125)?)
            } else { None },
            backdrop: if plan.ops.iter().any(|op| matches!(op, Op::Backdrop { .. })) {
                Some(self.reusable_texture(previous.backdrop, storage, 70)?)
            } else { None },
            primitive: if plan.ops.iter().any(|op| matches!(op, Op::Draw { part,.. } if matches!(&part.kind,PartKind::Rect(rect) if !rect.shadows.is_empty()))) {
                Some(self.reusable_texture(previous.primitive,storage,70)?)
            } else { None },
            samples: if plan.ops.iter().any(|op|matches!(op,Op::Draw{..}|Op::Image{..})){
                Some(self.reusable_samples(previous.samples,storage)?)
            }else{None},
        };
        let releases_at = target_releases(plan);
        let inputs = TileInputs {
            plan,
            layout: &layout,
            textures: &textures,
            glyphs: &glyphs,
            effects: &effects,
            releases_at: &releases_at,
        };
        for region in dirty {
            let end_x = region.x.checked_add(region.width).ok_or(Error::BufferSize)?;
            let end_y = region.y.checked_add(region.height).ok_or(Error::BufferSize)?;
            if region.width == 0 || region.height == 0 {
                continue;
            }
            for row in region.y / TILE_SIDE..=(end_y - 1) / TILE_SIDE {
                for column in region.x / TILE_SIDE..=(end_x - 1) / TILE_SIDE {
                    let x = column * TILE_SIDE;
                    let y = row * TILE_SIDE;
                    let tile = Region {
                        x,
                        y,
                        width: (size.width - x).min(TILE_SIDE),
                        height: (size.height - y).min(TILE_SIDE),
                    };
                    self.render_tile(&inputs, &output, tile)?;
                    // Repaint full dependency domains on the GPU, but copy
                    // only actual damage. Pixels outside it stay unchanged.
                    let x = tile.x.max(region.x);
                    let y = tile.y.max(region.y);
                    let width = (tile.x + tile.width).min(end_x) - x;
                    let height = (tile.y + tile.height).min(end_y) - y;
                    let read = Region {
                        x: layout.origin[0] + x - tile.x,
                        y: layout.origin[1] + y - tile.y,
                        width,
                        height,
                    };
                    let painted = Self::texture_region_bytes(&output, read)?;
                    for offset in 0..height as usize {
                        let from = offset * width as usize * 4;
                        let to = ((y as usize + offset) * size.width as usize + x as usize) * 4;
                        pixels[to..to + width as usize * 4]
                            .copy_from_slice(&painted[from..from + width as usize * 4]);
                    }
                }
            }
        }
        for id in releases {
            textures.remove(&id);
            glyphs.remove(&id);
        }
        self.effects = effects;
        self.textures = textures;
        self.glyphs = glyphs;
        self.output = Some(output);
        self.pixels = Some(pixels);
        self.size = size;
        Ok(())
    }
}

impl Device for MetalDevice {
    type Error = Error;
    fn submit(&mut self, plan: &Plan<'_>) -> Result<(), Error> {
        autoreleasepool(|| self.submit_commands(plan))
    }
}

/// Actual Metal execution plus a CPU-readable result for initial native
/// acceptance. IOSurface direct presentation/fence scheduling is a later
/// integration step; a readback bridge is not a zero-copy performance claim.
pub struct MetalRenderer {
    encoder: Encoder,
    device: MetalDevice,
}
impl MetalRenderer {
    pub fn new() -> Result<Self, Error> {
        Ok(Self { encoder: Encoder::new(), device: MetalDevice::new()? })
    }
    #[cfg(feature = "native-tests")]
    pub fn largest_texture_area(&self) -> u64 {
        self.device.texture_observation.get().0
    }
    #[cfg(feature = "native-tests")]
    pub fn texture_allocations(&self) -> u64 {
        self.device.texture_observation.get().1
    }
    pub fn render(&mut self, frame: &Frame) -> Result<Vec<u8>, Error> {
        if let Err(error) = self.encoder.render(frame, &mut self.device) {
            self.encoder.invalidate();
            self.device.output = None;
            self.device.pixels = None;
            return Err(match error {
                desen_render_gpu::RenderError::Plan(_) => Error::InvalidFrame,
                desen_render_gpu::RenderError::Device(e) => e,
            });
        }
        self.device.readback()
    }
}

impl MetalDevice {
    fn paint_primitive(
        &self,
        command: &Id<Object>,
        target: &Texture,
        primitive: &Primitive,
        pass: PrimitivePass<'_>,
    ) -> Result<(), Error> {
        let PrimitivePass { space: (matrix, origin), effects, regions, samples } = pass;
        let length =
            primitive.data.len().checked_mul(std::mem::size_of::<[f32; 4]>()).ok_or(Error::BufferSize)?;
        // SAFETY: maxBufferLength is the actual MTLDevice NSUInteger capacity.
        let maximum: usize = unsafe { send(self.device.as_ptr(), sel!(c"maxBufferLength"), ()) };
        if length > maximum {
            return Err(Error::BufferSize);
        }
        // SAFETY: the initialized repr(C) float4 data is copied by Metal into
        // an owned shared buffer, retained through command-buffer completion.
        let buffer = owned(
            unsafe {
                send(
                    self.device.as_ptr(),
                    sel!(c"newBufferWithBytes:length:options:"),
                    (primitive.data.as_ptr().cast::<c_void>(), length, 0usize),
                )
            },
            "Metal primitive geometry buffer",
        )?;
        if primitive.shadow {
            let source = effects.primitive.as_ref().ok_or(Error::InvalidFrame)?;
            for region in regions {
                self.dispatch_with_buffer(
                    command,
                    &self.primitive_mask,
                    source,
                    ComputeResources { source: None, buffer: Some(&buffer), samples: None },
                    primitive.params,
                    *region,
                )?;
            }
            let axes = BlurAxes::new(primitive.blur, matrix).map_err(|_| Error::InvalidFrame)?;
            self.convolve_axes(command, source, Sampling { axes, origin }, effects)?;
            for region in regions {
                self.dispatch_with_buffer(
                    command,
                    &self.primitive_shadow,
                    target,
                    ComputeResources { source: Some(source), buffer: Some(&buffer), samples: None },
                    primitive.params,
                    *region,
                )?;
            }
        } else {
            for region in regions {
                self.dispatch_with_buffer(
                    command,
                    &self.samples_primitive,
                    target,
                    ComputeResources { source: None, buffer: Some(&buffer), samples },
                    primitive.params,
                    *region,
                )?;
            }
        }
        Ok(())
    }
}
