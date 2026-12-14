# Building DeckManager

On Windows x64, install the stable Rust MSVC toolchain, Windows SDK, Visual Studio C++ Build Tools and WebView2. Build the app from the repository root with `cargo build --release --locked --bin deckmanager`. Start `target/release/deckmanager.exe`. The app uses Rust, Tao and Wry. CSS and JavaScript are embedded at compile time. No Node development server is needed.

## Components

The source build uses the studio artwork when optional ArtCraft icons are absent. The media player and password tools do not require a separate engine. Optional tools use an `engines` folder next to the executable. Settings → Tools can retrieve matching components when the corresponding signed installer is available on the official server. Unpublished versions may not have downloadable components yet.

For development with locally sourced engines, place 7z.exe and 7z.dll under engines/runtime, FFmpeg and FFprobe under engines/runtime, qpdf under engines/qpdf, ClamAV and its database under engines/clamav, and Upscayl under engines/bin and engines/models. See src/modules.rs for the expected file names. Follow the specific terms for any binaries you redistribute.

## Installer development

Use Python 3.11 or later and NSIS 3 with Unicode support. To generate an unsigned test package, prepare the engines tree at the repository root and run these commands from PowerShell.

```powershell
cargo build --release --locked --bin premiere-engine
curl.exe -fL https://github.com/HandBrake/HandBrake/releases/download/1.11.2/HandBrakeCLI-1.11.2-win-x86_64.zip -o target/handbrake-test.zip
curl.exe -fL https://github.com/HandBrake/HandBrake/releases/download/1.11.2/HandBrake-1.11.2-source.tar.bz2 -o target/HandBrake-1.11.2-source.tar.bz2
python release-tools/modules.py
cargo build --release --locked
Copy-Item target/release/deckmanager.exe DeckManager.exe
New-Item -ItemType Directory -Force public
makensis.exe /INPUTCHARSET UTF8 /DVERSION=1.4.23 release-tools/setup.nsi
python release-tools/package.py DeckManager-1.4.23-Setup.exe
```

This developer package cannot be deployed as a signed automatic update. The included publisher.pub is a public verification key. No private signing credentials are required to compile. Forks should set their own update origin and public key before distributing signed releases. The desktop feed is set by DECKMANAGER_FEED at build time. The component origin is defined in src/modules.rs.

## Testing

Run `cargo test --release --locked --bin deckmanager media::tests::ranges` for the local streaming test. Integration tests require the corresponding optional engines or local fixtures. The ignored HandBrake test expects the packaged installer at public/DeckManager-1.4.23-Setup.exe and an absolute DM_TEST_MEDIA file path. Do not use personal files in test reports.
