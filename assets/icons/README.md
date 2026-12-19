# RookieView application icons

This directory holds the processed production icon assets for RookieView.

## Provenance & Licensing

- **Source artwork**: user-supplied Gemini-generated image, `<icon-source-image>.jpg` (2048×2048 JPEG, 2026-12-19).
- The source is kept outside the repository; the vector-free, processed master and exports are committed here.
- The artwork uses RookieView's accepted cool gradient palette (cyan → blue → violet → magenta) on a deep navy rounded tile, with the eye inside the R bowl.
- **Trademark / relicensing boundary**: The processed icon assets serve as RookieView's brand identity and are **not** granted under the `Apache-2.0` code license (see [`TRADEMARK.md`](../../TRADEMARK.md) and `Apache-2.0` §6). Forks and derivative distributions should replace them with their own distinct icon and branding. AI-generated source imagery is disclosed here for transparency; copyright eligibility of raw AI-generated outputs may vary by jurisdiction.

## Processing

`scripts/release/build-icon-assets.py` (Pillow) performs:

1. crops the rounded tile at source pixels `(273,273)-(1775,1775)` (1502×1502);
2. masks the corners with a rounded-square alpha mask (source outer corner radius ≈ 368 px), removing the outer background;
3. centers the tile at 92 % of each canvas (4 % transparent margin per side) using Lanczos resampling;
4. applies a mild unsharp mask to the ≤48 px rasters;
5. exports 16–512 PNGs to `hicolor/<size>x<size>/apps/io.rookieview.RookieView.png`, the 1024 master `rookieview-1024.png`, and the multi-frame Windows icon `rookieview.ico` (16/24/32/48/64/128/256).

## Regenerate

```bash
# from the repository root, with Python 3 + Pillow available (WSL ubuntu_dev has Pillow)
python3 scripts/release/build-icon-assets.py \
  --source <icon-source-image>.jpg
```

## Consumers

- **Windows executable/window/taskbar**: `crates/rv-app/build.rs` compiles `crates/rv-app/resources/rookieview.rc` (resource id `1` icon) with `embed-resource`; GPUI's Windows platform loads resource id 1 for its window class.
- **Windows installer**: `installer/windows/rookieview.iss` uses `SetupIconFile` = `assets/icons/rookieview.ico`; installed shortcut/uninstall icon uses the embedded executable icon.
- **In-app titlebar**: `crates/rv-ui/src/chrome/titlebar.rs` embeds `hicolor/64x64/apps/io.rookieview.RookieView.png` with `include_bytes!` and renders it via `gpui::img`.
- **Linux**: `installer/linux/install-user.sh` installs the hicolor PNGs under `${XDG_DATA_HOME}/icons/hicolor/<size>x<size>/apps/` and removes them on uninstall; `rookieview.desktop` references `Icon=io.rookieview.RookieView`.
