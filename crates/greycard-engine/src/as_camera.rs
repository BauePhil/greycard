//! As shot in camera: the sliders that bring one raw's develop to the
//! JPEG its camera embedded.
//!
//! The camera match ([`crate::camera_match`]) fits a table over some
//! forty frames of one picture style; one frame cannot support a table,
//! since it shows few colors and the table would guess the rest. The
//! sliders can be fitted on one: each is a broad move, and one the frame
//! says nothing about is held at its default. What comes out is an
//! ordinary edit, to be dragged on from.
//!
//! The camera's JPEG is laid over the develop as the camera match lays
//! it, but its flat blocks are not what the fit is made on: a match has
//! forty frames to find a boat's orange flat in, and one frame has the
//! boat. Small cells are taken from all over the picture, textured or
//! not, evenly over the colors in it, and the search runs the finish's
//! own pixel function over them, the picture itself rendered only to lay
//! the JPEG over it.

use std::collections::BTreeMap;
use std::path::Path;

use greycard_edit::grading::Wheel;
use greycard_edit::lens::LensMode;
use greycard_edit::mixer::BANDS;
use greycard_edit::{Edit, Grading, Light, Section};
use greycard_match::Picture;
use greycard_match::color::{decode3, encode3, oklab};
use greycard_match::pairs::{block_means, block_stats};
use greycard_render::profile_tone::ProfileTone;
use greycard_render::{export, finish};
use rayon::prelude::*;

use crate::camera_match::{LONG_EDGE, Laid, camera_jpeg, lay_with_render, settings};
use crate::worker::FrameDevelop;

/// What the camera's rendering stands in the place of: every section
/// that says how the picture's tone and color look. The rest (the crop,
/// the lens, the camera profile, the display curve, the masks, the
/// retouch, the detail) is left as the edit has it, and the fit is made
/// on the profile and the curve the edit names.
pub const SECTIONS: &[Section] = &[
    Section::Look,
    Section::Negative,
    Section::WhiteBalance,
    Section::Light,
    Section::Film,
    Section::Color,
    Section::Curves,
    Section::Mixer,
    Section::BlackWhite,
    Section::Grading,
    Section::Tint,
];

/// `onto` with the rendering ([`SECTIONS`]) of `from`.
pub fn with_rendering(from: &Edit, onto: &Edit) -> Edit {
    let mut out = onto.clone();
    for section in SECTIONS {
        section.copy(from, &mut out);
    }
    out
}

/// A cell's side in pixels at the export's size.
const CELL: usize = 8;
/// The cells a fit is made on, about.
const CELLS: f32 = 1000.0;
/// The fewest cells a fit is made on.
const MIN_CELLS: usize = 100;
/// How finely the camera's colors are told apart when the cells are
/// taken: the steps in Oklab's lightness, and in its a and b.
const COLOR_STEPS: [f32; 3] = [0.15, 0.03, 0.03];
/// The fewest cells of a color for it to be in the picture, and not an
/// edge or a speck.
const MIN_OF_A_COLOR: usize = 8;
/// What a difference in lightness counts for beside one in color. The
/// color is what the fit is for: Exposure is easily moved after it.
const LIGHTNESS: f32 = 0.3;
/// The rounds of the search, each slider's reach halved every round.
const ROUNDS: usize = 5;
/// Where a slider is tried about the place it stands at, in reaches, and
/// what is left of the reach for each narrowing after the first.
const PLACES: [f32; 4] = [-0.75, -0.25, 0.25, 0.75];
const NARROWED: f32 = 0.25;
const NARROWINGS: usize = 2;
/// The ΔE a slider's whole travel costs: enough that a hue band the
/// frame does not show stays at its default, and no more, since a cost
/// that is felt leaves the small areas' colors where they were.
const TRAVEL_COST: f32 = 0.0001;
/// The ΔE two neighboring hue bands a whole reach apart cost, falling
/// with the square of the gap. A flat area's noise wanders across hues,
/// so luminances pulled apart turn it into light and dark blotches,
/// which the cells' means do not show the search.
const LUMINANCE_APART_COST: f32 = 0.01;
/// The same for a band's hue and saturation, which make no blotches.
const COLOR_APART_COST: f32 = 0.0002;

/// One slider of the search.
struct Slider {
    get: fn(&Edit, usize) -> f32,
    set: fn(&mut Edit, usize, f32),
    band: usize,
    /// Its default, which the cost pulls toward.
    rest: f32,
    /// How far from the default the fit may take it, short of the
    /// panel's own ends.
    reach: f32,
    /// What standing a whole reach from the next band of the hue circle
    /// costs; zero for a slider that is not a band's.
    apart_cost: f32,
}

impl Slider {
    /// What standing where `edit` has it costs, as a ΔE.
    fn price(&self, edit: &Edit) -> f32 {
        let at = (self.get)(edit, self.band);
        let apart = if self.apart_cost > 0.0 {
            (at - (self.get)(edit, (self.band + 1) % BANDS)) / self.reach
        } else {
            0.0
        };
        TRAVEL_COST * ((at - self.rest) / self.reach).abs() + self.apart_cost * apart * apart
    }
}

macro_rules! slider {
    ($($field:ident).+ $([$band:ident])?, $rest:expr, $reach:expr $(, $apart:expr)?) => {
        Slider {
            get: |e, _band| slider!(@at e _band $($field).+ $([$band])?),
            set: |e, _band, v| slider!(@at e _band $($field).+ $([$band])?) = v,
            band: 0,
            rest: $rest,
            reach: $reach,
            apart_cost: 0.0 $(+ $apart)?,
        }
    };
    (@at $e:ident $i:ident $($field:ident).+) => { $e.$($field).+ };
    (@at $e:ident $i:ident $($field:ident).+ [$band:ident]) => { $e.$($field).+[$i] };
}

const LIGHT: [Slider; 7] = [
    slider!(light.exposure, 0.0, 3.0),
    slider!(light.tone.contrast, 1.0, 0.5),
    slider!(light.tone.highlights, 0.0, 1.5),
    slider!(light.tone.midtones, 0.0, 1.5),
    slider!(light.tone.shadows, 0.0, 1.5),
    slider!(light.tone.whites, 0.0, 1.5),
    slider!(light.tone.blacks, 0.0, 0.2),
];

const COLOR: [Slider; 2] = [
    slider!(color.saturation, 0.0, 0.8),
    slider!(color.vibrance, 0.0, 0.8),
];

const MIXER: [Slider; 3] = [
    slider!(mixer.hue[band], 0.0, 25.0, COLOR_APART_COST),
    slider!(mixer.saturation[band], 0.0, 0.8, COLOR_APART_COST),
    slider!(mixer.luminance[band], 0.0, 0.8, LUMINANCE_APART_COST),
];

const GREY: [Slider; 1] = [slider!(bw.weights[band], 0.0, 1.0, LUMINANCE_APART_COST)];

/// The grading wheels, searched across and up rather than by hue and
/// saturation: at the center, where they rest, a hue does nothing.
const WHEELS: [Slider; 2] = [
    Slider {
        get: |e, i| wheel_at(e, i)[0],
        set: |e, i, v| set_wheel(e, i, [v, wheel_at(e, i)[1]]),
        band: 0,
        rest: 0.0,
        reach: 0.5,
        apart_cost: 0.0,
    },
    Slider {
        get: |e, i| wheel_at(e, i)[1],
        set: |e, i, v| set_wheel(e, i, [wheel_at(e, i)[0], v]),
        band: 0,
        rest: 0.0,
        reach: 0.5,
        apart_cost: 0.0,
    },
];

fn wheels(grading: &mut Grading) -> [&mut Wheel; 3] {
    [
        &mut grading.shadows,
        &mut grading.midtones,
        &mut grading.highlights,
    ]
}

fn wheel_at(edit: &Edit, i: usize) -> [f32; 2] {
    let wheel = [
        edit.grading.shadows,
        edit.grading.midtones,
        edit.grading.highlights,
    ][i];
    let (up, across) = wheel.hue.to_radians().sin_cos();
    [wheel.saturation * across, wheel.saturation * up]
}

fn set_wheel(edit: &mut Edit, i: usize, [across, up]: [f32; 2]) {
    let saturation = across.hypot(up);
    *wheels(&mut edit.grading)[i] = if saturation < 1e-4 {
        Wheel::default()
    } else {
        Wheel {
            hue: up.atan2(across).to_degrees().rem_euclid(360.0),
            saturation,
        }
    };
}

/// The sliders a frame is fitted with: the light, and the color's or,
/// for a camera's black and white, the conversion's weights.
fn sliders(monochrome: bool) -> Vec<Slider> {
    let banded = |set: &'static [Slider], bands: usize| {
        (0..bands).flat_map(move |band| set.iter().map(move |s| Slider { band, ..*s }))
    };
    let mut all: Vec<Slider> = LIGHT.into_iter().collect();
    if monochrome {
        all.extend(banded(&GREY, BANDS));
    } else {
        all.extend(COLOR);
        all.extend(banded(&MIXER, BANDS));
        all.extend(banded(&WHEELS, 3));
    }
    all
}

/// A cell as the search reads it.
struct Cell {
    /// The means of its quarters, linear in the working space, before the
    /// finish, and of the guide plane there, which the tone sliders read.
    quarters: [([f32; 3], Option<f32>); 4],
    /// The camera's mean, in Oklab.
    camera: [f32; 3],
}

/// A frame ready to be searched over.
struct Cells {
    cells: Vec<Cell>,
    range: [f32; 2],
    source: finish::Source,
    tone: Option<ProfileTone>,
}

/// How far apart two colors in Oklab are to the fit ([`LIGHTNESS`]).
fn distance(a: [f32; 3], b: [f32; 3]) -> f32 {
    ((LIGHTNESS * (a[0] - b[0])).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

impl Cells {
    /// What the finish reads over each of `places`, whose means in the
    /// camera's JPEG are `camera`.
    fn of(
        developed: &FrameDevelop,
        laid: &Laid,
        places: &[usize],
        camera: &[[f32; 3]],
        plain: &Edit,
    ) -> Result<Self, String> {
        // The guide is read only for an edit whose tone sliders act.
        let mut toned = plain.clone();
        toned.light.tone.shadows = 1.0;
        let scene = developed
            .scene(&toned, &settings())
            .map_err(|e| e.to_string())?;
        let (width, height) = (scene.image.width, scene.image.height);
        let quarters =
            |data: Vec<[f32; 3]>| block_stats(&Picture::new(width, height, data), CELL / 2).0;
        let guide = scene
            .guide
            .map(|g| quarters(g.into_iter().map(|v| [v; 3]).collect()));
        let scene_means = quarters(scene.image.data.as_chunks::<3>().0.to_vec());
        let (across, quarters_across) = (laid.laid.width / CELL, width / (CELL / 2));
        Ok(Self {
            cells: places
                .iter()
                .zip(camera)
                .map(|(place, &camera)| {
                    let (row, col) = (2 * (place / across), 2 * (place % across));
                    Cell {
                        quarters: [(0, 0), (0, 1), (1, 0), (1, 1)].map(|(down, right)| {
                            let i = (row + down) * quarters_across + col + right;
                            (scene_means[i], guide.as_ref().map(|g| g[i][0]))
                        }),
                        camera: oklab(camera),
                    }
                })
                .collect(),
            range: scene.range,
            source: developed.source(),
            tone: developed.profile_tone(plain),
        })
    }

    /// `edit` baked for the finish.
    fn baked(&self, edit: &Edit) -> finish::Baked {
        finish::Baked::global(edit, self.source).with_profile_tone(self.tone.clone())
    }

    /// The colors `global` gives the cells at `which`, in Oklab.
    fn finished(&self, global: &finish::Baked, which: &[usize]) -> Vec<[f32; 3]> {
        let to_out = export::Space::Srgb.matrix();
        which
            .par_iter()
            .with_min_len(64)
            .map(|&i| {
                let mut mean = [0.0f32; 3];
                for (scene, guide) in &self.cells[i].quarters {
                    let guide = guide.map(|g| (g, self.range));
                    let out = decode3(finish::finish_pixel_with(
                        *scene,
                        global,
                        &[],
                        0.0,
                        None,
                        None,
                        guide,
                        None,
                        None,
                        &to_out,
                    ));
                    for (m, v) in mean.iter_mut().zip(out) {
                        *m += 0.25 * v;
                    }
                }
                oklab(mean)
            })
            .collect()
    }

    /// The [`distance`]s from the camera's cells at `which` under
    /// `global`.
    fn errors(&self, global: &finish::Baked, which: &[usize]) -> Vec<f32> {
        self.finished(global, which)
            .into_iter()
            .zip(which)
            .map(|(color, &i)| distance(color, self.cells[i].camera))
            .collect()
    }

    /// The mean [`distance`] from the camera's cells under `edit`.
    fn error(&self, edit: &Edit) -> f32 {
        let all: Vec<usize> = (0..self.cells.len()).collect();
        self.errors(&self.baked(edit), &all).iter().sum::<f32>() / all.len() as f32
    }

    /// The cells `slider` moves: all of them, or for a hue band those
    /// of its hues, which the scene settles and no other slider changes.
    fn moved_by(&self, slider: &Slider, start: &Edit) -> Vec<usize> {
        let all: Vec<usize> = (0..self.cells.len()).collect();
        if slider.apart_cost == 0.0 {
            return all;
        }
        let [rest, low, high] = [0.0, -slider.reach, slider.reach].map(|by| {
            let mut edit = start.clone();
            (slider.set)(&mut edit, slider.band, slider.rest + by);
            self.finished(&self.baked(&edit), &all)
        });
        all.into_iter()
            .filter(|&i| rest[i] != low[i] || rest[i] != high[i])
            .collect()
    }

    /// `start` with `sliders` moved to where the cells sit nearest the
    /// camera's: each in turn searched about where it stands, a few
    /// places at a time. One place at a time would be a pass over the
    /// cells so short that the threads spend it waiting on each other.
    fn search(&self, start: &Edit, sliders: &[Slider]) -> Edit {
        // The exposure is free: it is the camera's own brightness, and
        // no part of a style.
        let price = |edit: &Edit| sliders[1..].iter().map(|s| s.price(edit)).sum::<f32>();
        let moved: Vec<Vec<usize>> = sliders.iter().map(|s| self.moved_by(s, start)).collect();
        let count = self.cells.len() as f32;
        let all: Vec<usize> = (0..self.cells.len()).collect();
        let mut at = start.clone();
        let mut look = self.baked(&at);
        let mut errors = self.errors(&look, &all);
        let mut best = errors.iter().sum::<f32>() / count + price(&at);
        let mut step = 0.5;
        for _ in 0..ROUNDS {
            for (s, moved) in sliders.iter().zip(&moved) {
                if moved.is_empty() {
                    continue;
                }
                let of_moved: f32 = moved.iter().map(|&i| errors[i]).sum();
                let others = errors.iter().sum::<f32>() - of_moved;
                let try_at = |&v: &f32| {
                    let mut edit = at.clone();
                    (s.set)(&mut edit, s.band, v);
                    // The wheels are in the tables, which are most of
                    // the baking; no other slider here is.
                    let look = if edit.grading == at.grading {
                        let mut look = look.clone();
                        look.light = edit.light.effective();
                        look.mixer = edit.acting_mixer();
                        look.color = edit.color;
                        look.bw = edit.bw;
                        look
                    } else {
                        self.baked(&edit)
                    };
                    let errors = self.errors(&look, moved);
                    let cost = (others + errors.iter().sum::<f32>()) / count + price(&edit);
                    Tried {
                        v,
                        cost,
                        edit,
                        look,
                        errors,
                    }
                };
                let (lo, hi) = (s.rest - s.reach, s.rest + s.reach);
                let mut about = (s.get)(&at, s.band);
                let mut reach = s.reach * step;
                let mut found: Option<Tried> = None;
                for narrowing in 0..NARROWINGS {
                    let mut places: Vec<f32> = PLACES
                        .iter()
                        .map(|p| hundredth((about + p * reach).clamp(lo, hi)))
                        .collect();
                    // The default first, to be taken over a move as good.
                    if narrowing == 0 {
                        places.insert(0, s.rest);
                    }
                    let nearest = places
                        .par_iter()
                        .map(try_at)
                        .collect::<Vec<_>>()
                        .into_iter()
                        .chain(found)
                        .min_by(|a, b| a.cost.total_cmp(&b.cost))
                        .expect("some places");
                    about = nearest.v;
                    reach *= NARROWED;
                    found = Some(nearest);
                }
                if let Some(found) = found.filter(|f| f.cost < best) {
                    for (&i, error) in moved.iter().zip(found.errors) {
                        errors[i] = error;
                    }
                    (best, at, look) = (found.cost, found.edit, found.look);
                }
            }
            step *= 0.5;
        }
        at
    }
}

/// A slider tried at a place.
struct Tried {
    v: f32,
    /// The mean error and the sliders' price.
    cost: f32,
    edit: Edit,
    look: finish::Baked,
    /// Of the cells the slider moves.
    errors: Vec<f32>,
}

/// Rounded to a hundredth, as a slider shows it.
fn hundredth(v: f32) -> f32 {
    let r = (v * 100.0).round() / 100.0;
    if r == 0.0 { 0.0 } else { r }
}

/// The edit the fit starts from: `edit`'s develop, with its rendering at
/// the defaults and nothing on it that moves a pixel or acts on a part
/// of the picture.
fn plain(edit: &Edit) -> Edit {
    let default = Edit::default();
    let mut plain = with_rendering(&default, edit);
    // The zero an older edit's exposure is counted from stays its own.
    plain.light = Light {
        baseline: edit.light.baseline,
        ..default.light
    };
    plain.adjustments.clear();
    plain.retouch = default.retouch;
    plain.detail = default.detail;
    plain.effects = default.effects;
    plain.lens_blur = default.lens_blur;
    plain.vignette = default.vignette;
    plain.grain = default.grain;
    plain.output_sharpen = default.output_sharpen;
    plain.geometry = default.geometry;
    plain.noise = default.noise;
    plain.highlight_fill = None;
    // As the camera match: it moves no flat block, and takes time.
    plain.sharpen.enabled = false;
    // Half the develop's time, for edges a cell does not show.
    plain.lens.ca_mode = Some(LensMode::Manual);
    plain
}

/// How a fit went.
#[derive(Debug, Clone, PartialEq)]
pub struct AsCamera {
    /// The edit asked for, with the camera's rendering on it.
    pub edit: Edit,
    /// How far the picture is from the camera's JPEG over the fit's
    /// cells, at the defaults and as fitted: a mean
    /// ΔE in Oklab, a difference in lightness counted at [`LIGHTNESS`].
    pub before: f32,
    pub after: f32,
    pub monochrome: bool,
}

/// `edit` with the sliders that bring the raw at `path` to the JPEG its
/// camera embedded. An error says why there is none: no JPEG in the
/// file, one that is not of the same picture, or too little of it flat.
///
/// Seconds of work, most of them the develop's.
pub fn fit(
    path: &Path,
    edit: &Edit,
    lenses: Option<&greycard_lens::Database>,
) -> Result<AsCamera, String> {
    let plain = plain(edit);
    // Binned: the cells are far coarser than what a demosaic adds.
    let (jpeg, developed) = rayon::join(
        || camera_jpeg(path).map(|jpeg| reduced(&jpeg)),
        || FrameDevelop::develop_reduced(path, &plain, lenses),
    );
    let (jpeg, mut developed) = (jpeg?, developed?);
    fit_developed(&mut developed, &jpeg, &plain, edit)
}

fn fit_developed(
    developed: &mut FrameDevelop,
    jpeg: &Picture,
    plain: &Edit,
    edit: &Edit,
) -> Result<AsCamera, String> {
    let (laid, render) = lay_with_render(developed, jpeg, plain)?;
    let camera = means(&laid.laid);
    let places = places(&laid, &camera);
    if places.len() < MIN_CELLS {
        return Err(format!("only {} cells to fit on", places.len()));
    }
    let at_places = |means: &[[f32; 3]]| -> Vec<[f32; 3]> {
        places.iter().map(|&place| means[place]).collect()
    };
    let camera = at_places(&camera);
    let first = at_places(&means(&render));
    let encoded = |means: &[[f32; 3]]| means.iter().map(|&m| encode3(m)).collect::<Vec<_>>();
    let monochrome = greycard_match::mono::is_monochrome(&encoded(&first), &encoded(&camera));
    let mut start = plain.clone();
    start.bw.enabled = monochrome;
    // From the camera's own brightness, where there is a flat block to
    // read it off; the search finds the rest.
    let offset = greycard_match::exposure::offset_stops(&laid.first).unwrap_or(0.0);
    start.light.exposure = hundredth(offset);

    let cells = Cells::of(developed, &laid, &places, &camera, plain)?;
    let before = cells.error(plain);
    // On one of the pool's own threads: from outside it each of the
    // thousand short passes would wait to be taken up.
    let found = rayon::scope(|_| cells.search(&start, &sliders(monochrome)));
    let after = cells.error(&found);
    tracing::info!(
        "as shot in camera: {} cells, correlation {:.3}, error {before:.4} to {after:.4}{}: {:?} {:?} {:?} {:?}",
        places.len(),
        laid.reg.ncc,
        if monochrome { ", monochrome" } else { "" },
        found.light,
        found.color,
        found.mixer,
        found.grading,
    );
    // A frame the defaults already bring as near keeps them.
    let (found, after) = if after < before {
        (found, after)
    } else {
        (plain.clone(), before)
    };
    Ok(AsCamera {
        edit: with_rendering(&found, edit),
        before,
        after,
        monochrome,
    })
}

/// `jpeg` averaged down by the whole number of times it is larger than
/// the fit's pictures: laying it over one reads every pixel.
fn reduced(jpeg: &Picture) -> Picture {
    match jpeg.width.max(jpeg.height) / LONG_EDGE as usize {
        0 | 1 => jpeg.clone(),
        times => {
            let (means, _, rows, cols) = block_stats(jpeg, times);
            Picture::new(cols, rows, means)
        }
    }
}

/// The linear means of an encoded picture over its cells.
fn means(picture: &Picture) -> Vec<[f32; 3]> {
    let linear = picture.data.par_iter().map(|&v| decode3(v)).collect();
    let linear = Picture::new(picture.width, picture.height, linear);
    block_stats(&linear, CELL).0
}

/// The cells the fit is made on, by their place in the grid, given the
/// camera's means. Of every color the camera shows there are as many as
/// the root of how often it does: a sky does not outvote a boat, nor a
/// boat a sky.
fn places(laid: &Laid, camera: &[[f32; 3]]) -> Vec<usize> {
    let covered = block_means(&laid.coverage, CELL);
    let mut colors: BTreeMap<[i32; 3], Vec<usize>> = BTreeMap::new();
    for (place, &mean) in camera.iter().enumerate() {
        // White and black say nothing of a color; one channel clipped
        // does, and the finish clips it too.
        let white = mean.iter().all(|&v| v >= 0.93);
        let black = mean.iter().all(|&v| v <= 0.0025);
        if covered[place] > 0.999 && !white && !black {
            let lab = oklab(mean);
            let color = [0, 1, 2].map(|k| (lab[k] / COLOR_STEPS[k]).round() as i32);
            colors.entry(color).or_default().push(place);
        }
    }
    colors.retain(|_, places| places.len() >= MIN_OF_A_COLOR);
    let roots: f32 = colors.values().map(|p| (p.len() as f32).sqrt()).sum();
    colors
        .values()
        .flat_map(|places| {
            let share = CELLS * (places.len() as f32).sqrt() / roots;
            let taken = (share.round() as usize).clamp(1, places.len());
            (0..taken).map(move |n| places[(2 * n + 1) * places.len() / (2 * taken)])
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Whether `a` and `b` have the same rendering ([`SECTIONS`]).
    fn same_rendering(a: &Edit, b: &Edit) -> bool {
        SECTIONS.iter().all(|s| s.same(a, b))
    }

    /// Patches of many colors and lights.
    fn patches() -> FrameDevelop {
        const SIDE: usize = 2 * greycard_match::BLOCK;
        let (across, down) = (24, 16);
        let mut image = greycard_core::image::WorkingImage::new(across * SIDE, down * SIDE);
        for y in 0..image.height {
            for x in 0..image.width {
                let n = (y / SIDE * across + x / SIDE) as f32;
                let part = |step: f32| (n * step).fract();
                let light = 0.18 * 2f32.powf(4.0 * part(0.618_034) - 3.5);
                let k = (y * image.width + x) * 3;
                image.data[k] = light * (0.6 + 0.8 * part(0.754_878));
                image.data[k + 1] = light * (0.7 + 0.6 * part(0.569_84));
                image.data[k + 2] = light * (0.5 + part(0.438_579));
            }
        }
        FrameDevelop::of_image(image)
    }

    fn fitted(camera: &Edit) -> AsCamera {
        let mut developed = patches();
        let jpeg = crate::camera_match::picture_of(
            &developed.finish(camera, &settings()).expect("a picture"),
        );
        let edit = Edit::default();
        fit_developed(&mut developed, &jpeg, &plain(&edit), &edit).expect("a fit")
    }

    #[test]
    fn a_camera_s_rendering_is_found() {
        let mut camera = plain(&Edit::default());
        camera.light.exposure = -0.4;
        camera.light.tone.contrast = 1.15;
        camera.color.saturation = 0.2;
        camera.grading.highlights = Wheel {
            hue: 80.0,
            saturation: 0.1,
        };
        let fit = fitted(&camera);
        assert!(!fit.monochrome);
        assert!(fit.before > 0.03, "{}", fit.before);
        assert!(fit.after < 0.006, "{} from {}", fit.after, fit.before);
    }

    #[test]
    fn a_small_area_s_color_is_not_outvoted() {
        let cell = |place: usize| {
            // One row in thirty orange, the rest blue.
            if place / 60 % 30 == 0 {
                [0.6, 0.2, 0.05]
            } else {
                [0.1, 0.2, 0.5]
            }
        };
        let (width, height) = (60 * CELL, 60 * CELL);
        let laid = Laid::over(Picture::filled(width, height, [0.5; 3]));
        let camera: Vec<_> = (0..3600).map(cell).collect();
        let places = places(&laid, &camera);
        let orange = places.iter().filter(|&&p| cell(p)[0] > 0.5).count();
        assert_eq!(orange, 120, "all there are, of {}", places.len());
        assert!((900..=1100).contains(&places.len()), "{}", places.len());
    }

    #[test]
    fn a_black_and_white_camera_gives_a_black_and_white_edit() {
        let mut camera = plain(&Edit::default());
        camera.bw.enabled = true;
        camera.light.exposure = 0.3;
        let fit = fitted(&camera);
        assert!(fit.monochrome && fit.edit.bw.enabled);
        assert!(fit.after < 0.006, "{} from {}", fit.after, fit.before);
    }

    #[test]
    fn a_camera_at_the_defaults_moves_nothing() {
        let fit = fitted(&plain(&Edit::default()));
        assert!(same_rendering(&fit.edit, &Edit::default()), "{fit:?}");
    }

    #[test]
    fn neighboring_bands_pulled_apart_cost_more_than_moved_together() {
        let price = |bands: &[(usize, f32)]| {
            let mut edit = Edit::default();
            for &(band, v) in bands {
                edit.mixer.luminance[band] = v;
            }
            sliders(false)[1..]
                .iter()
                .map(|s| s.price(&edit))
                .sum::<f32>()
        };
        assert_eq!(price(&[]), 0.0);
        assert!(price(&[(1, 0.2), (2, 0.2)]) < price(&[(1, -0.2), (2, 0.2)]));
        // The last band is the first's neighbor.
        assert_eq!(price(&[(7, -0.2), (0, 0.2)]), price(&[(1, -0.2), (2, 0.2)]));
    }

    #[test]
    fn only_the_rendering_is_taken() {
        let mut from = Edit::default();
        from.light.exposure = 1.0;
        from.geometry.angle = 3.0;
        from.detail.clarity = 0.5;
        let onto = Edit::default();
        let out = with_rendering(&from, &onto);
        assert!(same_rendering(&out, &from));
        assert_eq!(out.light.exposure, 1.0);
        assert_eq!((out.geometry, out.detail), (onto.geometry, onto.detail));
    }

    /// The fit on real raws, each named with its error before and after:
    /// `GREYCARD_AS_CAMERA=DIR cargo test -p greycard-engine --release
    /// as_camera -- --ignored --nocapture`.
    #[test]
    #[ignore = "reads the raws in GREYCARD_AS_CAMERA"]
    fn real_raws_come_nearer_their_jpeg() {
        let dir = std::env::var_os("GREYCARD_AS_CAMERA").expect("GREYCARD_AS_CAMERA");
        let lenses = greycard_lens::Store::user()
            .ok()
            .and_then(|s| s.load())
            .map(|(db, _)| db);
        let mut files: Vec<_> = std::fs::read_dir(dir)
            .unwrap()
            .map(|f| f.unwrap().path())
            .collect();
        files.sort();
        for path in files {
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            let raw = std::fs::read(&path)
                .ok()
                .and_then(|b| {
                    greycard_core::decode::style::camera_style_bytes(&b)
                        .ok()
                        .flatten()
                })
                .map(|s| s.style);
            // As the editor starts a frame: its capture's lift on it.
            let raw_edit = Edit {
                lift: FrameDevelop::develop(&path, &plain(&Edit::default()), lenses.as_ref())
                    .unwrap()
                    .lift(),
                ..Edit::default()
            };
            let started = std::time::Instant::now();
            match fit(&path, &raw_edit, lenses.as_ref()) {
                Ok(f) => println!(
                    "{name}: {:.4} -> {:.4}{} in {:.1} s {raw:?}\n  {:?}\n  {:?}\n  {:?}\n  {:?}",
                    f.before,
                    f.after,
                    if f.monochrome { " mono" } else { "" },
                    started.elapsed().as_secs_f32(),
                    f.edit.light,
                    f.edit.color,
                    f.edit.mixer,
                    f.edit.grading
                ),
                Err(e) => println!("{name}: {e}"),
            }
        }
    }
}
