# ferrite-ime

Rust-powered Chinese input method for Windows.

[中文](README.md) · English

## Project status

The project is preparing for MVP development. The first milestone is a Windows-only, offline-first Simplified Chinese full-pinyin input loop built from a reusable Rust core and a Windows TSF adapter.

## Goals

Ferrite IM is designed for daily personal use, with priority given to:

- Low-latency local text input
- A clear and controllable privacy boundary
- Local dictionary lookup and user frequency learning
- A clear Rust structure that can be maintained over time

## MVP scope

- Platform: Windows
- System integration: Text Services Framework (TSF)
- Input scheme: Simplified Chinese full pinyin
- Default behavior: `Shift` switches Chinese and English modes, `Esc` clears the composition, `Backspace` deletes input, number keys select candidates, Space or Enter commits the highlighted candidate, arrow keys move the highlight across pages, and punctuation keys commit full-width punctuation in Chinese mode
- Dictionary: an open-source base dictionary with a clear license that permits redistribution
- Data: frequency, learning results, and configuration are stored locally by default
- Network: core input, candidate generation, and learning work fully offline by default

The MVP does not include Linux, macOS, or mobile adapters; online candidates; accounts or cloud synchronization; large language model candidates; Traditional Chinese; or Wubi input.

## Design direction

```text
ferrite-core       Pure Rust engine: state machine, pinyin parsing, dictionary, ranking, learning
ferrite-tsf        Windows TSF adapter: keyboard events, candidate UI, text submission
ferrite-config     Configuration and data-directory conventions
ferrite-installer  Windows installation, registration, and removal flow
```

The Rust core will remain as platform-independent as practical. The Windows TSF layer will handle system events, text-service lifecycle, candidate-window interaction, and text submission. Linux and macOS can be added later through new adapters.

## Documentation

- [Documentation index](docs/README.md)
- [MVP requirements and acceptance criteria](REQUIREMENTS.md)
- [中文 README](README.md)

## Development status

The repository has completed project initialization, MVP requirements discovery, a minimal Rust skeleton for `ferrite-core` with TSV persistence for `LearningStore`, local configuration and data-directory conventions in `ferrite-config`, and the `ferrite-tsf-windows` key boundary, lifecycle façade, `ITfEditSession`-based edit session, plus the `com`-feature TSF entry points (`ITfTextInputProcessor` / `ITfThreadMgrEventSink`), `IClassFactory`, `DllGetClassObject` / `DllCanUnloadNow` exports, TSF profile registration module, and the `ferrite-ime-register` CLI (with a `check` preflight for administrator privileges, DLL existence, PE/DLL flags, and architecture match; profile registration failures roll back the COM class and print elevation/rollback hints, with `scripts/register.ps1` / `scripts/unregister.ps1` providing one-step elevated registration/unregistration); `ferrite-tsf-host` loads `config.conf` from `data_dir()` at creation (applying `candidate_count`, `theme`, and `shortcuts`) and wires `learning.tsv` into the engine, persisting it after each candidate selection; the candidate window now has a platform-neutral layout/hit-test/theme model plus a native Windows GDI non-activating window wired into the edit session, positioned from `ITfRange::GetTextExt` or the cursor position, with `PageUp` / `PageDown` paging, digit and mouse-click selection, and light/dark theme resolution from the `theme` config. A real-host end-to-end check now runs on GitHub Actions (`windows-latest`): after registering and enabling the TSF profile, a foreground EDIT-control host loads `ferrite_tsf_windows.dll`, `ITfTextInputProcessor::Activate` and the key sink take effect, and the run verifies `nihao`+Space (with the candidate window visible before commit), `nihao`+Down+Space, `nihao`+digit `2`, `nihao`+Enter, `nihao`+`.`, standalone `.`, `Shift`-toggled English `ab` then back to Chinese, `nihaoo`+`Backspace`+Space, `nihao`+`Esc` (composition cleared and candidate window hidden), `PageDown`/`PageUp` paging, mouse-click selection of the second candidate, candidate-window hiding on focus loss, and raw key passthrough with the DLL not loaded after unregistration; `tsf-e2e.yml` asserts `HOST_DLL_LOADED`, `HOST_CANDIDATE_WINDOW_VISIBLE=True`, `HOST_TEXT=你好`, `HOST_TEXT_CLICK=你号` and the other `HOST_*` outputs, plus `StartComposition ok` in the debug log. When the CI image lacks the zh-CN language, it temporarily registers and activates an en-US test profile (`RegisterProfile` + `ActivateLanguageProfile` + `ActivateProfile`) and unregisters/cleans up afterwards. No installable release is available yet, and candidate-window screen cursor positioning and physical mouse-device clicking still need manual acceptance on a real desktop; elevated registration/unregistration scripts and `unregister` have been verified locally, while dictionary sources, installer, DLL signing, and release flow will continue in later implementation stages.

## License

The project license has not been selected yet. The source, license, and redistribution terms of the base dictionary will be documented before the dictionary is added.
