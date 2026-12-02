# Amber-Diode Notes

Notes on how the A diode of RGBWA / RGBWAU fixtures is driven, and where the
numbers come from. These numbers drive `AMBER_DIODE` in `src/color.rs`. They
also explain why HSLuv and HSV use amber while HSI leaves it dark.
`RGBW_BRIGHTNESS.md` is the companion note for the W diode.

## What the code does

Amber is handled by the same rule the white step already uses: model the
extra die as the R, G, B drive whose light it matches, and let the die take
over that share of the drive.

| Color space | RGBWA rendering |
|:--|:--|
| HSLuv, HSV | Brightness-aware white subtraction, as for RGBW, then as much of the remaining red/green as amber can carry moves to A |
| HSI | The existing saikoled RGBW sectors; A stays at 0 |

In code, each die is a `DieLight`: the R, G, B drive whose light it matches at
full drive. `DieLight::take` gives the die the largest drive in `[0, 1]` whose
light fits within the RGB drive, and subtracts that light:

```rust
let white = WHITE_DIODE.take(&mut rgb); // (W_DIODE_BRIGHTNESS / 3) · (1, 1, 1)
let amber = AMBER_DIODE.take(&mut rgb); // (0.51, 0.17, 0)
// emit (r, g, b, white, amber)
```

The output emits the same light as the RGBW render, assuming the fixture's
amber matches `AMBER_DIODE`. Below full amber drive, one of red and green is
used up, so a warm color comes from red + amber or amber + green instead of
red + green. Once amber is at full drive, red and green carry the rest. UV
stays at 0; it adds nothing visible.

Three choices shape this:

- **White first.** If amber went first, it would take the green that the white
  step needs, and warm pastels would come out as amber + green + blue. In
  simulation, 3 of 4 warm pastels moved 0.035–0.11 u′v′ from the RGBW render.
  With white first, W's drive is identical to RGBW rendering, so amber is a
  pure refinement on top of it.
- **Full brightness, not a fringe-free cap.** Stopping at full amber, so that
  red and green are never on together, would cap every warm hue from amber
  through yellow at 0.51× the RGBW render's brightness. HSLuv's lightness would
  then no longer be uniform across hues. Instead, red and green return
  alongside full amber. Red/green fringing from imperfect optics is still much
  reduced (see "What amber buys").
- **HSI keeps amber dark.** HSI's contract is constant total drive with at most
  two chromatic dies on. A four-primary version (R → A → G → B) keeps that
  contract, but amber's small drive-equivalent turns into a brightness dip to
  0.68× at amber's hue. HSI is unchanged instead.

## Amber as a drive vector

The white step treats W at full drive as the light of
`(W_DIODE_BRIGHTNESS/3)·(1, 1, 1)` of RGB drive. The amber equivalent is

```
A at full  ≡  a_r·R + a_g·G        (drive units; k_a = a_r + a_g)
```

Amber needs two numbers where white needs one. `a_g/a_r` places amber on the
hue wheel, and `k_a` says how much drive it takes over.

### Solved from measured fixtures

Chauvet publishes goniometer reports measured with each channel alone at full,
giving total lumens and CIE xy per channel. For the COLORdash Par H7X:

| Channel | x | y | lm |
|:--|--:|--:|--:|
| R | 0.694 | 0.305 | 510 |
| G | 0.151 | 0.733 | 852 |
| B | 0.145 | 0.038 | 187 |
| A | 0.603 | 0.396 | 404 |
| W | 0.318 | 0.329 | 1000 |

The method:
1. Convert each channel to XYZ, with Y in lumens.
2. Solve `X_A = a_r·X_R + a_g·X_G + a_b·X_B` as a 3×3 linear system. That gives
   amber as RGB drive.
3. Do the same for W.

| Fixture | Amber = | `k_a` | White = | `k_w` (drive sum) |
|:--|:--|--:|:--|--:|
| [COLORdash Par H7X](https://es.chauvetprofessional.com/wp-content/uploads/2022/11/COLORdash_Par-H7X_Photometrics_Report.pdf) | 0.508 R + 0.172 G − 0.006 B | 0.67 | 0.567 R + 0.782 G + 0.240 B | 1.59 |
| [COLORdash Par-H12XIP](https://www.chauvetprofessional.com/wp-content/uploads/2022/11/COLORdash-Par-H12XIP_Photometrics-Report.pdf) | 0.543 R + 0.172 G − 0.006 B | 0.71 | 0.579 R + 0.755 G + 0.232 B | 1.57 |

`AMBER_DIODE` uses the H7X values, red 0.51 and green 0.17. The
two fixtures agree to within 0.04 in `a_r`, which is small next to the thermal
swing below.

As a cross-check, an independent spectral model gives amber = 0.502 R + 0.174 G,
which agrees. It used the Ohno (2005) single-LED spectrum at the H7X's lumens,
with an amber peak at 598 nm and 18 nm FWHM.

Reading the result:

- **`a_g/a_r ≈ 0.33`.** In drive space, amber sits at HSV hue ≈ 20°, which is
  Cobra hue ≈ 0.72 (red = 0.667, yellow = 0.833). It sits close to red because
  the green die is lumen-rich, so a little green drive pulls red to amber.
- **`k_a ≈ 0.7`, against white's ≈ 1.6–2.** Amber at full replaces only about
  0.7 units of R+G drive. It adds spectrum, not lumens.
- **The −0.006 B** means amber sits just outside the fixture's R–G edge. In the
  spectral model that distance is 0.008 u′v′.

### Side finding: white is not neutral in drive space

The same solve shows W ≈ 0.57 R + 0.78 G + 0.24 B, not `(2/3)(1, 1, 1)`.

- **By lumens:** W/(R+G+B) on the H7X is 1000/1549, so `k_w` = 1.94. That
  supports `W_DIODE_BRIGHTNESS = 2.0`.
- **By colour:** these fixtures are not white-balanced. R, G and B all at full
  measure xy (0.264, 0.200), which is violet. So the white step removes more
  blue than the W die replaces, relative to an RGB-only render.

That is arguably the better result, since the RGB-only "white" is violet. It is
a question about the reference, not a bug.

## What amber buys

| | White | Amber |
|:--|:--|:--|
| Drive-equivalent at full (sum of RGB drive replaced) | ≈ 1.6–2.0 | ≈ 0.67–0.71 |
| Gamut gain | none (inside the triangle) | ≈ 1.7 % of u′v′ area |
| What improves | whiter pastels, fewer dies on | more saturated oranges, oranges from fewer dies, warm pastels as W + A |

Simulated with H7X-calibrated die spectra across hue sweeps (HSLuv at L = 32.25
and 60, S = 100 and 50; HSV at S = 1, 0.6 and 0.3):

- **Luminance** matches the RGBW render, by construction.
- **Chromaticity** is within 0.011 u′v′ of the RGBW render. The worst case is
  saturated HSLuv at the default lightness, and the shift is toward more
  saturated amber. At S = 50 it is ≤ 0.003.
- **Where amber is used:** the warm sector from red to yellow, 11 of 36 HSLuv
  hues.
- **Warm pastels** use W + A + one of R/G instead of W + R + G.

**Fringing.** Multi-die optics separate the dies' colours at beam edges and in
shadows. Red + green is the widest pair: H7X dominant wavelengths are R 622,
A 595 and G 524 nm. With amber:

- **At the default HSLuv lightness** (boost 0), saturated warm colours run
  red + amber or amber + green. At level 1, amber just reaches full drive at its
  own hue, leaving at most 7 DMX steps of red and green. Below level 0.95, no
  warm hue runs red and green together.
- **At higher levels** amber reaches full drive and red and green both return:
  - 6 of 17 warm HSLuv hues at boost ≈ 0.11 (L 40).
  - 13 of 17 at boost ≈ 0.26 (L 50).
  - In HSV, every warm hue above V ≈ 0.51.

  Amber still carries the middle of the colour. For an HSV orange at full, red's
  light halves and green's drops by a third.

## Physical data

### Wavelength and type

- **Direct (AlInGaP) amber** has a dominant wavelength of 585–600 nm and a
  half-width of about 20 nm:
  - [LUXEON C](https://otmm.lumileds.com/adaptivemedia/f5fbe66cb9d857d62d895f92b8d6be3cc5919925):
    585–600 nm.
  - [LUXEON Rebel](https://otmm.lumileds.com/adaptivemedia/73c0bbb3dad3f9c1782bdc33f0d654e8ce3a507e):
    585–595 nm.
  - [LED Engin LZ4 RGBA](https://datasheet.chipsmall.com/LZ4-00MA00-0000/616866.pdf):
    590 nm.
- **Phosphor-converted (PC) amber** is about 590 nm dominant, with an 80 nm
  half-width.
- **Hex pars use direct amber.** The Chauvet H7X/H12XIP amber is a narrow peak
  at about 598 nm, roughly 595 nm dominant.
- **Premium RGBA uses PC amber.** The measured GDTF for the
  [Robe ParFect 150 RGBA](https://raw.githubusercontent.com/heliostate/OpenGDTFLibrary/main/unpackedGDTFs/Robe/Robe@Robin_ParFect_150_RGBA/description.xml)
  has an amber at xy (0.568, 0.423), 589.9 nm, 81 nm wide. Its amber/red
  intensity is 1.72, a very different vector from the hex pars. Such a fixture
  would need its own constants.
- **Naming gotcha:** Osram's "amber" is 617 nm
  ([LA CP7P](https://look.ams-osram.com/m/3547935c3b17fb24/original/LA-CP7P.pdf)),
  which Lumileds calls red-orange. Treat "amber" on a spec sheet as unknown
  until a wavelength is given.

### Amber vs red at equal current

| Source | Condition | R | A | A/R |
|:--|:--|--:|--:|--:|
| LUXEON C (DS144) | 350 mA, Tj 85 °C | 49 | 33 | 0.67 |
| LUXEON Rebel (DS68) | 350 mA, Tj 25 °C | 64 | 95 | 1.48 |
| LZ4-00MA00 RGBA | 700 mA, Tc 25 °C | 115 | 75 | 0.65 |
| COLORdash Par H7X (fixture) | each channel alone at full | 510 | 404 | 0.79 |
| COLORdash Par-H12XIP (fixture) | each channel alone at full | 848 | 717 | 0.85 |

The spread is mostly temperature. The `0.5–0.8×` figure in
`RGBW_BRIGHTNESS.md` matches the hot-tested datasheet values. The fixture
reports are measured through the real optics, so they are the better basis for
hex pars.

### Thermal droop

Relative flux at Tj = 85 °C against 25 °C, read from the datasheet derating
plots (±0.03):

| Part | Amber | Red | PC amber | Green | Blue |
|:--|--:|--:|--:|--:|--:|
| LUXEON C | 0.34 | 0.62 | 0.86 | 0.92 | 1.04 |
| LUXEON Rebel | 0.41 | 0.65 | 0.83 | ≈ 0.89 | ≈ 0.96 |

Direct amber loses flux with heat about twice as fast as red. Its dominant
wavelength also drifts redward, by +0.06 nm/°C (LUXEON C) to +0.10 nm/°C
(Rebel). The Chauvet reports show all-on output at 0.89–0.93× the sum of the
single-channel outputs, which is consistent with heating through a shared
substrate.

In simulation, with the constants calibrated at the reported values and the
amber die delivering less than that:

| Amber output vs constants | worst Δu′v′ | worst ΔY |
|--:|--:|--:|
| 90 % | 0.011 | −6 % |
| 80 % | 0.015 | −12 % |
| 70 % | 0.020 | −18 % |

These are worst cases over saturated HSV hues from red to yellow. Fixtures run
warm in a show, so warm calibration is the better reference.

### Checking the constants on a fixture

1. On a warmed-up fixture, alternate between amber alone at full and red at
   51 % + green 17 % (the constants as DMX).
2. If the constants fit, the two match in colour and brightness:
   - If the R+G mix looks redder than amber, `AMBER_DIODE.green` is low.
   - If the mix is brighter, both constants are high.

Like the white step, this substitution assumes the fixture's dimmer curve is
linear (DMX value proportional to light). Budget hex pars typically offer a
linear setting in their menus.

## Prior art

**Consoles.** All of these treat "which mix of emitters" as a choice:

- **grandMA3** has a Q (Quality) fader
  ([manual](https://help.malighting.com/grandMA3/2.5/HTML/operate_color_picker.html)):
  "Q at 100 results in small-band mixing (the specialized emitters are used)".
  GDTF standardises this as `ColorRGB_Quality` and names amber `ColorAdd_RY`
  ([spec](https://github.com/mvrdevelopment/spec/blob/main/gdtf-spec.md)).
- **ETC Eos** gel matching offers Brightest, Spectral and Hybrid
  ([ColorTools](https://www.etcconnect.com/uploadedFiles/Main_Site/Documents/Public/Video_Tutorial/Eos_Family_ColorTools_v2.3.0revA.pdf)).
- **Hog 4** uses calibration data "to achieve maximum light output"
  ([colour matching](https://www.etcconnect.com/webdocs/Controls/HOG/HTML/en/sect-colour_matching.htm)).

None of them document their solver. Cobra's rule sits at the narrow-band end
(grandMA3's Q = 100). It is not the brightest mix, because Cobra's color spaces
cap output at what RGB alone can make.

**Open source.** Most add amber by hue proximity, on top of unchanged RGB:
[Afterglow](https://github.com/brunchboy/afterglow/blob/master/src/afterglow/effects/color.clj)
rotates the colour so amber's hue lands on red, then uses the red component.
Adding amber on top shifts hue and lightness, which would break HSLuv's
lightness.

**HSI with more dies.** SaikoLED's
[TeensyLED](https://github.com/saikoLED/TeensyLED) `Colorspace::Hue2LEDs`
generalises the HSI sectors to any number of dies: "the color must use only 2
individual LED wavelengths, plus white for saturation control"
([post](https://blog.saikoled.com/post/120555513998/new-7-channel-lz7-led-with-full-cie-luv-color-and)).
That is the four-primary HSI variant described above.

**Academic.** These treat it as optimisation over the convex set of metamers:
- [Finlayson et al. (JOSA A 2014)](https://ueaeprints.uea.ac.uk/48818/1/josaa_31_7_1577_publisher.pdf).
- [US 9,779,644 B2](https://patents.google.com/patent/US9779644B2/en), which
  solves a linear program per chromaticity.

All need per-emitter XYZ for each fixture. Cobra's two-number vector is the
analytical, tune-by-eye counterpart.

## Sources

- [Chauvet COLORdash Par H7X photometrics report](https://es.chauvetprofessional.com/wp-content/uploads/2022/11/COLORdash_Par-H7X_Photometrics_Report.pdf)
- [Chauvet COLORdash Par-H12XIP photometrics report](https://www.chauvetprofessional.com/wp-content/uploads/2022/11/COLORdash-Par-H12XIP_Photometrics-Report.pdf)
- [LUXEON C Color Line datasheet DS144](https://otmm.lumileds.com/adaptivemedia/f5fbe66cb9d857d62d895f92b8d6be3cc5919925)
- [LUXEON Rebel Color datasheet DS68](https://otmm.lumileds.com/adaptivemedia/73c0bbb3dad3f9c1782bdc33f0d654e8ce3a507e)
- [LED Engin LZ4-00MA00 datasheet](https://datasheet.chipsmall.com/LZ4-00MA00-0000/616866.pdf)
- [Osram OSLON SSL LA CP7P datasheet](https://look.ams-osram.com/m/3547935c3b17fb24/original/LA-CP7P.pdf)
- [Robe Robin ParFect 150 RGBA GDTF description](https://raw.githubusercontent.com/heliostate/OpenGDTFLibrary/main/unpackedGDTFs/Robe/Robe@Robin_ParFect_150_RGBA/description.xml)
- [SaikoLED: 7-channel LZ7 with CIE color](https://blog.saikoled.com/post/120555513998/new-7-channel-lz7-led-with-full-cie-luv-color-and)
- [SaikoLED TeensyLED source](https://github.com/saikoLED/TeensyLED)
- [grandMA3 color picker](https://help.malighting.com/grandMA3/2.5/HTML/operate_color_picker.html)
- [GDTF specification](https://github.com/mvrdevelopment/spec/blob/main/gdtf-spec.md)
- [ETC Eos ColorTools v2.3.0](https://www.etcconnect.com/uploadedFiles/Main_Site/Documents/Public/Video_Tutorial/Eos_Family_ColorTools_v2.3.0revA.pdf)
- [Hog 4 colour matching](https://www.etcconnect.com/webdocs/Controls/HOG/HTML/en/sect-colour_matching.htm)
- [Afterglow color.clj](https://github.com/brunchboy/afterglow/blob/master/src/afterglow/effects/color.clj)
- [Finlayson et al., metamer sets for LED illuminators](https://ueaeprints.uea.ac.uk/48818/1/josaa_31_7_1577_publisher.pdf)
- [US 9,779,644 B2](https://patents.google.com/patent/US9779644B2/en)
