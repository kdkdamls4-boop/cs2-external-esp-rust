use std::collections::HashMap;
use std::ffi::c_void;
use std::mem::{size_of, zeroed};
use std::slice;

use bytemuck::{Pod, Zeroable};
use egui::epaint::{ImageData, Primitive, Vertex};
use egui::{ClippedPrimitive, TextureFilter, TextureId, TextureOptions, TexturesDelta};
use windows::core::PCSTR;
use windows::Win32::Foundation::{HMODULE, HWND, RECT};
use windows::Win32::Graphics::Direct3D::Fxc::D3DCompile;
use windows::Win32::Graphics::Direct3D::{
    ID3DBlob, D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST, D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP,
    D3D_FEATURE_LEVEL, D3D_FEATURE_LEVEL_10_0, D3D_FEATURE_LEVEL_11_0,
};
use windows::Win32::Graphics::Direct3D11::{
    D3D11CreateDeviceAndSwapChain, ID3D11BlendState, ID3D11Buffer, ID3D11Device,
    ID3D11DeviceContext, ID3D11InputLayout, ID3D11PixelShader, ID3D11RasterizerState,
    ID3D11RenderTargetView, ID3D11SamplerState, ID3D11ShaderResourceView, ID3D11Texture2D,
    ID3D11VertexShader, D3D11_BIND_CONSTANT_BUFFER, D3D11_BIND_INDEX_BUFFER,
    D3D11_BIND_SHADER_RESOURCE, D3D11_BIND_VERTEX_BUFFER, D3D11_BLEND_DESC,
    D3D11_BLEND_INV_SRC_ALPHA, D3D11_BLEND_ONE, D3D11_BLEND_OP_ADD, D3D11_BOX, D3D11_BUFFER_DESC,
    D3D11_COLOR_WRITE_ENABLE_ALL, D3D11_COMPARISON_ALWAYS, D3D11_CPU_ACCESS_WRITE,
    D3D11_CREATE_DEVICE_FLAG, D3D11_CULL_NONE, D3D11_FILL_SOLID, D3D11_FILTER_MIN_MAG_MIP_LINEAR,
    D3D11_FILTER_MIN_MAG_MIP_POINT, D3D11_INPUT_ELEMENT_DESC, D3D11_INPUT_PER_VERTEX_DATA,
    D3D11_MAPPED_SUBRESOURCE, D3D11_MAP_WRITE_DISCARD, D3D11_RASTERIZER_DESC,
    D3D11_RENDER_TARGET_BLEND_DESC, D3D11_SAMPLER_DESC, D3D11_SDK_VERSION,
    D3D11_SHADER_RESOURCE_VIEW_DESC, D3D11_SHADER_RESOURCE_VIEW_DESC_0, D3D11_SUBRESOURCE_DATA,
    D3D11_TEX2D_SRV, D3D11_TEXTURE2D_DESC, D3D11_TEXTURE_ADDRESS_CLAMP, D3D11_USAGE_DEFAULT,
    D3D11_USAGE_DYNAMIC, D3D11_VIEWPORT,
};
use windows::Win32::Graphics::Direct3D::D3D11_SRV_DIMENSION_TEXTURE2D;
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_R32G32_FLOAT, DXGI_FORMAT_R32_UINT,
    DXGI_FORMAT_R8G8B8A8_UNORM, DXGI_FORMAT_UNKNOWN, DXGI_MODE_DESC, DXGI_RATIONAL,
    DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{
    IDXGISwapChain, DXGI_PRESENT, DXGI_SWAP_CHAIN_DESC, DXGI_SWAP_CHAIN_FLAG,
    DXGI_SWAP_CHAIN_FLAG_ALLOW_MODE_SWITCH, DXGI_SWAP_EFFECT_DISCARD,
    DXGI_USAGE_RENDER_TARGET_OUTPUT,
};

const SHADER_SRC: &str = r#"
cbuffer ScreenConstants : register(b0) {
    float2 screen_size;
    float2 _pad;
};

struct VsInput {
    float2 pos   : POSITION;
    float2 uv    : TEXCOORD0;
    float4 color : COLOR0;
};

struct PsInput {
    float4 pos   : SV_POSITION;
    float2 uv    : TEXCOORD0;
    float4 color : COLOR0;
};

PsInput vs_main(VsInput input) {
    PsInput output;
    output.pos.x = (input.pos.x / screen_size.x) * 2.0 - 1.0;
    output.pos.y = 1.0 - (input.pos.y / screen_size.y) * 2.0;
    output.pos.z = 0.0;
    output.pos.w = 1.0;
    output.uv = input.uv;
    output.color = input.color;
    return output;
}

Texture2D tex0 : register(t0);
SamplerState sampler0 : register(s0);

float4 ps_main(PsInput input) : SV_TARGET {
    float4 sampled = tex0.Sample(sampler0, input.uv);
    return input.color * sampled;
}
"#;

#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
struct ScreenConstants {
    screen_size: [f32; 2],
    _pad: [f32; 2],
}

struct GpuTexture {
    texture: ID3D11Texture2D,
    srv: ID3D11ShaderResourceView,
    width: usize,
    height: usize,
    pixels: Vec<u8>,
    linear_filter: bool,
}

pub struct Dx11Renderer {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    swap_chain: IDXGISwapChain,
    rtv: Option<ID3D11RenderTargetView>,

    vertex_shader: ID3D11VertexShader,
    pixel_shader: ID3D11PixelShader,
    input_layout: ID3D11InputLayout,
    constant_buffer: ID3D11Buffer,
    blend_state: ID3D11BlendState,
    rasterizer_state: ID3D11RasterizerState,
    sampler_linear: ID3D11SamplerState,
    sampler_nearest: ID3D11SamplerState,

    vertex_buffer: Option<ID3D11Buffer>,
    vertex_capacity: usize,
    index_buffer: Option<ID3D11Buffer>,
    index_capacity: usize,

    textures: HashMap<TextureId, GpuTexture>,
    width: u32,
    height: u32,
}

impl Dx11Renderer {
    pub fn new(hwnd: HWND, width: u32, height: u32) -> anyhow::Result<Self> {
        let width = width.max(1);
        let height = height.max(1);

        let swap_desc = DXGI_SWAP_CHAIN_DESC {
            BufferDesc: DXGI_MODE_DESC {
                Width: width,
                Height: height,
                RefreshRate: DXGI_RATIONAL {
                    Numerator: 0,
                    Denominator: 1,
                },
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                ..Default::default()
            },
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
            BufferCount: 2,
            OutputWindow: hwnd,
            Windowed: true.into(),
            SwapEffect: DXGI_SWAP_EFFECT_DISCARD,
            Flags: DXGI_SWAP_CHAIN_FLAG_ALLOW_MODE_SWITCH.0 as u32,
        };

        let feature_levels = [D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_10_0];
        let mut device: Option<ID3D11Device> = None;
        let mut context: Option<ID3D11DeviceContext> = None;
        let mut swap_chain: Option<IDXGISwapChain> = None;
        let mut chosen_level = D3D_FEATURE_LEVEL::default();

        let hr = unsafe {
            D3D11CreateDeviceAndSwapChain(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_FLAG(0),
                Some(&feature_levels),
                D3D11_SDK_VERSION,
                Some(&swap_desc),
                Some(&mut swap_chain),
                Some(&mut device),
                Some(&mut chosen_level),
                Some(&mut context),
            )
        };

        if hr.is_err() {
            unsafe {
                D3D11CreateDeviceAndSwapChain(
                    None,
                    D3D_DRIVER_TYPE_WARP,
                    HMODULE::default(),
                    D3D11_CREATE_DEVICE_FLAG(0),
                    Some(&feature_levels),
                    D3D11_SDK_VERSION,
                    Some(&swap_desc),
                    Some(&mut swap_chain),
                    Some(&mut device),
                    Some(&mut chosen_level),
                    Some(&mut context),
                )?;
            }
        }

        let device = device.ok_or_else(|| anyhow::anyhow!("Missing ID3D11Device"))?;
        let context = context.ok_or_else(|| anyhow::anyhow!("Missing ID3D11DeviceContext"))?;
        let swap_chain = swap_chain.ok_or_else(|| anyhow::anyhow!("Missing IDXGISwapChain"))?;

        let rtv = create_rtv(&device, &swap_chain)?;

        let vs_blob = compile_shader(SHADER_SRC, "vs_main", "vs_4_0")?;
        let ps_blob = compile_shader(SHADER_SRC, "ps_main", "ps_4_0")?;

        let vs_bytes = blob_bytes(&vs_blob);
        let ps_bytes = blob_bytes(&ps_blob);

        let mut vertex_shader = None;
        let mut pixel_shader = None;
        unsafe {
            device.CreateVertexShader(vs_bytes, None, Some(&mut vertex_shader))?;
            device.CreatePixelShader(ps_bytes, None, Some(&mut pixel_shader))?;
        }
        let vertex_shader = vertex_shader.ok_or_else(|| anyhow::anyhow!("VertexShader is None"))?;
        let pixel_shader = pixel_shader.ok_or_else(|| anyhow::anyhow!("PixelShader is None"))?;

        let layout_desc = [
            D3D11_INPUT_ELEMENT_DESC {
                SemanticName: PCSTR(b"POSITION\0".as_ptr()),
                SemanticIndex: 0,
                Format: DXGI_FORMAT_R32G32_FLOAT,
                InputSlot: 0,
                AlignedByteOffset: 0,
                InputSlotClass: D3D11_INPUT_PER_VERTEX_DATA,
                InstanceDataStepRate: 0,
            },
            D3D11_INPUT_ELEMENT_DESC {
                SemanticName: PCSTR(b"TEXCOORD\0".as_ptr()),
                SemanticIndex: 0,
                Format: DXGI_FORMAT_R32G32_FLOAT,
                InputSlot: 0,
                AlignedByteOffset: 8,
                InputSlotClass: D3D11_INPUT_PER_VERTEX_DATA,
                InstanceDataStepRate: 0,
            },
            D3D11_INPUT_ELEMENT_DESC {
                SemanticName: PCSTR(b"COLOR\0".as_ptr()),
                SemanticIndex: 0,
                Format: DXGI_FORMAT_R8G8B8A8_UNORM,
                InputSlot: 0,
                AlignedByteOffset: 16,
                InputSlotClass: D3D11_INPUT_PER_VERTEX_DATA,
                InstanceDataStepRate: 0,
            },
        ];

        let mut input_layout = None;
        unsafe {
            device.CreateInputLayout(&layout_desc, vs_bytes, Some(&mut input_layout))?;
        }
        let input_layout = input_layout.ok_or_else(|| anyhow::anyhow!("InputLayout is None"))?;

        let cb_desc = D3D11_BUFFER_DESC {
            ByteWidth: size_of::<ScreenConstants>() as u32,
            Usage: D3D11_USAGE_DYNAMIC,
            BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
            CPUAccessFlags: D3D11_CPU_ACCESS_WRITE.0 as u32,
            MiscFlags: 0,
            StructureByteStride: 0,
        };
        let mut constant_buffer = None;
        unsafe {
            device.CreateBuffer(&cb_desc, None, Some(&mut constant_buffer))?;
        }
        let constant_buffer =
            constant_buffer.ok_or_else(|| anyhow::anyhow!("ConstantBuffer is None"))?;

        // Premultiplied alpha blend state for DWM transparent overlay
        let mut blend_desc: D3D11_BLEND_DESC = unsafe { zeroed() };
        blend_desc.AlphaToCoverageEnable = false.into();
        blend_desc.IndependentBlendEnable = false.into();
        blend_desc.RenderTarget[0] = D3D11_RENDER_TARGET_BLEND_DESC {
            BlendEnable: true.into(),
            SrcBlend: D3D11_BLEND_ONE,
            DestBlend: D3D11_BLEND_INV_SRC_ALPHA,
            BlendOp: D3D11_BLEND_OP_ADD,
            SrcBlendAlpha: D3D11_BLEND_ONE,
            DestBlendAlpha: D3D11_BLEND_INV_SRC_ALPHA,
            BlendOpAlpha: D3D11_BLEND_OP_ADD,
            RenderTargetWriteMask: D3D11_COLOR_WRITE_ENABLE_ALL.0 as u8,
        };
        let mut blend_state = None;
        unsafe {
            device.CreateBlendState(&blend_desc, Some(&mut blend_state))?;
        }
        let blend_state = blend_state.ok_or_else(|| anyhow::anyhow!("BlendState is None"))?;

        let rast_desc = D3D11_RASTERIZER_DESC {
            FillMode: D3D11_FILL_SOLID,
            CullMode: D3D11_CULL_NONE,
            FrontCounterClockwise: false.into(),
            DepthBias: 0,
            DepthBiasClamp: 0.0,
            SlopeScaledDepthBias: 0.0,
            DepthClipEnable: false.into(),
            ScissorEnable: true.into(),
            MultisampleEnable: false.into(),
            AntialiasedLineEnable: false.into(),
        };
        let mut rasterizer_state = None;
        unsafe {
            device.CreateRasterizerState(&rast_desc, Some(&mut rasterizer_state))?;
        }
        let rasterizer_state =
            rasterizer_state.ok_or_else(|| anyhow::anyhow!("RasterizerState is None"))?;

        let sampler_linear = create_sampler(&device, D3D11_FILTER_MIN_MAG_MIP_LINEAR)?;
        let sampler_nearest = create_sampler(&device, D3D11_FILTER_MIN_MAG_MIP_POINT)?;

        Ok(Self {
            device,
            context,
            swap_chain,
            rtv: Some(rtv),
            vertex_shader,
            pixel_shader,
            input_layout,
            constant_buffer,
            blend_state,
            rasterizer_state,
            sampler_linear,
            sampler_nearest,
            vertex_buffer: None,
            vertex_capacity: 0,
            index_buffer: None,
            index_capacity: 0,
            textures: HashMap::new(),
            width,
            height,
        })
    }

    pub fn resize(&mut self, width: u32, height: u32) -> anyhow::Result<()> {
        if width == 0 || height == 0 || (width == self.width && height == self.height) {
            return Ok(());
        }
        self.width = width;
        self.height = height;
        self.rtv = None;

        unsafe {
            self.context.OMSetRenderTargets(None, None);
            self.swap_chain.ResizeBuffers(
                0,
                width,
                height,
                DXGI_FORMAT_UNKNOWN,
                DXGI_SWAP_CHAIN_FLAG(0),
            )?;
        }
        self.rtv = Some(create_rtv(&self.device, &self.swap_chain)?);
        Ok(())
    }

    pub fn render(
        &mut self,
        pixels_per_point: f32,
        primitives: &[ClippedPrimitive],
        textures_delta: &mut TexturesDelta,
        vsync: bool,
    ) -> anyhow::Result<()> {
        for (id, delta) in textures_delta.set.drain(..) {
            self.set_texture(id, delta)?;
        }

        if let Some(rtv) = &self.rtv {
            let clear_color = [0.0f32, 0.0, 0.0, 0.0];
            unsafe {
                self.context
                    .OMSetRenderTargets(Some(&[Some(rtv.clone())]), None);
                self.context.ClearRenderTargetView(rtv, &clear_color);
            }

            let screen_w_pts = (self.width as f32) / pixels_per_point;
            let screen_h_pts = (self.height as f32) / pixels_per_point;
            self.update_constants(screen_w_pts, screen_h_pts)?;

            let viewport = D3D11_VIEWPORT {
                TopLeftX: 0.0,
                TopLeftY: 0.0,
                Width: self.width as f32,
                Height: self.height as f32,
                MinDepth: 0.0,
                MaxDepth: 1.0,
            };

            unsafe {
                self.context.RSSetViewports(Some(&[viewport]));
                self.context.IASetInputLayout(&self.input_layout);
                self.context
                    .IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
                self.context.VSSetShader(&self.vertex_shader, None);
                self.context
                    .VSSetConstantBuffers(0, Some(&[Some(self.constant_buffer.clone())]));
                self.context.PSSetShader(&self.pixel_shader, None);
                self.context
                    .OMSetBlendState(&self.blend_state, Some(&[0.0, 0.0, 0.0, 0.0]), u32::MAX);
                self.context.RSSetState(&self.rasterizer_state);
            }

            self.paint_primitives(pixels_per_point, primitives)?;
        }

        for id in textures_delta.free.drain(..) {
            self.textures.remove(&id);
        }

        let sync_interval = if vsync { 1 } else { 0 };
        unsafe {
            let _ = self.swap_chain.Present(sync_interval, DXGI_PRESENT(0));
        }

        Ok(())
    }

    fn update_constants(&self, screen_w_pts: f32, screen_h_pts: f32) -> anyhow::Result<()> {
        let mut mapped: D3D11_MAPPED_SUBRESOURCE = unsafe { zeroed() };
        unsafe {
            self.context.Map(
                &self.constant_buffer,
                0,
                D3D11_MAP_WRITE_DISCARD,
                0,
                Some(&mut mapped),
            )?;
            let data = ScreenConstants {
                screen_size: [screen_w_pts, screen_h_pts],
                _pad: [0.0, 0.0],
            };
            std::ptr::copy_nonoverlapping(&data, mapped.pData as *mut ScreenConstants, 1);
            self.context.Unmap(&self.constant_buffer, 0);
        }
        Ok(())
    }

    fn paint_primitives(
        &mut self,
        pixels_per_point: f32,
        primitives: &[ClippedPrimitive],
    ) -> anyhow::Result<()> {
        let mut total_vertices = 0usize;
        let mut total_indices = 0usize;
        for clipped in primitives {
            if let Primitive::Mesh(mesh) = &clipped.primitive {
                total_vertices += mesh.vertices.len();
                total_indices += mesh.indices.len();
            }
        }

        if total_vertices == 0 || total_indices == 0 {
            return Ok(());
        }

        self.ensure_buffers(total_vertices, total_indices)?;

        let (Some(vb), Some(ib)) = (&self.vertex_buffer, &self.index_buffer) else {
            return Ok(());
        };

        unsafe {
            let mut vb_mapped: D3D11_MAPPED_SUBRESOURCE = zeroed();
            self.context
                .Map(vb, 0, D3D11_MAP_WRITE_DISCARD, 0, Some(&mut vb_mapped))?;
            let mut ib_mapped: D3D11_MAPPED_SUBRESOURCE = zeroed();
            self.context
                .Map(ib, 0, D3D11_MAP_WRITE_DISCARD, 0, Some(&mut ib_mapped))?;

            let vb_dst = slice::from_raw_parts_mut(vb_mapped.pData as *mut Vertex, total_vertices);
            let ib_dst = slice::from_raw_parts_mut(ib_mapped.pData as *mut u32, total_indices);

            let mut v_offset = 0usize;
            let mut i_offset = 0usize;
            for clipped in primitives {
                if let Primitive::Mesh(mesh) = &clipped.primitive {
                    vb_dst[v_offset..v_offset + mesh.vertices.len()]
                        .copy_from_slice(&mesh.vertices);
                    ib_dst[i_offset..i_offset + mesh.indices.len()].copy_from_slice(&mesh.indices);
                    v_offset += mesh.vertices.len();
                    i_offset += mesh.indices.len();
                }
            }

            self.context.Unmap(vb, 0);
            self.context.Unmap(ib, 0);

            let stride = size_of::<Vertex>() as u32;
            let offset = 0u32;
            self.context
                .IASetVertexBuffers(0, 1, Some(&Some(vb.clone())), Some(&stride), Some(&offset));
            self.context
                .IASetIndexBuffer(ib, DXGI_FORMAT_R32_UINT, 0);
        }

        let mut v_base = 0i32;
        let mut i_start = 0u32;

        for clipped in primitives {
            let Primitive::Mesh(mesh) = &clipped.primitive else {
                continue;
            };

            let clip = clipped.clip_rect;
            let left = (clip.min.x * pixels_per_point).round().max(0.0) as i32;
            let top = (clip.min.y * pixels_per_point).round().max(0.0) as i32;
            let right = (clip.max.x * pixels_per_point).round().min(self.width as f32) as i32;
            let bottom = (clip.max.y * pixels_per_point)
                .round()
                .min(self.height as f32) as i32;

            if right > left && bottom > top {
                let rect = RECT {
                    left,
                    top,
                    right,
                    bottom,
                };
                unsafe {
                    self.context.RSSetScissorRects(Some(&[rect]));
                    if let Some(tex) = self.textures.get(&mesh.texture_id) {
                        let sampler = if tex.linear_filter {
                            self.sampler_linear.clone()
                        } else {
                            self.sampler_nearest.clone()
                        };
                        self.context
                            .PSSetShaderResources(0, Some(&[Some(tex.srv.clone())]));
                        self.context.PSSetSamplers(0, Some(&[Some(sampler)]));
                    }
                    self.context
                        .DrawIndexed(mesh.indices.len() as u32, i_start, v_base);
                }
            }

            v_base += mesh.vertices.len() as i32;
            i_start += mesh.indices.len() as u32;
        }

        Ok(())
    }

    fn ensure_buffers(&mut self, vertices: usize, indices: usize) -> anyhow::Result<()> {
        if vertices > self.vertex_capacity {
            let cap = vertices.next_power_of_two().max(4096);
            let desc = D3D11_BUFFER_DESC {
                ByteWidth: (cap * size_of::<Vertex>()) as u32,
                Usage: D3D11_USAGE_DYNAMIC,
                BindFlags: D3D11_BIND_VERTEX_BUFFER.0 as u32,
                CPUAccessFlags: D3D11_CPU_ACCESS_WRITE.0 as u32,
                MiscFlags: 0,
                StructureByteStride: 0,
            };
            let mut buf = None;
            unsafe {
                self.device.CreateBuffer(&desc, None, Some(&mut buf))?;
            }
            self.vertex_buffer = buf;
            self.vertex_capacity = cap;
        }

        if indices > self.index_capacity {
            let cap = indices.next_power_of_two().max(8192);
            let desc = D3D11_BUFFER_DESC {
                ByteWidth: (cap * size_of::<u32>()) as u32,
                Usage: D3D11_USAGE_DYNAMIC,
                BindFlags: D3D11_BIND_INDEX_BUFFER.0 as u32,
                CPUAccessFlags: D3D11_CPU_ACCESS_WRITE.0 as u32,
                MiscFlags: 0,
                StructureByteStride: 0,
            };
            let mut buf = None;
            unsafe {
                self.device.CreateBuffer(&desc, None, Some(&mut buf))?;
            }
            self.index_buffer = buf;
            self.index_capacity = cap;
        }

        Ok(())
    }

    fn set_texture(
        &mut self,
        id: TextureId,
        delta: egui::epaint::ImageDelta,
    ) -> anyhow::Result<()> {
        let ImageData::Color(image) = delta.image;
        let w = image.width();
        let h = image.height();
        let mut src_bytes = Vec::with_capacity(w * h * 4);
        for px in &image.pixels {
            src_bytes.extend_from_slice(&px.to_array());
        }
        let linear_filter = is_linear(delta.options);

        if let Some(pos) = delta.pos {
            if let Some(existing) = self.textures.get_mut(&id) {
                for row in 0..h {
                    let dst_y = pos[1] + row;
                    if dst_y >= existing.height {
                        continue;
                    }
                    let dst_start = (dst_y * existing.width + pos[0]) * 4;
                    let copy_w = w.min(existing.width.saturating_sub(pos[0])) * 4;
                    let src_start = row * w * 4;
                    existing.pixels[dst_start..dst_start + copy_w]
                        .copy_from_slice(&src_bytes[src_start..src_start + copy_w]);
                }

                let dst_box = D3D11_BOX {
                    left: pos[0] as u32,
                    top: pos[1] as u32,
                    front: 0,
                    right: (pos[0] + w) as u32,
                    bottom: (pos[1] + h) as u32,
                    back: 1,
                };
                unsafe {
                    self.context.UpdateSubresource(
                        &existing.texture,
                        0,
                        Some(&dst_box),
                        src_bytes.as_ptr() as *const c_void,
                        (w * 4) as u32,
                        0,
                    );
                }
                existing.linear_filter = linear_filter;
                return Ok(());
            }
        }

        let tex_desc = D3D11_TEXTURE2D_DESC {
            Width: w as u32,
            Height: h as u32,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_R8G8B8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
            CPUAccessFlags: 0,
            MiscFlags: 0,
        };
        let init_data = D3D11_SUBRESOURCE_DATA {
            pSysMem: src_bytes.as_ptr() as *const c_void,
            SysMemPitch: (w * 4) as u32,
            SysMemSlicePitch: 0,
        };

        let mut texture = None;
        unsafe {
            self.device
                .CreateTexture2D(&tex_desc, Some(&init_data), Some(&mut texture))?;
        }
        let texture = texture.ok_or_else(|| anyhow::anyhow!("Texture2D creation failed"))?;

        let srv_desc = D3D11_SHADER_RESOURCE_VIEW_DESC {
            Format: DXGI_FORMAT_R8G8B8A8_UNORM,
            ViewDimension: D3D11_SRV_DIMENSION_TEXTURE2D,
            Anonymous: D3D11_SHADER_RESOURCE_VIEW_DESC_0 {
                Texture2D: D3D11_TEX2D_SRV {
                    MostDetailedMip: 0,
                    MipLevels: 1,
                },
            },
        };
        let mut srv = None;
        unsafe {
            self.device
                .CreateShaderResourceView(&texture, Some(&srv_desc), Some(&mut srv))?;
        }
        let srv = srv.ok_or_else(|| anyhow::anyhow!("SRV creation failed"))?;

        self.textures.insert(
            id,
            GpuTexture {
                texture,
                srv,
                width: w,
                height: h,
                pixels: src_bytes,
                linear_filter,
            },
        );
        Ok(())
    }
}

fn is_linear(options: TextureOptions) -> bool {
    !matches!(options.magnification, TextureFilter::Nearest)
}

fn create_rtv(
    device: &ID3D11Device,
    swap_chain: &IDXGISwapChain,
) -> anyhow::Result<ID3D11RenderTargetView> {
    let back_buffer: ID3D11Texture2D = unsafe { swap_chain.GetBuffer(0)? };
    let mut rtv = None;
    unsafe {
        device.CreateRenderTargetView(&back_buffer, None, Some(&mut rtv))?;
    }
    rtv.ok_or_else(|| anyhow::anyhow!("Failed to create RenderTargetView"))
}

fn create_sampler(
    device: &ID3D11Device,
    filter: windows::Win32::Graphics::Direct3D11::D3D11_FILTER,
) -> anyhow::Result<ID3D11SamplerState> {
    let desc = D3D11_SAMPLER_DESC {
        Filter: filter,
        AddressU: D3D11_TEXTURE_ADDRESS_CLAMP,
        AddressV: D3D11_TEXTURE_ADDRESS_CLAMP,
        AddressW: D3D11_TEXTURE_ADDRESS_CLAMP,
        MipLODBias: 0.0,
        MaxAnisotropy: 1,
        ComparisonFunc: D3D11_COMPARISON_ALWAYS,
        BorderColor: [0.0; 4],
        MinLOD: 0.0,
        MaxLOD: f32::MAX,
    };
    let mut sampler = None;
    unsafe {
        device.CreateSamplerState(&desc, Some(&mut sampler))?;
    }
    sampler.ok_or_else(|| anyhow::anyhow!("Failed to create SamplerState"))
}

fn compile_shader(source: &str, entry: &str, target: &str) -> anyhow::Result<ID3DBlob> {
    let entry_c = std::ffi::CString::new(entry)?;
    let target_c = std::ffi::CString::new(target)?;
    let mut blob = None;
    let mut err_blob: Option<ID3DBlob> = None;

    let res = unsafe {
        D3DCompile(
            source.as_ptr() as *const c_void,
            source.len(),
            None,
            None,
            None,
            PCSTR(entry_c.as_ptr() as *const u8),
            PCSTR(target_c.as_ptr() as *const u8),
            0,
            0,
            &mut blob,
            Some(&mut err_blob),
        )
    };

    if let Err(e) = res {
        let msg = err_blob
            .map(|b| String::from_utf8_lossy(blob_bytes(&b)).into_owned())
            .unwrap_or_else(|| e.to_string());
        anyhow::bail!("D3DCompile({entry}) failed: {msg}");
    }

    blob.ok_or_else(|| anyhow::anyhow!("D3DCompile returned null blob"))
}

fn blob_bytes(blob: &ID3DBlob) -> &[u8] {
    unsafe { slice::from_raw_parts(blob.GetBufferPointer() as *const u8, blob.GetBufferSize()) }
}
