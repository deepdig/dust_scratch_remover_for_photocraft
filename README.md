# Dust & Scratch Remover — PhotoCraft

A WASM filter for PhotoCraft Desktop (Windows x64), based on the concept behind the original Photoshop script `Retouch__T.jsx`. The JSX script itself is designed for retouching dusty surfaces that feature low-contrast texture; it creates a `MedianT` copy, generates detail/noise maps and masks, and applies levels, blur, inversion, `Maximum`, and `Fade` operations. This new implementation adapts the core principle for the PhotoCraft ABI: it utilizes a local median, an anomaly map, threshold-based estimation, and a careful blending of the result with the original pixels.

> This is an independent implementation, not a bit-for-bit replica of the Photoshop Action Set `Retouch-T`. Since the actual action sequence is not contained within the original JSX file, it is impossible to recover its hidden parameters.

## Features of Version 0.3.6

- Detects only light-colored dust specks and light, localized scratches: the central pixel must be brighter than the median value of its neighbors.
- For RGB/RGBA images, the polarity of a defect is determined by its luminance (luma) rather than the absolute deviation of individual color channels; for single-channel images, the channel value itself is used.
- Dark spots and thin dark lines are not targeted for correction and will not be brightened.
- Employs a fixed four-sample pattern instead of performing multiple sorts across large neighborhoods, which significantly reduces the number of WASM instructions required.
- Evaluates the variance of neighboring values ​​and attenuates the correction near edges and in textured areas.
- Analyzes the channels of the original color model directly, avoiding computationally expensive color space conversions.
- Reduces the intensity of the correction near strong edges—without disabling it entirely—as a thin scratch can often resemble an edge.
- Preserves the alpha channel unchanged. - Supports PhotoCraft’s built-in live preview: whenever a parameter is adjusted, the host application re-invokes the filter and updates the preview.
- Does not include a separate "Preview" checkbox; it relies exclusively on PhotoCraft’s native preview feature, which updates the processing in real time as parameters are changed.

This filter is not a generative inpainting tool; it cannot reconstruct missing areas or repair large or elongated forms of damage. Such defects require manual retouching or a dedicated restoration tool.

## Parameters

| Parameter | Function | Default |
|---|---|---:|
| Radius | Distance to the four neighboring samples, 1–64 px | 2 |

| Sensitivity | Sensitivity to deviations relative to the surrounding area | 48 |
| Shadow reach | Brightness range within which light-colored defects can be detected: 0 — only bright areas; 100 — extending into midtones/shadows | 30 |
| Strength | Intensity of the replacement for detected defects | 78 |
| Edge protection | Preservation of edges/contours | 82 |
| Texture preservation | Retention of film grain and surface texture | 78 |
| Preview | No separate parameter; uses PhotoCraft’s built-in preview | — |

Recommended starting settings for old photographs: Radius 2, Sensitivity 45–55, Shadow reach 20–35, Strength 65–80, Edge protection 80–90, Texture preservation 75–90. If the filter inadvertently affects midtones, decrease the "Shadow reach" value; if it fails to detect light-colored dust particles in shadowed areas, increase this value incrementally. Always evaluate the results on a duplicate layer at 100% magnification.

**Important:** The "light-colored defect" detection logic is primarily designed for RGB/RGBA and grayscale images. For CMYK and other multi-channel color models, verify the result using a test sample: the ABI transmits channels in their original representation, and a universal interpretation of brightness across all models is not possible without an explicit color space conversion.

## Building on Windows

1. Install Rust via [rustup.rs](https://rustup.rs).
2. Open PowerShell in the project folder.
3. Execute:

```powershell
Set-ExecutionPolicy -Scope Process Bypass
.\build.ps1
```

4. The resulting file, `Dust-Scratch-Remover.wasm`, will appear next to `build.ps1`.

The script adds the `wasm32-unknown-unknown` target, builds the release version, and copies the WASM file to the project root.

## Installation in PhotoCraft

1. Launch PhotoCraft.
2. Go to **Filter → Plug-ins → Install Plug-in…**.
3. Select `Dust-Scratch-Remover.wasm`.
4. Open a photograph and duplicate the original layer.
5. Select the duplicate and run **Filter → Plug-ins → Dust & Scratch Remover**.
6. Adjust the parameters: PhotoCraft updates the live preview with every change. Use the built-in PhotoCraft "Preview" checkbox to review the changes, then confirm to apply.

Alternatively, go to **Edit → Preferences → Plug-ins**, enable **Use Additional Plug-ins Folder**, specify the folder containing the `.wasm` file, and restart the application.

## Important PhotoCraft API Limitations

The ABI v1 plugin receives pixels from a single active layer (or target) along with filter parameters. It cannot access other layers, create layer groups or masks, display a separate defect map, or perform content-aware reconstruction. Therefore, the original layer should be kept as a hidden backup, and the result should be applied to a duplicate. The plugin uses the official ABI v1 exports: `memory`, `pc_abi_version`, `pc_manifest`, `pc_alloc`, `pc_filte