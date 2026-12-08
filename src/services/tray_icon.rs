use crate::models::{ChargeState, DeviceBatteryInfo};
use crate::native::gdiplus::{Argb, BitmapSurface, Canvas, PointF, RectF};
use crate::native::{Hicon, win32};

/// Crisp 6x11 bold pixel-art digits for 16x16 small taskbars (discharging state).
const DIGITS_6X11: [[u8; 11]; 10] = [
    // 0
    [0b011110, 0b111111, 0b110011, 0b110011, 0b110011, 0b110011, 0b110011, 0b110011, 0b110011, 0b111111, 0b011110],
    // 1
    [0b001100, 0b011100, 0b111100, 0b001100, 0b001100, 0b001100, 0b001100, 0b001100, 0b001100, 0b111111, 0b111111],
    // 2
    [0b011110, 0b111111, 0b110011, 0b000011, 0b000110, 0b001100, 0b011000, 0b110000, 0b110000, 0b111111, 0b111111],
    // 3
    [0b011110, 0b111111, 0b000011, 0b000011, 0b001110, 0b001110, 0b000011, 0b000011, 0b110011, 0b111111, 0b011110],
    // 4
    [0b000110, 0b001110, 0b011110, 0b110110, 0b110110, 0b110110, 0b111111, 0b111111, 0b000110, 0b000110, 0b000110],
    // 5
    [0b111111, 0b111111, 0b110000, 0b110000, 0b111110, 0b111111, 0b000011, 0b000011, 0b110011, 0b111111, 0b011110],
    // 6
    [0b011110, 0b111111, 0b110000, 0b110000, 0b111110, 0b111111, 0b110011, 0b110011, 0b110011, 0b111111, 0b011110],
    // 7
    [0b111111, 0b111111, 0b000011, 0b000110, 0b000110, 0b001100, 0b001100, 0b011000, 0b011000, 0b011000, 0b011000],
    // 8
    [0b011110, 0b111111, 0b110011, 0b110011, 0b011110, 0b011110, 0b110011, 0b110011, 0b110011, 0b111111, 0b011110],
    // 9
    [0b011110, 0b111111, 0b110011, 0b110011, 0b110011, 0b111111, 0b011111, 0b000011, 0b000011, 0b111111, 0b011110],
];

/// Crisp 5x11 digits used alongside the charging lightning bolt (5 + 1 + 5 + 1 + 4 = 16px exact!).
const DIGITS_5X11: [[u8; 11]; 10] = [
    // 0
    [0b01110, 0b11111, 0b11011, 0b11011, 0b11011, 0b11011, 0b11011, 0b11011, 0b11011, 0b11111, 0b01110],
    // 1
    [0b00110, 0b01110, 0b11110, 0b00110, 0b00110, 0b00110, 0b00110, 0b00110, 0b00110, 0b11111, 0b11111],
    // 2
    [0b01110, 0b11111, 0b10011, 0b00011, 0b00110, 0b01100, 0b11000, 0b11000, 0b11000, 0b11111, 0b11111],
    // 3
    [0b01110, 0b11111, 0b00011, 0b00011, 0b01110, 0b01110, 0b00011, 0b00011, 0b10011, 0b11111, 0b01110],
    // 4
    [0b00110, 0b01110, 0b11110, 0b11010, 0b11010, 0b11111, 0b11111, 0b00010, 0b00010, 0b00010, 0b00010],
    // 5
    [0b11111, 0b11111, 0b11000, 0b11000, 0b11110, 0b11111, 0b00011, 0b00011, 0b10011, 0b11111, 0b01110],
    // 6
    [0b01110, 0b11111, 0b11000, 0b11000, 0b11110, 0b11111, 0b11011, 0b11011, 0b11011, 0b11111, 0b01110],
    // 7
    [0b11111, 0b11111, 0b00011, 0b00110, 0b00110, 0b01100, 0b01100, 0b01100, 0b01100, 0b01100, 0b01100],
    // 8
    [0b01110, 0b11111, 0b11011, 0b11011, 0b01110, 0b01110, 0b11011, 0b11011, 0b11011, 0b11111, 0b01110],
    // 9
    [0b01110, 0b11111, 0b11011, 0b11011, 0b11011, 0b11111, 0b01111, 0b00011, 0b00011, 0b11111, 0b01110],
];

/// Condensed 3x11 '1' so "100" fits crisply inside 16px (3 + 1 + 5 + 1 + 5 = 15px).
const CONDENSED_1_3X11: [u8; 11] = [
    0b011, 0b111, 0b111, 0b011, 0b011, 0b011, 0b011, 0b011, 0b011, 0b111, 0b111,
];

/// Crisp 4x11 charging lightning bolt shown beside the percentage when charging / plugged in.
const BOLT_4X11: [u8; 11] = [
    0b0010,
    0b0110,
    0b0100,
    0b1100,
    0b1111,
    0b1111,
    0b0011,
    0b0010,
    0b0110,
    0b0100,
    0b1000,
];

/// Crisp 10x12 power-plug silhouette for wired devices without battery percentage.
const PLUG_10X12: [u16; 12] = [
    0b0011001100,
    0b0011001100,
    0b0011001100,
    0b1111111111,
    0b1111111111,
    0b0111111110,
    0b0111111110,
    0b0011111100,
    0b0001111000,
    0b0000110000,
    0b0000110000,
    0b0000110000,
];

pub fn render_tray_icon(
    pinned: Option<&DeviceBatteryInfo>,
    selected: &[DeviceBatteryInfo],
    light_taskbar: bool,
) -> Option<Hicon> {
    if let Some(dev) = pinned {
        return render_crisp_pinned_icon(dev, light_taskbar);
    }

    let surface = BitmapSurface::new(32, 32)?;
    {
        let canvas = surface.canvas()?;
        canvas.set_text_hint_antialias();
        canvas.clear(Argb(0));
        draw_summary_battery(&canvas, selected, light_taskbar);
    }
    surface.to_hicon()
}

/// Renders a pixel-aligned 16x16 logical percentage badge scaled cleanly to `SM_CXSMICON`.
/// When plugged in / charging, renders a vivid golden lightning bolt beside the green percentage
/// (or a crisp plug glyph for wired-only devices).
fn render_crisp_pinned_icon(dev: &DeviceBatteryInfo, light_taskbar: bool) -> Option<Hicon> {
    let mut grid = [0u32; 16 * 16];

    let pct = dev.battery_percent;
    let is_plugged_charging = matches!(dev.charge_state, ChargeState::Charging | ChargeState::Full);
    let is_wired_only = dev.charge_state == ChargeState::WiredNoBattery && pct.is_none();
    let online = dev.is_online;

    let accent = battery_color(pct, dev.charge_state, online, light_taskbar);
    let bolt_color = if light_taskbar {
        Argb::rgb(217, 119, 6) // Deep vivid amber/gold for light taskbar
    } else {
        Argb::rgb(250, 204, 21) // Bright gold lightning bolt for dark taskbar
    };

    if is_wired_only {
        let plug_color = if light_taskbar {
            Argb::rgb(20, 24, 32)
        } else {
            Argb::rgb(242, 245, 250)
        };
        blit_glyph16(&mut grid, 3, 2, 10, &PLUG_10X12, plug_color.0);
        // Subtle accent dot / bar at bottom showing active wired connection
        for x in 4..12 {
            grid[15 * 16 + x] = accent.0;
        }
        return finish_pixel_icon(&grid);
    }

    let text_color = if pct.is_none() {
        if light_taskbar { Argb::rgb(110, 114, 124) } else { Argb::rgb(165, 170, 182) }
    } else if !online {
        if light_taskbar { Argb::rgb(82, 88, 102) } else { Argb::rgb(190, 196, 210) }
    } else if is_plugged_charging {
        if light_taskbar { Argb::rgb(14, 128, 56) } else { Argb::rgb(74, 222, 128) }
    } else if pct.unwrap_or(100) <= 15 {
        if light_taskbar { Argb::rgb(205, 28, 44) } else { Argb::rgb(255, 96, 102) }
    } else if pct.unwrap_or(100) <= 30 {
        if light_taskbar { Argb::rgb(188, 104, 0) } else { Argb::rgb(252, 200, 48) }
    } else if light_taskbar {
        Argb::rgb(16, 18, 24)
    } else {
        Argb::rgb(255, 255, 255)
    };

    match (pct, is_plugged_charging) {
        // 100% (charging or discharging): condensed "100"
        (Some(100..=u8::MAX), _) => {
            blit_glyph(&mut grid, 0, 1, 3, &CONDENSED_1_3X11, text_color.0);
            blit_glyph(&mut grid, 4, 1, 5, &DIGITS_5X11[0], text_color.0);
            blit_glyph(&mut grid, 10, 1, 5, &DIGITS_5X11[0], text_color.0);
        }
        // Charging 2-digit: 5x11 tens + 1px + 5x11 ones + 1px + 4x11 golden bolt (0..16 exact!)
        (Some(p @ 10..=99), true) => {
            let tens = (p / 10) as usize;
            let ones = (p % 10) as usize;
            blit_glyph(&mut grid, 0, 1, 5, &DIGITS_5X11[tens], text_color.0);
            blit_glyph(&mut grid, 6, 1, 5, &DIGITS_5X11[ones], text_color.0);
            blit_glyph(&mut grid, 12, 1, 4, &BOLT_4X11, bolt_color.0);
        }
        // Charging 1-digit: centered 6x11 digit + golden bolt beside it
        (Some(p @ 0..=9), true) => {
            blit_glyph(&mut grid, 2, 1, 6, &DIGITS_6X11[p as usize], text_color.0);
            blit_glyph(&mut grid, 10, 1, 4, &BOLT_4X11, bolt_color.0);
        }
        // Normal discharging 2-digit: extra-wide 6x11 bold digits
        (Some(p @ 10..=99), false) => {
            let tens = (p / 10) as usize;
            let ones = (p % 10) as usize;
            blit_glyph(&mut grid, 1, 1, 6, &DIGITS_6X11[tens], text_color.0);
            blit_glyph(&mut grid, 9, 1, 6, &DIGITS_6X11[ones], text_color.0);
        }
        // Normal discharging 1-digit
        (Some(p @ 0..=9), false) => {
            blit_glyph(&mut grid, 5, 1, 6, &DIGITS_6X11[p as usize], text_color.0);
        }
        // Unknown ("--")
        (None, _) => {
            for y in 5..=6 {
                for x in 2..=6 {
                    grid[y * 16 + x] = text_color.0;
                }
                for x in 9..=13 {
                    grid[y * 16 + x] = text_color.0;
                }
            }
        }
    }

    // Crisp 2px bottom battery bar (rows 13..=14)
    let track = if light_taskbar {
        Argb::argb(70, 0, 0, 0).0
    } else {
        Argb::argb(75, 255, 255, 255).0
    };
    for y in 13..=14 {
        for x in 1..15 {
            grid[y * 16 + x] = track;
        }
    }
    if let Some(p) = pct {
        let fill_px = (((p.min(100) as f32 / 100.0) * 14.0).round() as usize).clamp(2, 14);
        let bar_col = if online { accent.0 } else { accent.with_alpha(175).0 };
        for y in 13..=14 {
            for x in 1..(1 + fill_px) {
                grid[y * 16 + x] = bar_col;
            }
        }
        // For 100% plugged-in/full, add a bright gold charging pip centered in the bar
        if is_plugged_charging && p >= 100 {
            for y in 13..=14 {
                for x in 6..10 {
                    grid[y * 16 + x] = bolt_color.0;
                }
            }
        }
    }

    finish_pixel_icon(&grid)
}

fn finish_pixel_icon(grid: &[u32; 16 * 16]) -> Option<Hicon> {
    let target_size = unsafe { win32::GetSystemMetrics(win32::SM_CXSMICON) }.clamp(16, 48) as usize;
    let out_pixels = if target_size == 16 {
        grid.to_vec()
    } else {
        scale_nearest(grid, 16, target_size)
    };
    let surface = BitmapSurface::from_argb_pixels(target_size as i32, target_size as i32, out_pixels)?;
    surface.to_hicon()
}

fn blit_glyph(grid: &mut [u32; 16 * 16], ox: usize, oy: usize, width: usize, rows: &[u8; 11], color: u32) {
    for (dy, &mask) in rows.iter().enumerate() {
        let y = oy + dy;
        if y >= 16 {
            break;
        }
        for dx in 0..width {
            let bit = 1u8 << (width - 1 - dx);
            if (mask & bit) != 0 {
                let x = ox + dx;
                if x < 16 {
                    grid[y * 16 + x] = color;
                }
            }
        }
    }
}

fn blit_glyph16(grid: &mut [u32; 16 * 16], ox: usize, oy: usize, width: usize, rows: &[u16], color: u32) {
    for (dy, &mask) in rows.iter().enumerate() {
        let y = oy + dy;
        if y >= 16 {
            break;
        }
        for dx in 0..width {
            let bit = 1u16 << (width - 1 - dx);
            if (mask & bit) != 0 {
                let x = ox + dx;
                if x < 16 {
                    grid[y * 16 + x] = color;
                }
            }
        }
    }
}

fn scale_nearest(src: &[u32], src_size: usize, dst_size: usize) -> Vec<u32> {
    let mut dst = vec![0u32; dst_size * dst_size];
    for y in 0..dst_size {
        let sy = (y * src_size) / dst_size;
        for x in 0..dst_size {
            let sx = (x * src_size) / dst_size;
            dst[y * dst_size + x] = src[sy * src_size + sx];
        }
    }
    dst
}

fn draw_summary_battery(canvas: &Canvas, selected: &[DeviceBatteryInfo], light_taskbar: bool) {
    let online_with_pct: Vec<&DeviceBatteryInfo> = selected
        .iter()
        .filter(|d| d.is_online && d.battery_percent.is_some())
        .collect();
    let has_online = !online_with_pct.is_empty();
    let with_pct: Vec<&DeviceBatteryInfo> = if has_online {
        online_with_pct
    } else {
        selected.iter().filter(|d| d.battery_percent.is_some()).collect()
    };
    let lowest_pct = with_pct.iter().filter_map(|d| d.battery_percent).min();
    let any_charging = has_online
        && with_pct
            .iter()
            .any(|d| matches!(d.charge_state, ChargeState::Charging | ChargeState::Full));

    let outline = if light_taskbar {
        Argb::rgb(30, 30, 35)
    } else {
        Argb::rgb(240, 240, 245)
    };
    let fill_color = match lowest_pct {
        Some(p) => battery_color(
            Some(p),
            if any_charging { ChargeState::Charging } else { ChargeState::Discharging },
            has_online,
            light_taskbar,
        ),
        None => outline.with_alpha(120),
    };

    let body = RectF::new(2.5, 7.5, 23.5, 17.0);
    let nub = RectF::new(27.2, 12.2, 2.8, 7.6);
    canvas.draw_rounded_rect(body, 3.5, outline, 2.2);
    canvas.fill_rounded_rect(nub, 1.4, outline);

    if let Some(p) = lowest_pct {
        let pad = 3.2;
        let max_w = body.width - pad * 2.0;
        let fill_w = (max_w * (p.min(100) as f32 / 100.0)).max(2.5);
        canvas.fill_rounded_rect(
            RectF::new(body.x + pad, body.y + pad, fill_w, body.height - pad * 2.0),
            1.5,
            fill_color,
        );
    } else {
        canvas.fill_ellipse(RectF::new(12.0, 14.0, 4.0, 4.0), outline.with_alpha(140));
    }

    if any_charging {
        let bolt = [
            PointF { x: 16.0, y: 8.5 },
            PointF { x: 11.0, y: 16.5 },
            PointF { x: 14.5, y: 16.5 },
            PointF { x: 12.8, y: 23.5 },
            PointF { x: 18.2, y: 15.0 },
            PointF { x: 14.8, y: 15.0 },
        ];
        let bolt_color = if light_taskbar {
            Argb::rgb(217, 119, 6)
        } else {
            Argb::rgb(250, 204, 21)
        };
        canvas.fill_polygon(&bolt, bolt_color);
    }
}

pub fn battery_color(percent: Option<u8>, charge_state: ChargeState, is_online: bool, light_theme: bool) -> Argb {
    if charge_state == ChargeState::WiredNoBattery {
        return if light_theme { Argb::rgb(37, 99, 235) } else { Argb::rgb(96, 165, 250) };
    }
    if !is_online || percent.is_none() {
        return Argb::rgb(135, 138, 146);
    }
    if matches!(charge_state, ChargeState::Charging | ChargeState::Full) {
        return if light_theme { Argb::rgb(16, 138, 62) } else { Argb::rgb(74, 222, 128) };
    }
    let p = percent.unwrap();
    if p <= 15 {
        if light_theme { Argb::rgb(215, 38, 56) } else { Argb::rgb(248, 113, 113) }
    } else if p <= 30 {
        if light_theme { Argb::rgb(202, 118, 0) } else { Argb::rgb(251, 191, 36) }
    } else if light_theme {
        Argb::rgb(16, 138, 62)
    } else {
        Argb::rgb(74, 222, 128)
    }
}
