# foxhound

foxhound is a compatibility layer that runs Xbox Series (GDK) executables on Windows PCs. It is a fork of an
open-source layer (see *Credits*). It does not emulate the console's processor: an x64 executable runs on the PC's
processor, and the layer stands in for the console platform around it:

- **Loader**: maps the executable and its DLLs, binds their imports to the layer's own implementations, and runs the
  few instructions of the console's processor (Zen 2) that a PC's processor may lack.
- **Graphics**: implements the console's Direct3D 12 variant on the PC's Direct3D 12, and translates the console GPU's
  native shader code (RDNA 2 instructions) into DXIL. Console memory the GPU reads is mirrored into host resources.
  Optional: NVIDIA DLSS and frame generation through Streamline, AMD FSR through FidelityFX.
- **Memory and system**: the console's memory APIs (physical pages, mappings, placeholders), files and storage
  (including DirectStorage requests), threads and timing, users, saves, packages.
- **Audio and input**: the console's audio decoding and output, and its gamepad API on XInput, HID pads or keyboard
  and mouse.

Status: the layer has been developed and tested against one title so far, on NVIDIA RTX cards first. Much of the
platform is implemented only as far as that title uses it, and many defaults and workarounds were tuned for it.
Other executables are not expected to run without further work, and parts of the code still describe or patch
that title's behaviour (see *Where it stands*).

> **This repository contains no game files, code or assets**, and none are distributed with its releases. The layer
> runs only files you already have the right to use. foxhound is not affiliated with or endorsed by Microsoft/Xbox,
> NVIDIA, AMD or any game's developer or publisher. Official downloads come only from this repository's
> [Releases](https://github.com/readmet3xt-lab/foxhound/releases); bundles elsewhere that include game files are
> not ours. See [What is and is not here](#what-is-and-is-not-here) and [docs/asset-policy.md](docs/asset-policy.md).

## Quick start: the ready-made program

No tools and no build: about 10 minutes.

1. Download `foxhound-windows-x64.zip` from the [latest release](https://github.com/readmet3xt-lab/foxhound/releases)
   and unpack it anywhere. It holds `Foxhound.exe` (the launcher), `victory.exe` (the layer), a README and the
   licence. No game files and nothing of NVIDIA's are in it.
2. Start `Foxhound.exe`. Windows may warn about an unknown publisher (the programs are not signed): "More info",
   then "Run anyway". The release notes give each file's SHA-256, and you can build both programs yourself
   (below).
3. The first start asks once for **the folder of the program to run** (the folder with its `.exe`; the folder
   above it is found too) and puts a shortcut "Foxhound" on the desktop.
4. Choose your settings and press **Play**:

   | Setting | Choices |
   |---|---|
   | Resolution | 1080p class (Series S profile: lightest), 1440p (Series X profile, the tested one), 3440x1440 ultrawide (Series X profile, one display), 4K (Series X profile) |
   | DLSS | Off, DLAA, Quality, Balanced, Performance (NVIDIA; needs the Streamline folder, see *Set up*) |
   | Frame Generation | Off / On (RTX 40 or later, with DLSS) |
   | Display | Fullscreen (borderless; fits the picture with black bars when needed), borderless window, window with a title bar |
   | VRAM limit | Auto (what Windows reports for your card), 6 to 24 GB |
   | Texture loading | Auto, all detail loaded (12 GB or more), detail on demand (less VRAM, can blur) |
   | Dark areas | how much of the indirect-light estimate is used (ray tracing is off) |
   | Frame rate | 30 fps (the program's own), 40, 60 (see *What frame rate will I get?*) |
   | Process priority, Log, further switches | as named |
   | Layer build | Release, or Diagnostics if you built `victory-diag.exe` and put it beside the launcher: F2 then saves the frame being drawn for a bug hunt |

   The explicit **3440x1440 ultrawide** resolution keeps its wide output; other fullscreen resolutions keep their aspect ratio with black bars when the monitor differs.

   **DLSS and Frame Generation are greyed out** until the launcher knows where NVIDIA's Streamline SDK is.
   NVIDIA's licence does not let us ship it, so you download it once: `streamline-sdk-v2.14.16.zip` from
   <https://github.com/NVIDIA-RTX/Streamline/releases>, unpack it anywhere, then in the launcher window press the
   button in the **Streamline folder** row and choose the unpacked folder (or its `bin\x64`, which holds
   `sl.interposer.dll`). A folder named `streamline` beside `Foxhound.exe` is found without asking. No other
   DLL is needed.

5. Behind a loading screen the launcher translates the program's shaders (2 to 5 minutes, once per version of
   foxhound) and compiles the pipelines earlier runs asked for (seconds; minutes after an update of foxhound or
   of the graphics driver). Then the game starts.
6. While playing, **F1** opens the settings. Each one says whether it takes effect "at once" or "after restart";
   "Restart the game" and "Quit the game" are in the same menu.
   With "Statistics on screen" in the launcher (off by default), the top-left overlay shows native FPS and, when frame generation is running, output FPS with generated frames included.

**The very first run is slow, once.** A scene shown for the first time on your PC compiles its pipelines while
you play: for about a minute each the picture runs at a few frames a second and objects (faces too) are missing.
Every pipeline is written down; from the second start on the launcher compiles them all on the loading screen.
The list cannot be shipped: it is made from your own files.

### Build it yourself instead

You need about 30 minutes and 10 GB of free disk space.

1. **Install the tools** (once). In a PowerShell window:

   ```powershell
   winget install Git.Git
   winget install Rustlang.Rustup
   winget install Microsoft.VisualStudio.2022.BuildTools --override "--add Microsoft.VisualStudio.Workload.VCTools --includeRecommended --passive"
   ```

   Close the window and open a new one, so that `git` and `cargo` are found.

2. **Get foxhound and build the release folder** (10-15 minutes the first time):

   ```powershell
   git clone https://github.com/readmet3xt-lab/foxhound
   cd foxhound
   .\scripts\build-launcher.ps1 -Package
   ```

   If PowerShell answers that running scripts is disabled, allow your own scripts once with
   `Set-ExecutionPolicy -Scope CurrentUser RemoteSigned` and start again. The folder
   `target\foxhound-windows-x64` is what the release's .zip holds: start `Foxhound.exe` in it.

Without the launcher: `cargo build --release --locked -p victory`, then `scripts\play-foxhound.ps1 -Exe <the
program's folder or .exe>` (see *Run*).

## Where it stands

Tested on one PC: Windows 11, Ryzen 7 7800X3D, 32 GB RAM, **RTX 4070 SUPER 12 GB**, NVMe SSD; Series X profile,
2560x1440 output, DLSS Quality, no Frame Generation, every pipeline compiled before the run (a second start, not
a first). The program tested runs at a fixed 30 fps (33.3 ms a frame).

| | Measured (2026-11-28, one 26-minute run through the launcher) |
|---|---|
| Gameplay, 20 minutes | median 33.3 ms, mean 34.4 ms; 97 of 1,175 seconds at 40 ms or more, the worst 50 ms |
| Heavy scenes | median 33.4 ms, mean 36.4 ms; 47 of 256 seconds at 40 ms or more |
| First 40 s after the start | mean 36.8 ms |
| Memory | flat for 25 minutes: 27 GB committed (keep the page file on), 14 to 21 GB of RAM in use, 11.7 GB of VRAM on the 12 GB card |

Later releases were measured in shorter runs (6 to 10 minutes, and 80-second runs that log every frame's time);
their frame times matched these within the runs' scatter. A scene cut still costs single long frames (in one
80-second run, 150 of 2,487 frames over 50 ms after the first cut, the cut itself one frame of 3.3 s).

**It is not a stable 30 fps yet.** Where the frame rate falls, the card is idle a third of the time: one thread
of the layer (it prepares and submits every frame's work) is the limit, and in heavy frames most of its time
goes to copying the program's changed buffers (17 to 25 ms a frame at 8,000 draws). That is the work ahead; 60 fps
needs the same thread at half of what it costs in the lightest frames today (26 ms).

What is known to be wrong:

- **No ray tracing.** Ray tracing done in a program's own compute shaders is off by default (`VICTORY_BVH_BUILDER=1`
  turns it on: about 3 fps and a broken picture today). An estimate stands in for indirect light and for
  reflections on opaque surfaces and glass: interiors are lit, reflections are blurry, dark areas can be too dark
  (launcher: "Dark areas"). Reflections on water show the sky only.
- **First run:** each pipeline is compiled by the driver the first time it is drawn: for about a minute per new
  scene the picture runs at a few frames a second and objects are missing. Once per scene. After an update of
  foxhound or of the graphics driver, or from a new folder, the driver compiles them all again on the loading
  screen (16 minutes for 88,604 pipelines here; "Skip" starts without waiting).
- **Start:** the picture stands still for 1 to 2 s at the first 3D frame, and the first frames can be too dark.
- **Reported, not reproduced here:** all-white frames with only the HUD, objects that show or vanish for an
  instant, blocky faces, dark patches on water.
- **Video textures** shown in bright surroundings are far too dark; which input differs from the console is not
  found yet.
- **Left out:** two of the tested program's passes, by shader identifier (`VICTORY_LEAVE_OUT`): one smeared blocks
  of pixels, the other cost 5.6 ms of GPU a frame.
- **Frame rate:** see above. The launcher's 40 and 60 fps settings tell the program to run faster; the layer does
  not reach them. DLSS Frame Generation shows twice the frames the program renders.
- **Also reported:** soft surface textures, flicker at the draw distance, objects that load only when near (with
  under 3 GB of RAM free the layer throttles its texture prefetch: close other programs).
- Long play is tested less than the first hour. Frame-generation tools that work on the window from outside
  (Lossless Scaling) see uneven frame times.

Still open: dark patches on some surfaces; 8 GB cards run short of memory (issue #68); in dense frames the frame
rate drops into the mid 20s on the test PC.

### Recent changes

Each release's notes ([Releases](https://github.com/readmet3xt-lab/foxhound/releases)) give the details and
measurements. In short, since the first public build:

- **Shader translation:** four kinds of the console's float instructions (max, min, median of three and the
  "0 times anything is 0" multiply) are written as the card's own instructions where they give the console's
  results to the bit: 8 to 10 ms less GPU time in heavy lighting near the card's memory limit
  (`VICTORY_HOST_FLOAT=0` turns it off). 64-lane compute programs on 32-lane NVIDIA waves keep each wave together
  through loops, set up and bound their shared memory and keep shared-memory atomics in loops right
  (`VICTORY_LOOPS_WAVE`, `VICTORY_LDS_FIRST_INIT`, `VICTORY_LDS_BOUNDS`, `VICTORY_LDS_LOOP_ATOMICS`); transmission on
  wave32 cards (PR #16, by JokerAttack); bake draws translated at the program's call (`VICTORY_THIN_BAKE`, issue #17,
  edsuuu and MrEjecutor); a probe pass the light estimate needs runs (`VICTORY_ACTIVATE_RAYS`, issue #2), and its
  leftovers no longer tint the estimate (Ahyildiz, after Belobug).
- **Submission thread:** the next submission is prepared while one is sent (PR #80, by Grein); released objects go
  to a thread of their own (`VICTORY_BURY_ASIDE`); single-channel textures are uploaded again only when their bytes
  changed (`VICTORY_PLANE_SAME`); write faults and plane uploads no longer wait on Windows or the mapping lock
  (`VICTORY_FAULT_ASK`, `VICTORY_PLANE_PIN`); single stores into guarded memory are done beside the guard
  (`VICTORY_STORE_BESIDE`, `VICTORY_GUARD_HOT`); change checks run in one pass per resource (VIctory-NVIDIA 330d1c27);
  fewer locks and allocations, a 16 MiB block pool for textures in PC memory and AVX2 streaming copies (PR #36, by
  Dilim0n); speed work from [VIctory-NVIDIA](https://github.com/trustno1-coder/VIctory-NVIDIA) and its
  contributors (AVX2 compares, a lock-free check for pending card writes, narrower write-watch holds, fewer
  allocations per draw, pooled compare buffers, no pipeline-library save in a burst of new pipelines).
- **Video memory:** no new textures while the card is within 256 MB of its budget (`VICTORY_ROOM_REAL`, issues #27,
  #29); a texture the card has no room for is made in PC memory (`VICTORY_TEXTURES_IN_PC`, issues #5, #15, #19) and
  moved back once there is room (`VICTORY_TEXTURES_BACK`); the launcher's "Auto" loads every detail level; looks for
  textures to let go no longer slow down over a long session (issue #12).
- **Memory:** leftover bytes in unused fields of the views a program places in memory are cleared, which ended a
  leak of about 3 GB every 20 minutes; the driver's helper lists are pooled (about 190 alive instead of 1,100); the
  log names every resource or heap a program could not get (issue #9).
- **Pipelines:** static samplers are given to the driver in one fixed order in every process, so its shader cache
  finds the pipelines again on the next start (`VICTORY_SAMPLER_ORDER`); the launcher compiles every pipeline earlier
  runs used, with the run's own switches; the last whole picture stays while a new scene's pipelines compile
  (`VICTORY_FIRST_HOLD`); pipeline names hashed with fewer copies (PR #22, by Jineggegg); the shader cache's key
  includes the switches that change a translation (PR #25, by tv7).
- **DLSS:** DLSS and Frame Generation on the Series S profile, Multi Frame Generation 3x / 4x on RTX 50 cards
  (untested here), latency markers at the program's frame start and end; DLSS works when the NVIDIA app overrides its
  mode (issue #10); the card with the most memory of its own is used everywhere (`VICTORY_ADAPTER`, issue #14).
- **Audio:** the console audio DSP's mono 1024-frame convolutions are computed (port of Yve's work in
  VIctory-NVIDIA `eca45ac`; `VICTORY_DSP_CONVOLVE=0` turns it off, `VICTORY_DSP_GAIN` sets the level). Stereo and
  512-frame streams still give zeros.
- **System:** an async call's status is published before a waiter can miss it (PR #23, by Jineggegg); write faults
  no longer take the guards lock (`VICTORY_FAULT_UNLOCKED`, issue #8); a frame recorder capture is given up after
  `VICTORY_RECORD_LIMIT_S` (issue #18); a frame-time line in the log (median, p95, p99, longest, frames over 50 and
  100 ms each second; port of shawn's change).
- **Launcher:** scales with the display above 100 % (issue #38); DLSS Balanced and 30 fps by default; FSR 3 frame
  generation with FidelityFX SDK 2.3.0's DLLs (PR #77, by kc01-8); Sony pads over raw HID and Windows kept awake
  (PR #59); Windows 10 through a D3D12 runtime folder (PR #26), and a plain message where it is missing; Wine/Proton
  keeps pipelines between starts (PR #66); warnings for a page file too small or unable to grow (issue #9) and for
  RAM and page file under 52 GB; "Cache folder", "Recommended settings" and "Profile" (issue #11); a changed
  executable that ends early is named, with the unchanged copy beside it (issue #6); a folder is accepted where an
  `.exe` was expected.
- Ported from other forks (see *Credits*): BC7 textures with rotation bits decoded right, raw buffer views kept
  inside their buffers, descriptor slots given back to the right heap.

## Questions people asked

**Is ray tracing on or off?** Off. Ray tracing done in a program's own compute shaders cannot run fast enough in
this layer yet. An estimate stands in for indirect light and for reflections on opaque surfaces and glass;
reflections on water show the sky only.

**Is DLSS on?** With Streamline set up, DLSS Super Resolution (Balanced by default) takes the place of the
program's own FidelityFX upscaler: the layer answers that upscaler's call with DLSS, from the program's own motion
vectors and depth. The launcher has the other modes (Balanced and Performance take load off the card). Frame
Generation is off unless you turn it on.

**I built the shaders and it still stutters at every new scene.** Two causes, both handled by the launcher now.
(1) A translation is only found again by a run with the same switches; older instructions translated with other
switches than the launcher sets, so the run translated everything again while playing. (2) The GPU driver
compiles a pipeline the first time it is drawn; the launcher now compiles every pipeline earlier sessions used
before the start. A scene shown for the first time ever can still stutter once.

**It gets smoother after a few launches. Why?** That is (2) above: each session writes down the pipelines it
needed, and the next start compiles them ahead.

**Can it do 60 fps?** Not yet as rendered frames: the layer needs 26 ms a frame in the lightest frames. What
works today is DLSS Frame Generation (launcher: on), which shows 60 from 30 rendered, with NVIDIA Reflex on. The
launcher's 40 and 60 fps settings change what the program asks for; they help only where the layer is faster than
33 ms.

**Everything looks like slow motion.** A program that advances its world by a fixed step per frame and expects 30
frames a second runs slower than real time below 30 fps, sound aside.

**What frame rate will I get?** One CPU thread of the layer limits the frame rate most of the time, so a CPU with
fast cores and a large cache matters more than the GPU. Reports from the first public build (not measured by us):

| GPU | CPU | RAM | Reported |
|---|---|---|---|
| RTX 4070 Ti | Ryzen 7 9800X3D | 48 GB | "nice frames", playable |
| RTX 4070 SUPER | Ryzen 7 7800X3D | 32 GB | 30 fps (this is the PC it is tuned on) |
| RTX 4070 SUPER | Ryzen 7 5800X3D | 32 GB DDR4 | about 30 fps, frequent stutter |
| RTX 4070 SUPER | Core i5-12600KF | 32 GB DDR4 | 10-15 fps at first, 30 later |
| RTX 4090 | not given | 64 GB | below 30 half of the time, some stutter |
| RTX 3080 12 GB | Ryzen 7 5700X | 32 GB DDR4 | about 15 fps |
| RTX 2080 SUPER | Ryzen 5 2600 | not given | about 12 fps |
| RX 9060 XT 16 GB | Ryzen 5 7500F | 32 GB DDR5 | 10-25 fps |

**I have an AMD card.** It runs, but this fork's choices are made for NVIDIA cards. Try
[Belobug/VIctory-Belobug-AMD](https://github.com/Belobug/VIctory-Belobug-AMD), which is tuned on AMD cards.

**Are saves kept?** Yes. Saves are in `%LOCALAPPDATA%\victory\data` and are kept between builds.

**Is this safe to run?** The release's two programs are built from this source by `scripts\build-launcher.ps1
-Package`; the release notes give their SHA-256, and you can build them yourself and compare what they do. They
are not signed, so Windows SmartScreen warns once. Neither goes online. They read the program's files you point
them at and write caches, logs and saves under `%LOCALAPPDATA%\victory` and settings and logs under
`%LOCALAPPDATA%\foxhound`; the launcher also makes one desktop shortcut. Nothing else.

**"My antivirus flags Foxhound.exe."** The launcher of 0.2.0-pre.2 was flagged by 3 of 68 engines on
VirusTotal (Symantec ML.Attribute.HighConfidence, Bkav and SecureAge: machine-learning and generic verdicts). It
did things malware also does: it read F1 and F2 while another program was in front, forced its menu to the front,
changed another program's window, made the desktop shortcut through the Windows Script Host and ended processes
with `taskkill`. Since 0.2.0-pre.3 the layer's own window handles F1, F2 and its display mode, and the launcher does
none of those things. Neither program is signed (a code-signing certificate costs money every year). The release
lists the SHA-256 of every file, and the source builds both programs with one script, so you can compare.

**"Error: reading ...: Access is denied. (os error 5)".** `victory run` was given a folder where it wanted an
`.exe` (Windows answers a read of a folder that way). Since 2026-11-27 a folder is accepted and the executable in
it is used; the launcher asks for the folder only.

**I get 10 to 15 fps on a card like yours.** Three things to check. (1) The first run compiles pipelines while
you play (see *Quick start*): judge the second run. (2) The switch set matters: started with plain `victory run`
or another fork's script, most of what makes this fork fast is off. The launcher sets all of it. (3) Under 32 GB
of RAM or under 12 GB of VRAM the Series X profile swaps: choose "1080p class". If it is still slow, open an
issue with the newest file of `%LOCALAPPDATA%\foxhound\logs` (launcher: "Logs").

**Where do I get games for it?** Not here. No game files are in this repository, none are linked, and requests for
them are closed without an answer.

## What you need

- **Windows 11 or Windows 10** (x64), a CPU with AVX2, 32 GB of RAM or more, an SSD. Windows 10's own Direct3D 12
  lacks the Shader Model 6.6 descriptor heaps that every translated shader uses. There `victory.exe` loads
  Microsoft's newer runtime (the D3D12 Agility SDK) from a `D3D12` folder beside it: `scripts\get-d3d12.ps1 -Dir
  <the folder of victory.exe>` fetches it from nuget.org and keeps it only when Microsoft signed it
  (`build-launcher.ps1 -Package` puts `agility\D3D12` into the release folder). On Windows 10 without it the
  launcher offers to fetch it before the first start; without the folder the program says so and stops. Tested on
  Windows 10 22H2.
- **RAM and page file together at least 52 GB**, or a page file whose size Windows manages (the default). While
  the game runs the test PC commits about 48 GB in all; past Windows' limit the program stops ("Failed to
  allocate ..."). The launcher warns before Play when the page file is off or too small, and says how to fix it.
- An NVIDIA GeForce RTX GPU with a recent driver for DLSS (RTX 40 or later for Frame Generation, with
  hardware-accelerated GPU scheduling on). Any Direct3D 12 GPU with shader model 6.6 and mesh shaders runs the
  layer without DLSS.
- **The program's files** (its folder), from a copy you may run. The layer's image patches (1440p output,
  FidelityFX path, frame rate) were written for the one build it was tested with: they check every byte they
  change against a hash and leave any other executable alone.
- [Rust](https://rustup.rs) (the toolchain is pinned in `rust-toolchain.toml`; rustup fetches it), and the
  **Visual Studio Build Tools** with "Desktop development with C++" (MSVC and a Windows SDK).
- For DLSS: NVIDIA's **Streamline SDK** (below). You download it yourself; nothing of NVIDIA's is in this
  repository.

## Build

```powershell
git clone https://github.com/readmet3xt-lab/foxhound
cd foxhound
cargo build --release --locked -p victory
```

The diagnostics build (frame timelines, captures, GPU timing) is optional:
`cargo build --locked --profile diag -p victory --features diagnostics`.

## Set up

1. **Point it at the program.** Copy `victory.example.toml` to `victory.toml` (git-ignored) and set `game_dir`
   to the program's folder. Keep your files **outside** this repository; the tools refuse otherwise.

   ```toml
   [paths]
   game_dir = 'D:\Games\MyCopy'
   ```

2. **DLSS (optional, recommended on RTX).** Download the Streamline SDK release from
   <https://github.com/NVIDIA-RTX/Streamline/releases> (tested: `streamline-sdk-v2.14.16.zip`; it comes under
   NVIDIA's RTX SDK license, which you accept yourself), unpack it **outside** the repository, and point foxhound
   at its `bin\x64` folder:

   ```powershell
   [Environment]::SetEnvironmentVariable('VICTORY_STREAMLINE_DIR', 'D:\sdk\streamline-sdk-v2.14.16\bin\x64', 'User')
   ```

   Check it without a program: `target\release\victory.exe upscaler-check --device` (and `--present` for Frame
   Generation). Details: [docs/dlss.md](docs/dlss.md). Without Streamline the launcher runs without DLSS.

3. **Nothing else.** The launcher translates the shaders and compiles the pipelines before each start
   (`-PrepareOnly` does only that; `-NoPrepare` skips it).

## Run

`Foxhound.exe` (see *Quick start*) is the way meant for playing. `Foxhound.exe --play` starts at once with the
saved settings; `--game <folder>` sets the game folder and `--streamline <folder>` the Streamline SDK's folder
(both can also be typed or pasted in the launcher's folder dialogs). The script below does the same from PowerShell, for
development:

```powershell
.\scripts\play-foxhound.ps1 -Exe 'D:\Games\MyCopy'
```

| Option | What |
|---|---|
| *(none)* | Series X profile, 2560x1440, DLSS Balanced (if Streamline is set up), all fixes on |
| `-Dlss off` / `dlaa` / `balanced` / `performance` | the program's own upscaling, or another DLSS mode |
| `-FrameGen` | DLSS Frame Generation (about +1.4 GB of VRAM) |
| `-SeriesS` | the Series S profile: 1280x720 inside, faster, softer |
| `-Res 1080to1440` / `4k` | scene at 1080p upscaled by the program / the stock 3840x2160 output |
| `-Build diag` | the diagnostics build |
| `-More @{VICTORY_X='1'}` | add or override any switch |
| `-PrepareOnly` / `-NoPrepare` | only translate shaders and compile pipelines / start without doing so |

Full screen: start the game, then run `.\scripts\fullscreen.ps1` in another window (borderless, the size of the
monitor the game is on).

Logs go to `%LOCALAPPDATA%\victory\logs`, saves to `%LOCALAPPDATA%\victory\data`. Close the game window to quit.

### Shaders and pipelines

Before the game window opens the launcher runs `victory.exe shaders` (the program's shaders translated, once per
build of foxhound and per set of switches: 2-4 minutes) and `victory.exe warm` (every pipeline that earlier sessions
asked for, compiled by the GPU driver: seconds, or minutes after a new build or driver). It runs both with the
switches of the run itself; translations made with other switches are not found by the run. Runs write down every
pipeline the program makes (`VICTORY_PIPELINE_BOOK=1`), so a scene stutters at most the first time it is ever seen.

The NVIDIA driver keeps its compiled pipelines **per program path**: a build run from another folder starts cold.

## Switches worth knowing

Every `VICTORY_...` switch is described in a comment where the code reads it. The launcher's full set is in
`scripts/play-foxhound.ps1`; these are the ones foxhound added or changed:

| Switch | Launcher | What |
|---|---|---|
| `VICTORY_DLSS`, `VICTORY_DLSS_MODE` | `quality` | DLSS Super Resolution through the program's FidelityFX dispatch |
| `VICTORY_FRAMEGEN` | off (`-FrameGen`) | DLSS Frame Generation, with the picture before the HUD tagged |
| `VICTORY_NATIVE_1440P` | on | Series X renders and outputs 2560x1440 (image patched) |
| `VICTORY_NATIVE_ULTRAWIDE` | off (launcher: Resolution 3440) | Series X renders and outputs 3440x1440 (image patched; same 1440p-tall profile, wider) |
| `VICTORY_SOFT_VIEWS` | `copies` | the program's tiled-heap page mappings kept without Windows views: no freezes at scene cuts |
| `VICTORY_WC_NO_BACK`, `_MIN_KB` | `1`, `1024` | shader writes into big write-combined copies are not copied back |
| `VICTORY_CARD_WORDS_KEPT` | `1` | copies whose shader writes stay on the card get only the dwords the program changed, so those writes are not overwritten (`0`: whole pages; `2`: copies of 128 MiB and more too) |
| `VICTORY_AMBIENT`, `VICTORY_AMBIENT_SPECULAR` | `0.8`, `1` | estimates of indirect light and of reflections (no ray tracing) |
| `VICTORY_EARLY_DEPTH` | on | pixel programs keep the console's early depth test |
| `VICTORY_LOOPS_WAVE` | `1` (in the code) | compute programs that depend on the GPU's waves keep each wave together through their loops (`2`: every compute program, `0`: off); without it some tiled work is dropped on NVIDIA |
| `VICTORY_LDS_FIRST_INIT` | on (in the code) | a thread group's first thread always sets up its shared memory (`0`: only if its lane runs, as the console); without it some tiles come out dark at their edges |
| `VICTORY_DSTORAGE_PRIORITY`, `VICTORY_DSTORAGE_WORKERS` | `-1`, all processors (in the code) | the threads that unpack streamed assets run below normal priority, so the frame's threads get the processors first (`0`: normal, as before) |
| `VICTORY_PLACED_READS` | off | experimental: a fill of constants that reads what a buffer copy earlier in the same submission wrote is done on the card out of that copy's source, instead of waiting about 30 ms for the card. Faster in tests, but it caused picture faults in some runs; a guard for the cause found is in, not tested enough to be on |
| `VICTORY_BUFFERS_AHEAD` | 4096 (in the code) | buffers of 64 KiB made by a background thread before the program asks for thousands of them in one frame (`0`: each made when asked for) |
| `VICTORY_VRAM_BUDGET_MB` | launcher: "VRAM limit" | the most video memory the layer plans with (not given: what Windows reports, less frame generation's share while it is on) |
| `VICTORY_FRAMEGEN_RESERVE_MB` | a sixteenth of the budget, 256 to 512 (in the code) | video memory left free while frame generation is on and no VRAM limit is given, against DLSS answering "out of VRAM" after some 20 to 30 minutes (#106, #169, #202); `0`: none |
| `VICTORY_DLSS_SHED` | on (in the code) | when DLSS answers "out of VRAM" for 30 upscalings in a row, the budget of video memory is taken 512 MB lower (2048 MB at most), so textures leave the card and DLSS works again; `0`: the failures are only logged |
| `VICTORY_MEMORY_MAP` | off | `1`: once a minute the log says what the process has committed by kind (the program's own memory, memory shared with the card, the layer's and the driver's allocations), for reports of high memory use; the walk can cost one long frame each time |
| `VICTORY_PANEL` | launcher: "Statistics on screen" | `1`: a box of numbers in the upper left corner (frame rate, longest frame, draws, memory); F3 hides and shows it (#170) |
| `VICTORY_LDS_BOUNDS` | on (in the code) | compute programs' reads outside their shared memory give 0 and writes are dropped, as on the console (`0`: as before) |
| `VICTORY_RAW_VIEW_CLAMP` | on (in the code) | raw buffer views stay inside their buffer (from fxceless/victory-fork) |
| `VICTORY_LDS_LOOP_ATOMICS` | on (in the code) | shared-memory atomics in loops do not wait for the whole thread group (`0`: they do, as before); without it a sort can lose entries |
| `VICTORY_ACTIVATE_RAYS` | on (in the code) | a pass that marks which screen probes trace runs (`0`: left out, as before: coloured casts) |
| `VICTORY_SAMPLER_ORDER` | on (in the code) | static samplers are given to the driver in one fixed order in every process (list in the cache folder), so its shader cache finds the program's pipelines again (`0`: in the order each run makes them, as before) |
| `VICTORY_ADAPTER` | not set | the graphics card to run on, by a part of its name (not given: the card with the most memory of its own; the launcher shows the same one) |
| `VICTORY_TEXSPK_PASS_MS` | launcher: `8` | a frame's runs of the pass over textures picked by index take at most this many ms together; the rest waits a frame (`0`: each run 16 ms on its own). By Dastano (PR #13) |
| `VICTORY_PASSES_HOT` | launcher: `1` | the helper threads are woken at each submission's start (µs they wait awake; `0`: off). By Dastano (PR #13) |
| `VICTORY_PRELUDE_POOL` | on (in the code) | the small lists that run before a list's work come from a shared pool while that work runs (`0`: each list keeps its own: about 1,100 alive instead of about 190) |
| `VICTORY_WIDE_THREADS` | three eighths of the logical processors, 2 to 8 | the threads that copy the program's changed buffers for a submission (it was a quarter, 2 to 6) |
| `VICTORY_HELPER_PRIORITY` | `1` | the layer's threads that a frame waits for run above normal priority (`0`: normal) |
| `VICTORY_JOURNAL_SHORT` | off | `1`: the checks of copies known to copy nothing take the write watch's journal one copy at a time, not for a batch of 32 (helpers) or 256 (the submitting thread); a batch held it while a writer waited and every other reader waited behind that writer |
| `VICTORY_SPARE_MOST_MB` | 128 | the most spare scratch chunks kept while no list holds them when the PC's memory is limited (16 to 4096); under the default the list threads made new write-back chunks again |
| `VICTORY_PRIORITY_TIERS` | not set | `<submit>,<helpers>,<many>` (each -2 to 2): the submitting thread, the threads that work for it or that a frame waits for, and those whose work is ahead of the frame (list translators, some landing threads) run at those priorities; takes the place of `VICTORY_HELPER_PRIORITY` where given. `2,1,0` on an 8 GB laptop |
| `VICTORY_PRELUDE_UPLOADS`, `VICTORY_SHOW_NEW_LATER`, `VICTORY_TABLED_REREAD` | on | texture upload order and slot changes (flicker, device losses) |
| `VICTORY_SYNC_IN_PLACE`, `VICTORY_SPANS_QUICK`, `VICTORY_HEAP_SYNC_AT_SUBMIT` | on | cheaper descriptor-heap bookkeeping |
| `VICTORY_PORT_CONSTANTS` | off | the program's constants heap read in place: less CPU, but on a 12 GB card the GPU then waits (slower overall; measured again 2026-11-28: constant fills 4,693 to 68 a frame, the submitting thread 31.5 to 27.5 ms, the frame 34.3 to 37.2 ms) |
| `VICTORY_BURY_ASIDE` | on (in the code) | objects the layer let go are released by a thread of their own, not by the thread that tells the program the card is done (`0`: as before) |
| `VICTORY_PLANE_SAME` | on (in the code) | single-channel one-level textures are uploaded again only when their bytes changed (`0`: by every list, every frame) |
| `VICTORY_FAULT_ASK` | off | `1`: a write fault on a block another thread is opening asks Windows whether it is writable, as before (slow in heavy scenes) |
| `VICTORY_PLANE_PIN` | off | `1`: uploads of CPU-written planes always take the runtime's mapping lock, as before |
| `VICTORY_STORE_BESIDE`, `VICTORY_GUARD_HOT` | launcher: `1`, `50` | the program's single stores into guarded memory are done beside the guard; a block written again and again is left open for that many ms |
| `VICTORY_TEXTURES_BACK` | on (in the code) | textures made in the PC's memory are made in the card's again once it has room (`0`: they stay) |
| `VICTORY_ALLOCATOR` | mimalloc (in the code) | the allocator of the layer's own code (`system`: the Windows heap, as before); the program's and the driver's memory are not touched |
| `VICTORY_ROOM_REAL` | on (in the code) | no room for new textures while the card's memory in use is within 256 MB of its budget, whatever lies free inside texture blocks (`0`: as before) |
| `VICTORY_DSP_CONVOLVE`, `VICTORY_DSP_GAIN` | on, `2` | the audio DSP's mono convolutions (in-world speakers, reverb); `0` turns them off, the gain sets their level |
| `VICTORY_SPLIT_SUBMIT` | off | `N`: a submission goes to the card as one call per N runs instead of one call; against device losses near a full card on AMD RDNA2 (PR #30, by Ingenioeren, after Belobug) |
| `VICTORY_RESIDENCY_LIMITED` | RAM test | `1`: the memory budgets of a PC with 32 GB or less, whatever the RAM (`0`: never); against device losses as the world streams in on AMD RDNA2 (PR #31, by Ingenioeren, after Belobug) |
| `VICTORY_FSR_RESET` | off | `1`: the program's own FidelityFX upscaling runs with its history reset every frame, against trails behind moving people on that path (PR #32, by Ingenioeren) |
| `VICTORY_HID_PADS` | launcher: "PlayStation pads" | `0`: gamepads from XInput only; on, DualShock 4, DualSense and DualSense Edge are also read over raw HID (USB and Bluetooth) in the slots XInput leaves free (PR #59, by hatefulpineapple) |
| `VICTORY_KEEP_AWAKE` | on | `0`: Windows may sleep while the game runs (a gamepad does not reset its idle timer) |
| `VICTORY_HDR_INFO`, `VICTORY_HDR_ENABLED` | off | tests only: fill the program's HDR display information, or answer that HDR is on (the picture is still SDR) |
| `VICTORY_ASK_HOLD_ALL` | off | `1`: a write-watch asking holds all memory, as before |
| `VICTORY_SCRATCH_WB` | on (in the code) | the lists' scratch memory is write-back memory the card reads (`0`: write-combined, as before) |
| `VICTORY_EXACT_POOL_MB` | 256-320 | buffers for card compares kept for reuse (`0`: none) |
| `VICTORY_LIBRARY_SAVE_BUSY_S` | `180` | how often the pipeline library may be saved while new pipelines keep coming (20: as before) |
| `VICTORY_SETTINGS_DUMP`, `VICTORY_SETTINGS_SET` | not set | diagnostics: the program's graphics settings written to a file when they change; single fields of them set (hex `offset:value`) |
| `VICTORY_WC_BAR`, `VICTORY_COPY_BESIDE` | off | measured 2026-11-28 and left off: the first flickers and breaks faces, the second makes textures load late |
| `VICTORY_FRAME_INTERVAL_MS` | off | experimental: the title's own 30 fps setting patched to a higher rate |
| `VICTORY_BVH_BUILDER` | off | the title's ray tracing (slow, broken) |
| `VICTORY_INT_NATIVE` | on | integer bit-field extracts and min/max/med3 are translated to native DXIL operations; `=0` keeps the compare-and-select forms (a translation change: shaders are translated again) |
| `VICTORY_COPY_WALK_ONCE` | on | a submission walks its lists' copy steps once and looks through held ranges before the published bits; `=0` walks and looks as before |
| `VICTORY_TEXTURE_ONE_QUERY` | on | a texture's refresh asks the write watch and the guards in one query; `=0` asks each with a list of its own, as before |
| `VICTORY_BY_ADDRESS_ALIVE` | on | the card's limit for copies found by address counts the bytes alive; `=0` counts every copy ever placed, as before |
| `VICTORY_HEAP_VIEW_ADDRESSES` | on | programs that pick a buffer from the view heap by a computed index are given the views' addresses (16 MiB of upload memory per view heap; trace programs among them only while the structure builder is on); `=0` no table, those programs refused, as before (a translation change) |
| `VICTORY_FRAME_INTERVAL_MS` | off | experimental: the program's own 30 fps setting patched to a higher rate |
| `VICTORY_BVH_BUILDER` | off | the program's ray tracing (slow, broken) |

## How it works, and the findings

- [docs/architecture.md](docs/architecture.md): the layer's parts.
- [docs/findings.md](docs/findings.md): measurements behind the choices.
- [docs/dlss.md](docs/dlss.md): DLSS and Frame Generation.
- [docs/fork-ray-tracing.md](docs/fork-ray-tracing.md): ray tracing in compute shaders, and the light estimate.
- [docs/replay.md](docs/replay.md): recording a frame and replaying it.
- [docs/asset-policy.md](docs/asset-policy.md): what may and may not be in this repository.

## Contributing

Issues and pull requests are welcome. Never attach or commit anything from the game: files, shader dumps or
extracted data. Describe faults technically. `cargo xtask policy` (also the pre-commit hook in `.githooks/`)
checks the asset policy.

## Credits

A tree of other people's work with more on top. This repository starts from one commit; the history of the work
before it is in the projects named here, whose authors wrote most of this code.

- **[VIctory](https://github.com/Marvisak/VIctory)** by Marvisak and its contributors: the loader, the runtime
  services, the Direct3D 12 back end and the shader recompiler.
- **[fxceless/victory-fork](https://github.com/fxceless/victory-fork)** and the people whose pull requests it carries.
- **[avatarmanz/VIctory-7900XTX](https://github.com/avatarmanz/VIctory-7900XTX)**: the submission line, write
  guards, relay and much of the speed work this fork starts from.
- **[codec-d/cool_fox](https://github.com/codec-d/cool_fox)**: the base this fork was taken from.
- **[DexNom/VIctory](https://github.com/DexNom/VIctory)**: native 1440p output, the FidelityFX path on Series X,
  ray tracing fixes.
- **[Belobug/VIctory-Belobug-AMD](https://github.com/Belobug/VIctory-Belobug-AMD)**: the light estimate, renderer
  ports (constants heap in place, heap records), texture upload order, the frame rate switch; ported commits name
  their source.
- Fixes taken as source patches, each read line by line: the BC7 rotation fix (fxceless), violet probe leftovers
  dropped from the light estimate (Ahyildiz, after Belobug), raw buffer views kept inside their buffer
  (lichenlang89, by way of CuteBooty/victory-8gb), dynamic descriptor slots given back only to their own heap
  (fxceless/victory-fork#1324), statistics kept out of release builds (LucaruluDev).
- **[trustno1-coder/VIctory-NVIDIA](https://github.com/trustno1-coder/VIctory-NVIDIA)** and the authors of the
  commits ported from it in v0.8, named in each commit: Yve (audio DSP convolution), qlfu, Ethan Anderson,
  Wiktorxd-1, 0xkn0wh3r3, harrisotiropoulos-jpg, mint17, BE29ZZ (with ToolxMaster, Miquella135, adrianmjim and
  Robotniq), Capt-Speed, henriazz10 and shawn.
- **[FQY55kai/ZJOU-VICTORY](https://github.com/FQY55kai/ZJOU-VICTORY)**, **[myokex/victory-amd](https://github.com/myokex/victory-amd)**
  (with Spexivus, joroyt and tightfall), Joshua Odom, **Geckomacabre** and **cxy0072019-sketch**.
- **[XCL](https://github.com/ivall/xcl)** (GPL-2.0-only) was read as a reference; its instruction decoder and
  console-instruction emulation were replaced on 2026-12-02 by code of our own.
- **[Microsoft silicon-rans](https://github.com/microsoft/silicon-rans)** (MIT): the rANS probability models of the
  BCPack decoder (see [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)).
- NVIDIA Streamline, DLSS and Reflex are NVIDIA's; they are loaded at run time from a folder you supply.
- Much of this fork's code was written with [Claude Code](https://claude.com/claude-code).

## Mods

Every `.dll` in `%LOCALAPPDATA%\victory\mods` is loaded, in name order, just before the program starts (PR #37, by
openragee). Each is named in the log, loaded or not. A mod runs inside the game's process with full access: only
put DLLs there that you trust, and say so when you report a crash.

## What is and is not here

- **No part of any game is in this repository or its releases**: no files, code, shaders, textures, audio,
  screenshots or footage, and no links to any of them. The places the image patches change are checked against
  the length and BLAKE3 hash of the stock bytes, not against copies of them; shader identifiers in the code are
  hashes and short names the layer looks for in the program's files at run time.
- foxhound is a compatibility layer: it reads the files you point it at, translates their graphics commands and
  shaders on your PC while they run, and keeps the translations in a cache folder on your PC. Nothing it makes
  from them is uploaded or shared; neither program goes online.
- It is meant only for software that you own and may run. It contains no game files, keys or
  decryption, and no tools or instructions to obtain, decrypt or extract a copy. Requests for game files, or posts
  that link to them, are deleted.
- **Official downloads come only from this repository's
  [Releases](https://github.com/readmet3xt-lab/foxhound/releases).** Repacks or bundles distributed elsewhere,
  especially ones that include game files, are not made, checked or endorsed by this project.
- foxhound is not affiliated with or endorsed by Microsoft/Xbox, NVIDIA, AMD or any game's developer or publisher.
  Names and trademarks belong to their owners.
- It is provided as is, without warranty of any kind (see [LICENSE](LICENSE)). Nothing here is legal advice.

## License

GPL-3.0-or-later, as VIctory. See [LICENSE](LICENSE); the one file that is not covered is named in
[docs/asset-policy.md](docs/asset-policy.md).
