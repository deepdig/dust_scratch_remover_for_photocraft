#![no_std]

use core::{arch::wasm32, slice};

const MANIFEST: &[u8] = br#"{
  "id":"org.photocraft.dust-scratch-remover",
  "name":"Dust & Scratch Remover",
  "version":"0.3.6",
  "kind":"filter",
  "author":"OpenAI",
  "description":"Bright-only dust and fine-scratch cleanup; preserves dark details using luminance-polarity detection.",
  "params":{
    "radius":{"type":"int","min":1,"max":64,"default":2,"unit":"px"},
    "sensitivity":{"type":"number","min":1,"max":100,"default":48},
    "shadow_reach":{"type":"number","min":0,"max":100,"default":30},
    "strength":{"type":"number","min":0,"max":100,"default":78},
    "edge_protection":{"type":"number","min":0,"max":100,"default":82},
    "texture_preservation":{"type":"number","min":0,"max":100,"default":78},
  },
  "overlap":64,
  "area":"content"
}"#;

static mut HEAP_NEXT: usize = 0;

#[no_mangle]
pub extern "C" fn pc_abi_version() -> i32 { 1 }

#[no_mangle]
pub extern "C" fn pc_manifest() -> i64 {
    let ptr = MANIFEST.as_ptr() as u32 as u64;
    (((MANIFEST.len() as u64) << 32) | ptr) as i64
}

#[no_mangle]
pub extern "C" fn pc_alloc(size: i32) -> i32 {
    if size <= 0 { return 0; }
    unsafe {
        let base = if HEAP_NEXT == 0 {
            extern "C" { static __heap_base: u8; }
            (&__heap_base as *const u8 as usize + 15) & !15
        } else { HEAP_NEXT };
        let aligned = (base + 15) & !15;
        let end = match aligned.checked_add(size as usize) { Some(v) => v, None => return 0 };
        let pages = wasm32::memory_size(0);
        let needed = (end.saturating_add(65535)) / 65536;
        if needed > pages && wasm32::memory_grow(0, needed - pages) == usize::MAX { return 0; }
        if aligned > i32::MAX as usize || end > (i32::MAX as usize) { return 0; }
        HEAP_NEXT = end;
        aligned as i32
    }
}

fn param_number(params: &[u8], key: &[u8], default: f32) -> f32 {
    let mut i = 0usize;
    while i + key.len() + 2 < params.len() {
        if params[i] == b'"' && params.get(i + 1..i + 1 + key.len()) == Some(key)
            && params[i + 1 + key.len()] == b'"' {
            i += key.len() + 2;
            while i < params.len() && matches!(params[i], b' ' | b'\t' | b'\n' | b'\r' | b':') { i += 1; }
            let start = i;
            while i < params.len() && (params[i].is_ascii_digit() || matches!(params[i], b'.' | b'-' | b'+')) { i += 1; }
            if i == start { return default; }
            let mut value = 0.0f32;
            let mut frac = 0.1f32;
            let mut negative = false;
            let mut decimal = false;
            let mut j = start;
            if params[j] == b'-' { negative = true; j += 1; }
            else if params[j] == b'+' { j += 1; }
            while j < i {
                let c = params[j];
                if c == b'.' { decimal = true; j += 1; continue; }
                if c.is_ascii_digit() {
                    let d = (c - b'0') as f32;
                    if decimal { value += d * frac; frac *= 0.1; }
                    else { value = value * 10.0 + d; }
                }
                j += 1;
            }
            return if negative { -value } else { value };
        }
        i += 1;
    }
    default
}

#[inline]
fn clamp01(v: f32) -> f32 { if v < 0.0 { 0.0 } else if v > 1.0 { 1.0 } else { v } }

#[inline]
fn abs(v: f32) -> f32 { if v < 0.0 { -v } else { v } }


#[no_mangle]
pub unsafe extern "C" fn pc_filter(
    buf: i32, buf_len: i32, width: i32, height: i32, channels: i32,
    format: i32, params_ptr: i32, params_len: i32
) -> i32 {
    if buf <= 0 || width <= 0 || height <= 0 || channels <= 0 || channels > 8 || buf_len <= 0 || params_len < 0 {
        return 1;
    }
    let w = width as usize;
    let h = height as usize;
    let ch = channels as usize;
    let count = match w.checked_mul(h).and_then(|v| v.checked_mul(ch)) { Some(v) => v, None => return 2 };
    let bytes = match count.checked_mul(core::mem::size_of::<f32>()) { Some(v) => v, None => return 2 };
    if bytes > buf_len as usize || bytes > i32::MAX as usize { return 2; }

    let params: &[u8] = if params_len > 0 {
        if params_ptr <= 0 { return 1; }
        slice::from_raw_parts(params_ptr as *const u8, params_len as usize)
    } else { &[] };

    let radius_value = param_number(params, b"radius", 2.0).clamp(1.0, 64.0);
    let radius = (radius_value + 0.5) as usize;
    let sensitivity = param_number(params, b"sensitivity", 48.0).clamp(1.0, 100.0) / 100.0;
    // 0 = only very bright pixels; 100 = allow targets down into mid-shadows.
    // This is an absolute target-luminance floor, independent of contrast sensitivity.
    let shadow_reach = param_number(params, b"shadow_reach", 30.0).clamp(0.0, 100.0) / 100.0;
    let min_target_luma = 0.88 - shadow_reach * 0.60;
    let strength = param_number(params, b"strength", 78.0).clamp(0.0, 100.0) / 100.0;
    let edge_protection = param_number(params, b"edge_protection", 82.0).clamp(0.0, 100.0) / 100.0;
    let texture_preservation = param_number(params, b"texture_preservation", 78.0).clamp(0.0, 100.0) / 100.0;
    if strength <= 0.0 { return 0; }

    let has_alpha = ((format >> 8) & 1) != 0;
    let color_ch = if has_alpha && ch > 1 { ch - 1 } else { ch };
    if color_ch == 0 { return 0; }
    let pixels = slice::from_raw_parts_mut(buf as *mut f32, count);

    // Keep an immutable source copy: neighbour reads must never see already-filtered pixels.
    let out_ptr = pc_alloc(bytes as i32);
    if out_ptr <= 0 { return 4; }
    let output = slice::from_raw_parts_mut(out_ptr as *mut f32, count);
    output.copy_from_slice(pixels);

    let base_threshold = 0.004 + (1.0 - sensitivity) * 0.035;
    for y in 0..h {
        let ym = y.saturating_sub(radius);
        let yp = (y + radius).min(h - 1);
        for x in 0..w {
            let xm = x.saturating_sub(radius);
            let xp = (x + radius).min(w - 1);
            if xm == x || xp == x || ym == y || yp == y { continue; }

            let idx = (y * w + x) * ch;
            let north = (ym * w + x) * ch;
            let south = (yp * w + x) * ch;
            let west = (y * w + xm) * ch;
            let east = (y * w + xp) * ch;

            let mut max_spread = 0.0f32;
            let mut max_edge = 0.0f32;
            let mut refs = [0.0f32; 8];

            for c in 0..color_ch {
                let a = pixels[north + c];
                let b = pixels[south + c];
                let d = pixels[west + c];
                let e = pixels[east + c];
                // Median of four samples, computed with a fixed comparison network.
                let lo1 = if a < b { a } else { b };
                let hi1 = if a > b { a } else { b };
                let lo2 = if d < e { d } else { e };
                let hi2 = if d > e { d } else { e };
                let lower = if lo1 > lo2 { lo1 } else { lo2 };
                let upper = if hi1 < hi2 { hi1 } else { hi2 };
                let reference = (lower + upper) * 0.5;
                refs[c] = reference;

                let mn = lo1.min(lo2);
                let mx = hi1.max(hi2);
                let spread = mx - mn;
                if spread > max_spread { max_spread = spread; }
                let vertical = abs(a - b);
                let horizontal = abs(d - e);
                let edge = if vertical > horizontal { vertical } else { horizontal };
                if edge > max_edge { max_edge = edge; }
            }

            // Bright-only polarity test. For RGB/RGBA use perceptual luma; for
            // grayscale and other channel layouts fall back to the channel mean.
            // A dark line or dark point therefore cannot become a repair target.
            let (center_luma, reference_luma) = if color_ch >= 3 {
                let center = 0.2126 * pixels[idx] + 0.7152 * pixels[idx + 1] + 0.0722 * pixels[idx + 2];
                let reference = 0.2126 * refs[0] + 0.7152 * refs[1] + 0.0722 * refs[2];
                (center, reference)
            } else {
                (pixels[idx], refs[0])
            };
            let bright_dev = center_luma - reference_luma;

            // Tone-range gate: at low settings, ignore bright outliers located in
            // darker midtones; increasing the slider gradually admits them.
            // The positive-polarity test below remains active at every setting,
            // so dark lines and dark specks are never repair targets.
            if center_luma < min_target_luma { continue; }

            let texture_gate = 1.0 + max_spread * (2.0 + texture_preservation * 6.0);
            let edge_gate = 1.0 + max_edge * edge_protection * 2.0;
            let threshold = base_threshold * texture_gate * edge_gate;
            if bright_dev <= threshold { continue; }

            // Soft transition instead of a binary repair mask. Smoothstep gives
            // zero slope at both ends, reducing the visible hard halo where a
            // defect's diameter is larger than the chosen Radius.
            let feather_width = threshold * 3.0 + 0.012;
            let t = clamp01((bright_dev - threshold) / feather_width);
            let confidence = t * t * (3.0 - 2.0 * t);

            // Large, very bright blemishes are repaired more gently near their
            // perimeter. Keep the neighborhood reference (rather than black or
            // a fixed fill color) so the replacement follows local image tone.
            let edge_penalty = 1.0 - edge_protection * clamp01(max_edge * 1.5) * 0.45;
            let mix = strength * confidence * edge_penalty;
            if mix <= 0.001 { continue; }

            for c in 0..color_ch {
                let old = pixels[idx + c];
                output[idx + c] = old + (refs[c] - old) * mix;
            }
        }
    }

    pixels.copy_from_slice(output);
    0
}

#[panic_handler]
fn panic(_info: &core::panic::PanicInfo) -> ! { core::arch::wasm32::unreachable() }
