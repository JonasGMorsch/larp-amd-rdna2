# larp — RDNA 2 build

A fork of [gamingwithhomie/larp](https://github.com/gamingwithhomie/larp) (`amd-test`), which itself
builds on [VIctory](https://github.com/Marvisak/VIctory): a compatibility layer that runs an Xbox
Series title natively on Windows from files the user supplies.

This build focuses on **AMD Radeon RX 6000 (RDNA 2) cards with 8 GB of VRAM**. It combines the
RDNA 2 crash fixes from [iceboerg00/larp-amd](https://github.com/iceboerg00/larp-amd), several
**open pull requests from other larp/VIctory forks** (credited below), and a few fixes of its own.

**This repository contains no game files, code or assets.** You need your own copy of the game.
It is not affiliated with or endorsed by the game's developer or publisher, Microsoft or AMD.

> **Tested on:** RX 6650 XT 8 GB (RDNA 2), Adrenalin 26.11.2, Ryzen 5 9600X, 32 GB RAM, Windows 11,
> Series S profile, 1080p FSR Quality + FSR frame generation 2×. Other cards are best effort:
> reports are welcome in Issues (attach `larp zip-logs` output, which strips your user name).

---

## What this build adds

### Own fixes
- **AMD Radeon Anti-Lag 2.0 (DX12)** — native backend through the driver's `amdxc64.dll`
  (`IAmdExtAntiLagApi`), integrated with the FidelityFX frame generation swap chain
  (`IID_IFfxAntiLag2Data`) so real and generated frames are marked correctly. On in F10 →
  "AMD Anti-Lag 2.0"; `Alt+Shift+L` shows AMD's latency monitor. `LARP_ANTILAG2=0` turns it off.
- **No ghosting with the FidelityFX swap chain (`LARP_FSR_PROXY=1`)** — on Series S the HUD and the
  cutscenes' black bars are separate planes. They (and the F9/F10 panel) are now drawn into a
  texture that FidelityFX composes over real and generated frames (`RegisterUiResourceDX12`), with a
  3-texture HUD-less ring as fallback. Switches: `LARP_FSR_UI_COMP=0`, `LARP_FG_HUDLESS=0`.
- **RDNA 2 first-cutscene crash (`0x887A0006`)** — isolated to compute shader `3e28ebd6128bd351`
  reading heap indices as uniform; it is now translated with `NonUniformResourceIndex` on RDNA 2
  ([larp-amd#13](https://github.com/iceboerg00/larp-amd/issues/13)).
- **`LARP_WORLD_DIST_SCALE` fix** — the RAGE 9 world-LOD patch multiplied LOD1/LOD2 by zero
  (packed multiply on a scalar input); fixed with a broadcast and a pre-scaled table.
- **D3D12 error 1331 on texture barriers** — a texture's non-`COMMON` access is no longer handed to
  the global (`ACCESS_COMMON`) barrier path, which the debug layer rejected.
- **`LARP_COPY_SLAB` on 8 GB cards** — copy slabs shrink from 64 to 16 MiB when VRAM is tight, check
  the card-memory budget before growing, and empty slabs are given back.
- **8 GB VRAM texture-pool spare cap** — caps empty texture-pool spare blocks to 1 under target and
  0 over target on ≤ 8 GB cards so PR `#595` and PR `#1017`'s five size-segregated pools do not pin
  excess free heap VRAM.

### Ported from open pull requests and other forks
| Source | Author | What |
|---|---|---|
| [gamingwithhomie/larp#388](https://github.com/gamingwithhomie/larp/pull/388) | gaut33680-sudo | `LARP_HEAP_MB` smaller placed-buffer heaps |
| [gamingwithhomie/larp#392](https://github.com/gamingwithhomie/larp/pull/392) | Lakanya | Clamp loose WC windows (chase stutters) |
| [gamingwithhomie/larp#393](https://github.com/gamingwithhomie/larp/pull/393) | Lakanya | Tighter VRAM pools on ≤ 8 GB cards |
| [gamingwithhomie/larp#464](https://github.com/gamingwithhomie/larp/pull/464) | Lakanya | Targeted RT UAV barriers, async sweep |
| [gamingwithhomie/larp#435](https://github.com/gamingwithhomie/larp/pull/435) | nikitronick-crypto | `LARP_KEEP_USED` pipelines across runs |
| [gamingwithhomie/larp#515](https://github.com/gamingwithhomie/larp/pull/515) | HolyRoses | XMA decoding without mixer stalls |
| [gamingwithhomie/larp#526](https://github.com/gamingwithhomie/larp/pull/526) | ZerefDragnee1l | DirectStorage HoL, `xmem` reuse, less contention |
| [gamingwithhomie/larp#457](https://github.com/gamingwithhomie/larp/pull/457) | ZerefDragnee1l | `cbufferLoadLegacy` row clamp, `WaveSize(64)` on AMD, water LDS sync |
| [gamingwithhomie/larp#595](https://github.com/gamingwithhomie/larp/pull/595) | brunofgmag | Empty texture heaps stay mapped |
| [gamingwithhomie/larp#597](https://github.com/gamingwithhomie/larp/issues/597) (issue) | murraydylan77-commits | `v_interp_p2_f16` fix (blocky smoke/fire/blood) |
| [gamingwithhomie/larp#591](https://github.com/gamingwithhomie/larp/pull/591) | rlenci99 | F10 screen effects: depth of field, vignette, dark edges (from Darner) |
| [gamingwithhomie/larp#604](https://github.com/gamingwithhomie/larp/pull/604) | Luislariosss | Pooled host copies on AMD (`LARP_COPY_SLAB`) |
| [gamingwithhomie/larp#608](https://github.com/gamingwithhomie/larp/pull/608) | professional-pussy-eater | Less CPU in command recording and submission |
| [gamingwithhomie/larp#613](https://github.com/gamingwithhomie/larp/pull/613) | muhammed-aksoy | Pause menu: Exit Game |
| [gamingwithhomie/larp#614](https://github.com/gamingwithhomie/larp/pull/614) | H-Bole | Darner-style F9 performance panel, 6 positions |
| [gamingwithhomie/larp#615](https://github.com/gamingwithhomie/larp/pull/615) | professional-pussy-eater | Fewer tile-unmap stalls and upscaler reset hitches |
| [gamingwithhomie/larp#623](https://github.com/gamingwithhomie/larp/pull/623) | professional-pussy-eater | Faster RT BVH builds, compaction and lookups |
| [gamingwithhomie/larp#627](https://github.com/gamingwithhomie/larp/pull/627) | KelboLive | F10 close-game action, classic display mode |
| [gamingwithhomie/larp#637](https://github.com/gamingwithhomie/larp/pull/637) | ZerefDragnee1l | Black squares on water, local-light NaNs |
| [gamingwithhomie/larp#638](https://github.com/gamingwithhomie/larp/pull/638) | ZerefDragnee1l | Purple tints, HDR NaNs, CubeArray, d16, 3D mip tail |
| [gamingwithhomie/larp#639](https://github.com/gamingwithhomie/larp/pull/639) | ZerefDragnee1l | Stability: TDR hangs, use-after-free, out-of-bounds hazards |
| [gamingwithhomie/larp#641](https://github.com/gamingwithhomie/larp/pull/641) | ZerefDragnee1l | VRAM: idle sweeps, mip store cap, RT/placed leaks |
| [gamingwithhomie/larp#642](https://github.com/gamingwithhomie/larp/pull/642) | ZerefDragnee1l | RAM: capped idle caches, blob leaks |
| [gamingwithhomie/larp#644](https://github.com/gamingwithhomie/larp/pull/644) | ZerefDragnee1l | CPU: x86-64-v3 + fat LTO, fewer lock/COM hotspots |
| [gamingwithhomie/larp#645](https://github.com/gamingwithhomie/larp/pull/645) | ZerefDragnee1l | GPU: scoped UAV barriers, waitable pacing, FXC/DXC flags |
| [gamingwithhomie/larp#654](https://github.com/gamingwithhomie/larp/pull/654) | beamdotdev | Sound threads in Windows' Pro Audio class |
| [gamingwithhomie/larp#655](https://github.com/gamingwithhomie/larp/pull/655) | RussianSanta12 | Device made on the high-performance GPU |
| [gamingwithhomie/larp#665](https://github.com/gamingwithhomie/larp/pull/665) | snakeed | Sampler record in a view heap becomes a null view |
| [gamingwithhomie/larp#667](https://github.com/gamingwithhomie/larp/pull/667) | snakeed | Lock-free DirectStorage enqueue, kept read buffers, `LARP_DSTORAGE_IO` |
| [gamingwithhomie/larp#668](https://github.com/gamingwithhomie/larp/pull/668) | snakeed | 2M view heap (`heap-2097152`) and integer view marks (`LARP_VIEW_HEAP=1m` fallback) |
| [gamingwithhomie/larp#669](https://github.com/gamingwithhomie/larp/pull/669) | snakeed | Survive driver compiler crashes on pipeline worker threads |
| [gamingwithhomie/larp#676](https://github.com/gamingwithhomie/larp/pull/676) | ajcorrea | `LARP_RT=off\|hardware` switch (note: `off` hangs RX 6650 XT with `0x887A0006`) |
| [gamingwithhomie/larp#687](https://github.com/gamingwithhomie/larp/pull/687) | MoonYueya | Coalesce concurrent shader cache misses |
| [gamingwithhomie/larp#709](https://github.com/gamingwithhomie/larp/pull/709) | deebsy | Fix range allocator slot-ensure race (long-session freeze, `-1` link crash) |
| [gamingwithhomie/larp#710](https://github.com/gamingwithhomie/larp/pull/710) | XG2020 | Fix conflicting writes to shadow tile flags |
| [gamingwithhomie/larp#713](https://github.com/gamingwithhomie/larp/pull/713) | LightzzN0C0DE | AMD: reserve headroom under 4 GiB so large `DxcCache` does not block boot |
| [gamingwithhomie/larp#825](https://github.com/gamingwithhomie/larp/pull/825) | mikakod | Clear unread padding on placed views (fixes long-session leak / audio stutter) |
| [gamingwithhomie/larp#995](https://github.com/gamingwithhomie/larp/pull/995) | Logan1h | Gate `rt_counts` atomics (`LARP_RT_COUNTS`) & skip procedural primitives in RT shaders |
| [gamingwithhomie/larp#996](https://github.com/gamingwithhomie/larp/pull/996) | ambrosia-works | Process/thread priorities: title idle ahead of idle CPUs, pipeline workers behind |
| [gamingwithhomie/larp#997](https://github.com/gamingwithhomie/larp/pull/997) | ambrosia-works | 3D volume format views keep alias copy by default (`LARP_CAST_VOLUMES=1` opt-in) |
| [gamingwithhomie/larp#1010](https://github.com/gamingwithhomie/larp/pull/1010) | Geckomacabre | Save Photo Mode photos as PNG (`XAppCaptureTakeScreenshot`) |
| [gamingwithhomie/larp#1014](https://github.com/gamingwithhomie/larp/pull/1014) | SteamEngineAmur | Adaptive gate watch, lock-free `WAITING` fast path, `VecDeque` drain in `queue` |
| [gamingwithhomie/larp#1017](https://github.com/gamingwithhomie/larp/pull/1017) | Doffi4 | Adaptive 8 GB D3D12MA 5-pool sizing (`LARP_TEX_BLOCK_MB`), alias residency HIGH, `LARP_MEM_LOG` |
| [gamingwithhomie/larp#1025](https://github.com/gamingwithhomie/larp/pull/1025) | SteamEngineAmur | Eliminate `O(|H|×|F|)` `Held::retain` and hot-path `Vec`/`Arc` allocs in `finals` |
| [gamingwithhomie/larp#1033](https://github.com/gamingwithhomie/larp/pull/1033) | owsware | Fix scalar `R32_UINT` UAV typing in `CS_ShadowTileClassify` |
| [lobomfz/VIctory-xmem#661](https://github.com/lobomfz/VIctory-xmem/pull/661) | tevanc14 | Shared XMA2 scale factor tables |
| [iceboerg00/larp-amd#18](https://github.com/iceboerg00/larp-amd/pull/18) | 9070XT-enjoyer | FidelityFX swap chain pacing (`LARP_FSR_PROXY`) |
| [iceboerg00/larp-amd#61](https://github.com/iceboerg00/larp-amd/pull/61) | hsiebsudbdu | Unify pixel-shader discard exits |
| [ReTerryDavis/ReVIctory#87](https://github.com/ReTerryDavis/ReVIctory/pull/87) | JonasGMorsch | FSR frame generation on async compute |
| [ReTerryDavis/ReVIctory#113](https://github.com/ReTerryDavis/ReVIctory/pull/113) | SovietBearz0r | Opt-in RAGE 9 shadow/LOD switches |
| [ReTerryDavis/ReVIctory](https://github.com/ReTerryDavis/ReVIctory) | ReVIctory contributors | `LARP_VIGNETTE=0` (post-FX vignette) |
| [wizard369op/wizardslop `e32cea6`](https://github.com/wizard369op/wizardslop/commit/e32cea6) | wizard369op | RDNA 2: first-lane heap reads in pixel programs only |

The commit that brought each change in names the pull request it came from. Upstream authorship
is kept in the git history.

### Measured on the RX 6650 XT (Series S, 1080p FSR Quality + FG 2×)
- **1.2 (all changes together, `LARP_HEAP_MB=32`, `LARP_TEX_BLOCK_MB=16`, `LARP_KEEP_USED_MAX=4096`):**
  `29.2–31.1 fps` (`32.1–34.2 ms`) at ~7.5k draws, `28.0 fps` (`35.7 ms`) at ~9.8k draws (+1.6 to
  +2.3 fps base over 1.1 in the same scenes); longest frame `39.7–43.0 ms`; free heap space dropped
  from `685 MB` to `368 MB` (`276 MB` outdoors) and shared memory from `0.7 GB` to `0.5 GB`.
  Note: `LARP_RT=off` (`#676`) triggers `DXGI_ERROR_DEVICE_HUNG` (`0x887A0006`) shortly after
  entering the world on RX 6650 XT — leave host ray tracing enabled on RDNA 2.
- **1.0 baseline (before the 1.1 and 1.2 ports):** 1% low 112 ms, 0.1% low 388 ms, longest frame
  434 ms (up to 6,519 ms before); free heap space 1.1 GB → 662 MB; FSR frame generation on async
  compute: 28.5–31 fps base vs 19.8–21.4 fps without it, in the open world.

---

## Quick start

0. Needs a CPU with AVX2 (x86-64-v3: Intel Haswell / AMD Zen or newer).
1. Download the release zip and extract it. It is a complete `Larp\` folder.
2. Run `configure.cmd` once and select your own unpacked game folder.
3. Laptops / CPUs with integrated graphics: Windows Settings → System → Display → Graphics →
   add `Larp\bin\larp.exe` → **High performance**.
4. Start `series-s.cmd` (recommended for 8 GB cards). The first start compiles all shaders
   (20–30 minutes); input is held until the counter reaches 100 %.
5. In F10: FSR upscaler, FSR frame generation 2×, "AMD Anti-Lag 2.0" on.

Settings this build starts with are in `bin\launch.ps1` (every `LARP_*` switch is described in
[docs/environment-variables.md](docs/environment-variables.md)).

## Building from source

Windows 10/11 x64, Rust (pinned in `rust-toolchain.toml`), Visual Studio 2022 C++ Build Tools and
the Windows 10/11 SDK (`dxc.exe`).

```powershell
cargo build --release -p larp
# copy target\release\larp.exe into Larp\bin\ and target\shader-replace\* recursively (including heap-2097152\) into Larp\bin\shader-replace\
```

## Upstream documentation

The upstream README (setup, troubleshooting, exit codes, controls) is kept in
[docs/upstream-README.md](docs/upstream-README.md) together with the rest of `docs/`.

## Credits & license

- **[VIctory](https://github.com/Marvisak/VIctory)** by Marvisak and contributors — the base of everything here.
- **[gamingwithhomie/larp](https://github.com/gamingwithhomie/larp)** and its contributors — the base of this fork.
- **[iceboerg00/larp-amd](https://github.com/iceboerg00/larp-amd)** — the RDNA 2 fixes this build started from.
- **[Darner](https://github.com/tyr0nsur/Darner)** and contributors, as credited upstream.
- **[XCL](https://github.com/ivall/xcl)** by ivall (`GPL-2.0-only`) — behavioural reference upstream; no code from it.
- Every author in the table above.

Licensed under **GPL-3.0-or-later**, as upstream. See [LICENSE](LICENSE). The third-party
libraries in release packages are under their own licenses, not the GPL; each package lists them
with their notices in `THIRD-PARTY-NOTICES.txt`: AMD FidelityFX (`bin\fsr`, MIT), Microsoft's
DirectX 12 Agility SDK runtime (`bin\D3D12\D3D12Core.dll`) and Visual C++ runtime, and SDL 3
(`bin\SDL3.dll`, zlib). Packages carry no NVIDIA DLSS files: their license does not allow
distribution with GPL software, and DLSS needs an NVIDIA card. On an NVIDIA card, use upstream.
