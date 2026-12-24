# GBurn

**Free laser design and control for Mac, Windows and Linux.** Draw or import a design, set cut and engrave settings per layer, preview the job, then frame and burn on your laser: GRBL, Marlin and other G-code diode lasers, Ruida CO2 lasers, K40 lasers, the xTool S1, and EZCAD2 fibre and UV galvo lasers.

[![Latest release](https://img.shields.io/github/v/release/gworkshopapps/gburn?label=download&color=1a73e8)](https://github.com/gworkshopapps/gburn/releases/latest)
[![Downloads](https://img.shields.io/github/downloads/gworkshopapps/gburn/total?color=1a73e8)](https://github.com/gworkshopapps/gburn/releases)
[![Web app](https://img.shields.io/badge/try%20it-gburn.app-f39c12)](https://gburn.app/app/)

[**Download**](https://github.com/gworkshopapps/gburn/releases/latest) · [Use it online](https://gburn.app/app/) · [Website](https://gburn.app) · [Docs](https://gburn.app/docs/) · [Support](https://gworkshop.app/support/) · [Donate](https://gburn.app/donate/)

![GBurn](docs/screenshot.png)

## What it does

- **Design:** rectangles, ellipses, polygons and stars, lines and curves, text in any installed font (on a path, bent letters, single-line fonts), QR codes, Data Matrix and barcodes, a box maker, a shapes library and your own art library.
- **Edit:** nodes, booleans, offset, weld, trim, round corners, bridges, living hinges, warp and deform, arrays (grid, circular, along a path, virtual), align and distribute, nesting, pages.
- **Layers:** line, fill, fill + line, offset fill and image modes, with speed, power, passes, interval, angle, kerf, tabs, perforation, lead-ins, overscan, ramps and sub-layers. Material library and material, focus and interval tests.
- **Pictures:** dithering (Floyd–Steinberg, Jarvis, Stucki, Atkinson, halftone, newsprint, 3D slices and more), brightness / contrast / gamma, trace to vectors (outline or centerline), depth maps from STL / 3MF.
- **Preview:** the whole job in time order with a speed control, travel moves, time per layer, and how it will look on wood, acrylic, slate, leather or metal.
- **Lasers:** GRBL over USB or the network (also Smoothieware, Marlin, RepRapFirmware, Snapmaker, fan-pin lasers and the xTool S1 over USB; the xTool F1 and M1 on older firmware), G-code files for Klipper, Ruida over the network or USB, K40s with the stock M2 / M3 Nano board over USB, EZCAD2 (BJJCZ LMC) fibre and UV galvos over USB with lens correction. Jog, frame, start, pause and stop; rotary; print and cut; camera overlay; variable text and serial numbers.
- **Files:** opens SVG, DXF, PDF, AI, EPS, HPGL, LightBurn projects (.lbrn2 / .lbrn), G-code, Gerber and Excellon drill files, STL / 3MF (as depth maps) and pictures; exports G-code, Ruida .rd, K40 .egv, SVG, DXF, PDF and LightBurn projects. Saves `.gburn`.

## Download

Get the file for your computer from the [latest release](../../releases/latest). On Windows, run the installer or unpack the zip; on Linux, install the .deb or unpack the .tar.gz.

| Your computer | File |
|---|---|
| macOS (Apple silicon and Intel) | `GBurn-0.4.48-macOS.dmg` |
| Windows 10 / 11 (64-bit), installer | `GBurn-0.4.48-Windows-setup.exe` |
| Windows 10 / 11 (64-bit), portable | `GBurn-0.4.48-Windows-x64.zip` |
| Linux x86_64, Debian / Ubuntu / Mint | `GBurn-0.4.48-Linux-x86_64.deb` |
| Linux x86_64, other systems | `GBurn-0.4.48-Linux-x86_64.tar.gz` |
| Linux ARM64 (Raspberry Pi 4/5, ARM laptops), Debian / Ubuntu / Mint | `GBurn-0.4.48-Linux-aarch64.deb` |
| Linux ARM64 (Raspberry Pi 4/5, ARM laptops), other systems | `GBurn-0.4.48-Linux-aarch64.tar.gz` |
| GBurn Link for Mac (see below) | `GBurn-Link-0.4.48-macOS.zip` |

`SHA256SUMS.txt` in the release lists a checksum for every file: `shasum -a 256 -c SHA256SUMS.txt`.

### First start

- **macOS:** open the .dmg, drag GBurn to Applications. It is signed and notarized by Apple, so it opens like any other app.
- **Windows:** run the installer, or unzip the zip and run `gburn.exe`. Both are signed by Fill in the Blank, LLC. Windows may still show a SmartScreen warning for a while: **More info → Run anyway**.
- **Linux, .deb:** open the file, or run `sudo apt install ./GBurn-0.4.48-Linux-x86_64.deb` in its folder (use the `aarch64` file on ARM64). GBurn is then in your applications menu; `sudo apt remove gburn` takes it out.
- **Linux, .tar.gz:** `tar xzf` the file, then run `./gburn` (or `./install.sh` to add it to your applications menu).

No account is needed on the desktop: designs are `.gburn` files on your computer. Signing in (free, the same G Workshop account as GCarve and GSketch) adds designs saved online.

### Your first job on a machine

Click **Frame** first: the head traces the job's outline with the beam off (or at the low frame power you set). Then run a small test at low power on scrap before a real job. Never leave a running laser.

### GBurn Link

A browser can't reach a Ruida laser on your network. GBurn Link is a small helper you run on the computer next to the laser; the online version at gburn.app talks to it. The Windows and Linux downloads include it (`gburn-link`); Mac users download `GBurn-Link-0.4.48-macOS.zip`. The desktop app doesn't need it.

### Fibre galvo lasers (EZCAD2)

The galvo uses the computer's USB directly. On Windows it needs the WinUSB driver (Zadig), which means EZCAD2 can't use the same PC at the same time; macOS needs nothing; Linux needs a udev rule. Use your machine's lens correction (.cor) file from the maker in Machine Settings.

## System requirements

- **macOS:** Apple silicon, or Intel with macOS 10.15 or newer.
- **Windows:** 10 or 11, 64-bit. No admin rights needed.
- **Linux:** x86-64 or ARM64, glibc 2.30 or newer (Debian 11, Ubuntu 20.04 and later).
- **All:** OpenGL 2.0 graphics.

## FAQ

**Is it really free?** Yes. The desktop apps are free with every tool. The online version needs a free account (3 cloud designs).

**Is it LightBurn?** No. GBurn is an independent app that works the way LightBurn users expect, and opens LightBurn projects. LightBurn Software has nothing to do with it.

**Does it work offline?** Yes.

## Help and feedback

- Questions, bugs and requests: [gworkshop.app/support](https://gworkshop.app/support/), or Help › Report a Bug in the app.
- Please attach the `.gburn` file that went wrong and say what you clicked.

## Licence

GBurn is free to use. The program and its files are © Fill in the Blank, all rights reserved; see [LICENSE](LICENSE), the [Terms](https://gworkshop.app/terms/) and [Privacy](https://gworkshop.app/privacy/) pages. This repository holds the downloads, release notes and the source of the installed apps (it builds beside [fillinthe/gcarve](https://github.com/fillinthe/gcarve)).

LightBurn is a trademark of LightBurn Software, LLC. GBurn is not affiliated with or endorsed by LightBurn Software.
