# Ctrl+Shift+Q adds to the export queue

*2026-12-31*

Adding the selection to the export queue was on the roadmap with its
key not chosen yet. **Ctrl+Shift+Q** does it, without opening the
sheet, using the sheet's choices as they stand, as Ctrl+E exports with
the last settings. Q alone is already Retouch's alternate key, so the
chord takes both modifiers and no other action holds it.

The handler follows Ctrl+E's gating: no sheet is up, a frame is
selected, and nothing is busy or being sent. A held key is one press.
The queue's own checks still run, so a mark or profile that does not
serve, or a subfolder that is not one, puts the sheet up with the
reason, as the Add to queue button does. It is a rebindable action in
the Files, menus, and help group of the keys table.
