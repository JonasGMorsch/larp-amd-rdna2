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
| [gamingwithhomie/larp#595](https://github.com/gamingwithhomie/larp/pull/595) | brunofgmag | Empty texture heaps stay mapped |
| [gamingwithhomie/larp#597](https://github.com/gamingwithhomie/larp/issues/597) (issue) | murraydylan77-commits | `v_interp_p2_f16` fix (blocky smoke/fire/blood) |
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
All of the above together, not isolated per change: 1% low 112 ms, 0.1% low 388 ms, longest frame
434 ms (up to 6,519 ms before); free heap space 1.1 GB → 662 MB; FSR frame generation on async
compute: 28.5–31 fps base vs 19.8–21.4 fps without it, in the open world.

---

## Quick start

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
# copy target\release\larp.exe and target\shader-replace\* into Larp\bin\ and Larp\bin\shader-replace\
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
