# The camera's preview on a key

Develop shows the JPEG inside the raw on Ctrl+Shift+Y and from
View > Camera preview, as it shows the Original on the backslash. It was
asked for on pixls (2026-12-13), and it is what the As shot button
is judged against.

It is the Original's on and off (`panel/original.rs`) with another
picture: the edit's picture on the GPU is kept and put back, so the way
back develops nothing where the edit had settled, and whatever turns the
Original off, a key, a change, another frame, turns this off too. The
drawing is the stand-in's (`panel/cull.rs`), which already lays a camera
JPEG out as the develop's footprint, so the zoom means the same in both.

What differs from the stand-in:

- It is always the JPEG inside the raw. A stand-in takes the edit's own
  picture for an edited frame, and the JPEG beside the raw where there
  is one; neither is the preview.
- The picture is whole, without the edit's crop. A zoomed view keeps its
  place through the crop, both ways.
- Zoomed in, the full-size JPEG is decoded, on a network mount too,
  since no develop is coming to replace the copy.

Ctrl+Y was the first thought and is Redo's. Ctrl+Shift+Y was free and
sits with Y and Shift+Y; the Keyboard page rebinds it.
