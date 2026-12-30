//! Instanced rounded rectangles for a single wgpu device. No window or UI tree required.
//! Use one Boxes per device. Select None for transient data, or a stable run
//! key including geometry revision, viewport, scale and format. On a cache hit,
//! draw with reuse=true without pushing data. On a miss push every instance
//! before drawing. Submit the command buffer before rewriting the same run.
use wgpu::{Device, Queue, Texture, TextureFormat};
const WORDS: usize = 18;
// Keep small independent panels resident without increasing the byte budget.
// Bound driver objects even when most runs contain only a few boxes.
const MAX_IDLE_RUNS: usize = 31;
/// Native-endian f32 words in vertex order: clip center, half size in pixels,
/// clip axes, radius, stroke width, premultiplied fill and stroke RGBA.
pub type Instance = [[u8; 4]; WORDS];
const STRIDE: u64 = std::mem::size_of::<Instance>() as u64;

// One allocation on the GPU, two independently writable vertex streams.
// Preserve Instance as the public input layout.
type Center = [[u8; 4]; 2];
type Appearance = [[u8; 4]; WORDS - 2];
const CENTER_BYTES: u64 = std::mem::size_of::<Center>() as u64;
const APPEARANCE_BYTES: u64 = STRIDE - CENTER_BYTES;
#[derive(Default)]
struct Streams {
    centers: Vec<Center>,
    appearance: Vec<Appearance>,
}
impl Streams {
    fn push(&mut self, instance: Instance) {
        let (xy, rest) = instance.split_first_chunk::<2>().unwrap();
        self.centers.push(*xy);
        self.appearance.push(rest.try_into().unwrap());
    }
    fn len(&self) -> usize {
        self.centers.len()
    }
    fn clear(&mut self) {
        self.centers.clear();
        self.appearance.clear();
    }
    fn bytes(&self) -> u64 {
        self.centers.capacity() as u64 * CENTER_BYTES
            + self.appearance.capacity() as u64 * APPEARANCE_BYTES
    }
}

struct Pipeline {
    format: TextureFormat,
    pipeline: wgpu::RenderPipeline,
    buffer: wgpu::Buffer,
    count: usize,
    uploaded: Streams,
    watched: Vec<(usize, Instance)>,
    uniform: wgpu::Buffer,
    group: wgpu::BindGroup,
    offset: [f32; 2],
    bundle: Option<(usize, wgpu::RenderBundle)>,
}
impl Pipeline {
    fn buffer(device: &Device, count: usize) -> wgpu::Buffer {
        device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Canto box instances"),
            size: STRIDE * count.next_power_of_two() as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    }
    fn program(device: &Device, format: TextureFormat) -> wgpu::RenderPipeline {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Canto rounded boxes"),
            source: wgpu::ShaderSource::Wgsl(include_str!("boxes.wgsl").into()),
        });
        let attributes = wgpu::vertex_attr_array![
            1 => Float32x2, 2 => Float32x4, 3 => Float32x2, 4 => Float32x4, 5 => Float32x4
        ];
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Canto rounded boxes"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[
                    Some(wgpu::VertexBufferLayout {
                        array_stride: CENTER_BYTES,
                        step_mode: wgpu::VertexStepMode::Instance,
                        attributes: &wgpu::vertex_attr_array![0 => Float32x2],
                    }),
                    Some(wgpu::VertexBufferLayout {
                        array_stride: APPEARANCE_BYTES,
                        step_mode: wgpu::VertexStepMode::Instance,
                        attributes: &attributes,
                    }),
                ],
            },
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleStrip,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        })
    }
    fn new(
        device: &Device,
        format: TextureFormat,
        count: usize,
        pipeline: wgpu::RenderPipeline,
    ) -> Self {
        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Canto group translation"),
            size: 8,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform.as_entire_binding(),
            }],
        });
        Self {
            uniform,
            group,
            offset: [0.; 2],
            bundle: None,
            format,
            pipeline,
            buffer: Self::buffer(device, count),
            count: 0,
            uploaded: Streams::default(),
            watched: Vec::new(),
        }
    }
}

// Only changed instances are uploaded to an existing buffer.
fn changed_range<T: PartialEq>(previous: &[T], next: &[T]) -> std::ops::Range<usize> {
    let first = previous
        .iter()
        .zip(next)
        .take_while(|(a, b)| a == b)
        .count();
    let mut end = next.len();
    while end > first && previous.get(end - 1) == Some(&next[end - 1]) {
        end -= 1;
    }
    first..end
}

// Avoid a full upload when only opposite ends change. At most two writes,
// and a single contiguous comparison for the common dense update.
fn upload_ranges<T: PartialEq>(previous: &[T], next: &[T]) -> [std::ops::Range<usize>; 2] {
    let span = changed_range(previous, next);
    if span.len() >= 128 && span.end <= previous.len() {
        let mid = span.start + span.len() / 2;
        let center = mid - 32..mid + 32;
        if previous[center.clone()] == next[center] {
            let mut left = mid - 32;
            let mut right = mid + 32;
            while left > span.start && previous[left - 1] == next[left - 1] {
                left -= 1
            }
            while right < span.end && previous[right] == next[right] {
                right += 1
            }
            return [span.start..left, right..span.end];
        }
    }
    [span, 0..0]
}

pub type RunKey = (u64, usize, u32, u32, u32, TextureFormat);
#[derive(Default)]
pub struct Boxes {
    active: Option<RunKey>,
    // Least-recently used runs come first. The count cap bounds bundle metadata.
    idle: std::collections::VecDeque<(Option<RunKey>, Pipeline)>,
    budget: Option<u64>,
    programs: Vec<(TextureFormat, wgpu::RenderPipeline)>,
    pipeline: Option<Pipeline>,
    data: Streams,
    patches: Vec<(usize, Instance)>,
    upload_bytes: u64,
    #[cfg(feature = "profiling")]
    pub timestamps: Option<(wgpu::QuerySet, wgpu::Buffer)>,
}
impl Boxes {
    fn idle_bytes(&self) -> u64 {
        self.idle.iter().map(|(_, p)| p.buffer.size()).sum()
    }
    /// Heap capacity of CPU instance arrays including staging and saved runs.
    /// Does not include graphics API objects, the UI tree or allocator overhead.
    pub fn host_instance_bytes(&self) -> u64 {
        let retained = self
            .pipeline
            .iter()
            .chain(self.idle.iter().map(|(_, pipeline)| pipeline))
            .map(|pipeline| {
                pipeline.uploaded.bytes()
                    + pipeline.watched.capacity() as u64
                        * std::mem::size_of::<(usize, Instance)>() as u64
            })
            .sum::<u64>();
        self.data.bytes()
            + retained
            + self.patches.capacity() as u64 * std::mem::size_of::<(usize, Instance)>() as u64
    }
    /// Instance buffer bytes written by the last draw, excluding uniforms.
    pub fn last_upload_bytes(&self) -> u64 {
        self.upload_bytes
    }
    pub fn resident_bytes(&self) -> u64 {
        self.idle_bytes() + self.pipeline.as_ref().map_or(0, |p| p.buffer.size())
    }
    pub fn set_budget(&mut self, bytes: u64) {
        self.budget = Some(bytes);
        self.trim();
    }
    fn trim(&mut self) {
        while self.idle.len() > MAX_IDLE_RUNS
            || self.idle_bytes() > self.budget.unwrap_or(16 * 1024 * 1024)
        {
            self.idle.pop_front();
        }
    }
    /// Drop inactive GPU buffers and release excess host staging capacity.
    /// Retain the current run to keep the active cache key valid.
    pub fn trim_idle(&mut self) {
        self.idle.clear();
        self.programs.clear();
        self.data.appearance.shrink_to_fit();
        self.data.centers.shrink_to_fit();
        self.patches.shrink_to_fit();
    }
    pub fn abandon(&mut self) {
        self.clear();
        self.active = None;
    }
    pub fn select(&mut self, key: Option<RunKey>) -> bool {
        if self.active == key {
            return key.is_some();
        }
        // Keep a scratch slot for transient runs between retained groups.
        // A scratch hit only reuses storage, never the instance contents.
        let hit = self
            .idle
            .iter()
            .position(|(stored, _)| *stored == key)
            .and_then(|i| self.idle.remove(i));
        if let Some(p) = self.pipeline.take() {
            self.idle.push_back((self.active, p));
        }
        self.active = key;
        let reused = hit.is_some() && key.is_some();
        self.pipeline = hit.map(|(_, p)| p);
        if self.pipeline.is_none()
            && (self.idle.len() > MAX_IDLE_RUNS
                || self.idle_bytes() > self.budget.unwrap_or(16 * 1024 * 1024))
        {
            self.pipeline = self.idle.pop_front().map(|(_, p)| p);
        }
        self.trim();
        reused
    }
    /// Preallocate staging streams together, retaining capacity across frames.
    pub fn reserve_instances(&mut self, additional: usize) {
        self.data.centers.reserve(additional);
        self.data.appearance.reserve(additional);
    }
    pub fn push(&mut self, instance: Instance) {
        self.data.push(instance)
    }
    /// Replace a slot in a keyed run. Stage in increasing index order before
    /// draw. On the first draw also push the complete run. Subsequent draws
    /// only compare the staged slots against their last submitted values.
    pub fn patch(&mut self, index: usize, instance: Instance) {
        assert!(self.active.is_some() && self.patches.last().is_none_or(|p| p.0 < index));
        self.patches.push((index, instance));
    }
    pub fn clear(&mut self) {
        self.patches.clear();
        self.data.clear();
    }
    pub fn is_empty(&self) -> bool {
        self.data.centers.is_empty()
    }
    pub fn len(&self) -> usize {
        self.data.len()
    }
    pub fn draw(
        &mut self,
        device: &Device,
        queue: &Queue,
        target: &Texture,
        scissor: [u32; 4],
        offset: [f32; 2],
        (reuse, clear): (bool, bool),
    ) -> (usize, wgpu::CommandBuffer) {
        let (uploaded, bundle) = self.prepare(device, queue, target, offset, reuse, false);
        (
            uploaded,
            self.encode(device, target, scissor, clear, bundle.as_slice()),
        )
    }

    /// Prepare a keyed cache hit for a shared pass. Submit the bundle before
    /// modifying the same run or recycling its buffers on a cache miss.
    pub fn replay(
        &mut self,
        device: &Device,
        queue: &Queue,
        target: &Texture,
        offset: [f32; 2],
    ) -> (usize, wgpu::RenderBundle) {
        let (uploaded, bundle) = self.prepare(device, queue, target, offset, true, true);
        (uploaded, bundle.unwrap())
    }
    fn prepare(
        &mut self,
        device: &Device,
        queue: &Queue,
        target: &Texture,
        offset: [f32; 2],
        reuse: bool,
        bundle: bool,
    ) -> (usize, Option<wgpu::RenderBundle>) {
        let n = if reuse {
            self.pipeline.as_ref().unwrap().count
        } else {
            self.data.len()
        };
        if self
            .pipeline
            .as_ref()
            .is_none_or(|p| p.format != target.format())
        {
            let format = target.format();
            // Keep the common RGBA8, BGRA8 and half-float programs together.
            // Reuse bind groups via the existing per-run Pipeline entries.
            let program =
                if let Some((_, p)) = self.programs.iter().find(|(known, _)| *known == format) {
                    p.clone()
                } else {
                    let p = Pipeline::program(device, format);
                    if self.programs.len() == 3 {
                        self.programs.remove(0);
                    }
                    self.programs.push((format, p.clone()));
                    p
                };
            self.pipeline = Some(Pipeline::new(device, format, n, program));
        }
        let p = self.pipeline.as_mut().unwrap();
        if p.buffer.size() < n as u64 * STRIDE {
            p.buffer = Pipeline::buffer(device, n);
            p.uploaded.clear();
            p.bundle = None;
        }
        if p.offset != offset {
            queue.write_buffer(&p.uniform, 0, offset.map(f32::to_ne_bytes).as_flattened());
            p.offset = offset;
        }
        // Place centers after the larger stream so changing the number of
        // instances only relocates the smaller one.
        let split = n.max(1) as u64 * APPEARANCE_BYTES;
        let mut uploaded = 0;
        self.upload_bytes = 0;
        // Compare only slots explicitly marked dynamic. The remaining
        // instances stay on the GPU with no full CPU copy or scan.
        for (at, &(index, ref value)) in self.patches.iter().enumerate() {
            assert!(index < n);
            if !reuse {
                self.data.centers[index].copy_from_slice(&value[..2]);
                self.data.appearance[index].copy_from_slice(&value[2..]);
                continue;
            }
            let old = p.watched.get(at).filter(|v| v.0 == index).map(|v| &v.1);
            let position = old.is_none_or(|v| v[..2] != value[..2]);
            let appearance = old.is_none_or(|v| v[2..] != value[2..]);
            if position {
                queue.write_buffer(
                    &p.buffer,
                    split + index as u64 * CENTER_BYTES,
                    value[..2].as_flattened(),
                );
                self.upload_bytes += CENTER_BYTES;
            }
            if appearance {
                queue.write_buffer(
                    &p.buffer,
                    index as u64 * APPEARANCE_BYTES,
                    value[2..].as_flattened(),
                );
                self.upload_bytes += APPEARANCE_BYTES;
            }
            uploaded += usize::from(position || appearance);
        }
        p.watched.clone_from(&self.patches);
        self.patches.clear();
        if !reuse {
            if p.count != n {
                p.uploaded.centers.clear();
            }
            let centers = upload_ranges(&p.uploaded.centers, &self.data.centers);
            let attrs = upload_ranges(&p.uploaded.appearance, &self.data.appearance);
            // Adjacent full streams share one staging allocation and copy.
            // Fall back to separate writes if staging is unavailable.
            if n != 0
                && centers[0].len() == n
                && attrs[0].len() == n
                && let Some(mut staging) = queue.write_buffer_with(
                    &p.buffer,
                    0,
                    wgpu::BufferSize::new(n as u64 * STRIDE).unwrap(),
                )
            {
                staging
                    .slice(..split as usize)
                    .copy_from_slice(self.data.appearance.as_flattened().as_flattened());
                staging
                    .slice(split as usize..)
                    .copy_from_slice(self.data.centers.as_flattened().as_flattened());
                uploaded = n;
                self.upload_bytes = n as u64 * STRIDE;
            } else {
                for dirty in &centers {
                    if dirty.is_empty() {
                        continue;
                    }
                    uploaded += dirty.len();
                    let bytes = self.data.centers[dirty.clone()]
                        .as_flattened()
                        .as_flattened();
                    queue.write_buffer(&p.buffer, split + dirty.start as u64 * CENTER_BYTES, bytes);
                    self.upload_bytes += bytes.len() as u64;
                }
                for dirty in attrs {
                    if dirty.is_empty() {
                        continue;
                    }
                    // The public counter counts each instance touched only once.
                    uploaded += dirty.len();
                    for xy in &centers {
                        uploaded -= dirty
                            .end
                            .min(xy.end)
                            .saturating_sub(dirty.start.max(xy.start));
                    }
                    let bytes = self.data.appearance[dirty.clone()]
                        .as_flattened()
                        .as_flattened();
                    queue.write_buffer(&p.buffer, dirty.start as u64 * APPEARANCE_BYTES, bytes);
                    self.upload_bytes += bytes.len() as u64;
                }
            }
        }
        // A retained run uses the same buffer and pipeline even when its
        // parent moves. Record once per instance count, never per frame.
        if bundle && p.bundle.as_ref().is_none_or(|(count, _)| *count != n) {
            let mut b = device.create_render_bundle_encoder(&wgpu::RenderBundleEncoderDescriptor {
                label: Some("Canto retained run"),
                color_formats: &[Some(p.format)],
                depth_stencil: None,
                sample_count: 1,
                multiview: None,
            });
            b.set_pipeline(&p.pipeline);
            b.set_bind_group(0, &p.group, &[]);
            b.set_vertex_buffer(0, p.buffer.slice(split..));
            b.set_vertex_buffer(1, p.buffer.slice(..split));
            b.draw(0..4, 0..n as u32);
            p.bundle = Some((n, b.finish(&Default::default())));
        }
        if !reuse {
            p.count = n;
            // A keyed hit replays the retained GPU buffer. Only transient
            // runs need a CPU mirror for the next changed-range comparison.
            if self.active.is_some() {
                p.uploaded = Streams::default();
            } else {
                std::mem::swap(&mut p.uploaded, &mut self.data);
            }
        }
        self.data.clear();
        (
            uploaded,
            bundle.then(|| p.bundle.as_ref().unwrap().1.clone()),
        )
    }

    /// Encode ordered retained runs for one target with a common scissor.
    pub fn encode_replays(
        &mut self,
        device: &Device,
        target: &Texture,
        scissor: [u32; 4],
        clear: bool,
        bundles: &[wgpu::RenderBundle],
    ) -> wgpu::CommandBuffer {
        assert!(!bundles.is_empty());
        self.encode(device, target, scissor, clear, bundles)
    }
    fn encode(
        &mut self,
        device: &Device,
        target: &Texture,
        scissor: [u32; 4],
        clear: bool,
        bundles: &[wgpu::RenderBundle],
    ) -> wgpu::CommandBuffer {
        let mut encoder = device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("Canto box batch"),
                #[cfg(feature = "profiling")]
                timestamp_writes: self.timestamps.as_ref().map(|(query_set, _)| {
                    wgpu::RenderPassTimestampWrites {
                        query_set,
                        beginning_of_pass_write_index: Some(0),
                        end_of_pass_write_index: Some(1),
                    }
                }),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &target.create_view(&Default::default()),
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: if clear {
                            wgpu::LoadOp::Clear(wgpu::Color::BLACK)
                        } else {
                            wgpu::LoadOp::Load
                        },
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            let [x, y, w, h] = scissor;
            pass.set_scissor_rect(x, y, w, h);
            if !bundles.is_empty() {
                pass.execute_bundles(bundles.iter());
            } else {
                let p = self.pipeline.as_ref().unwrap();
                let n = p.count;
                let split = n.max(1) as u64 * APPEARANCE_BYTES;
                pass.set_pipeline(&p.pipeline);
                pass.set_bind_group(0, &p.group, &[]);
                pass.set_vertex_buffer(0, p.buffer.slice(split..));
                pass.set_vertex_buffer(1, p.buffer.slice(..split));
                pass.draw(0..4, 0..n as u32);
            }
        }

        #[cfg(feature = "profiling")]
        if let Some((q, resolve)) = self.timestamps.take() {
            encoder.resolve_query_set(&q, 0..2, &resolve, 0);
        }
        encoder.finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sparse_and_dense_writes_reconstruct_instances() {
        let a = [[0; 4]; WORDS];
        let b = [[1; 4]; WORDS];
        let prev = [a; 1000];
        let mut next = prev;
        next[0] = b;
        next[999] = b;
        assert_eq!(upload_ranges(&prev, &next), [0..1, 999..1000]);
        for len in [0, 10, 127, 128, 999, 1000] {
            for stride in [1, 2, 100, 500, 999] {
                let mut updated = prev;
                for i in (0..len).step_by(stride) {
                    updated[i] = b;
                }
                let mut replay = prev;
                for span in upload_ranges(&prev, &updated[..len]) {
                    replay[span.clone()].copy_from_slice(&updated[span])
                }
                assert_eq!(replay, updated)
            }
        }
    }
    #[test]
    fn uploads_only_a_changed_span() {
        let a = [[0; 4]; WORDS];
        let b = [[1; 4]; WORDS];
        assert_eq!(changed_range(&[], &[a, b]), 0..2);
        assert_eq!(changed_range(&[a, b, a], &[a, b, a]), 3..3);
        assert_eq!(changed_range(&[a, b, a], &[a, a, a]), 1..2);
        assert_eq!(changed_range(&[a, b, a], &[a, b]), 2..2);
        assert_eq!(changed_range(&[a, b], &[a, b, a]), 2..3);
    }
}
pub mod indirect;
