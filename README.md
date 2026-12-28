<div align="center">

<img src="src/Assets/Flick.svg" alt="Flick" width="96" height="96">

# Flick

**One gesture. Infinite possibilities.**

**English** · [Русский](README.ru.md)

A radial menu and a collection of quick tools for Windows 11.<br>
Capture a region, copy text, scan a QR code or translate what’s on screen.

[![Windows 11 x64](https://img.shields.io/badge/Windows-11%20x64-0078D4?style=flat-square&logo=windows&logoColor=white)](https://github.com/SheraInf/Flick/releases/latest)
[![Rust](https://img.shields.io/badge/Rust-native-B9A0FF?style=flat-square&logo=rust&logoColor=white)](rust/Cargo.toml)
[![Release](https://img.shields.io/github/v/release/SheraInf/Flick?style=flat-square&color=B9A0FF)](https://github.com/SheraInf/Flick/releases/latest)
[![Build](https://github.com/SheraInf/Flick/actions/workflows/windows.yml/badge.svg)](https://github.com/SheraInf/Flick/actions/workflows/windows.yml)

**[Download Flick](https://github.com/SheraInf/Flick/releases/latest) · [QR codes](#qr-codes) · [Documentation](RUST.md) · [Roadmap](ROADMAP.md)**

</div>

---

## What is Flick?

Flick helps you switch between apps less often. Instead of searching for a utility, hold <kbd>Alt</kbd> + <kbd>Space</kbd>, move your cursor toward a tool's sector, and release the keys.

![Hold Alt and Space to open the radial menu, move from Pin to Color, then release the keys to select the color picker.](docs/radial-menu-en.gif)

The radial menu opens at your cursor, adapts to your workflow, and can change its tools depending on the active application. To cancel, simply return to the center or press <kbd>Esc</kbd>.

![Flick in light mode with eight tools arranged around the center of the radial menu](docs/flick-en.png)

<details>
<summary>View dark mode with the Russian interface</summary>

![Flick in dark mode with Russian labels on the radial menu and sidebar](docs/flick-ru.png)

</details>

The screenshots use a custom shortcut. The default is <kbd>Alt</kbd> + <kbd>Space</kbd>.

## Features

| Tool | What it does |
| :--- | :--- |
| **Text / OCR** | Copies text from a screen region. Select a phrase in the result to copy or translate just that part. |
| **QR codes** | Reads QR codes from the screen or a clipboard image and turns text or a link into a code for your phone. |
| **Screenshot and Snip** | Copies a screen region or pins it above other windows. |
| **Color Picker and Palette** | Samples pixel colors and stores recent colors and palette collections. |
| **Freeze** | Freezes the screen so you can annotate, copy, and save the result. |
| **Shelf** | Temporarily holds files, images, and text for moving between applications. |
| **Smart Paste** | Converts keyboard layouts and letter case, formats JSON, and removes extra spaces and duplicates. |
| **Translation** | Translates screen text offline between English and Russian. Type text manually or copy a selection from either the original or the translation. |
| **Quick Actions** | Opens apps, folders, and websites; controls windows and media playback. |
| **Flows** | Combines tools into customizable sequences of actions. |

### Command search and favorites

Press **Ctrl+K** in the main Flick window or choose **Find a command** from the tray. To open search over other apps, drag **Search** onto a sector in **Radial menu**.

Search for a tool or one of your flows in English or Russian. Flick also checks the other keyboard layout. For example, `еуче` finds **Text**. To translate without a screen capture, look for **Translate text**.

Use **↑ ↓** to select a command and **Enter** to run it. Click the pin or press **Ctrl+P** to toggle a favorite. Favorites appear first when the search box is empty. **Esc** closes search. Flick saves favorites locally and keeps no search history.

### QR codes

Open **Tools → QR codes**. Scanning and creating codes both work offline.

- **Scan screen** — drag around the whole code, leaving a small margin. If Flick finds several codes, use **Back** and **Next** to review them.
- **Clipboard** — read a QR code from an image you’ve already copied.
- **Create QR** — paste a link or text, then point your phone’s camera at the preview. You can also copy the code as an image or save it as a PNG.

Flick shows the decoded text first. Web links open only when you click **Open in browser**. For quick access, assign **Scan QR** and **Create QR** to separate sectors in **Radial menu**.

### Make the menu your own

- Choose 3–8 sectors, drag and drop tools, and customize icons and colors.
- Use a nested More menu, custom hotkeys, and gestures with the secondary mouse side button (XButton2).
- Assign profiles to EXE names, with separate menus for a graphics editor and browser, for example.
- In **Appearance**, choose a dark, light, or system theme. **Acrylic** controls how much of the backdrop shows through the main window and floating panels. Set it to 0% for a solid background. **Opacity** adjusts the radial menu separately.
- Select **Try at cursor** on the home screen to preview the menu on your desktop. Press **Esc** to cancel.
- Use the interface in English or Russian.

### Flows: automation without scripting

Build sequences from ready-made action blocks and assign them a custom hotkey or radial menu sector.

| Example | Sequence |
| :--- | :--- |
| Extract text from an image | Capture region → OCR → Copy |
| Prepare an image | Capture region → Resize → WebP → Save |
| Process text quickly | Clipboard text → Remove duplicates → Copy |
| Start a workspace | Select profile → Launch app → Position window |

Flows validates data types throughout a sequence. Launching an EXE requires confirmation; arbitrary commands are not supported.

## Download and install

**System requirements:** Windows 11 x64 and a graphics driver with OpenGL support. The packaged app does not require Rust, .NET, or administrator rights for normal use.

| Edition | Download |
| :--- | :--- |
| MSI installer | [Flick-Rust-Setup-x64.msi](https://github.com/SheraInf/Flick/releases/latest/download/Flick-Rust-Setup-x64.msi) |
| Portable + Offline EN ↔ RU | [Flick-Rust-Portable-Offline-x64.zip](https://github.com/SheraInf/Flick/releases/latest/download/Flick-Rust-Portable-Offline-x64.zip) |
| Portable | [Flick-Rust-Portable-x64.zip](https://github.com/SheraInf/Flick/releases/latest/download/Flick-Rust-Portable-x64.zip) |
| Standalone executable | [Flick.exe](https://github.com/SheraInf/Flick/releases/latest/download/Flick.exe) |
| Offline translation EN ↔ RU | [Flick-Offline-EN-RU.zip](https://github.com/SheraInf/Flick/releases/latest/download/Flick-Offline-EN-RU.zip) |
| All versions and checksums | [GitHub Releases](https://github.com/SheraInf/Flick/releases) |

1. Install the MSI and open **Flick Rust** from the Start menu. For the portable edition, extract the ZIP to a writable folder and run `Flick.exe`.
2. Check the active hotkey on the home page. If the default conflicts with another application, Flick tries `Ctrl+Alt+Space`, then `Ctrl+Alt+Shift+Space`.
3. Customize the sectors and try opening the menu.
4. Close the window to keep Flick running in the system tray. To quit completely, right-click the tray icon and select **Quit Flick**.

> [!NOTE]
> Releases are not yet signed by the publisher. Download packages from this official repository and verify them against `SHA256-Rust.txt` in Releases when needed.

## Offline translation

Select **Download offline translation** on first launch or later in **Settings → Offline translation**. Flick downloads 241 MiB from GitHub, verifies SHA-256 and installs both models next to `Flick.exe`. Settings shows the status and lets you open the folder or copy its path. Once installed, translation works offline.

For a PC without internet access, download **Portable + Offline** in advance and extract the whole archive. If you already have Flick, you can extract the separate language pack alongside `Flick.exe`.

For the MSI edition, the path is:

```text
%LOCALAPPDATA%\Programs\Flick Rust\Offline
```

- Install the corresponding Windows OCR language components to recognize text on your screen.
- The on-device translation tab uses a local package with Python, CTranslate2, and SentencePiece.
- The service tab supports LibreTranslate and local Ollama. Before sending any text, Flick displays the destination address and asks for your consent.

## Uninstall

Quit Flick from the tray, run `Uninstall.exe` beside `Flick.exe` and confirm removal. Settings are kept. Removing unmodified language pack files requires a separate confirmation. If you only have the standalone EXE, download [Uninstall.exe](https://github.com/SheraInf/Flick/releases/latest/download/Uninstall.exe) into the same folder.

## Privacy and data storage

Flick does not persist clipboard content history, screenshots, OCR text, or service keys in its settings. Settings, profiles, palettes, and Flows are stored locally:

```text
%LOCALAPPDATA%\Flick\Rust\flick.db
```

On the first launch, compatible data from the previous version is imported from `%LOCALAPPDATA%\Flick\flick.db` without modifying the old database. The portable edition also uses the Windows user profile.

## Updates

Open Settings and select Check on GitHub. Automatic checks at startup and every six hours are disabled by default and can be enabled at any time.

Flick verifies the downloaded package's size and SHA-256 checksum against GitHub's metadata. Save temporary snips and Shelf contents before installing an update. For the portable edition, choose **Update and restart**. For MSI, launch the installer.

When updating from Portable 0.3.6 or later, Flick temporarily keeps the old executable beside the new one. After startup, the new version checks the old file's hash and removes that copy. If Windows cannot launch the replacement, Flick tries to restore the previous file. A backup may remain if startup stops before the window opens or another process keeps the file locked. Windows Installer handles removal for MSI upgrades. Your settings, Offline language pack and personal backups stay in place.

## Development

Flick is written in Rust. The radial menu, hotkeys, system tray, and integrations use Win32/WinRT. The interface uses egui/eframe with OpenGL, and local storage uses Windows SQLite.

```text
rust/src/           Main Rust source code
src/Assets/         Icons and assets
src/Extras/         Offline translator
build/              Build, tests, and MSI packaging
.github/workflows/  GitHub Actions
```

Building requires PowerShell 7, Rust GNU x64, LLVM MinGW, and WiX 4.

```powershell
git clone https://github.com/SheraInf/Flick.git
cd Flick
./build/rust.ps1 -Test -Package
```

See [RUST.md](RUST.md) for detailed commands and checks for OCR, translation models, and UI.

GitHub Actions tests and builds Windows packages when code, assets, or build scripts change in `main`. Successful builds of new code are published to Releases under version `v0.3.N`. The initial import, manual runs, and documentation-only changes do not create a new release.

### Found a bug?

Message the developer on Telegram [@sheradxd](https://t.me/sheradxd). Include your Flick version, what you did and what happened. The same link is available in Flick settings.

### Project status

Flick is in active development. Additional testing is planned for mixed DPI settings, multiple monitors, wake from sleep, and clean installations and updates. See the [roadmap](ROADMAP.md) for the current plan.

---

<div align="center">

Created by [SheraInf](https://github.com/SheraInf) · [Report an issue](https://github.com/SheraInf/Flick/issues) · [All releases](https://github.com/SheraInf/Flick/releases)

</div>
