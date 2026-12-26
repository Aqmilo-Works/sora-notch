<div align="center">

<img src="icons/icon.png" width="88" alt="Sora Notch icon">

# Sora Notch

A friendly notch for Windows and macOS: weather, music, files and more.

<a href="https://github.com/Aqmilo-Works/sora-notch/releases/download/v1.2.2/SoraNotch-1.2.2-x64.msi"><img src="docs/download/windows.png" alt="Download for Windows (.msi)" height="44"></a>
<a href="https://apps.microsoft.com/detail/9p58p6lvwkvl?mode=direct"><img src="https://get.microsoft.com/images/en-us%20dark.svg" alt="Download from the Microsoft Store" height="44"></a>
<a href="https://github.com/Aqmilo-Works/sora-notch/releases/download/v1.2.2/SoraNotch-1.0.0-macOS.dmg"><img src="docs/download/macos.png" alt="Download for macOS (.dmg)" height="44"></a>

<sub>Windows 10/11 · macOS 12+ · [Portable .exe and source](https://github.com/Aqmilo-Works/sora-notch/releases/latest) · [soranotch.com](https://soranotch.com)</sub>

<img src="docs/screens/home.jpg" alt="Sora Notch open on Home: weather, calendar and focus timer" width="100%">

</div>

## Features

[Home](#home) · [Music](#music) · [Tray](#tray) · [Send](#send) · [Board](#board) · [AI Agent](#ai-agent) · [Teleprompter](#teleprompter) · [Chat](#chat-beta) · [Meeting](#meeting-beta)

A small black notch with a face sits at the top of your screen. Click it to open the panel. No account, no ads, no tracking.

### Home

Pick your widgets: weather, week calendar, to-dos, alarms, focus timer, now playing, markets, system monitor, screen time, water and prayer times.

<img src="docs/screens/home-edit.jpg" alt="Choosing Home widgets" width="100%">

### Music

Now playing from Spotify, browsers or any media app, with controls and synced lyrics. Japanese, Korean and Chinese lyrics can switch to romanization.

<img src="docs/screens/music.jpg" alt="Music with synced lyrics" width="100%">

<table>
<tr>
<td width="50%"><img src="docs/screens/lyrics-korean.jpg" alt="Korean lyrics" width="100%"></td>
<td width="50%"><img src="docs/screens/lyrics-romanized.jpg" alt="Romanized lyrics" width="100%"></td>
</tr>
</table>

### Tray

Drag files onto the notch to keep them close, then drag them out when you need them. Right-click to convert images, video, audio and documents.

<table>
<tr>
<td width="50%"><img src="docs/screens/tray.jpg" alt="Files kept in the Tray" width="100%"></td>
<td width="50%"><img src="docs/screens/convert.jpg" alt="Converting a file" width="100%"></td>
</tr>
</table>

### Send

Send to your phone over Wi-Fi with LocalSend or Quick Share, or to an iPhone or Mac through a QR code, with no app needed. Incoming files ask first. **Sora Contact** (off by default) sends from one Sora to another over the internet, encrypted.

<table>
<tr>
<td width="50%"><img src="docs/screens/send.jpg" alt="Send" width="100%"></td>
<td width="50%"><img src="docs/screens/quick-share.jpg" alt="Nearby devices" width="100%"></td>
</tr>
</table>

### Board

Everything you copy, as a row of cards. Keep, search, preview links, read the text in a picture or share an item.

<img src="docs/screens/board.jpg" alt="Board" width="100%">

### AI Agent

See what Claude Code, Codex, Gemini CLI and Antigravity are doing, approve their actions from the notch and watch your plan usage.

<img src="docs/screens/agents.jpg" alt="AI Agent" width="100%">

### Teleprompter

Your script right under the camera, with cues and import from Word or PDF. Hidden from screen sharing and recording. Windows only.

<img src="docs/screens/teleprompter.jpg" alt="Teleprompter" width="100%">

### Chat (beta)

Notifications from WhatsApp, Discord and other chat apps appear in the notch, with WhatsApp replies. Windows only.

<img src="docs/screens/chat.jpg" alt="Chat with a quick reply" width="100%">

### Meeting (beta)

Record a call, then get a transcript and summary on your PC, or with a cloud service and your own key if you allow it. Recordings are encrypted. Windows only.

<img src="docs/screens/meeting.jpg" alt="Meeting recorder" width="100%">

## Install

| File | For |
|-|-|
| `SoraNotch-<version>-x64.msi` | Windows installer (recommended, no administrator rights). |
| `SoraNotch-<version>-portable.exe` | Windows without installation. |
| `SoraNotch-<version>-macOS.dmg` | macOS 12 or later. First open: System Settings > Privacy & Security > Open Anyway. |

Also on the [Microsoft Store](https://apps.microsoft.com/detail/9p58p6lvwkvl?mode=direct). The files are not code-signed, so SmartScreen or Gatekeeper may ask you to confirm. Windows needs the WebView2 Runtime (included in Windows 11). The Mac app may lag behind the Windows version.

Press `Ctrl + Alt + Space` (`Cmd + Shift + Space` on a Mac) to show or hide Sora.

## More

<details>
<summary><b>Privacy</b></summary>

Sora has no analytics and no account system; the only Sora-run servers are static pages (send.soranotch.com, update.soranotch.com) that hold no user data. It goes online for these features, and only when you use them. The Microsoft Store edition has no auto-update rows.

| Feature | Service | What is sent |
|-|-|-|
| Weather | [Open-Meteo](https://open-meteo.com) | The coordinates of the city you chose. |
| Place names | OpenStreetMap Nominatim, BigDataCloud | Your coordinates, or the place you search for. |
| Approximate location (only if Windows location is unavailable) | ipwho.is, ipapi.co | Nothing but the request: they see your IP address. |
| Markets | Yahoo Finance | The symbols you added. |
| Lyrics | [LRCLIB](https://lrclib.net), Lyrics.ovh, NetEase Cloud Music, QQ Music | Title, artist and album of the song that is playing. |
| Link previews | The linked website | A plain request for a link you copied. |
| Send | Your own devices on your local network | The files you choose, directly from PC to phone. The iPhone/Mac QR page is static (send.soranotch.com, with Cloudflare DNS); it only learns a random name and your local address. |
| Sora Contact (off by default) | The public relay and discovery servers of [iroh](https://www.iroh.computer) | This computer's public key and network addresses, to help two Sora computers find each other. Files go directly between them and are never sent to these servers. |
| Meeting recorder | GitHub, Hugging Face | Downloads of the transcript and summary models you choose to install. |
| Cloud summaries (off by default) | The AI service you pick | The transcript of one meeting, only when you click Summarize. |
| WhatsApp (Windows, only if you link it) | WhatsApp | Your messages, as the official app sends them. An unofficial connection. |
| Claude usage (AI Agent on) | api.anthropic.com | A request with your own Claude Code login. |
| Updates, chat helpers (not the Store edition) | update.soranotch.com, GitHub | A plain request for a newer version, then the download from this repository's release. |

Files are never uploaded. Read the full [Privacy Policy](PRIVACY.md).

</details>

<details>
<summary><b>Build from source</b></summary>

You need:

- Rust (stable, MSVC toolchain)
- Visual Studio C++ Build Tools and the Windows 10/11 SDK
- Microsoft WebView2 Runtime

Then run in PowerShell:

```powershell
./build.ps1
```

The app is written to `target/release/sora.exe`. The interface, fonts, city data and converter tools are bundled, so Node.js is not needed for a normal build. `build.ps1` remaps source paths so that your user name does not end up inside the program. If a `modules` folder with the WhatsApp helper is present it is packed into `Sora.exe`; without it chat is simply unavailable.

#### Tests

```powershell
cargo test --release --locked
npm test
```

`npm run test:ui` runs the interface tests. They need Playwright installed.

#### Installer (.msi)

```powershell
./installer/build-msi.ps1 -Build
```

`installer/build-msi.ps1` builds `dist/SoraNotch-<version>-x64.msi` with [WiX 3.14](https://github.com/wixtoolset/wix3/releases) (unzip `wix314-binaries.zip` next to the repository as `wix3in`, or pass `-Wix <folder>`; .NET is not needed). The installer has a Welcome, Destination folder and Finish wizard (`installer/Sora.wxs`). It refuses to package an executable that contains the builder's user name. Publish a release `v<version>` with the `.msi`, `SoraNotch-<version>-portable.exe` (the same Sora.exe as in the installer) and the macOS `.dmg`. The update information (version, SHA-256 and size of each file) is signed and published separately at update.soranotch.com; the release holds no signature files. Point the download buttons at the top of this page to the new version's files (images in `docs/download`, made by `docs/download/render.cjs`).

#### Microsoft Store package

`cargo build --release --locked --features store` builds the Store edition; `msix/build-msix.ps1` packages it.

| Path | Contents |
|-|-|
| `src/` | Rust backend: windows, notch shape, media, tray, conversion, LocalSend and Quick Share senders. |
| `ui/` | HTML, CSS and JavaScript for the notch, panel and Settings. |
| `data/` | Offline city catalogue (GeoNames) and the bundled FFmpeg and ImageMagick converters. |
| `romanization/` | Source of the bundled lyric romanization script. |
| `tools/` | Scripts to rebuild the converter bundles and the macOS artwork. |
| `whatsapp/` | Source of the WhatsApp helper (Go). |
| `installer/` | The .msi builder. |
| `msix/` | The Microsoft Store package builder. |
| `docs/` | Images for this page. |
| `tests/` | Logic and interface tests. |

</details>

<details>
<summary><b>Credits</b></summary>

- Fonts: Poppins and Noto Sans JP/KR/SC (SIL Open Font License), Inter. See `ui/fonts/` and `ui/Inter-LICENSE.txt`.
- City data: [GeoNames](https://www.geonames.org) (CC BY 4.0). See `data/GeoNames-LICENSE.txt`.
- Converters: [FFmpeg](https://ffmpeg.org) (GPLv3 build by gyan.dev) and [ImageMagick](https://imagemagick.org), unchanged. Licenses and source links are inside each bundle in `data/converter/`.
- Romanization: Kuroshiro, Kuromoji, es-hangul and pinyin-pro. See `ui/vendor/licenses/`.
- Player, browser and chat app icons: [Simple Icons](https://simpleicons.org) (CC0), plus the apps' own icons for Meeting and music players. Trademarks belong to their owners. See `ui/logos/`.
- Sora Contact: [iroh](https://github.com/n0-computer/iroh) (Apache-2.0 or MIT) for the peer-to-peer connection.
- Meeting: [whisper.cpp](https://github.com/ggml-org/whisper.cpp) and the Whisper models (MIT), Silero VAD (MIT), [llama.cpp](https://github.com/ggml-org/llama.cpp) (MIT) with the Qwen3-ASR and Qwen3.5 models (Apache-2.0), [sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx) (Apache-2.0) with pyannote segmentation (MIT) and 3D-Speaker (Apache-2.0). They are downloaded on request; the Vulkan build of ggml for Whisper inside Sora is built from the same MIT source.
- Chat: [whatsmeow](https://github.com/tulir/whatsmeow) (MPL-2.0), as a separate helper program packed into Sora. It includes libsignal (GPL-3.0); its source is in `whatsapp/` and all license texts are in `NOTICES.md`.
- Weather data by [Open-Meteo](https://open-meteo.com). Lyrics by [LRCLIB](https://lrclib.net) and other lyric providers.

Sora is not affiliated with Microsoft, Google, Spotify, WhatsApp, Anthropic, OpenAI or any music, lyrics or chat service. WhatsApp support uses an unofficial connection, and WhatsApp may limit accounts that use one. Quick Share support is an independent, interoperable implementation and may stop working if Google changes the protocol.

</details>

## License

[GPL-3.0](LICENSE). The name "Sora Notch" and the mascot are not covered by this license. Questions: open an issue or email aqmilooooo@gmail.com.

© 2026 Aqmilo Works
