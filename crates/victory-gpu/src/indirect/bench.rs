//! A frame's worth of one-record indirect draws on the host GPU, clamped one
//! at a time and in windows, recorded as `main` does (the scratch buffer
//! back to the common state after every execution, the clamp charging the
//! budget record by record) and as this tree does (readable until the next
//! clamp, one charge per group). Ignored by default; run it with
//! `cargo test -p victory-gpu --release --lib indirect::bench -- --ignored --nocapture`.
//! It needs no title files: the draws are tiny triangles of ours.

use super::*;
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_R8G8B8A8_UNORM, DXGI_SAMPLE_DESC};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory2, DXGI_CREATE_FACTORY_FLAGS, IDXGIFactory4,
};
use windows::Win32::System::Threading::{CreateEventW, INFINITE, WaitForSingleObject};
use windows::core::{Interface, PCSTR};

/// Draws a frame (the title's gameplay frames hold about 3,200 indirect
/// executions, #107), records a window holds, and how far apart the
/// records are (the title keeps them 32 bytes apart).
const DRAWS: u32 = 3200;
const WINDOW: u32 = 32;
const STEP: u32 = 32;
const RUNS: usize = 9;

const SHADERS: &str = r#"
#define RS "RootFlags(0)"
[RootSignature(RS)]
float4 vs(uint v : SV_VertexID, uint i : SV_InstanceID) : SV_Position {
float2 p = float2((v & 1) ? 0.05 : 0.0, (v & 2) ? 0.05 : 0.0) - 0.5;
return float4(p, 0.5, 1);
}
float4 ps() : SV_Target { return float4(1, 0.5, 0.25, 1); }
[RootSignature(RS)]
[numthreads(1, 1, 1)]
void cs() {}
"#;

fn compile(entry: &str, target: &str) -> Vec<u8> {
    compile_from(SHADERS, entry, target)
}

fn compile_from(source: &str, entry: &str, target: &str) -> Vec<u8> {
    let entry = std::ffi::CString::new(entry).unwrap();
    let target = std::ffi::CString::new(target).unwrap();
    let mut code: Option<ID3DBlob> = None;
    let mut errors: Option<ID3DBlob> = None;
    // SAFETY: the source and names outlive the call.
    unsafe {
        let compiled = D3DCompile(
            source.as_ptr().cast(),
            source.len(),
            s!("bench"),
            None,
            None,
            PCSTR(entry.as_ptr().cast()),
            PCSTR(target.as_ptr().cast()),
            0,
            0,
            &mut code,
            Some(&mut errors),
        );
        if let Err(e) = compiled {
            let text = errors.map(|b| {
                String::from_utf8_lossy(std::slice::from_raw_parts(b.GetBufferPointer().cast::<u8>(), b.GetBufferSize())).into_owned()
            });
            panic!("{entry:?}: {e} {}", text.unwrap_or_default());
        }
        let code = code.unwrap();
        std::slice::from_raw_parts(code.GetBufferPointer().cast::<u8>(), code.GetBufferSize())
            .to_vec()
    }
}

/// The clamp as it was before it charged the budget once per group
/// (record by record, every thread racing for the budget word), kept
/// here to measure against.
const OLD_SOURCE: &str = r#"
#define RS "RootConstants(num32BitConstants=6, b0), SRV(t0), SRV(t1), UAV(u0), UAV(u1)"
cbuffer Record : register(b0) {
uint kind;
uint stride;
uint records;
uint args_offset;
// Bit 0: a count buffer bounds the records. Bit 1: the records are a
// window clamped ahead of their draws: one that asks for more than can
// run is left empty and costs nothing.
uint has_count;
uint count_offset;
};
ByteAddressBuffer src_args : register(t0);
ByteAddressBuffer count_buf : register(t1);
RWByteAddressBuffer dst_args : register(u0);
// The list's work so far (vertex instances, threads): past the budget,
// records run empty.
RWByteAddressBuffer budget : register(u1);
static const uint BUDGET = 1u << 27;
// Groups of one dispatch; more run empty.
static const uint GROUPS = 1u << 20;
[RootSignature(RS)]
[numthreads(64, 1, 1)]
void main(uint3 id : SV_DispatchThreadID) {
uint eff_count = records;
bool ahead = (has_count & 2u) != 0;
if ((has_count & 1u) != 0) {
    eff_count = min(eff_count, count_buf.Load(count_offset));
}
if (id.x >= eff_count) return;
uint src_at = args_offset + id.x * stride;
uint dst_at = id.x * stride;
uint cost;
uint2 draw_counts = uint2(0, 0);
uint3 groups = uint3(0, 0, 0);
if (kind <= 1) {
    // Draws: vertex or index count, then instances.
    uint2 asked = src_args.Load2(src_at);
    if (ahead && (asked.x > (1u << 24) || asked.y > (1u << 24))) {
        asked = uint2(0, 0);
    }
    uint count = min(asked.x, 1u << 24);
    uint instances = min(asked.y, (1u << 26) / max(count, 1u));
    cost = count * instances;
    draw_counts = uint2(count, instances);
} else if (kind == 2) {
    uint3 g = min(src_args.Load3(src_at), uint3(65535u, 65535u, 65535u));
    // x * y fits 32 bits; the whole count may not.
    if (g.z != 0 && g.x * g.y > GROUPS / g.z) {
        g = uint3(0, 0, 0);
    }
    cost = g.x * g.y * g.z * 64u;
    groups = g;
} else {
    // Mesh dispatches: the console's are one-dimensional.
    uint3 g = src_args.Load3(src_at);
    // Ahead of its draw, a record over the most a dispatch runs is a
    // slot the title has not filled (the title leaves all
    // ones there): empty, and not counted below either.
    if (ahead && g.x > 65535u) {
        g = uint3(0, 0, 0);
    }
    // Diagnostics, in the budget buffer's next words: the largest
    // group count a mesh record asked for, and the groups asked in all.
    uint was;
    budget.InterlockedMax(4, g.x, was);
    budget.InterlockedAdd(8, min(g.x, 1u << 24), was);
    g = uint3(min(g.x, 65535u), min(g.y, 1u), min(g.z, 1u));
    cost = g.x * g.y * g.z * 128u;
    groups = g;
}
bool over = false;
if (cost > 0) {
    uint before;
    budget.InterlockedOr(0, 0, before);
    [allow_uav_condition]
    while (before < BUDGET) {
        uint next = (BUDGET - before <= cost) ? BUDGET : (before + cost);
        uint prev;
        budget.InterlockedCompareExchange(0, before, next, prev);
        if (prev == before) break;
        before = prev;
    }
    over = before >= BUDGET || BUDGET - before < cost;
}
if (kind <= 1) {
    if (over) {
        draw_counts = uint2(0, 0);
    }
    dst_args.Store2(dst_at, draw_counts);
    for (uint off = 8; off < stride; off += 4) {
        dst_args.Store(dst_at + off, src_args.Load(src_at + off));
    }
} else {
    if (over) {
        groups = uint3(0, 0, 0);
    }
    dst_args.Store3(dst_at, groups);
    for (uint off = 12; off < stride; off += 4) {
        dst_args.Store(dst_at + off, src_args.Load(src_at + off));
    }
}
}
"#;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Barriers {
    /// Back to the common state after every execution (as before).
    Old,
    /// Readable as arguments until the next clamp, common at the end.
    New,
}

#[test]
#[ignore = "benchmark; see the module notes"]
fn bench_indirect_draw_barriers() {
    let Some(host) = super::host() else {
        eprintln!("no host GPU");
        return;
    };
    let device = &host.device;
    let clamps = [
        make_from(device, OLD_SOURCE).expect("the old clamp"),
        make_for(device).expect("the clamp"),
    ];
    // SAFETY: plain D3D12 object creation with valid descriptions; the
    // objects outlive every list recorded and run below.
    unsafe {
        let adapter = {
            let luid = device.GetAdapterLuid();
            CreateDXGIFactory2::<IDXGIFactory4>(DXGI_CREATE_FACTORY_FLAGS(0))
                .and_then(|f| {
                    f.EnumAdapterByLuid::<windows::Win32::Graphics::Dxgi::IDXGIAdapter1>(luid)
                })
                .and_then(|a| a.GetDesc1())
                .map(|d| {
                    String::from_utf16_lossy(&d.Description)
                        .trim_end_matches('\0')
                        .to_owned()
                })
                .unwrap_or_else(|_| "an unnamed adapter".to_owned())
        };
        let queue: ID3D12CommandQueue = device
            .CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC {
                Type: D3D12_COMMAND_LIST_TYPE_DIRECT,
                ..Default::default()
            })
            .unwrap();
        let allocator: ID3D12CommandAllocator = device
            .CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT)
            .unwrap();
        let list: ID3D12GraphicsCommandList = device
            .CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &allocator, None)
            .unwrap();
        list.Close().unwrap();
        let fence: ID3D12Fence = device.CreateFence(0, D3D12_FENCE_FLAG_NONE).unwrap();
        let event = CreateEventW(None, false, false, None).unwrap();
        let frequency = queue.GetTimestampFrequency().unwrap() as f64;

        // The pipeline: tiny triangles into a small target.
        let (vs, ps) = (compile("vs", "vs_5_1"), compile("ps", "ps_5_1"));
        let root: ID3D12RootSignature = device.CreateRootSignature(0, &vs).unwrap();
        let mut desc = D3D12_GRAPHICS_PIPELINE_STATE_DESC {
            pRootSignature: std::mem::transmute_copy(&root),
            VS: D3D12_SHADER_BYTECODE {
                pShaderBytecode: vs.as_ptr().cast(),
                BytecodeLength: vs.len(),
            },
            PS: D3D12_SHADER_BYTECODE {
                pShaderBytecode: ps.as_ptr().cast(),
                BytecodeLength: ps.len(),
            },
            SampleMask: u32::MAX,
            RasterizerState: D3D12_RASTERIZER_DESC {
                FillMode: D3D12_FILL_MODE_SOLID,
                CullMode: D3D12_CULL_MODE_NONE,
                DepthClipEnable: true.into(),
                ..Default::default()
            },
            PrimitiveTopologyType: D3D12_PRIMITIVE_TOPOLOGY_TYPE_TRIANGLE,
            NumRenderTargets: 1,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            ..Default::default()
        };
        desc.BlendState.RenderTarget[0].RenderTargetWriteMask =
            D3D12_COLOR_WRITE_ENABLE_ALL.0 as u8;
        desc.RTVFormats[0] = DXGI_FORMAT_R8G8B8A8_UNORM;
        let pso: ID3D12PipelineState = device.CreateGraphicsPipelineState(&desc).unwrap();
        // The same with blending, so a switch between the two is a real one.
        desc.BlendState.RenderTarget[0].BlendEnable = true.into();
        desc.BlendState.RenderTarget[0].SrcBlend = D3D12_BLEND_ONE;
        desc.BlendState.RenderTarget[0].DestBlend = D3D12_BLEND_ONE;
        desc.BlendState.RenderTarget[0].BlendOp = D3D12_BLEND_OP_ADD;
        desc.BlendState.RenderTarget[0].SrcBlendAlpha = D3D12_BLEND_ONE;
        desc.BlendState.RenderTarget[0].DestBlendAlpha = D3D12_BLEND_ONE;
        desc.BlendState.RenderTarget[0].BlendOpAlpha = D3D12_BLEND_OP_ADD;
        let pso_b: ID3D12PipelineState = device.CreateGraphicsPipelineState(&desc).unwrap();
        let target_desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
            Width: 256,
            Height: 256,
            DepthOrArraySize: 1,
            MipLevels: 1,
            Format: DXGI_FORMAT_R8G8B8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Flags: D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET,
            ..Default::default()
        };
        let mut target: Option<ID3D12Resource> = None;
        device
            .CreateCommittedResource(
                &D3D12_HEAP_PROPERTIES {
                    Type: D3D12_HEAP_TYPE_DEFAULT,
                    ..Default::default()
                },
                D3D12_HEAP_FLAG_NONE,
                &target_desc,
                D3D12_RESOURCE_STATE_RENDER_TARGET,
                None,
                &mut target,
            )
            .unwrap();
        let target = target.unwrap();
        // A second target, only moved between states (mode 8 below).
        let mut side: Option<ID3D12Resource> = None;
        device
            .CreateCommittedResource(
                &D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() },
                D3D12_HEAP_FLAG_NONE,
                &target_desc,
                D3D12_RESOURCE_STATE_RENDER_TARGET,
                None,
                &mut side,
            )
            .unwrap();
        let side = side.unwrap();
        let flip = host.uav_buffer(64 << 10).unwrap();
        let rtvs: ID3D12DescriptorHeap = device
            .CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                Type: D3D12_DESCRIPTOR_HEAP_TYPE_RTV,
                NumDescriptors: 1,
                ..Default::default()
            })
            .unwrap();
        let rtv = rtvs.GetCPUDescriptorHandleForHeapStart();
        device.CreateRenderTargetView(&target, None, rtv);

        // The title's records: three vertices, one instance, 32 bytes apart.
        let (src, src_ptr) = host.shared_buffer(u64::from(DRAWS * STEP)).unwrap();
        for i in 0..DRAWS as usize {
            let words = [3u32, 1, 0, 0];
            std::ptr::copy_nonoverlapping(
                words.as_ptr().cast::<u8>(),
                src_ptr.add(i * STEP as usize),
                16,
            );
        }
        let (budget, budget_ptr) = host.shared_buffer(256).unwrap();
        let budget_gpu = budget.GetGPUVirtualAddress();
        // The same words in the card's own memory (zeroed when made; the
        // runs below charge far less than the budget).
        let card_budget = host.uav_buffer(256).unwrap();
        let card_budget_gpu = card_budget.GetGPUVirtualAddress();
        let scratch = host
            .uav_buffer(u64::from(WINDOW * STEP).max(64 << 10))
            .unwrap();
        let signature = {
            let arg = D3D12_INDIRECT_ARGUMENT_DESC {
                Type: D3D12_INDIRECT_ARGUMENT_TYPE_DRAW,
                ..Default::default()
            };
            let desc = D3D12_COMMAND_SIGNATURE_DESC {
                ByteStride: 16,
                NumArgumentDescs: 1,
                pArgumentDescs: &arg,
                NodeMask: 0,
            };
            let mut sig: Option<ID3D12CommandSignature> = None;
            device
                .CreateCommandSignature(&desc, None::<&ID3D12RootSignature>, &mut sig)
                .unwrap();
            sig.unwrap()
        };
        let stamps: ID3D12QueryHeap = {
            let mut heap: Option<ID3D12QueryHeap> = None;
            device
                .CreateQueryHeap(
                    &D3D12_QUERY_HEAP_DESC {
                        Type: D3D12_QUERY_HEAP_TYPE_TIMESTAMP,
                        Count: 2,
                        NodeMask: 0,
                    },
                    &mut heap,
                )
                .unwrap();
            heap.unwrap()
        };
        let mut back: Option<ID3D12Resource> = None;
        device
            .CreateCommittedResource(
                &D3D12_HEAP_PROPERTIES {
                    Type: D3D12_HEAP_TYPE_READBACK,
                    ..Default::default()
                },
                D3D12_HEAP_FLAG_NONE,
                &D3D12_RESOURCE_DESC {
                    Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
                    Width: 16,
                    Height: 1,
                    DepthOrArraySize: 1,
                    MipLevels: 1,
                    SampleDesc: DXGI_SAMPLE_DESC {
                        Count: 1,
                        Quality: 0,
                    },
                    Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
                    ..Default::default()
                },
                D3D12_RESOURCE_STATE_COPY_DEST,
                None,
                &mut back,
            )
            .unwrap();
        let back = back.unwrap();
        let mut submitted = 0u64;

        // One frame's lists: GPU ms (timestamps around the list), CPU ms
        // recording it, ms from submission to the end of its run.
        let mut frame = |barriers: Barriers, clamp: &Clamp, window: u32, card: bool| -> [f64; 3] {
            allocator.Reset().unwrap();
            list.Reset(&allocator, None).unwrap();
            let recording = std::time::Instant::now();
            list.EndQuery(&stamps, D3D12_QUERY_TYPE_TIMESTAMP, 0);
            list.OMSetRenderTargets(1, Some(&rtv), false, None);
            list.RSSetViewports(&[D3D12_VIEWPORT {
                Width: 256.0,
                Height: 256.0,
                MaxDepth: 1.0,
                ..Default::default()
            }]);
            list.RSSetScissorRects(&[RECT {
                left: 0,
                top: 0,
                right: 256,
                bottom: 256,
            }]);
            list.IASetPrimitiveTopology(
                windows::Win32::Graphics::Direct3D::D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST,
            );
            list.SetGraphicsRootSignature(&root);
            let mut state = D3D12_RESOURCE_STATE_COMMON;
            for first in (0..DRAWS).step_by(window as usize) {
                let records = window.min(DRAWS - first);
                assert!(record_clamp_as(
                    clamp,
                    &list,
                    (&scratch, state),
                    if card { (&card_budget, card_budget_gpu) } else { (&budget, budget_gpu) },
                    (&src, u64::from(first * STEP)),
                    None,
                    (0, STEP, records),
                    window > 1,
                ));
                state = D3D12_RESOURCE_STATE_INDIRECT_ARGUMENT;
                list.SetPipelineState(&pso);
                for k in 0..records {
                    list.ExecuteIndirect(&signature, 1, &scratch, u64::from(k * STEP), None, 0);
                    if barriers == Barriers::Old {
                        crate::barstat::rb(&list, &[transition(
                            &scratch,
                            D3D12_RESOURCE_STATE_INDIRECT_ARGUMENT,
                            D3D12_RESOURCE_STATE_COMMON,
                        )]);
                        state = D3D12_RESOURCE_STATE_COMMON;
                    }
                }
            }
            if state != D3D12_RESOURCE_STATE_COMMON {
                crate::barstat::rb(&list, &[transition(&scratch, state, D3D12_RESOURCE_STATE_COMMON)]);
            }
            list.EndQuery(&stamps, D3D12_QUERY_TYPE_TIMESTAMP, 1);
            list.ResolveQueryData(&stamps, D3D12_QUERY_TYPE_TIMESTAMP, 0, 2, &back, 0);
            list.Close().unwrap();
            let recorded = recording.elapsed().as_secs_f64() * 1e3;
            let running = std::time::Instant::now();
            queue.ExecuteCommandLists(&[Some(list.cast::<ID3D12CommandList>().unwrap())]);
            submitted += 1;
            queue.Signal(&fence, submitted).unwrap();
            fence.SetEventOnCompletion(submitted, event).unwrap();
            WaitForSingleObject(event, INFINITE);
            let ran = running.elapsed().as_secs_f64() * 1e3;
            let mut data = std::ptr::null_mut();
            back.Map(0, None, Some(&mut data)).unwrap();
            let t = std::slice::from_raw_parts(data.cast::<u64>(), 2);
            let gpu = t[1].saturating_sub(t[0]) as f64 / frequency * 1e3;
            back.Unmap(0, None);
            (budget_ptr as *mut u32).write_volatile(0);
            [gpu, recorded, ran]
        };

        // What `main` records, then this branch; the windows a step at a
        // time (barriers, then the clamp's one charge per group).
        let (old, new) = (&clamps[0], &clamps[1]);
        // The last two keep the budget in the card's memory instead of
        // memory the CPU maps (where the list's budget is now).
        let cases: [(&str, Barriers, &Clamp, u32, bool); 7] = [
            ("one at a time, main", Barriers::Old, old, 1, false),
            ("one at a time, this", Barriers::New, new, 1, false),
            ("windows of 32, main", Barriers::Old, old, WINDOW, false),
            ("windows, new barriers", Barriers::New, old, WINDOW, false),
            ("windows of 32, this", Barriers::New, new, WINDOW, false),
            ("one at a time, card", Barriers::New, new, 1, true),
            ("windows of 32, card", Barriers::New, new, WINDOW, true),
        ];
        // Warm up, then the cases in turn, so drift falls on all alike.
        for &(_, barriers, clamp, window, card) in &cases {
            frame(barriers, clamp, window, card);
        }
        let mut times: Vec<Vec<[f64; 3]>> = vec![Vec::new(); cases.len()];
        for _ in 0..RUNS {
            for (i, &(_, barriers, clamp, window, card)) in cases.iter().enumerate() {
                times[i].push(frame(barriers, clamp, window, card));
            }
        }
        let median = |v: &[[f64; 3]], k: usize| {
            let mut x: Vec<f64> = v.iter().map(|t| t[k]).collect();
            x.sort_by(f64::total_cmp);
            x[x.len() / 2]
        };
        eprintln!(
            "indirect draw barriers on {adapter}: {DRAWS} one-record draws a frame, \
             medians of {RUNS} frames"
        );
        for (i, (name, ..)) in cases.iter().enumerate() {
            let gpu = median(&times[i], 0);
            eprintln!(
                "  {name:<22} GPU {gpu:7.2} ms ({:5.2} us a draw), recording {:6.2} ms, \
                 submit to done {:7.2} ms",
                gpu * 1e3 / f64::from(DRAWS),
                median(&times[i], 1),
                median(&times[i], 2),
            );
        }
        // Baselines, same draws: plain DrawInstanced, and one-record
        // ExecuteIndirect straight from the records (no clamp, no barrier),
        // then that with one more thing between every two draws, to find
        // what drains the GPU between the title's draws.
        let cs = compile("cs", "cs_5_1");
        let compute: ID3D12PipelineState = device
            .CreateComputePipelineState(&D3D12_COMPUTE_PIPELINE_STATE_DESC {
                pRootSignature: std::mem::transmute_copy(&root),
                CS: D3D12_SHADER_BYTECODE { pShaderBytecode: cs.as_ptr().cast(), BytecodeLength: cs.len() },
                ..Default::default()
            })
            .unwrap();
        let heaps: [ID3D12DescriptorHeap; 2] = std::array::from_fn(|_| {
            device
                .CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                    Type: D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV,
                    NumDescriptors: 16,
                    Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
                    ..Default::default()
                })
                .unwrap()
        });
        let mut plain = |mode: u8| -> f64 {
            let indirect = mode != 0;
            allocator.Reset().unwrap();
            list.Reset(&allocator, None).unwrap();
            list.EndQuery(&stamps, D3D12_QUERY_TYPE_TIMESTAMP, 0);
            list.OMSetRenderTargets(1, Some(&rtv), false, None);
            list.RSSetViewports(&[D3D12_VIEWPORT { Width: 256.0, Height: 256.0, MaxDepth: 1.0, ..Default::default() }]);
            list.RSSetScissorRects(&[RECT { left: 0, top: 0, right: 256, bottom: 256 }]);
            list.IASetPrimitiveTopology(windows::Win32::Graphics::Direct3D::D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            list.SetGraphicsRootSignature(&root);
            list.SetPipelineState(&pso);
            for k in 0..DRAWS {
                match mode {
                    2 => list.SetDescriptorHeaps(&[Some(heaps[k as usize % 2].clone())]),
                    3 => {
                        list.SetComputeRootSignature(&root);
                        list.SetPipelineState(&compute);
                        list.Dispatch(1, 1, 1);
                        list.SetPipelineState(&pso);
                    }
                    4 => crate::barstat::rb(&list, &[D3D12_RESOURCE_BARRIER {
                        Type: D3D12_RESOURCE_BARRIER_TYPE_UAV,
                        ..Default::default()
                    }]),
                    5 => list.CopyBufferRegion(&card_budget, 0, &budget, 0, 16),
                    6 => list.SetPipelineState(if k % 2 == 0 { &pso } else { &pso_b }),
                    // A buffer the next work reads, then writes again: the
                    // transitions the title's passes mostly are.
                    7 => {
                        let (a, b) = if k % 2 == 0 {
                            (D3D12_RESOURCE_STATE_COMMON, D3D12_RESOURCE_STATE_UNORDERED_ACCESS)
                        } else {
                            (D3D12_RESOURCE_STATE_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_COMMON)
                        };
                        crate::barstat::rb(&list, &[transition(&flip, a, b)]);
                    }
                    // A texture between being drawn to and being read.
                    8 => {
                        let (a, b) = if k % 2 == 0 {
                            (D3D12_RESOURCE_STATE_RENDER_TARGET, D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE)
                        } else {
                            (D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE, D3D12_RESOURCE_STATE_RENDER_TARGET)
                        };
                        crate::barstat::rb(&list, &[transition(&side, a, b)]);
                    }
                    _ => {}
                }
                if mode == 9 {
                    // Bounded by a count, as the title's are (the record's first word, 3).
                    list.ExecuteIndirect(&signature, 1, &src, u64::from(k * STEP), Some(&src), u64::from(k * STEP));
                } else if indirect {
                    list.ExecuteIndirect(&signature, 1, &src, u64::from(k * STEP), None, 0);
                } else {
                    list.DrawInstanced(3, 1, 0, 0);
                }
            }
            list.EndQuery(&stamps, D3D12_QUERY_TYPE_TIMESTAMP, 1);
            list.ResolveQueryData(&stamps, D3D12_QUERY_TYPE_TIMESTAMP, 0, 2, &back, 0);
            list.Close().unwrap();
            queue.ExecuteCommandLists(&[Some(list.cast::<ID3D12CommandList>().unwrap())]);
            submitted += 1;
            queue.Signal(&fence, submitted).unwrap();
            fence.SetEventOnCompletion(submitted, event).unwrap();
            WaitForSingleObject(event, INFINITE);
            let mut data = std::ptr::null_mut();
            back.Map(0, None, Some(&mut data)).unwrap();
            let t = std::slice::from_raw_parts(data.cast::<u64>(), 2);
            let gpu = t[1].saturating_sub(t[0]) as f64 / frequency * 1e3;
            back.Unmap(0, None);
            gpu
        };
        for (name, mode) in [
            ("plain draws", 0),
            ("indirect, no clamp", 1),
            ("+ heaps switched", 2),
            ("+ tiny dispatch", 3),
            ("+ UAV barrier", 4),
            ("+ small copy", 5),
            ("+ pipeline switched", 6),
            ("+ buffer transition", 7),
            ("+ texture transition", 8),
            ("with a count buffer", 9),
        ] {
            plain(mode);
            let mut x: Vec<f64> = (0..RUNS).map(|_| plain(mode)).collect();
            x.sort_by(f64::total_cmp);
            let gpu = x[x.len() / 2];
            eprintln!("  {name:<22} GPU {gpu:7.2} ms ({:5.2} us a draw)", gpu * 1e3 / f64::from(DRAWS));
        }
        for (from, to) in [(0, 1), (2, 3), (3, 4), (2, 4), (1, 5), (4, 6)] {
            let (a, b) = (median(&times[from], 0), median(&times[to], 0));
            eprintln!(
                "  {} -> {}: GPU time {:+.1} %",
                cases[from].0,
                cases[to].0,
                (b / a - 1.0) * 100.0
            );
        }
    }
}

/// Pixel programs heavy enough that a draw takes microseconds, so whether a
/// pipeline switch drains the card (the next draw waits for the last to
/// finish) shows. Each draw is a small triangle of its own cell, depth-tested.
const HEAVY: &str = r#"
#define RS "RootFlags(0), UAV(u0)"
RWByteAddressBuffer sink : register(u0);
[RootSignature(RS)]
float4 vs(uint v : SV_VertexID) : SV_Position {
uint cell = (v / 3) % 64;
float2 at = float2(cell % 8, cell / 8) / 4.0 - 1.0;
uint c = v % 3;
float2 p = at + float2((c & 1) ? 0.25 : 0.0, (c & 2) ? 0.25 : 0.0);
return float4(p, 0.5, 1);
}
float4 work(float4 pos) {
float4 c = pos * 0.001;
[loop] for (int i = 0; i < 1024; i++) c = sin(c * 1.7 + 0.3);
return c;
}
float4 ps(float4 pos : SV_Position) : SV_Target { return work(pos); }
float4 ps_kill(float4 pos : SV_Position) : SV_Target {
float4 c = work(pos);
if (c.x > 2.0) discard;
return c;
}
struct DepthOut { float4 c : SV_Target; float d : SV_Depth; };
DepthOut ps_depth(float4 pos : SV_Position) {
DepthOut o; o.c = work(pos); o.d = 0.5; return o;
}
[earlydepthstencil]
float4 ps_early(float4 pos : SV_Position) : SV_Target { return work(pos); }
float4 ps_uav(float4 pos : SV_Position) : SV_Target {
float4 c = work(pos);
if (c.x > 2.0) sink.Store(0, 1);
return c;
}
[earlydepthstencil]
float4 ps_uav_early(float4 pos : SV_Position) : SV_Target {
float4 c = work(pos);
if (c.x > 2.0) sink.Store(0, 1);
return c;
}
struct DepthLe { float4 c : SV_Target; float d : SV_DepthLessEqual; };
DepthLe ps_depth_le(centroid float4 pos : SV_Position) {
DepthLe o; o.c = work(pos); o.d = pos.z; return o;
}
float4 ps_local(float4 pos : SV_Position) : SV_Target {
float4 a[48];
float4 c = work(pos);
[loop] for (int i = 0; i < 48; i++) a[i] = c + i;
return a[(uint)pos.x % 48] + a[(uint)pos.y % 48];
}
"#;

#[test]
#[ignore = "benchmark; see the module notes"]
fn bench_pipeline_switches() {
    let Some(host) = super::host() else {
        eprintln!("no host GPU");
        return;
    };
    let device = &host.device;
    const N: u32 = 2000;
    // SAFETY: plain D3D12 object creation and recording with valid
    // descriptions; everything outlives the lists run below.
    unsafe {
        let queue: ID3D12CommandQueue = device
            .CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC { Type: D3D12_COMMAND_LIST_TYPE_DIRECT, ..Default::default() })
            .unwrap();
        let allocator: ID3D12CommandAllocator = device.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT).unwrap();
        let list: ID3D12GraphicsCommandList =
            device.CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &allocator, None).unwrap();
        list.Close().unwrap();
        let fence: ID3D12Fence = device.CreateFence(0, D3D12_FENCE_FLAG_NONE).unwrap();
        let event = CreateEventW(None, false, false, None).unwrap();
        let frequency = queue.GetTimestampFrequency().unwrap() as f64;
        let vs = compile_from(HEAVY, "vs", "vs_5_1");
        let root: ID3D12RootSignature = device.CreateRootSignature(0, &vs).unwrap();
        let mut desc = D3D12_GRAPHICS_PIPELINE_STATE_DESC {
            pRootSignature: std::mem::transmute_copy(&root),
            VS: D3D12_SHADER_BYTECODE { pShaderBytecode: vs.as_ptr().cast(), BytecodeLength: vs.len() },
            SampleMask: u32::MAX,
            RasterizerState: D3D12_RASTERIZER_DESC {
                FillMode: D3D12_FILL_MODE_SOLID,
                CullMode: D3D12_CULL_MODE_NONE,
                DepthClipEnable: true.into(),
                ..Default::default()
            },
            DepthStencilState: D3D12_DEPTH_STENCIL_DESC {
                DepthEnable: true.into(),
                DepthWriteMask: D3D12_DEPTH_WRITE_MASK_ALL,
                DepthFunc: D3D12_COMPARISON_FUNC_LESS_EQUAL,
                ..Default::default()
            },
            DSVFormat: windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_D32_FLOAT,
            PrimitiveTopologyType: D3D12_PRIMITIVE_TOPOLOGY_TYPE_TRIANGLE,
            NumRenderTargets: 1,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            ..Default::default()
        };
        desc.BlendState.RenderTarget[0].RenderTargetWriteMask = D3D12_COLOR_WRITE_ENABLE_ALL.0 as u8;
        desc.RTVFormats[0] = DXGI_FORMAT_R8G8B8A8_UNORM;
        let make = |desc: &mut D3D12_GRAPHICS_PIPELINE_STATE_DESC, entry: &str, blend: bool| -> ID3D12PipelineState {
            let ps = compile_from(HEAVY, entry, "ps_5_1");
            desc.PS = D3D12_SHADER_BYTECODE { pShaderBytecode: ps.as_ptr().cast(), BytecodeLength: ps.len() };
            let rt = &mut desc.BlendState.RenderTarget[0];
            rt.BlendEnable = blend.into();
            rt.SrcBlend = D3D12_BLEND_ONE;
            rt.DestBlend = D3D12_BLEND_ONE;
            rt.BlendOp = D3D12_BLEND_OP_ADD;
            rt.SrcBlendAlpha = D3D12_BLEND_ONE;
            rt.DestBlendAlpha = D3D12_BLEND_ONE;
            rt.BlendOpAlpha = D3D12_BLEND_OP_ADD;
            device.CreateGraphicsPipelineState(desc).unwrap()
        };
        let base = make(&mut desc, "ps", false);
        let base2 = make(&mut desc, "ps", false);
        let blend = make(&mut desc, "ps", true);
        let kill = make(&mut desc, "ps_kill", false);
        let depth = make(&mut desc, "ps_depth", false);
        let local = make(&mut desc, "ps_local", false);
        let early = make(&mut desc, "ps_early", false);
        let uav = make(&mut desc, "ps_uav", false);
        let uav_early = make(&mut desc, "ps_uav_early", false);
        let sink = host.uav_buffer(64 << 10).unwrap();
        let depth_le = make(&mut desc, "ps_depth_le", false);
        // Depth and output state alone, with the plain program.
        desc.DepthStencilState.DepthWriteMask = D3D12_DEPTH_WRITE_MASK_ZERO;
        let z_write_off = make(&mut desc, "ps", false);
        desc.DepthStencilState.DepthWriteMask = D3D12_DEPTH_WRITE_MASK_ALL;
        desc.DepthStencilState.DepthFunc = D3D12_COMPARISON_FUNC_GREATER_EQUAL;
        let z_greater = make(&mut desc, "ps", false);
        desc.DepthStencilState.DepthFunc = D3D12_COMPARISON_FUNC_ALWAYS;
        let z_always = make(&mut desc, "ps", false);
        desc.DepthStencilState.DepthFunc = D3D12_COMPARISON_FUNC_LESS_EQUAL;
        desc.DepthStencilState.DepthEnable = false.into();
        let z_off = make(&mut desc, "ps", false);
        desc.DepthStencilState.DepthEnable = true.into();
        desc.BlendState.RenderTarget[0].RenderTargetWriteMask = 0;
        let color_off = make(&mut desc, "ps", false);
        desc.BlendState.RenderTarget[0].RenderTargetWriteMask = D3D12_COLOR_WRITE_ENABLE_ALL.0 as u8;
        desc.RasterizerState.CullMode = D3D12_CULL_MODE_BACK;
        let cull_back = make(&mut desc, "ps", false);
        desc.RasterizerState.CullMode = D3D12_CULL_MODE_NONE;
        let texture = |format, flags, state, clear: Option<D3D12_CLEAR_VALUE>| {
            let mut r: Option<ID3D12Resource> = None;
            device
                .CreateCommittedResource(
                    &D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() },
                    D3D12_HEAP_FLAG_NONE,
                    &D3D12_RESOURCE_DESC {
                        Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
                        Width: 256,
                        Height: 256,
                        DepthOrArraySize: 1,
                        MipLevels: 1,
                        Format: format,
                        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                        Flags: flags,
                        ..Default::default()
                    },
                    state,
                    clear.as_ref().map(|c| c as *const _),
                    &mut r,
                )
                .unwrap();
            r.unwrap()
        };
        let d32 = windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_D32_FLOAT;
        let target = texture(DXGI_FORMAT_R8G8B8A8_UNORM, D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET, D3D12_RESOURCE_STATE_RENDER_TARGET, None);
        let mut cv = D3D12_CLEAR_VALUE { Format: d32, ..Default::default() };
        cv.Anonymous.DepthStencil.Depth = 1.0;
        let zbuf = texture(d32, D3D12_RESOURCE_FLAG_ALLOW_DEPTH_STENCIL, D3D12_RESOURCE_STATE_DEPTH_WRITE, Some(cv));
        let heap = |kind| -> ID3D12DescriptorHeap {
            device.CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC { Type: kind, NumDescriptors: 1, ..Default::default() }).unwrap()
        };
        let (rtvs, dsvs) = (heap(D3D12_DESCRIPTOR_HEAP_TYPE_RTV), heap(D3D12_DESCRIPTOR_HEAP_TYPE_DSV));
        let rtv = rtvs.GetCPUDescriptorHandleForHeapStart();
        let dsv = dsvs.GetCPUDescriptorHandleForHeapStart();
        device.CreateRenderTargetView(&target, None, rtv);
        device.CreateDepthStencilView(&zbuf, None, dsv);
        let stamps: ID3D12QueryHeap = {
            let mut q: Option<ID3D12QueryHeap> = None;
            device
                .CreateQueryHeap(&D3D12_QUERY_HEAP_DESC { Type: D3D12_QUERY_HEAP_TYPE_TIMESTAMP, Count: 2, NodeMask: 0 }, &mut q)
                .unwrap();
            q.unwrap()
        };
        let back = {
            let mut r: Option<ID3D12Resource> = None;
            device
                .CreateCommittedResource(
                    &D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_READBACK, ..Default::default() },
                    D3D12_HEAP_FLAG_NONE,
                    &D3D12_RESOURCE_DESC {
                        Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
                        Width: 16,
                        Height: 1,
                        DepthOrArraySize: 1,
                        MipLevels: 1,
                        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                        Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
                        ..Default::default()
                    },
                    D3D12_RESOURCE_STATE_COPY_DEST,
                    None,
                    &mut r,
                )
                .unwrap();
            r.unwrap()
        };
        let mut submitted = 0u64;
        let mut run = |a: &ID3D12PipelineState, b: &ID3D12PipelineState| -> f64 {
            allocator.Reset().unwrap();
            list.Reset(&allocator, None).unwrap();
            list.ClearDepthStencilView(dsv, D3D12_CLEAR_FLAG_DEPTH, 0.5, 0, None);
            list.EndQuery(&stamps, D3D12_QUERY_TYPE_TIMESTAMP, 0);
            list.OMSetRenderTargets(1, Some(&rtv), false, Some(&dsv));
            list.RSSetViewports(&[D3D12_VIEWPORT { Width: 256.0, Height: 256.0, MaxDepth: 1.0, ..Default::default() }]);
            list.RSSetScissorRects(&[RECT { left: 0, top: 0, right: 256, bottom: 256 }]);
            list.IASetPrimitiveTopology(windows::Win32::Graphics::Direct3D::D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            list.SetGraphicsRootSignature(&root);
            list.SetGraphicsRootUnorderedAccessView(0, sink.GetGPUVirtualAddress());
            for k in 0..N {
                list.SetPipelineState(if k % 2 == 0 { a } else { b });
                list.DrawInstanced(3, 1, 3 * k, 0);
            }
            list.EndQuery(&stamps, D3D12_QUERY_TYPE_TIMESTAMP, 1);
            list.ResolveQueryData(&stamps, D3D12_QUERY_TYPE_TIMESTAMP, 0, 2, &back, 0);
            list.Close().unwrap();
            queue.ExecuteCommandLists(&[Some(list.cast::<ID3D12CommandList>().unwrap())]);
            submitted += 1;
            queue.Signal(&fence, submitted).unwrap();
            fence.SetEventOnCompletion(submitted, event).unwrap();
            WaitForSingleObject(event, INFINITE);
            let mut data = std::ptr::null_mut();
            back.Map(0, None, Some(&mut data)).unwrap();
            let t = std::slice::from_raw_parts(data.cast::<u64>(), 2);
            let gpu = t[1].saturating_sub(t[0]) as f64 / frequency * 1e3;
            back.Unmap(0, None);
            gpu
        };
        eprintln!("{N} small heavy draws, the pipeline set before each, alternating:");
        for (name, a, b) in [
            ("same pipeline", &base, &base),
            ("twin pipeline", &base, &base2),
            ("blend on/off", &base, &blend),
            ("discard / none", &base, &kill),
            ("depth out / none", &base, &depth),
            ("local array / none", &base, &local),
            ("depth writes off/on", &base, &z_write_off),
            ("depth <= / >=", &base, &z_greater),
            ("depth <= / always", &base, &z_always),
            ("depth test off/on", &base, &z_off),
            ("color writes off/on", &base, &color_off),
            ("cull back / none", &base, &cull_back),
            ("depth <= out / none", &base, &depth_le),
            ("depth <= / depth out", &depth_le, &depth),
            ("forced early / none", &base, &early),
            ("UAV write / none", &base, &uav),
            ("UAV+early / none", &base, &uav_early),
            ("UAV+early / early", &early, &uav_early),
            ("discard / early", &kill, &early),
            ("discard only", &kill, &kill),
            ("depth out only", &depth, &depth),
            ("local array only", &local, &local),
        ] {
            run(a, b);
            let mut x: Vec<f64> = (0..RUNS).map(|_| run(a, b)).collect();
            x.sort_by(f64::total_cmp);
            let gpu = x[x.len() / 2];
            eprintln!("  {name:<20} GPU {gpu:7.2} ms ({:5.2} us a draw)", gpu * 1e3 / f64::from(N));
        }
    }
}


/// Heavy small compute dispatches whose programs differ in shared memory
/// (groupshared) size: does a change of it drain the card?
const SHARED: &str = r#"
#define RS "RootFlags(0), UAV(u0)"
RWByteAddressBuffer sink : register(u0);
float4 work(uint t) {
float4 c = t * 0.001;
[loop] for (int i = 0; i < 1024; i++) c = sin(c * 1.7 + 0.3);
return c;
}
[RootSignature(RS)] [numthreads(64, 1, 1)]
void cs(uint t : SV_GroupIndex) { sink.Store(t * 4, asuint(work(t).x)); }
[RootSignature(RS)] [numthreads(64, 1, 1)]
void cs_b(uint t : SV_GroupIndex) { sink.Store(t * 4, asuint(work(t + 1).y)); }
#define SHARE(name, n) groupshared float name##_m[n]; \
[RootSignature(RS)] [numthreads(64, 1, 1)] \
void name(uint t : SV_GroupIndex) { \
float4 c = work(t); \
for (uint k = t; k < n; k += 64) name##_m[k] = c.x + k; \
GroupMemoryBarrierWithGroupSync(); \
sink.Store(t * 4, asuint(name##_m[(t * 7) % n])); }
SHARE(g1, 256)
SHARE(g4, 1024)
SHARE(g4b, 1024)
SHARE(g16, 4096)
SHARE(g32, 8192)
"#;

#[test]
#[ignore = "benchmark; see the module notes"]
fn bench_shared_memory_switches() {
    let Some(host) = super::host() else {
        eprintln!("no host GPU");
        return;
    };
    let device = &host.device;
    const N: u32 = 2000;
    // SAFETY: plain D3D12 object creation and recording with valid
    // descriptions; everything outlives the lists run below.
    unsafe {
        let queue: ID3D12CommandQueue = device
            .CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC { Type: D3D12_COMMAND_LIST_TYPE_DIRECT, ..Default::default() })
            .unwrap();
        let allocator: ID3D12CommandAllocator = device.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT).unwrap();
        let list: ID3D12GraphicsCommandList =
            device.CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &allocator, None).unwrap();
        list.Close().unwrap();
        let fence: ID3D12Fence = device.CreateFence(0, D3D12_FENCE_FLAG_NONE).unwrap();
        let event = CreateEventW(None, false, false, None).unwrap();
        let frequency = queue.GetTimestampFrequency().unwrap() as f64;
        let first = compile_from(SHARED, "cs", "cs_5_1");
        let root: ID3D12RootSignature = device.CreateRootSignature(0, &first).unwrap();
        let make = |entry: &str| -> ID3D12PipelineState {
            let cs = compile_from(SHARED, entry, "cs_5_1");
            device
                .CreateComputePipelineState(&D3D12_COMPUTE_PIPELINE_STATE_DESC {
                    pRootSignature: std::mem::transmute_copy(&root),
                    CS: D3D12_SHADER_BYTECODE { pShaderBytecode: cs.as_ptr().cast(), BytecodeLength: cs.len() },
                    ..Default::default()
                })
                .unwrap()
        };
        let [cs, cs_b, g1, g4, g4b, g16, g32] = ["cs", "cs_b", "g1", "g4", "g4b", "g16", "g32"].map(make);
        let sink = host.uav_buffer(64 << 10).unwrap();
        let stamps: ID3D12QueryHeap = {
            let mut q: Option<ID3D12QueryHeap> = None;
            device
                .CreateQueryHeap(&D3D12_QUERY_HEAP_DESC { Type: D3D12_QUERY_HEAP_TYPE_TIMESTAMP, Count: 2, NodeMask: 0 }, &mut q)
                .unwrap();
            q.unwrap()
        };
        let back = {
            let mut r: Option<ID3D12Resource> = None;
            device
                .CreateCommittedResource(
                    &D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_READBACK, ..Default::default() },
                    D3D12_HEAP_FLAG_NONE,
                    &D3D12_RESOURCE_DESC {
                        Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
                        Width: 16,
                        Height: 1,
                        DepthOrArraySize: 1,
                        MipLevels: 1,
                        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                        Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
                        ..Default::default()
                    },
                    D3D12_RESOURCE_STATE_COPY_DEST,
                    None,
                    &mut r,
                )
                .unwrap();
            r.unwrap()
        };
        let mut submitted = 0u64;
        let mut run = |a: &ID3D12PipelineState, b: &ID3D12PipelineState| -> f64 {
            allocator.Reset().unwrap();
            list.Reset(&allocator, None).unwrap();
            list.EndQuery(&stamps, D3D12_QUERY_TYPE_TIMESTAMP, 0);
            list.SetComputeRootSignature(&root);
            list.SetComputeRootUnorderedAccessView(0, sink.GetGPUVirtualAddress());
            for k in 0..N {
                list.SetPipelineState(if k % 2 == 0 { a } else { b });
                list.Dispatch(4, 1, 1);
            }
            list.EndQuery(&stamps, D3D12_QUERY_TYPE_TIMESTAMP, 1);
            list.ResolveQueryData(&stamps, D3D12_QUERY_TYPE_TIMESTAMP, 0, 2, &back, 0);
            list.Close().unwrap();
            queue.ExecuteCommandLists(&[Some(list.cast::<ID3D12CommandList>().unwrap())]);
            submitted += 1;
            queue.Signal(&fence, submitted).unwrap();
            fence.SetEventOnCompletion(submitted, event).unwrap();
            WaitForSingleObject(event, INFINITE);
            let mut data = std::ptr::null_mut();
            back.Map(0, None, Some(&mut data)).unwrap();
            let t = std::slice::from_raw_parts(data.cast::<u64>(), 2);
            let gpu = t[1].saturating_sub(t[0]) as f64 / frequency * 1e3;
            back.Unmap(0, None);
            gpu
        };
        eprintln!("{N} small heavy dispatches (no UAV barriers), the pipeline set before each, alternating:");
        for (name, a, b) in [
            ("same, no shared", &cs, &cs),
            ("A/B, no shared", &cs, &cs_b),
            ("same, 4 KB", &g4, &g4),
            ("4 KB / 4 KB twin", &g4, &g4b),
            ("none / 1 KB", &cs, &g1),
            ("none / 4 KB", &cs, &g4),
            ("none / 16 KB", &cs, &g16),
            ("none / 32 KB", &cs, &g32),
            ("4 KB / 16 KB", &g4, &g16),
            ("16 KB / 32 KB", &g16, &g32),
            ("same, 32 KB", &g32, &g32),
        ] {
            run(a, b);
            let mut x: Vec<f64> = (0..RUNS).map(|_| run(a, b)).collect();
            x.sort_by(f64::total_cmp);
            let gpu = x[x.len() / 2];
            eprintln!("  {name:<18} GPU {gpu:7.2} ms ({:5.2} us a dispatch)", gpu * 1e3 / f64::from(N));
        }
    }
}


/// Mesh shading as the title's main pass does it: a small triangle of a
/// heavy pixel program per mesh dispatch, direct and indirect, with and
/// without a pipeline switch before each, beside vertex draws.
const MESHY: &str = r#"
#define RS "RootFlags(0), RootConstants(num32BitConstants=1, b0)"
cbuffer C : register(b0) { uint cell_k; };
float2 corner(uint k, uint c) {
uint cell = k % 64;
float2 at = float2(cell % 8, cell / 8) / 4.0 - 1.0;
return at + float2((c & 1) ? 0.25 : 0.0, (c & 2) ? 0.25 : 0.0);
}
[RootSignature(RS)]
float4 vs(uint v : SV_VertexID) : SV_Position { return float4(corner(cell_k, v % 3), 0.5, 1); }
struct V { float4 pos : SV_Position; };
[RootSignature(RS)]
[outputtopology("triangle")]
[numthreads(3, 1, 1)]
void ms(uint t : SV_GroupThreadID, out vertices V verts[3], out indices uint3 tris[1]) {
SetMeshOutputCounts(3, 1);
verts[t].pos = float4(corner(cell_k, t), 0.5, 1);
if (t == 0) tris[0] = uint3(0, 1, 2);
}
float4 ps(float4 pos : SV_Position) : SV_Target {
float4 c = pos * 0.001;
[loop] for (int i = 0; i < 1024; i++) c = sin(c * 1.7 + 0.3);
return c;
}
float4 ps_b(float4 pos : SV_Position) : SV_Target {
float4 c = pos * 0.002;
[loop] for (int i = 0; i < 1024; i++) c = cos(c * 1.3 + 0.1);
return c;
}
"#;

#[test]
#[ignore = "benchmark; see the module notes"]
fn bench_mesh_draws() {
    let Some(host) = super::host() else {
        eprintln!("no host GPU");
        return;
    };
    let device = &host.device;
    const N: u32 = 2000;
    let dxc = |entry: &str, target: &str| crate::hlsl::dxc_compile_for("mesh bench", MESHY, entry, target).unwrap();
    let (vs, ms, ps, ps_b) = (dxc("vs", "vs_6_5"), dxc("ms", "ms_6_5"), dxc("ps", "ps_6_5"), dxc("ps_b", "ps_6_5"));
    // SAFETY: plain D3D12 object creation and recording with valid
    // descriptions; everything outlives the lists run below.
    unsafe {
        let queue: ID3D12CommandQueue = device
            .CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC { Type: D3D12_COMMAND_LIST_TYPE_DIRECT, ..Default::default() })
            .unwrap();
        let allocator: ID3D12CommandAllocator = device.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT).unwrap();
        let list: ID3D12GraphicsCommandList6 =
            device.CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &allocator, None).unwrap();
        list.Close().unwrap();
        let fence: ID3D12Fence = device.CreateFence(0, D3D12_FENCE_FLAG_NONE).unwrap();
        let event = CreateEventW(None, false, false, None).unwrap();
        let frequency = queue.GetTimestampFrequency().unwrap() as f64;
        let root: ID3D12RootSignature = device.CreateRootSignature(0, &vs).unwrap();
        let d32 = windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_D32_FLOAT;
        let code = |c: &[u8]| D3D12_SHADER_BYTECODE { pShaderBytecode: c.as_ptr().cast(), BytecodeLength: c.len() };
        let mut blend = D3D12_BLEND_DESC::default();
        blend.RenderTarget[0].RenderTargetWriteMask = D3D12_COLOR_WRITE_ENABLE_ALL.0 as u8;
        let raster = D3D12_RASTERIZER_DESC {
            FillMode: D3D12_FILL_MODE_SOLID,
            CullMode: D3D12_CULL_MODE_NONE,
            DepthClipEnable: true.into(),
            ..Default::default()
        };
        let depth = D3D12_DEPTH_STENCIL_DESC {
            DepthEnable: true.into(),
            DepthWriteMask: D3D12_DEPTH_WRITE_MASK_ALL,
            DepthFunc: D3D12_COMPARISON_FUNC_LESS_EQUAL,
            ..Default::default()
        };
        let samples = DXGI_SAMPLE_DESC { Count: 1, Quality: 0 };
        let mut targets = D3D12_RT_FORMAT_ARRAY { NumRenderTargets: 1, ..Default::default() };
        targets.RTFormats[0] = DXGI_FORMAT_R8G8B8A8_UNORM;
        let vertex = |p: &[u8]| -> ID3D12PipelineState {
            let desc = D3D12_GRAPHICS_PIPELINE_STATE_DESC {
                pRootSignature: std::mem::transmute_copy(&root),
                VS: code(&vs),
                PS: code(p),
                BlendState: blend,
                SampleMask: u32::MAX,
                RasterizerState: raster,
                DepthStencilState: depth,
                DSVFormat: d32,
                PrimitiveTopologyType: D3D12_PRIMITIVE_TOPOLOGY_TYPE_TRIANGLE,
                NumRenderTargets: 1,
                RTVFormats: targets.RTFormats,
                SampleDesc: samples,
                ..Default::default()
            };
            device.CreateGraphicsPipelineState(&desc).unwrap()
        };
        #[repr(C, align(8))]
        struct Sub<T>(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE, T);
        #[repr(C)]
        struct Stream {
            root: Sub<*mut std::ffi::c_void>,
            ms: Sub<D3D12_SHADER_BYTECODE>,
            ps: Sub<D3D12_SHADER_BYTECODE>,
            blend: Sub<D3D12_BLEND_DESC>,
            mask: Sub<u32>,
            raster: Sub<D3D12_RASTERIZER_DESC>,
            depth: Sub<D3D12_DEPTH_STENCIL_DESC>,
            targets: Sub<D3D12_RT_FORMAT_ARRAY>,
            dsv: Sub<windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT>,
            samples: Sub<DXGI_SAMPLE_DESC>,
            topology: Sub<D3D12_PRIMITIVE_TOPOLOGY_TYPE>,
        }
        let device2 = device.cast::<ID3D12Device2>().unwrap();
        let mesh = |p: &[u8]| -> ID3D12PipelineState {
            let mut stream = Stream {
                root: Sub(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_ROOT_SIGNATURE, root.as_raw()),
                ms: Sub(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_MS, code(&ms)),
                ps: Sub(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_PS, code(p)),
                blend: Sub(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_BLEND, blend),
                mask: Sub(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_SAMPLE_MASK, u32::MAX),
                raster: Sub(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_RASTERIZER, raster),
                depth: Sub(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_DEPTH_STENCIL, depth),
                targets: Sub(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_RENDER_TARGET_FORMATS, targets),
                dsv: Sub(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_DEPTH_STENCIL_FORMAT, d32),
                samples: Sub(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_SAMPLE_DESC, samples),
                topology: Sub(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_PRIMITIVE_TOPOLOGY, D3D12_PRIMITIVE_TOPOLOGY_TYPE_TRIANGLE),
            };
            let desc = D3D12_PIPELINE_STATE_STREAM_DESC {
                SizeInBytes: size_of::<Stream>(),
                pPipelineStateSubobjectStream: std::ptr::from_mut(&mut stream).cast(),
            };
            device2.CreatePipelineState(&desc).unwrap()
        };
        let (vtx_a, vtx_b, mesh_a, mesh_a2, mesh_b) = (vertex(&ps), vertex(&ps_b), mesh(&ps), mesh(&ps), mesh(&ps_b));
        // One mesh record per draw (1, 1, 1); its first word doubles as a count of 1.
        let (args, args_ptr) = host.shared_buffer(u64::from(N) * 12).unwrap();
        for i in 0..N as usize {
            std::ptr::copy_nonoverlapping([1u32, 1, 1].as_ptr().cast::<u8>(), args_ptr.add(i * 12), 12);
        }
        let mesh_sig = {
            let arg = D3D12_INDIRECT_ARGUMENT_DESC { Type: D3D12_INDIRECT_ARGUMENT_TYPE_DISPATCH_MESH, ..Default::default() };
            let desc = D3D12_COMMAND_SIGNATURE_DESC { ByteStride: 12, NumArgumentDescs: 1, pArgumentDescs: &arg, NodeMask: 0 };
            let mut sig: Option<ID3D12CommandSignature> = None;
            device.CreateCommandSignature(&desc, None::<&ID3D12RootSignature>, &mut sig).unwrap();
            sig.unwrap()
        };
        let texture = |format, flags, state, clear: Option<D3D12_CLEAR_VALUE>| {
            let mut r: Option<ID3D12Resource> = None;
            device
                .CreateCommittedResource(
                    &D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() },
                    D3D12_HEAP_FLAG_NONE,
                    &D3D12_RESOURCE_DESC {
                        Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
                        Width: 256,
                        Height: 256,
                        DepthOrArraySize: 1,
                        MipLevels: 1,
                        Format: format,
                        SampleDesc: samples,
                        Flags: flags,
                        ..Default::default()
                    },
                    state,
                    clear.as_ref().map(|c| c as *const _),
                    &mut r,
                )
                .unwrap();
            r.unwrap()
        };
        let target = texture(DXGI_FORMAT_R8G8B8A8_UNORM, D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET, D3D12_RESOURCE_STATE_RENDER_TARGET, None);
        let mut cv = D3D12_CLEAR_VALUE { Format: d32, ..Default::default() };
        cv.Anonymous.DepthStencil.Depth = 0.5;
        let zbuf = texture(d32, D3D12_RESOURCE_FLAG_ALLOW_DEPTH_STENCIL, D3D12_RESOURCE_STATE_DEPTH_WRITE, Some(cv));
        let heap = |kind| -> ID3D12DescriptorHeap {
            device.CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC { Type: kind, NumDescriptors: 1, ..Default::default() }).unwrap()
        };
        let (rtvs, dsvs) = (heap(D3D12_DESCRIPTOR_HEAP_TYPE_RTV), heap(D3D12_DESCRIPTOR_HEAP_TYPE_DSV));
        let rtv = rtvs.GetCPUDescriptorHandleForHeapStart();
        let dsv = dsvs.GetCPUDescriptorHandleForHeapStart();
        device.CreateRenderTargetView(&target, None, rtv);
        device.CreateDepthStencilView(&zbuf, None, dsv);
        let stamps: ID3D12QueryHeap = {
            let mut q: Option<ID3D12QueryHeap> = None;
            device
                .CreateQueryHeap(&D3D12_QUERY_HEAP_DESC { Type: D3D12_QUERY_HEAP_TYPE_TIMESTAMP, Count: 2, NodeMask: 0 }, &mut q)
                .unwrap();
            q.unwrap()
        };
        let back = {
            let mut r: Option<ID3D12Resource> = None;
            device
                .CreateCommittedResource(
                    &D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_READBACK, ..Default::default() },
                    D3D12_HEAP_FLAG_NONE,
                    &D3D12_RESOURCE_DESC {
                        Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
                        Width: 16,
                        Height: 1,
                        DepthOrArraySize: 1,
                        MipLevels: 1,
                        SampleDesc: samples,
                        Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
                        ..Default::default()
                    },
                    D3D12_RESOURCE_STATE_COPY_DEST,
                    None,
                    &mut r,
                )
                .unwrap();
            r.unwrap()
        };
        // How a draw goes out: vertex draw, direct mesh, indirect mesh, indirect mesh with a count.
        #[derive(Clone, Copy, PartialEq)]
        enum How {
            Draw,
            Mesh,
            Indirect,
            Counted,
        }
        let mut submitted = 0u64;
        let pipes = [&vtx_a, &vtx_b, &mesh_a, &mesh_a2, &mesh_b];
        let mut run = |pick: &dyn Fn(u32) -> (usize, How)| -> f64 {
            allocator.Reset().unwrap();
            list.Reset(&allocator, None).unwrap();
            list.ClearDepthStencilView(dsv, D3D12_CLEAR_FLAG_DEPTH, 0.5, 0, None);
            list.EndQuery(&stamps, D3D12_QUERY_TYPE_TIMESTAMP, 0);
            list.OMSetRenderTargets(1, Some(&rtv), false, Some(&dsv));
            list.RSSetViewports(&[D3D12_VIEWPORT { Width: 256.0, Height: 256.0, MaxDepth: 1.0, ..Default::default() }]);
            list.RSSetScissorRects(&[RECT { left: 0, top: 0, right: 256, bottom: 256 }]);
            list.IASetPrimitiveTopology(windows::Win32::Graphics::Direct3D::D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            list.SetGraphicsRootSignature(&root);
            let mut bound = 0usize;
            for k in 0..N {
                let (at, how) = pick(k);
                let p = pipes[at];
                if p.as_raw() as usize != bound {
                    list.SetPipelineState(p);
                    bound = p.as_raw() as usize;
                }
                list.SetGraphicsRoot32BitConstant(0, k, 0);
                match how {
                    How::Draw => list.DrawInstanced(3, 1, 0, 0),
                    How::Mesh => list.DispatchMesh(1, 1, 1),
                    How::Indirect => list.ExecuteIndirect(&mesh_sig, 1, &args, u64::from(k) * 12, None, 0),
                    How::Counted => list.ExecuteIndirect(&mesh_sig, 1, &args, u64::from(k) * 12, Some(&args), u64::from(k) * 12),
                }
            }
            list.EndQuery(&stamps, D3D12_QUERY_TYPE_TIMESTAMP, 1);
            list.ResolveQueryData(&stamps, D3D12_QUERY_TYPE_TIMESTAMP, 0, 2, &back, 0);
            list.Close().unwrap();
            queue.ExecuteCommandLists(&[Some(list.cast::<ID3D12CommandList>().unwrap())]);
            submitted += 1;
            queue.Signal(&fence, submitted).unwrap();
            fence.SetEventOnCompletion(submitted, event).unwrap();
            WaitForSingleObject(event, INFINITE);
            let mut data = std::ptr::null_mut();
            back.Map(0, None, Some(&mut data)).unwrap();
            let t = std::slice::from_raw_parts(data.cast::<u64>(), 2);
            let gpu = t[1].saturating_sub(t[0]) as f64 / frequency * 1e3;
            back.Unmap(0, None);
            gpu
        };
        let alt = |k: u32| k % 2 == 1;
        let cases: [(&str, &dyn Fn(u32) -> (usize, How)); 12] = [
            ("vertex, one pipeline", &|_| (0, How::Draw)),
            ("vertex, A/B switch", &|k| (if alt(k) { 1 } else { 0 }, How::Draw)),
            ("mesh direct, one", &|_| (2, How::Mesh)),
            ("mesh direct, A/B", &|k| (if alt(k) { 4 } else { 2 }, How::Mesh)),
            ("mesh indirect, one", &|_| (2, How::Indirect)),
            ("mesh indirect, twin", &|k| (if alt(k) { 3 } else { 2 }, How::Indirect)),
            ("mesh indirect, A/B", &|k| (if alt(k) { 4 } else { 2 }, How::Indirect)),
            ("mesh counted, one", &|_| (2, How::Counted)),
            ("mesh counted, A/B", &|k| (if alt(k) { 4 } else { 2 }, How::Counted)),
            ("vertex / mesh direct", &|k| if alt(k) { (2, How::Mesh) } else { (0, How::Draw) }),
            ("vertex / mesh indir.", &|k| if alt(k) { (2, How::Indirect) } else { (0, How::Draw) }),
            ("mesh A/B, every 8th", &|k| (if (k / 8) % 2 == 1 { 4 } else { 2 }, How::Indirect)),
        ];
        eprintln!("{N} small heavy draws:");
        for (name, pick) in cases {
            run(pick);
            let mut x: Vec<f64> = (0..RUNS).map(|_| run(pick)).collect();
            x.sort_by(f64::total_cmp);
            let gpu = x[x.len() / 2];
            eprintln!("  {name:<22} GPU {gpu:7.2} ms ({:5.2} us a draw)", gpu * 1e3 / f64::from(N));
        }
    }
}
