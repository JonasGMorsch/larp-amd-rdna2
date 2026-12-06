larp - RDNA 2 build (GPL-3.0-or-later)
======================================

COMPLETE PACKAGE - everything needed is in this folder.

This package contains NO game files. You need your own copy of the game
(the folder containing game_scarlett_master.exe).

Built for AMD Radeon RX 6000 (RDNA 2) with 8 GB of VRAM. Tested on an
RX 6650 XT, Series S profile, 1080p FSR Quality + FSR frame generation 2x.
Other cards: best effort.

Needs a CPU with AVX2 (x86-64-v3: Intel Haswell / AMD Zen or newer).

HOW TO RUN (Windows)
--------------------
1. Extract this ZIP anywhere. You get a "Larp" folder.
2. Run  configure.cmd  once and point it at your game folder
   (the one with game_scarlett_master.exe). It writes game-dir.txt.
3. Laptops / integrated graphics: Windows Settings > System > Display >
   Graphics > add Larp\bin\larp.exe > High performance.
4. Run  series-s.cmd  (recommended for 8 GB cards) or  series-x.cmd.
5. The first start compiles all shaders (20-30 minutes). Input is held
   until the counter reaches 100%. cache\ is created here.
6. In F10: FSR upscaler, FSR frame generation 2x, "AMD Anti-Lag 2.0" on.

KEYS
----
F9 performance panel, F10 settings, F7 first-person view.
Alt+Shift+L: AMD Anti-Lag 2 monitor.

SETTINGS
--------
options.ini        frame-rate cap and streaming budget
bin\launch.ps1     the LARP_* switches this build starts with

UPDATING
--------
Extract the new ZIP into a NEW folder, then copy over from the old one:
data\  cache\  game-dir.txt  (and controls.ini / options.ini if you changed them).
If the release notes say "shader recompile: yes", skip cache\.

BUG REPORTS
-----------
Run  bin\larp.exe zip-logs  (it strips your Windows user name) and attach
the ZIP from logs\ to an issue in the source repository.

SOURCE AND CREDITS
------------------
The complete source of bin\larp.exe, and the credits for every change this
build carries, are in the repository named in SOURCE.txt.
The AMD FidelityFX files in bin\fsr, Microsoft's D3D12Core.dll in
bin\D3D12 and Visual C++ runtime DLLs, and bin\SDL3.dll (SDL 3, used for
DualSense / DualShock 4) are under their own licenses, not the GPL: see
THIRD-PARTY-NOTICES.txt. NVIDIA DLSS is not included (AMD build).
