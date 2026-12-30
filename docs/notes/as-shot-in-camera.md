# As shot in camera

The camera match (§180, §181) learns a picture style as a table, over
twenty frames or more. Somebody with one raw, or who wants this frame
to start where its camera left it, has no use for that. The Light
section gains a button beside Auto, **As shot**, which sets the sliders
so the develop looks like the JPEG embedded in that raw.

## Sliders, not a table

One frame shows few colors. A table fitted on it would guess the rest,
which is why a group needs its twenty frames. A slider is a broad move,
and one the frame says nothing about can be left at its default. The
result is also an ordinary edit: nothing new is stored, exported, or
drawn, and it is dragged on from like any other.

## The fit

`greycard_engine::as_camera` develops the raw as the camera match does
and lays the JPEG over it. It then searches the sliders in turn, halving
the reach each round, with the finish's own pixel function, so the
picture itself is rendered only to register it.

The sliders: Light's seven, Saturation and Vibrance, the mixer's eight
bands, and the three grading wheels. The wheels came from measuring.
Without them every test frame, all Nostalgic Neg., was left less yellow
than the camera in its lights, which is what that simulation is. They
are searched across and up, since a hue does nothing at a wheel's
center. The two color curves were tried beside them and in their place,
and gained next to nothing. A camera's black and white is told as the
camera match tells it (`greycard_match::mono`) and fitted with the
conversion's weights in the color's place.

## Where it looks

The first version took the camera match's block pairs: 24 px, flat on
both sides, unclipped. Its own error came out at 0.002 to 0.004 in
chroma, and the pictures were still plainly off. The rule that serves
forty frames fails one. Trees, houses, and boats are texture, so of the
colorful parts of three frames in eight it saw 1 to 3 %, and a slider
for a color it had not seen stayed where it was.

It now takes 8 px cells from all over the picture, textured or not, and
finishes each as four quarters. The cells are sorted by the camera's
color, and of each color as many are taken as the root of how often it
comes, some 1000 in all (2000 for the table below), so a sky does not outvote a boat. Only what is
all white, all black, or a color of under eight cells is left out.

Two more things held the color back. A slider's whole travel cost a ΔE
of 0.001, which is more than a small area gains by a band moved for it;
it is a tenth of that now, enough to keep a band the frame does not show
at its default. And lightness counts 0.3 of color in the error, since
Exposure is easily moved after and a color is not.

Measured apart from the fit, on exports at 4416 px in 16 px cells: the
mean chroma error in Oklab where the camera's chroma is over 0.05, and
the mean lightness error of the whole picture. Ten X-Trans raws at
Nostalgic Neg.; the frames marked * had been edited after the first
version's fit.

| | color: defaults | first | now | lightness: defaults | first | now |
|---|---|---|---|---|---|---|
| DSCF1254 | 0.0183 | 0.0145 | 0.0031 | 0.022 | 0.009 | 0.009 |
| DSCF1332* | 0.0214 | 0.0117 | 0.0053 | 0.016 | 0.010 | 0.011 |
| DSCF1733 | 0.0159 | 0.0092 | 0.0045 | 0.029 | 0.014 | 0.012 |
| DSCF1746 | 0.0061 | 0.0025 | 0.0019 | 0.029 | 0.008 | 0.010 |
| DSCF1866 | 0.0234 | 0.0096 | 0.0062 | 0.025 | 0.012 | 0.012 |
| DSCF1899 | 0.0251 | 0.0061 | 0.0048 | 0.020 | 0.009 | 0.009 |
| DSCF1901* | 0.0299 | 0.0065 | 0.0051 | 0.022 | 0.009 | 0.010 |
| DSCF1906 | 0.0206 | | 0.0031 | 0.029 | | 0.008 |
| DSCF1929 | 0.0131 | | 0.0073 | 0.015 | | 0.009 |
| DSCF1930 | 0.0181 | 0.0104 | 0.0070 | 0.016 | 0.019 | 0.011 |

A free map from the develop's color to the camera's, each cell given the
median of its 24 nearest, leaves 0.0014 to 0.0049 on the eight frames it
was tried on: about the floor for anything that moves colors alone. What
is left over that is past these sliders. Not measured: other makers and
other styles, and a camera's black and white on a real raw.

## Its time

The first version that looked everywhere took 14.6 s a frame on a laptop
of ten used cores (i7-1360P, no GPU), over the ten frames; it takes 4.3 s
now.

- The develop, 5.8 s to about 1.4: the mosaic binned
  (`greycard_core::develop::reduced`, still over 2048 px here) and no
  automatic chromatic aberration, which was half of what was left and
  moves edges by about a pixel. Both are the fit's own develop alone.
- The search, 4.1 s to about 1.3. A hue band is priced on the cells of
  its hues, which the scene settles. Each slider is tried at four or five
  places in one pass over the cells, twice, in place of nine passes one
  after another: a pass that short was mostly threads waiting on the
  slowest, which gets worse with cores of two speeds. And 1000 cells fit
  as well as 2000.
- Laying the JPEG over, 1.9 s to 0.9 to 1.4: the JPEG averaged down
  first, and the pixels' conversions spread over the threads, which the
  camera match gains from too, with the same numbers out.
- Two renders fewer: the first was made twice, and the last only
  confirmed the search's own error.

On exports the mean color error of the ten goes from 0.0044 to 0.0046,
lightness from 0.0106 to 0.0107, and the two pictures sit 0.002 apart.
Not measured on a Mac.

## Noise

The cells' means hold no noise, so nothing in the error says when a
slider brings it up. Two did, on ISO 1000 raws. The mixer set neighbors
apart, orange's luminance to -0.17 and yellow's to 0.38 for one sky
between the two, and the noise's wander across the hues became light and
dark blotches. And a raised Saturation raises the color noise, which no
denoiser had touched, since none runs by default, while the camera takes
it out of its JPEG.

So two neighboring bands' luminances cost by the square of the gap
between them, 0.01 for a slider's whole reach. Their hues and
saturations, which make no blotches, cost a fiftieth of that: held as
hard, they hardly moved. Over the flattest tenth of each of the ten
frames, the spread about a 3 px blur rises over the defaults' by at most
6 % in lightness on nine, and by 19 % on DSCF1901, whose own is the
least. In chroma it goes from 9 % lower to 44 % higher.

The denoiser is left to whoever edits: turning the profiled one on with
the step was tried, and taken out, as a choice about detail and not
about color. The camera's grain effect, on in these frames, is not
imitated either: Effects has a grain.

## What it sets and leaves

It replaces every section that gives the picture its tone and color:
white balance (to As shot), Light, Film, Color, Curves, Mixer, Black and
white, Grading, Tint, Look, and Negative. A look or a curve left on
would sit on top of a match made without it. The crop, the lens, the
masks, the retouch, Detail, and Noise stay, and so do the camera profile and
the display curve, which the fit is made on.

## The button

A press is one history step, labeled `As shot in camera`, and the
history is the way back. A switch at the top of the section came first,
its state read off the history; it said nothing the history does not,
and took a row over the sliders. The button is dimmed while the fit
runs, and a frame left meanwhile lets its answer go.
