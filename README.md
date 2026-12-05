<div align="center">

# Halflight

A Direct3D 12 translation layer, written in Rust, for running Xbox Series titles on desktop NVIDIA GPUs.
Built for cards with 8 GB of video memory.

[![Rust 1.89+](https://img.shields.io/badge/rust-1.89%2B-555?style=flat-square&logo=rust)](https://www.rust-lang.org)
[![Direct3D 12](https://img.shields.io/badge/Direct3D-12-555?style=flat-square)](https://learn.microsoft.com/windows/win32/direct3d12/directx-12-programming-guide)
[![Windows](https://img.shields.io/badge/platform-Windows%2010%20%7C%2011-555?style=flat-square)](#requirements)
[![License: GPL-3.0](https://img.shields.io/badge/license-GPL--3.0-555?style=flat-square)](LICENSE)
[![Discord](https://img.shields.io/badge/Discord-join-5865F2?style=flat-square&logo=discord&logoColor=white)](https://discord.gg/EAYdNF6qJg)
[![Telegram](https://img.shields.io/badge/Telegram-join-26A5E4?style=flat-square&logo=telegram&logoColor=white)](https://t.me/halflightvi)

[Status](#status) · [What Halflight changes](#what-halflight-changes) · [Getting started](#getting-started) · [Reporting a problem](#reporting-a-problem) · [Credits](#credits)

</div>

## Status

Tested on an NVIDIA GeForce RTX 3060 8 GB: fully playable at 20+ fps.

Some textures take a moment to load the first time they appear. They are not
missing, and load times will improve with further optimization.

There is no prebuilt download yet. Build it from source as described below.

## What Halflight changes

Halflight starts from the VIctory family of projects (see [Credits](#credits))
and focuses on one problem: on 8 GB cards the game ran out of video memory, and
Windows started moving it to system RAM. That alone cut the frame rate roughly
in half. Halflight's work so far:

**Video memory**
- Texture blocks of 32 MiB instead of 64 MiB. Half-empty large blocks were
  holding up to 1.3 GB of VRAM (`VICTORY_TEXTURE_BLOCK_MB`).
- New textures are placed in free space inside existing blocks when the card
  has no room for a new block.
- Room reserved for render targets is given back once they settle.
- Eviction respects the VRAM budget: free-block placement only under budget,
  and idle textures are evicted when over it.

**Stability**
- A pipeline the driver refuses for lack of memory is retried with a growing
  delay (1 s up to 256 s) instead of failing.
- Preload remakes pipelines that found no memory, and the launcher preloads
  before the first start.
- Diagnostic switches no longer invalidate the preload cache.

**Measurement**
- Frame recording and replay: capture a full frame, replay it without the game,
  and time every command on the GPU. Replay experiments change one thing at a
  time to find what costs time.
- GPU meter with the compute-queue share, barrier statistics by source, and
  benchmarks for what stalls the GPU between draws.
- The log file is flushed to disk every two seconds, so a crash keeps it.

## Getting started

### Requirements

- Windows 10 or 11 (x64), a CPU with AVX2, 32 GB of RAM, an SSD
- An NVIDIA GeForce RTX card (RTX 20 series or newer) with a recent driver
- [Rust](https://rustup.rs) (the toolchain version is pinned in the repository)
- Visual Studio Build Tools with "Desktop development with C++"
- **Your own dump** of the title's Xbox Series build v1.0.2.1 (the folder with
  `game_scarlett_master.exe`)

Halflight does not include or link to any game files.

### Build and run

```powershell
git clone https://github.com/woreksami/Halflight
cd Halflight
copy victory.example.toml victory.toml      # set game_dir to your dump's folder
.\Get-NVIDIA-DLSS.cmd                        # once: NVIDIA's DLSS files, about 70 MB
.\Get-D3D12.cmd                              # once, Windows 10 only: newer Direct3D 12 runtime
scripts\play-nvidia.ps1 -Exe 'D:\Games\MyDump\game_scarlett_master.exe' -SeriesS -Dlss balanced -Preload
```

The first start builds the layer, which takes a few minutes. DLSS files come
from NVIDIA's own [Streamline](https://github.com/NVIDIA-RTX/Streamline)
repository and are not part of Halflight.

### Recommended settings for 8 GB cards

These are the settings behind the 20+ fps result. Put them in
`victory-settings.txt` in the repository folder:

```
VICTORY_CARD_ALL=0
VICTORY_TEXTURE_BLOCK_MB=32
VICTORY_SAMPLED_EVICT=1
```

Use `-SeriesS` (1280x720 internal resolution) with DLSS Balanced. Close other
programs that use video memory, such as browsers and video players: the budget
Windows gives the game shrinks when they are open.

### Launcher options

| Option | Effect |
|---|---|
| `-SeriesS` | Series S profile: lower internal resolution, faster |
| `-Dlss off` / `dlaa` / `quality` / `balanced` / `performance` | upscaling mode |
| `-Fps 60` | frame rate cap (the title's own is 30) |
| `-Preload` | build all shaders and known pipelines before the game starts |
| `-FrameGen` | DLSS frame generation (RTX 40 or newer) |
| `-Build diag` | diagnostics build: slower, with captures and timelines |

More options and details: [docs/README-nvidia.md](docs/README-nvidia.md).

## Reporting a problem

Attach the logs from the run that went wrong:

1. The play log: the newest file in `%LOCALAPPDATA%\victory\logs\`
2. The crash log: `%LOCALAPPDATA%\VIctory\data\7952987A\crashes.log`

Also include your GPU, driver version and Windows version. Many errors are
already covered in [docs/troubleshooting.md](docs/troubleshooting.md), and
memory problems on 8 GB cards in [docs/windows-memory.md](docs/windows-memory.md).

## Documentation

- [docs/architecture.md](docs/architecture.md): how the layer is put together
- [docs/findings.md](docs/findings.md): measurements behind the design choices
- [docs/dlss.md](docs/dlss.md): DLSS and frame generation
- [docs/troubleshooting.md](docs/troubleshooting.md): common errors
- [docs/crash-addresses.md](docs/crash-addresses.md): known crash sites

## Credits

> [!NOTE]
> We studied and built on the projects below for educational and research
> purposes. We picked them because, in our own testing, they looked the most
> promising for running Xbox games on a PC. Each keeps its own licence and authors.

- **[VIctory](https://github.com/Marvisak/VIctory)** by Marvisak and
  contributors: the loader, runtime services, Direct3D 12 back end and shader
  recompiler.
- **[foxhound](https://github.com/readmet3xt-lab/foxhound)** by readmet3xt-lab.
- **VIctory-NVIDIA** by trustno1-coder: the NVIDIA-focused fork Halflight is
  directly based on.
- **[fxceless/victory-fork](https://github.com/fxceless/victory-fork)**,
  **[avatarmanz/VIctory-7900XTX](https://github.com/avatarmanz/VIctory-7900XTX)**,
  **[codec-d/cool_fox](https://github.com/codec-d/cool_fox)**,
  **[DexNom/VIctory](https://github.com/DexNom/VIctory)** and
  **[Belobug/VIctory-Belobug-AMD](https://github.com/Belobug/VIctory-Belobug-AMD)**.
- NVIDIA Streamline, DLSS and Reflex belong to NVIDIA and are loaded at run time
  from a folder you supply.

## License

GPL-3.0-or-later, the same as VIctory. See [LICENSE](LICENSE) and
[docs/asset-policy.md](docs/asset-policy.md).
