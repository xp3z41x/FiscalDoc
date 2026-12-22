# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

FiscalDoc is a Windows desktop viewer and printer for Brazilian electronic fiscal documents (NF-e, NFC-e, CT-e, MDF-e and their events). It opens an XML file, lays out the official auxiliary document (DANFE, DACTE, DAMDFE) and prints it. It uses no network and saves nothing, settings included. README, interface text and test messages are in Portuguese; code identifiers are in English.

## Commands

Requires Windows 10 1607+ and Rust with the MSVC toolchain.

```powershell
cargo build --release
cargo test
cargo test --test danfe                                  # one file in tests/
cargo test --test danfe prints_the_essential_content     # one integration test
cargo test --lib scroll::                                # unit tests of one module
cargo clippy --all-targets                               # kept at zero warnings
cargo fmt
cargo run -- tests\samples\nfe-homologacao.xml           # open a file; add --cpu before it to force CPU drawing
cargo run --example snapshot -- target\paginas tests\samples\nfe-homologacao.xml   # one PNG per page, no window
iscc installer\fiscaldoc.iss                             # dist\FiscalDoc-Setup.exe; needs Inno Setup 7.1 or later (ISCC.exe is often not on PATH) and a release build
```

`snapshot` is the quickest way to see a layout change. It does not show the window's own interface.

## Architecture

There are two halves, joined by `canvas::Document`.

**XML to pages** (no window needed; this is what `tests/` covers):

- `documents::open` decodes the file, identifies the document from its elements and `ide/mod`, and calls that type's `render`. `OpenError` holds every message shown for a rejected file.
- There is no intermediate data model. Layouts read the tree directly through `xml::Element`, where a missing path yields an empty element or `""`, never an error.
- `Canvas` collects `Item`s (bars, text, barcodes, QR codes) positioned **in millimetres**. `Flow` sits on top of it and handles sections, fields, tables and page breaks. Headers are drawn in `Flow::finish`, once the page count is known. `finish_roll` is the variant for receipt paper.
- `transport.rs` holds what DACTE and DAMDFE share. `Source` in `documents/mod.rs` holds document, info and protocol, and decides the "sem valor fiscal" notices.
- `Item::Text` keeps the DirectWrite layout that was measured, and that same object is drawn on screen and on paper. Do not measure text one way and draw it another.

**Pages to screen or paper:**

- `render::Renderer` draws the items for both. `Snap::Pixels` aligns lines to screen pixels; `Snap::Exact` keeps true sizes for print. Barcode dimensions are regulated, so check both paths when changing it.
- `window::App::open` reads the file on a worker thread; after 300 ms without an answer the window says it is waiting, and `WM_FILE_READ` delivers the result.
- `print` shows the dialog, builds the print ticket and sends vector pages through Direct2D's print control, always on the CPU device. `run` waits for unfinished jobs after the window closes.
- `chrome` (where controls go), `scroll` (zoom, page positions, scrollbars) and `motion` (springs) are pure calculations with unit tests. `window::App` holds state and handles messages, and `graphics::Stage` does the drawing.
- Each paint advances the springs and requests another only while something is moving, so the app is idle at rest. The scene (background and pages) is cached and redrawn only when scroll, scale or entrance change; the interface is drawn over it every frame.

## Constraints

**Fiscal layouts** follow official documents: MOC 7.0 Anexo II and NT 2026.010 (DANFE), Manual DANFE NFC-e e QR Code 6.1, NT 2026.003 (DANFE Simplificado Tipo 2, drawn by `nfce.rs`), MOC CT-e 4.00 Anexo II and NT CT-e 2026.004 (DACTE), MOC MDF-e 3.00b (DAMDFE), NT Conjunta 2025.001 (11.5 cm minimum barcode, alphanumeric CNPJ). Check the current official version before changing a layout. Events, CT-e Simplificado, and IBS/CBS on DACTE and DAMDFE have no official layout.

**Rendering**

- The window presents through an `IDCompositionSurface`. Do not use a DXGI swap chain, not even a composition one: the NVIDIA App then classifies FiscalDoc as a game.
- GPU and CPU (WARP) must both work and look the same. `App` moves to CPU at once if the GPU device cannot be created, and after two drawing failures within 10 seconds. Avoid per-frame full-window effects; they are what makes CPU mode slow.
- The surface can be handed out at an offset, so interface drawing runs under a translation and a clip.
- The app looks the same whatever the Windows visual settings: no system backdrops, title bar, theme colours or default text rendering parameters.
- Elements are sharp: no drop shadows or visible grain, 1 px outlines, icons and shapes on whole pixels. The only blur is what shows through the glass panels.

**Code and samples**

- Code carries no comments; names and structure explain it.
- Files in `tests/samples` contain only fictitious data. Never add a real document, certificate or signature. The `recusar-*` files must be refused.
- The C runtime is linked statically (`.cargo/config.toml`), so the installer ships only the executable and the licence texts. `installer/THIRD-PARTY.txt` lists the linked libraries; update it when dependencies change.
