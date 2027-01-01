# VEXEL — Cross-Platform Coding Assessment IDE

VEXEL is a native desktop coding practice and assessment IDE built with **Tauri 2**, **React**, **TypeScript**, **Tailwind CSS**, **Monaco Editor**, **Rust**, and **SQLite**. It runs natively on both **macOS** and **Windows** with zero remote backend and zero internet requirement during normal use.

---

## Features

- **JSON Question Pack Importer** with strict schema and syntax validation (reports exact JSON path locations). Never modifies the original JSON file.
- **Hidden Testcase Security**: Hidden testcases and expected outputs never leave the Rust backend and are never passed via CLI arguments, environment variables, or disk files visible to user code.
- **Isolated Java & Python Execution**: Per-execution temp directories, minimal environment, random UUID stdout sentinels, strict wall-clock timeouts (5s/testcase, 15s compile), RSS memory watchdog, full process tree termination, Python socket blocking, and macOS `sandbox-exec` kernel isolation when available.
- **Monaco Editor**: Local offline bundle, Java & Python modes, comprehensive VS Code-style snippet collections, stdlib API completions, real-time offline bracket/syntax diagnostics, document formatting, and debounced SQLite autosave per `(question, language)`.
- **Exact Scoring Engine**: Testcase points, question-level perfect bonuses, one-time negative penalties (including compile/runtime errors), persistent elapsed-time bonus awards, and separate manual point adjustments with history.
- **Protected Settings**: Authenticated with salted **Argon2id** password hashing stored in SQLite (initial default credentials: `Ritwik` / `Ritwik0`).
- **Runtime & Dependency Manager**: Automatically detects Java JRE, Java JDK (`javac`), and Python 3 on macOS & Windows, supports custom executable paths, and downloads official installers (Eclipse Temurin OpenJDK 21 LTS via Adoptium API with SHA-256 verification, and Python.org official installers) with explicit user consent before launching.
- **Centralized CSS Variable Design System**: Dark (default) and Light themes powered by `:root` and `[data-theme]` design tokens integrated into Tailwind CSS.

---

## Prerequisites

### Common
- **Node.js** 18+ (20+ recommended) & **npm**
- **Rust** (stable toolchain via [rustup.rs](https://rustup.rs/))

### macOS
- Xcode Command Line Tools:
  ```bash
  xcode-select --install
  ```

### Windows
- **Microsoft C++ Build Tools** (Desktop development with C++ workload)
- **WebView2 Runtime** (pre-installed on Windows 11 and modern Windows 10)

### Code Execution Runtimes (Optional at build time; detected at runtime)
- **Java JDK 11+** (recommended: Eclipse Temurin OpenJDK 21 LTS)
- **Python 3.8+** (recommended: Python 3.12+)

VEXEL can also guide users to install or update missing runtimes directly from inside the app.

---

## Development Setup

1. Install frontend dependencies:
   ```bash
   npm install
   ```

2. Generate platform app icons from the official VEXEL SVG logo:
   ```bash
   npx tauri icon src-tauri/icons/vexel-logo.svg
   ```

3. Run in development mode:
   ```bash
   npm run tauri dev
   ```

4. Import the included demo pack at `examples/sample-quiz.json` to test everything immediately.

---

## Running Verification & Tests

- TypeScript check & frontend build:
  ```bash
  npm run typecheck
  npm run build
  ```

- Rust backend unit & execution tests:
  ```bash
  cargo test --manifest-path src-tauri/Cargo.toml
  ```

---

## Building Distributable Packages

### macOS (`.app` and `.dmg`)
Run on macOS:
```bash
npm run tauri build
```
Outputs are created in:
- `src-tauri/target/release/bundle/macos/VEXEL.app`
- `src-tauri/target/release/bundle/dmg/VEXEL_1.0.0_<arch>.dmg`

### Windows (`.msi` and NSIS `.exe`)
Run on Windows:
```bash
npm run tauri build
```
Outputs are created in:
- `src-tauri/target/release/bundle/msi/VEXEL_1.0.0_x64_en-US.msi`
- `src-tauri/target/release/bundle/nsis/VEXEL_1.0.0_x64-setup.exe`

---

## Configuring Java & Python Runtimes

- **macOS (Homebrew)**:
  ```bash
  brew install openjdk@21 python@3.12
  ```
- **Windows**:
  - Install **Eclipse Temurin OpenJDK 21** (enable *Set JAVA_HOME* and *Add to PATH*).
  - Install **Python 3.12+** from python.org (check *Add python.exe to PATH*).
- **Custom Paths**: Open **Settings → Runtimes** to specify custom executable paths for `java`, `javac`, and `python3` / `python.exe`.

---

## Keyboard Shortcuts

| Shortcut | Action |
|---|---|
| `Ctrl/Cmd + S` | Save code immediately |
| `Ctrl/Cmd + Enter` | Run public examples |
| `Ctrl/Cmd + Shift + Enter` | Submit solution (hidden testcases) |
| `Ctrl/Cmd + /` | Toggle line comment |
| `Ctrl/Cmd + Z` / `Shift + Z` | Undo / Redo |
| `Ctrl/Cmd + F` / `H` | Find / Replace |
| `Ctrl/Cmd + A` / `D` | Select all / Select next occurrence |
| `Alt + Up` / `Down` | Move line up / down |
| `Ctrl/Cmd + Shift + K` | Delete line |
| `F11` | Toggle fullscreen (respects lock) |
| `Ctrl/Cmd + [` / `]` | Previous / Next question |
| `Ctrl/Cmd + Shift + P` | Open Command Palette |
| `Ctrl/Cmd + ,` | Open Protected Settings |

---

## Project Architecture

```text
src/
├── assets/vexel-logo.svg        # Official VEXEL SVG logo
├── styles/tokens.css            # Centralized CSS variables (dark & light)
├── components/
│   ├── Common/                  # VexelLogo, Modal, ConfirmDialog, CommandPalette, ImportScreen
│   ├── Navbar/                  # Top bar, live clock, timers, points, controls
│   ├── Sidebar/                 # Question navigation & status indicators
│   ├── QuestionPanel/           # Markdown + syntax highlighting, signature, examples
│   ├── Editor/                  # Local Monaco Editor, snippets, language services, autosave
│   ├── ResultsPanel/            # Run examples, submit summary, submission history
│   ├── DependencyManager/       # Runtime detection, official installer flow, custom paths
│   └── Settings/                # Argon2id-locked settings modal
├── services/api.ts              # Typed Tauri IPC service layer
├── types/index.ts               # Shared TypeScript interfaces
├── utils/                       # Templates & formatters
└── App.tsx

src-tauri/
├── icons/vexel-logo.svg         # Official VEXEL SVG logo source
├── capabilities/default.json    # Tauri 2 permissions
├── tauri.conf.json
└── src/
    ├── commands/mod.rs          # Tauri IPC commands & scoring logic
    ├── database/mod.rs          # SQLite persistence layer
    ├── dependencies/mod.rs      # Cross-platform detection & verified installer flow
    ├── execution/mod.rs         # Isolated Java & Python runner + JSON harnesses
    ├── security/mod.rs          # Salted Argon2id auth & session unlock
    ├── validation.rs            # Strict JSON schema validator
    ├── models.rs                # Shared DTOs & backend-only raw pack structs
    ├── error.rs                 # Unified AppError
    └── lib.rs / main.rs
```
