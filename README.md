<div align="center">

<img src="launcher/public/brand/halflight.svg" width="96" alt="">

# Halflight

A Direct3D 12 compatibility layer, written in Rust, for running Xbox Series titles on a Windows PC.
Made for every supported card, and tuned hardest for low to mid-range cards with
8-12 GB: steady medium graphics there, full performance on high-end cards.

[![Download](https://img.shields.io/github/v/release/woreksami/Halflight?style=flat-square&label=download&color=f5f5f5)](https://github.com/woreksami/Halflight/releases/latest)
[![Windows](https://img.shields.io/badge/platform-Windows%2010%20%7C%2011-555?style=flat-square)](#requirements)
[![License: GPL-3.0](https://img.shields.io/badge/license-GPL--3.0-555?style=flat-square)](LICENSE)
[![Discord](https://img.shields.io/badge/Discord-join-5865F2?style=flat-square&logo=discord&logoColor=white)](https://discord.gg/EAYdNF6qJg)
[![Telegram](https://img.shields.io/badge/Telegram-join-26A5E4?style=flat-square&logo=telegram&logoColor=white)](https://t.me/halflightvi)

[What is different](#what-is-different) · [Install](#install) · [Guide](docs/guide.md) · [Build](#build-from-source) · [Credits](#credits)

</div>

Halflight combines [VODKA](https://github.com/skuza-oss/vodka)'s speed with
[Kelvaroq](https://github.com/fablinoo/kelvaroq)'s memory handling and shader
preparation, and adds its own launcher and performance panel.

**It contains no game files.** You need your own copy of the title.

## What is different

Compared with VODKA 0.8.1:

- **Shaders are ready before you play.** Halflight ships a list of 10,010
  pipelines the game really draws with and keeps them once they are built. The
  engine no longer has to build them again in the middle of a frame.
- **Better memory use,** which helps most on cards with 8-12 GB. The GPU reads suitable data straight from
  system memory, and Windows is told what to keep on the card. Both come from
  Kelvaroq's approach. `LARP_DIRECT_READS=0` and `LARP_RESIDENCY_PRIORITY=0` turn
  them off.
- **The first shader build no longer ends in a false GPU failure** when the
  driver holds work back for a long time.
- **Console picture.** The three switches that brightened the picture are gone.
- **FSR frame generation skips frames where the camera jumps.**
- **New launcher and F9 panel** in one dark theme.

## Install

### Requirements

- Windows 10 or 11 x64 and a CPU with AVX2
- An NVIDIA RTX card with 8 GB or more and a recent driver. AMD RX 6000 or newer
  is experimental in VODKA and untested here.
- 32 GB of RAM recommended, and an SSD with about 20 GB free for shaders
- Your own copy of the title's Xbox Series version

### Steps

1. Download `halflight-win64.zip` from the
   [latest release](https://github.com/woreksami/Halflight/releases/latest) and
   extract it to a new folder outside the game folder.
2. Start `halflight-launcher.exe`. It is not signed, so Windows may warn you.
   You can check the file against `SHA256SUMS.txt` first.
3. Choose your game folder. The launcher downloads the runtimes your card needs
   (DLSS, FSR and so on) from their publishers.
4. Select **Play**, and let the first shader build finish. It can take 10 minutes
   or more. Later starts are much faster.

On a low to mid-range card (8-12 GB), start with the **Series S** profile and DLSS Quality. On a
high-end card, try **Series X** and turn the settings up.
**F9** shows performance, **F10** opens the settings in the game.
Everything else is in the [guide](docs/guide.md).

## Reporting a problem

Open the launcher's **Log** page, save the log, and attach it to an
[issue](https://github.com/woreksami/Halflight/issues) with your card, driver and
Windows version. Please report Halflight problems here, not to VODKA or Kelvaroq.

## Build from source

You need [Rust](https://rustup.rs), Visual Studio Build Tools with C++ and the
Windows SDK, Node.js 24 and pnpm 11.

```powershell
git clone https://github.com/woreksami/Halflight
cd Halflight
.\scripts\build-release.ps1 -SkipInstaller
```

The result is in `dist\`. More in the [guide](docs/guide.md#build-from-source).

## Credits

Halflight would not exist without the developers of these three projects:

| Project | Developers | What Halflight owes them |
|---|---|---|
| **[VODKA](https://github.com/skuza-oss/vodka)** | **skuza** ([@skuzadev](https://github.com/skuzadev)) and contributors | The engine and launcher Halflight is directly built on |
| **[Kelvaroq](https://github.com/fablinoo/kelvaroq)** | **[@fablinoo](https://github.com/fablinoo)** and the Kelvaroq contributors | Direct reads from system memory, residency priorities, and most of the list of pipelines the game draws with |
| **XCL** | **ivall** and contributors | The reference for how the title behaves, used by VIctory and through it by VODKA |

VODKA and Kelvaroq are GPL-3.0-or-later. Thank you to all of them.

VODKA's own credits:

- **VIctory**, by Marvisak and contributors, provides the original Xbox Series compatibility layer. [VIctory](https://github.com/Marvisak/VIctory).
- **XCL**, by ivall and contributors, served as a reference for title behavior. The resulting fixes were written in VIctory's code. [XCL](https://github.com/ivall/xcl).
- **[@frizzynero](https://github.com/nerofrizzy)** (GitHub nerofrizzy) contributed the ideas and implementation behind the shader cache write fallback and opt-in sun-shadow tile packing adapted from [Whiskey v0.1.1](https://github.com/nerofrizzy/Whiskey/releases/tag/v0.1.1).
- **[oVolkra](https://github.com/skuza-oss/vodka/pull/991)** corrected the layout of 3D texture mip levels across depth blocks in VODKA and [LarpCity](https://github.com/larpcity/larp/pull/4123).
- **[wh0am-i](https://github.com/skuza-oss/vodka/pull/1314)** contributed the design for retaining warm pipeline lists across configurations.
- **[borxR](https://github.com/skuza-oss/vodka/pull/1324)** contributed save read size checks.
- **[YCX81](https://github.com/skuza-oss/vodka/pull/1327)** contributed launcher diagnostics for fatal missing imports.
- **[CreativeNa](https://github.com/skuza-oss/vodka/issues/1323)** reported a compiler compatibility problem in two replacement shaders.
- **[VGLALALA](https://github.com/VGLALALA/vodka-rdna/pull/63)** identified five pixel shaders for the optional Radeon discard workaround.
- **[joshdude/PengVIn](https://git.gtahub.st/joshdude/PengVIn)** (GPL-3.0-or-later) provided the basis for Linux PCIe and Resizable BAR diagnostics, log search that ignores ANSI escape sequences, and the sharded texture layout cache.
- **[larp-more-better](https://github.com/larp-more-better/larp-more-better)** (GPL-3.0-or-later): **EmanuelErnesto** provided single-pass mip-0 detiling and direct plain-file DirectStorage reads (larp-more-better PR #219).
- **[geektechniquestudios](https://github.com/larpcity/larp/pull/2998)** developed the fog tile bounds fix, ported to VODKA by **[rinsrevenge](https://github.com/skuza-oss/vodka/pull/404)**.
- **Darner**, by TrustNo1 and contributors, provided mouse and keyboard bindings, 1:1 mouse look, map and menu hooks, and post-processing shader/hook strips (`depth_of_field`, `vignette`, `aim_vignette`, `dark_edges`, originally by way of VIda and ZiZc3's VI-Patch) ported from `v2026.12.04.01`. Darner also provided the benchmark baseline. [Darner](https://git.gtahub.st/TrustNo1/Darner).
- **larp (CNF build)** and its contributors provided the direct source base for this fork. [CNF-larp-GTA-6](https://github.com/roystonfernz21/CNF-larp-GTA-6).
- **Community Enhanced larp** (`gamingwithhomie/larp`) and its contributors provided several ported correctness, stability, performance, and screen-effect toggles (save recovery, indirect-record validation, BC7 dictionary decoding, GPU buffer sync/readback, `Wait32BitValueX` mask, Chapter 1 hang fix, upload deduplication, VRAM/RT/query optimizations, and PR #591 screen-effect wiring). [gamingwithhomie/larp](https://github.com/gamingwithhomie/larp).
- **VI-Ultrawide**, by outcome, provides ultrawide and any-resolution support with a scaled HUD (v0.1.9, built in as `crates/larp-ultrawide`). [outcome/VI-Ultrawide](https://github.com/outcome/VI-Ultrawide).
- **Universal MFG-Unlocker** (`dashdogy/MFG-Unlocker`), downloaded on demand with pinned SHA-256 verification by the launcher and `scripts/get-runtimes.ps1`, unlocks native Streamline DLSS Frame Generation on RTX 20/30/40 GPUs. [dashdogy/MFG-Unlocker](https://github.com/dashdogy/MFG-Unlocker).
- **OceanDrive**, by SpaYco and contributors (GPL-3.0), provided async depth-tested geometry / depth-only / shadow / quad-mask PSO compilation, slow PSO stall diagnostics, Series S native TAAU upscaler fallback, and automatic NVIDIA shader-heap profile setup. [OceanDrive](https://oceanport.site/SpaYco/OceanDrive).
- **Upstream `larpcity/larp`** contributors (GPL-3.0-or-later) provided dozens of ported CPU/GPU/DXR/shader/correctness improvements integrated across `v0.3.0`–`v0.4.0` (including `#930`, `#1017`, `#1092`, `#1127`, `#1140`, `#1400`, `#1403`, `#1418`, `#1432`, `#1436`, `#1437`, `#1444`, `#1447`, `#1459`, `#1465`, `#1477`, `#1526`, `#1549`, `#1585`, `#1640`, `#1679`, `#1684`, `#1700`, `#1712`, `#1713`, `#1716`, `#1717`, `#1719`, `#1735`, `#1755`, `#1769`, `#1774`, `#1818`, `#1820`, `#1837`, `#1860`, `#1864`, `#1874`, `#1965`, `#2458`, `#3096`, `#3121`, `#3145`, `#3251`, `#3531`). [larpcity/larp](https://github.com/larpcity/larp).
- **GIMZZY** (`GimzzyLarpSrcV3.0.0`, GPL-3.0-or-later) provided the audio crackling fix suite (MMCSS `"Pro Audio"` + `THREAD_PRIORITY_TIME_CRITICAL`, x86_64 MXCSR FTZ+DAZ denormal flushing, 60 ms XMA decoded-ahead lead buffer, pooled XMA/Opus buffers, non-blocking refill, 50 ms dry-hold), RAM/VRAM leak & settle-hitch cures (`drivercache` NVIDIA DXCache working-set trimmer, `sweepfree`, `cardwait`, placed-view shape ring & descriptor normalization), GPU overlap/RT improvements (`sendprep`, `placeline`, `cullfirst`, `LARP_RT_FAST_TRACE`), and `larp-shader` passes (`meshexact`, `interphigh`, `f16native`).
- **DropItLikeItsHot** (`RicerBoy/DropItLikeItsHot`, GPL-3.0-or-later), **MiniXS** (`Androtim/MiniXS`, GPL-3.0-or-later), and **Boxon** (`CaullenOmdahl/Boxon`, GPL-3.0-or-later) provided `LARP_FILLED_LEVELS` (`#764`), the `descriptor::remake` / `with_host_or_pending` fixes (`#469`/`#471`), 64-way address-striped `watch.rs` + 4 KiB dirty tracking + 2 MiB `cold_skip` + hybrid `frame.rs` spin-sleep + dynamic MMCSS `"Games"` worker boost (`MiniXS #482`).

Earlier Halflight versions were based on **VIctory-NVIDIA** by trustno1-coder and
on **[larp](https://github.com/gamingwithhomie/larp)**.

> [!NOTE]
> We studied and built on these projects for educational and research purposes.
> Each keeps its own licence and authors. NVIDIA, AMD, Intel and Microsoft
> runtimes belong to their owners and are not part of Halflight. The project is
> independent of the game's developer and publisher.

## License

[GPL-3.0-or-later](LICENSE). The source of each release is the commit its tag points to.
