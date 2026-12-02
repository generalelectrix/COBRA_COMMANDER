//! Throwaway PNG generator that compares how HSV, HSI, and HSLuv each render
//! into RGB, RGBW and RGBWA emitter spaces.
//!
//! Output layout (rows × cols):
//!     HSV   RGB | HSV   RGBW | HSV   RGBWA
//!     HSI   RGB | HSI   RGBW | HSI   RGBWA
//!     HSLuv RGB | HSLuv RGBW | HSLuv RGBWA
//!
//! Each panel is a hue × saturation grid. Each cell is a perceived-color
//! swatch on top with grayscale per-diode strips beneath, so the W and A
//! diodes' contributions are visible even on an sRGB monitor.

use std::path::PathBuf;

use anyhow::Result;
use clap::Parser;
use cobra_commander::color::{
    AMBER_DIODE, ColorRgbwa, HSLUV_LIGHTNESS_OFFSET, Hsi, Hsluv, Hsv, RenderColor,
    W_DIODE_BRIGHTNESS,
};
use image::{ImageBuffer, Rgb};
use number::{Phase, UnipolarFloat};

#[derive(Parser)]
struct Args {
    /// Output PNG path.
    #[clap(long, default_value = "target/color_space_comparison.png")]
    output: PathBuf,

    /// HSLuv lightness. Defaults to [`HSLUV_LIGHTNESS_OFFSET`] — the level at
    /// which all three primaries are at the brightness of full blue, which
    /// produces the most chromatically informative comparison.
    #[clap(long)]
    hsluv_lightness: Option<f64>,

    /// W-diode brightness ratio used when simulating RGBW output on an sRGB
    /// monitor. Defaults to [`W_DIODE_BRIGHTNESS`] — set this to investigate
    /// what the conversion looks like on a fixture with a different real ratio.
    #[clap(long)]
    simulated_kw: Option<f64>,

    /// Hue samples per panel (cell columns).
    #[clap(long, default_value_t = 60)]
    hue_steps: u32,

    /// Saturation samples per panel (cell rows; sat = 1 at the top).
    #[clap(long, default_value_t = 8)]
    sat_steps: u32,

    /// Cell width in pixels.
    #[clap(long, default_value_t = 16)]
    cell_w: u32,

    /// Swatch (perceived color) height in pixels at the top of each cell.
    #[clap(long, default_value_t = 24)]
    swatch_h: u32,

    /// Per-diode strip height in pixels (3 strips for RGB, 4 for RGBW, 5 for RGBWA).
    #[clap(long, default_value_t = 6)]
    strip_h: u32,

    /// Gutter in pixels between panels.
    #[clap(long, default_value_t = 16)]
    gutter: u32,
}

impl Args {
    /// Height of one cell. Cells differ in strip count between gamuts; every
    /// cell takes the largest so panel rows align even though their content
    /// differs.
    fn cell_h(&self) -> u32 {
        self.swatch_h + Gamut::MAX_DIODES * self.strip_h
    }
}

#[derive(Clone, Copy)]
enum Space {
    Hsv,
    Hsi,
    Hsluv,
}

impl Space {
    const ALL: [Space; 3] = [Space::Hsv, Space::Hsi, Space::Hsluv];
    fn label(self) -> &'static str {
        match self {
            Space::Hsv => "HSV",
            Space::Hsi => "HSI",
            Space::Hsluv => "HSLuv",
        }
    }
}

#[derive(Clone, Copy)]
enum Gamut {
    Rgb,
    Rgbw,
    Rgbwa,
}

impl Gamut {
    const ALL: [Gamut; 3] = [Gamut::Rgb, Gamut::Rgbw, Gamut::Rgbwa];
    /// The most diodes any gamut has.
    const MAX_DIODES: u32 = Gamut::Rgbwa.n_diodes();
    const fn n_diodes(self) -> u32 {
        match self {
            Gamut::Rgb => 3,
            Gamut::Rgbw => 4,
            Gamut::Rgbwa => 5,
        }
    }
    fn label(self) -> &'static str {
        match self {
            Gamut::Rgb => "RGB",
            Gamut::Rgbw => "RGBW",
            Gamut::Rgbwa => "RGBWA",
        }
    }
}

fn main() -> Result<()> {
    let args = Args::parse();

    let lightness = match args.hsluv_lightness {
        Some(x) => UnipolarFloat::new(x.clamp(0.0, 1.0)),
        None => HSLUV_LIGHTNESS_OFFSET,
    };
    let simulated_kw = args.simulated_kw.unwrap_or(W_DIODE_BRIGHTNESS);
    let appearance = Appearance {
        lightness,
        simulated_kw,
    };

    let panel_w = args.cell_w * args.hue_steps;
    let panel_h = args.cell_h() * args.sat_steps;

    let n_cols = Gamut::ALL.len() as u32;
    let n_rows = Space::ALL.len() as u32;
    let total_w = n_cols * panel_w + (n_cols + 1) * args.gutter;
    let total_h = n_rows * panel_h + (n_rows + 1) * args.gutter;

    let bg = Rgb([24u8, 24, 24]);
    let mut img: ImageBuffer<Rgb<u8>, Vec<u8>> = ImageBuffer::from_pixel(total_w, total_h, bg);

    for (row, space) in Space::ALL.iter().enumerate() {
        for (col, gamut) in Gamut::ALL.iter().enumerate() {
            let panel_x = args.gutter + (col as u32) * (panel_w + args.gutter);
            let panel_y = args.gutter + (row as u32) * (panel_h + args.gutter);
            render_panel(
                &mut img, panel_x, panel_y, *space, *gamut, &args, appearance,
            );
        }
    }

    if let Some(parent) = args.output.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)?;
    }
    img.save(&args.output)?;

    println!(
        "wrote {} ({}x{} px)",
        args.output.display(),
        total_w,
        total_h
    );
    println!(
        "  rows (top→bottom): {}",
        Space::ALL
            .iter()
            .map(|s| s.label())
            .collect::<Vec<_>>()
            .join(", ")
    );
    println!(
        "  cols (left→right): {}",
        Gamut::ALL
            .iter()
            .map(|g| g.label())
            .collect::<Vec<_>>()
            .join(", ")
    );
    println!("  per cell: swatch on top, then per-diode grayscale strips (R, G, B[, W[, A]])");
    println!("  hsluv lightness: {:.4}", lightness.val());
    println!("  simulated kw:    {:.4}", simulated_kw);
    Ok(())
}

/// The settings every cell of a run is rendered at.
#[derive(Clone, Copy)]
struct Appearance {
    lightness: UnipolarFloat,
    simulated_kw: f64,
}

fn render_panel(
    img: &mut ImageBuffer<Rgb<u8>, Vec<u8>>,
    panel_x: u32,
    panel_y: u32,
    space: Space,
    gamut: Gamut,
    args: &Args,
    appearance: Appearance,
) {
    let n_strips = gamut.n_diodes();
    let cell_h = args.cell_h();

    for sy in 0..args.sat_steps {
        let sat = sat_for_row(sy, args.sat_steps);
        for hx in 0..args.hue_steps {
            let hue = Phase::new((hx as f64) / (args.hue_steps as f64));
            let cell = build_cell(space, gamut, hue, sat, appearance);

            let cx = panel_x + hx * args.cell_w;
            let cy = panel_y + sy * cell_h;

            fill_rect(img, cx, cy, args.cell_w, args.swatch_h, Rgb(cell.swatch));
            for (i, drive) in cell.diodes.iter().enumerate().take(n_strips as usize) {
                let g = *drive;
                let strip_y = cy + args.swatch_h + (i as u32) * args.strip_h;
                fill_rect(img, cx, strip_y, args.cell_w, args.strip_h, Rgb([g, g, g]));
            }
        }
    }
}

fn sat_for_row(sy: u32, sat_steps: u32) -> UnipolarFloat {
    if sat_steps <= 1 {
        UnipolarFloat::ONE
    } else {
        let t = (sy as f64) / ((sat_steps - 1) as f64);
        UnipolarFloat::new((1.0 - t).clamp(0.0, 1.0))
    }
}

struct Cell {
    swatch: [u8; 3],
    diodes: ColorRgbwa, // index 3 is W, index 4 is A; zero for smaller gamuts
}

fn build_cell(
    space: Space,
    gamut: Gamut,
    hue: Phase,
    sat: UnipolarFloat,
    appearance: Appearance,
) -> Cell {
    let Appearance {
        lightness,
        simulated_kw,
    } = appearance;
    let color: Box<dyn RenderColor> = match space {
        Space::Hsv => Box::new(Hsv {
            hue,
            sat,
            val: UnipolarFloat::ONE,
        }),
        Space::Hsi => Box::new(Hsi {
            hue,
            sat,
            intensity: UnipolarFloat::ONE,
        }),
        Space::Hsluv => Box::new(Hsluv {
            hue,
            sat,
            lightness,
        }),
    };
    let drive = match gamut {
        Gamut::Rgb => {
            let [r, g, b] = color.rgb();
            [r, g, b, 0, 0]
        }
        Gamut::Rgbw => {
            let [r, g, b, w] = color.rgbw();
            [r, g, b, w, 0]
        }
        Gamut::Rgbwa => color.rgbwa(),
    };
    cell_from_rgbwa(drive, simulated_kw)
}

/// A cell showing the light of an RGBWA drive, with W emitting `kw`
/// chromatic-channel-units and A emitting its red/green drive equivalent.
fn cell_from_rgbwa(rgbwa: ColorRgbwa, kw: f64) -> Cell {
    let [r, g, b, w, a] = rgbwa.map(|v| v as f64 / 255.0);
    let white = w * kw / 3.0;
    let to_u8 = |v: f64| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    Cell {
        swatch: [
            to_u8(r + white + a * AMBER_DIODE.red),
            to_u8(g + white + a * AMBER_DIODE.green),
            to_u8(b + white),
        ],
        diodes: rgbwa,
    }
}

fn fill_rect(
    img: &mut ImageBuffer<Rgb<u8>, Vec<u8>>,
    x: u32,
    y: u32,
    w: u32,
    h: u32,
    color: Rgb<u8>,
) {
    let (img_w, img_h) = (img.width(), img.height());
    for dy in 0..h {
        let py = y + dy;
        if py >= img_h {
            break;
        }
        for dx in 0..w {
            let px = x + dx;
            if px >= img_w {
                break;
            }
            img.put_pixel(px, py, color);
        }
    }
}
