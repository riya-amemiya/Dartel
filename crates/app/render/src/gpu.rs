use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::error::Error;
use std::ops::Range;
use std::pin::pin;
use std::rc::Rc;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Weak};
use std::task::{Context, Poll, Waker};
use std::time::{Duration, Instant};

use dartel_image::Image;
use dartel_term::Picture;
use winit::window::Window;

use crate::atlas::Atlas;

pub const ATLAS_SIZE: u32 = 2048;
pub(crate) const MASK: u16 = 1 << 15;

const INITIAL_CAPACITY: u64 = 16 * 1024;
const PICTURE_BUDGET: u64 = 256 << 20;
const ATLAS_USAGE: wgpu::TextureUsages = wgpu::TextureUsages::TEXTURE_BINDING
    .union(wgpu::TextureUsages::COPY_DST)
    .union(wgpu::TextureUsages::COPY_SRC);
const PICTURE_USAGE: wgpu::TextureUsages =
    wgpu::TextureUsages::TEXTURE_BINDING.union(wgpu::TextureUsages::COPY_DST);
const SHOT_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const SHOT_USAGE: wgpu::TextureUsages =
    wgpu::TextureUsages::RENDER_ATTACHMENT.union(wgpu::TextureUsages::COPY_SRC);
const SHOT_TIMEOUT: Duration = Duration::from_secs(5);
const SHOT_PAUSE: Duration = Duration::from_millis(1);

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Quad {
    pub rect: [i16; 4],
    pub source: [u16; 4],
    pub color: [u8; 4],
}

pub(crate) const QUAD_SIZE: usize = size_of::<Quad>();

const ATTRIBUTES: [wgpu::VertexAttribute; 3] =
    wgpu::vertex_attr_array![0 => Sint16x4, 1 => Uint16x4, 2 => Unorm8x4];

#[derive(Clone, Debug)]
pub struct Layer {
    pub picture: Option<Arc<Picture>>,
    pub quads: Range<u32>,
}

impl Layer {
    fn continues(&self, picture: Option<&Arc<Picture>>, start: u32) -> bool {
        self.quads.end == start
            && match (&self.picture, picture) {
                (None, None) => true,
                (Some(own), Some(picture)) => Arc::ptr_eq(own, picture),
                _ => false,
            }
    }
}

pub(crate) fn stack(layers: &mut Vec<Layer>, picture: Option<&Arc<Picture>>, quads: Range<usize>) {
    let quads = quads.start as u32..quads.end as u32;
    if quads.is_empty() {
        return;
    }
    match layers.last_mut() {
        Some(last) if last.continues(picture, quads.start) => last.quads.end = quads.end,
        _ => layers.push(Layer {
            picture: picture.cloned(),
            quads,
        }),
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Batch<'a> {
    pub bytes: &'a [u8],
    pub writes: &'a [Range<usize>],
    pub layers: &'a [Layer],
    pub clip: Option<[i32; 4]>,
}

#[derive(Clone, Debug)]
pub struct Portrait {
    pub bytes: Vec<u8>,
    pub layers: Vec<Layer>,
    pub size: [u32; 2],
}

impl Portrait {
    #[must_use]
    pub fn batch(&self) -> Batch<'_> {
        Batch {
            bytes: &self.bytes,
            writes: &[],
            layers: &self.layers,
            clip: None,
        }
    }
}

struct Instances {
    buffer: wgpu::Buffer,
    capacity: u64,
    blank: bool,
}

struct Canvas {
    texture: wgpu::Texture,
    bindings: wgpu::BindGroup,
    picture: Weak<Picture>,
    bytes: u64,
    frame: u64,
}

struct Textures {
    masks: wgpu::Texture,
    colors: wgpu::Texture,
    version: u64,
}

pub struct Hardware {
    instance: wgpu::Instance,
    adapter: wgpu::Adapter,
    device: wgpu::Device,
    queue: wgpu::Queue,
    shader: wgpu::ShaderModule,
    layout: wgpu::BindGroupLayout,
    textures: Textures,
}

pub struct Graphics {
    instance: wgpu::Instance,
    adapter: wgpu::Adapter,
    device: wgpu::Device,
    queue: wgpu::Queue,
    shader: wgpu::ShaderModule,
    layout: wgpu::BindGroupLayout,
    pipelines: RefCell<Vec<(wgpu::TextureFormat, wgpu::RenderPipeline)>>,
    textures: RefCell<Textures>,
    atlas: Atlas,
    windows: Cell<u32>,
}

pub struct Painter {
    shared: Rc<Graphics>,
    bindings: wgpu::BindGroup,
    version: u64,
    globals: wgpu::Buffer,
    pictures: HashMap<usize, Canvas>,
    frame: u64,
}

pub struct Gpu {
    painter: Painter,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    pipeline: wgpu::RenderPipeline,
    instances: Vec<Instances>,
}

pub struct Shot {
    device: wgpu::Device,
    buffer: wgpu::Buffer,
    stride: u32,
    width: u32,
    height: u32,
}

fn block_on<F: Future>(future: F) -> F::Output {
    let mut future = pin!(future);
    let mut context = Context::from_waker(Waker::noop());
    loop {
        if let Poll::Ready(output) = future.as_mut().poll(&mut context) {
            return output;
        }
        std::thread::yield_now();
    }
}

fn clipped(clip: Option<[i32; 4]>, [width, height]: [u32; 2]) -> [u32; 4] {
    let Some([left, top, wide, tall]) = clip else {
        return [0, 0, width, height];
    };
    let within = |at: i32, room: u32| at.clamp(0, room as i32) as u32;
    let (x, y) = (within(left, width), within(top, height));
    [
        x,
        y,
        within(left + wide, width) - x,
        within(top + tall, height) - y,
    ]
}

impl Instances {
    fn new(device: &wgpu::Device, capacity: u64) -> Instances {
        Instances {
            buffer: device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: capacity * size_of::<Quad>() as u64,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            capacity,
            blank: true,
        }
    }

    fn write(&mut self, shared: &Graphics, batch: &Batch<'_>) {
        let count = (batch.bytes.len() / QUAD_SIZE) as u64;
        if count > self.capacity {
            *self = Instances::new(&shared.device, count.next_power_of_two());
        }
        if std::mem::take(&mut self.blank) {
            shared.queue.write_buffer(&self.buffer, 0, batch.bytes);
        } else {
            for range in batch.writes {
                shared.queue.write_buffer(
                    &self.buffer,
                    range.start as u64,
                    &batch.bytes[range.clone()],
                );
            }
        }
    }
}

fn put(quad: &Quad, chunk: &mut [u8; QUAD_SIZE]) {
    let (pairs, _) = chunk.as_chunks_mut::<2>();
    for (pair, value) in pairs.iter_mut().zip(quad.rect) {
        *pair = value.to_ne_bytes();
    }
    for (pair, value) in pairs[4..].iter_mut().zip(quad.source) {
        *pair = value.to_ne_bytes();
    }
    let [red, green, blue, alpha] = quad.color;
    pairs[8] = [red, green];
    pairs[9] = [blue, alpha];
}

fn take(chunk: &[u8; QUAD_SIZE]) -> Quad {
    let (pairs, _) = chunk.as_chunks::<2>();
    Quad {
        rect: std::array::from_fn(|index| i16::from_ne_bytes(pairs[index])),
        source: std::array::from_fn(|index| u16::from_ne_bytes(pairs[4 + index])),
        color: [pairs[8][0], pairs[8][1], pairs[9][0], pairs[9][1]],
    }
}

pub(crate) fn encode(quads: &[Quad], bytes: &mut [u8]) -> bool {
    let (used, rest) = bytes
        .as_chunks_mut::<QUAD_SIZE>()
        .0
        .split_at_mut(quads.len());
    let mut changed = false;
    for (chunk, quad) in used.iter_mut().zip(quads) {
        if take(chunk) != *quad {
            put(quad, chunk);
            changed = true;
        }
    }
    for chunk in rest {
        if *chunk != [0; QUAD_SIZE] {
            *chunk = [0; QUAD_SIZE];
            changed = true;
        }
    }
    changed
}

pub(crate) fn append(quads: &[Quad], room: usize, bytes: &mut Vec<u8>) {
    let start = bytes.len();
    bytes.resize(start + (quads.len() + room) * QUAD_SIZE, 0);
    for (chunk, quad) in bytes[start..]
        .as_chunks_mut::<QUAD_SIZE>()
        .0
        .iter_mut()
        .zip(quads)
    {
        put(quad, chunk);
    }
}

fn texture(
    device: &wgpu::Device,
    width: u32,
    height: u32,
    format: wgpu::TextureFormat,
    usage: wgpu::TextureUsages,
) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage,
        view_formats: &[],
    })
}

fn bind(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    globals: &wgpu::Buffer,
    texture: &wgpu::Texture,
    masks: &wgpu::Texture,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: globals.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(
                    &texture.create_view(&wgpu::TextureViewDescriptor::default()),
                ),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::TextureView(
                    &masks.create_view(&wgpu::TextureViewDescriptor::default()),
                ),
            },
        ],
    })
}

fn write(
    queue: &wgpu::Queue,
    texture: &wgpu::Texture,
    origin: [u32; 2],
    size: [u32; 2],
    pixels: &[u8],
    depth: u32,
) {
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture,
            mip_level: 0,
            origin: wgpu::Origin3d {
                x: origin[0],
                y: origin[1],
                z: 0,
            },
            aspect: wgpu::TextureAspect::All,
        },
        pixels,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(size[0] * depth),
            rows_per_image: None,
        },
        wgpu::Extent3d {
            width: size[0],
            height: size[1],
            depth_or_array_layers: 1,
        },
    );
}

fn key(picture: &Arc<Picture>) -> usize {
    Arc::as_ptr(picture).addr()
}

fn instance() -> wgpu::Instance {
    wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle())
}

impl Hardware {
    pub fn open() -> Result<Hardware, Box<dyn Error>> {
        Hardware::request(instance(), None)
    }

    fn request(
        instance: wgpu::Instance,
        surface: Option<&wgpu::Surface>,
    ) -> Result<Hardware, Box<dyn Error>> {
        let adapter = block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::LowPower,
            compatible_surface: surface,
            ..Default::default()
        }))?;
        let (device, queue) = block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            required_limits: wgpu::Limits::downlevel_defaults().using_resolution(adapter.limits()),
            ..Default::default()
        }))?;
        let shader = device.create_shader_module(wgpu::include_wgsl!("shader.wgsl"));
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
            ],
        });
        let textures = Textures {
            masks: texture(
                &device,
                ATLAS_SIZE,
                ATLAS_SIZE,
                wgpu::TextureFormat::R8Unorm,
                ATLAS_USAGE,
            ),
            colors: texture(&device, 1, 1, wgpu::TextureFormat::Rgba8Unorm, ATLAS_USAGE),
            version: 0,
        };
        Ok(Hardware {
            instance,
            adapter,
            device,
            queue,
            shader,
            layout,
            textures,
        })
    }
}

impl From<Hardware> for Graphics {
    fn from(hardware: Hardware) -> Graphics {
        Graphics {
            instance: hardware.instance,
            adapter: hardware.adapter,
            device: hardware.device,
            queue: hardware.queue,
            shader: hardware.shader,
            layout: hardware.layout,
            pipelines: RefCell::new(Vec::new()),
            textures: RefCell::new(hardware.textures),
            atlas: Atlas::default(),
            windows: Cell::new(0),
        }
    }
}

impl Graphics {
    fn open(window: Arc<Window>) -> Result<(Rc<Graphics>, wgpu::Surface<'static>), Box<dyn Error>> {
        let instance = instance();
        let surface = instance.create_surface(window)?;
        let hardware = Hardware::request(instance, Some(&surface))?;
        Ok((Rc::new(Graphics::from(hardware)), surface))
    }

    #[must_use]
    pub fn atlas(&self) -> Atlas {
        self.atlas.clone()
    }

    fn pipeline(&self, format: wgpu::TextureFormat) -> wgpu::RenderPipeline {
        let mut pipelines = self.pipelines.borrow_mut();
        if let Some((_, pipeline)) = pipelines.iter().find(|(kept, _)| *kept == format) {
            return pipeline.clone();
        }
        let pipeline = self
            .device
            .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: None,
                layout: Some(&self.device.create_pipeline_layout(
                    &wgpu::PipelineLayoutDescriptor {
                        label: None,
                        bind_group_layouts: &[Some(&self.layout)],
                        immediate_size: 0,
                    },
                )),
                vertex: wgpu::VertexState {
                    module: &self.shader,
                    entry_point: Some("vertex"),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    buffers: &[Some(wgpu::VertexBufferLayout {
                        array_stride: size_of::<Quad>() as u64,
                        step_mode: wgpu::VertexStepMode::Instance,
                        attributes: &ATTRIBUTES,
                    })],
                },
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleStrip,
                    ..Default::default()
                },
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &self.shader,
                    entry_point: Some("fragment"),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            });
        pipelines.push((format, pipeline.clone()));
        pipeline
    }

    fn count(&self, windows: u32) {
        self.windows.set(windows);
        let ceiling = (self.device.limits().max_texture_dimension_2d / ATLAS_SIZE).max(1);
        self.atlas.limit(ATLAS_SIZE * windows.clamp(1, ceiling));
    }

    fn resize(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        old: &wgpu::Texture,
        height: u32,
        copy: bool,
    ) -> wgpu::Texture {
        let texture = texture(&self.device, ATLAS_SIZE, height, old.format(), ATLAS_USAGE);
        if copy {
            encoder.copy_texture_to_texture(
                old.as_image_copy(),
                texture.as_image_copy(),
                wgpu::Extent3d {
                    width: ATLAS_SIZE,
                    height: old.height().min(height),
                    depth_or_array_layers: 1,
                },
            );
        }
        texture
    }

    pub(crate) fn reserve(&self, [masks, colors]: [u32; 2], colored: bool, cleared: bool) {
        let mut textures = self.textures.borrow_mut();
        let made = textures.colors.width() == ATLAS_SIZE;
        let masks = (textures.masks.height() != masks).then_some(masks);
        let colors = ((made || colored) && textures.colors.height() != colors).then_some(colors);
        if masks.is_none() && colors.is_none() {
            return;
        }
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        if let Some(height) = masks {
            textures.masks = self.resize(&mut encoder, &textures.masks, height, !cleared);
        }
        if let Some(height) = colors {
            textures.colors = self.resize(&mut encoder, &textures.colors, height, made && !cleared);
        }
        self.queue.submit([encoder.finish()]);
        textures.version += 1;
    }

    pub(crate) fn upload_mask(&self, origin: [u32; 2], size: [u32; 2], pixels: &[u8]) {
        write(
            &self.queue,
            &self.textures.borrow().masks,
            origin,
            size,
            pixels,
            1,
        );
    }

    pub(crate) fn upload_color(&self, origin: [u32; 2], size: [u32; 2], pixels: &[u8]) {
        write(
            &self.queue,
            &self.textures.borrow().colors,
            origin,
            size,
            pixels,
            4,
        );
    }
}

impl Gpu {
    pub fn new(window: Arc<Window>, shared: Option<&Rc<Graphics>>) -> Result<Gpu, Box<dyn Error>> {
        let size = window.inner_size();
        let kept = shared.and_then(|shared| {
            let surface = shared.instance.create_surface(Arc::clone(&window)).ok()?;
            shared
                .adapter
                .is_surface_supported(&surface)
                .then(|| (Rc::clone(shared), surface))
        });
        let (shared, surface) = match kept {
            Some(kept) => kept,
            None => Graphics::open(window)?,
        };
        let mut config = surface
            .get_default_config(&shared.adapter, size.width.max(1), size.height.max(1))
            .ok_or("the adapter cannot present to this window")?;
        config.format = surface
            .get_capabilities(&shared.adapter)
            .formats
            .into_iter()
            .find(|format| !format.is_srgb())
            .unwrap_or(config.format);
        config.desired_maximum_frame_latency = 1;
        surface.configure(&shared.device, &config);
        shared.count(shared.windows.get() + 1);
        let gpu = Gpu {
            instances: vec![Instances::new(&shared.device, INITIAL_CAPACITY)],
            pipeline: shared.pipeline(config.format),
            painter: Painter::new(shared),
            surface,
            config,
        };
        gpu.painter.write_globals(gpu.extent());
        Ok(gpu)
    }

    #[must_use]
    pub fn graphics(&self) -> &Rc<Graphics> {
        &self.painter.shared
    }

    fn extent(&self) -> [u32; 2] {
        [self.config.width, self.config.height]
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        self.config.width = width.max(1);
        self.config.height = height.max(1);
        self.surface
            .configure(&self.painter.shared.device, &self.config);
        self.painter.write_globals(self.extent());
    }
}

impl Painter {
    #[must_use]
    pub fn new(shared: Rc<Graphics>) -> Painter {
        let globals = shared.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let (bindings, version) = {
            let textures = shared.textures.borrow();
            (
                bind(
                    &shared.device,
                    &shared.layout,
                    &globals,
                    &textures.colors,
                    &textures.masks,
                ),
                textures.version,
            )
        };
        Painter {
            shared,
            bindings,
            version,
            globals,
            pictures: HashMap::new(),
            frame: 0,
        }
    }

    fn write_globals(&self, [width, height]: [u32; 2]) {
        let mut data = [0; 16];
        data[..4].copy_from_slice(&(width as f32).to_ne_bytes());
        data[4..8].copy_from_slice(&(height as f32).to_ne_bytes());
        self.shared.queue.write_buffer(&self.globals, 0, &data);
    }

    fn canvas(&self, width: u32, height: u32) -> Canvas {
        let texture = texture(
            &self.shared.device,
            width,
            height,
            wgpu::TextureFormat::Rgba8Unorm,
            PICTURE_USAGE,
        );
        Canvas {
            bindings: bind(
                &self.shared.device,
                &self.shared.layout,
                &self.globals,
                &texture,
                &self.shared.textures.borrow().masks,
            ),
            texture,
            picture: Weak::new(),
            bytes: 0,
            frame: 0,
        }
    }

    fn prepare(&mut self, picture: &Arc<Picture>, spare: &mut Vec<Canvas>) {
        if let Some(canvas) = self.pictures.get_mut(&key(picture)) {
            canvas.frame = self.frame;
            return;
        }
        let limit = self.shared.device.limits().max_texture_dimension_2d;
        if picture.width > limit || picture.height > limit {
            return;
        }
        let canvas = match spare.iter().position(|canvas| {
            canvas.texture.width() == picture.width && canvas.texture.height() == picture.height
        }) {
            Some(index) => spare.swap_remove(index),
            None => self.canvas(picture.width, picture.height),
        };
        write(
            &self.shared.queue,
            &canvas.texture,
            [0; 2],
            [picture.width, picture.height],
            &picture.pixels,
            4,
        );
        self.pictures.insert(
            key(picture),
            Canvas {
                picture: Arc::downgrade(picture),
                bytes: picture.pixels.len() as u64,
                frame: self.frame,
                ..canvas
            },
        );
    }

    fn prepare_pictures(&mut self, batches: &[Batch<'_>]) {
        self.frame += 1;
        let mut spare: Vec<Canvas> = self
            .pictures
            .extract_if(|_, canvas| canvas.picture.strong_count() == 0)
            .map(|(_, canvas)| canvas)
            .collect();
        for picture in batches
            .iter()
            .flat_map(|batch| batch.layers)
            .filter_map(|layer| layer.picture.as_ref())
        {
            self.prepare(picture, &mut spare);
        }
        if self
            .pictures
            .values()
            .map(|canvas| canvas.bytes)
            .sum::<u64>()
            > PICTURE_BUDGET
        {
            let frame = self.frame;
            self.pictures.retain(|_, canvas| canvas.frame == frame);
        }
    }

    fn rebind(&mut self) {
        let textures = self.shared.textures.borrow();
        if textures.version != self.version {
            self.bindings = bind(
                &self.shared.device,
                &self.shared.layout,
                &self.globals,
                &textures.colors,
                &textures.masks,
            );
            self.pictures.clear();
            self.version = textures.version;
        }
    }

    fn paint(
        &self,
        target: &wgpu::Texture,
        pipeline: &wgpu::RenderPipeline,
        instances: &[Instances],
        batches: &[Batch<'_>],
        clear: [f64; 3],
    ) -> wgpu::CommandEncoder {
        let mut encoder = self
            .shared
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &target.create_view(&wgpu::TextureViewDescriptor::default()),
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: clear[0],
                            g: clear[1],
                            b: clear[2],
                            a: 1.0,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            pass.set_pipeline(pipeline);
            for (instances, batch) in instances.iter().zip(batches) {
                let [x, y, width, height] = clipped(batch.clip, [target.width(), target.height()]);
                if batch.bytes.is_empty() || width == 0 || height == 0 {
                    continue;
                }
                if batches.len() > 1 {
                    pass.set_scissor_rect(x, y, width, height);
                }
                pass.set_vertex_buffer(0, instances.buffer.slice(..batch.bytes.len() as u64));
                for layer in batch.layers {
                    let bindings = match &layer.picture {
                        Some(picture) => self
                            .pictures
                            .get(&key(picture))
                            .map(|canvas| &canvas.bindings),
                        None => Some(&self.bindings),
                    };
                    if let Some(bindings) = bindings {
                        pass.set_bind_group(0, bindings, &[]);
                        pass.draw(0..4, layer.quads.clone());
                    }
                }
            }
        }
        encoder
    }

    pub fn shoot(
        &mut self,
        batches: &[Batch<'_>],
        [width, height]: [u32; 2],
        clear: [f64; 3],
    ) -> Option<Shot> {
        let limits = self.shared.device.limits();
        let stride = (width * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let length = u64::from(stride) * u64::from(height);
        if width.max(height) > limits.max_texture_dimension_2d || length > limits.max_buffer_size {
            return None;
        }
        let instances: Vec<Instances> = batches
            .iter()
            .map(|batch| {
                let mut instances = Instances::new(&self.shared.device, INITIAL_CAPACITY);
                instances.write(&self.shared, batch);
                instances
            })
            .collect();
        self.write_globals([width, height]);
        self.rebind();
        self.prepare_pictures(batches);
        let target = texture(&self.shared.device, width, height, SHOT_FORMAT, SHOT_USAGE);
        let mut encoder = self.paint(
            &target,
            &self.shared.pipeline(SHOT_FORMAT),
            &instances,
            batches,
            clear,
        );
        let buffer = self.shared.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: length,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        encoder.copy_texture_to_buffer(
            target.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(stride),
                    rows_per_image: None,
                },
            },
            target.size(),
        );
        self.shared.queue.submit([encoder.finish()]);
        Some(Shot {
            device: self.shared.device.clone(),
            buffer,
            stride,
            width,
            height,
        })
    }
}

impl Gpu {
    pub fn draw(&mut self, batches: &[Batch<'_>], clear: [f64; 3]) -> bool {
        while self.instances.len() < batches.len() {
            self.instances.push(Instances::new(
                &self.painter.shared.device,
                INITIAL_CAPACITY,
            ));
        }
        for (instances, batch) in self.instances.iter_mut().zip(batches) {
            instances.write(&self.painter.shared, batch);
        }
        let frame = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(frame)
            | wgpu::CurrentSurfaceTexture::Suboptimal(frame) => frame,
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                self.surface
                    .configure(&self.painter.shared.device, &self.config);
                return false;
            }
            wgpu::CurrentSurfaceTexture::Timeout
            | wgpu::CurrentSurfaceTexture::Occluded
            | wgpu::CurrentSurfaceTexture::Validation => return true,
        };
        self.painter.rebind();
        self.painter.prepare_pictures(batches);
        let encoder = self.painter.paint(
            &frame.texture,
            &self.pipeline,
            &self.instances,
            batches,
            clear,
        );
        self.painter.shared.queue.submit([encoder.finish()]);
        self.painter.shared.queue.present(frame);
        true
    }

    pub fn shoot(&mut self, portrait: &Portrait, clear: [f64; 3]) -> Option<Shot> {
        let shot = self
            .painter
            .shoot(&[portrait.batch()], portrait.size, clear);
        self.painter.write_globals(self.extent());
        shot
    }
}

impl Shot {
    #[must_use]
    pub fn read(&self) -> Option<Image> {
        let (sender, mapped) = mpsc::channel();
        self.buffer
            .map_async(wgpu::MapMode::Read, .., move |result| {
                let _ = sender.send(result.is_ok());
            });
        let start = Instant::now();
        while start.elapsed() < SHOT_TIMEOUT {
            self.device.poll(wgpu::PollType::Poll).ok()?;
            match mapped.recv_timeout(SHOT_PAUSE) {
                Ok(true) => return self.image(),
                Err(RecvTimeoutError::Timeout) => {}
                Ok(false) | Err(RecvTimeoutError::Disconnected) => return None,
            }
        }
        None
    }

    fn image(&self) -> Option<Image> {
        let view = self.buffer.get_mapped_range(..).ok()?;
        let used = self.width as usize * 4;
        let mut pixels = Vec::with_capacity(used * self.height as usize);
        for row in view.chunks_exact(self.stride as usize) {
            pixels.extend_from_slice(&row[..used]);
        }
        Some(Image {
            width: self.width,
            height: self.height,
            pixels,
        })
    }
}

impl Drop for Gpu {
    fn drop(&mut self) {
        let shared = &self.painter.shared;
        shared.count(shared.windows.get() - 1);
    }
}

#[cfg(test)]
mod tests {
    use super::clipped;

    #[test]
    fn batch_without_a_clip_covers_the_window() {
        assert_eq!(clipped(None, [800, 600]), [0, 0, 800, 600]);
    }

    #[test]
    fn clip_past_the_window_stops_at_its_edges() {
        assert_eq!(
            clipped(Some([700, 20, 200, 600]), [800, 600]),
            [700, 20, 100, 580]
        );
    }

    #[test]
    fn clip_outside_the_window_is_empty() {
        assert_eq!(
            clipped(Some([900, 0, 50, 600]), [800, 600]),
            [800, 0, 0, 600]
        );
    }
}
