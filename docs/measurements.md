# Measurements and units

OccluView works in millimeters. STL, PLY, OBJ, and OFF do not establish a
trusted physical unit, so their numbers are read as millimeters. GLB declares
meters, but scanner exports also use millimeter numbers. An ambiguous GLB keeps
its coordinates and carries a persistent unit warning.

For an ambiguous GLB layer, use the layer's context menu to confirm millimeters
or meters; unitless STL, PLY, OBJ, and OFF layers are always read as
millimeters and offer no unit decision. The size recommendation belongs to that
layer's original import bounds and is advisory. Only the explicit decision
changes scale; confirming meters applies ×1000 in the layer's local frame. The
decision also updates pieces of that same source in the current scene, with one
Undo step; other scenes remain independent. The layer's translation and
original import bounds are preserved; the geometry scales about the layer
origin. Undo restores the previous interpretation and scale, and repeating a
confirmation does not apply it twice.

An operator decision is recorded separately from format-declared certainty. The
layer list marks each layer whose units are unresolved, and its context menu
offers millimeters or meters.

Exported STL/PLY/OBJ geometry has the layer's current transform baked in,
including any confirmed unit scale; these formats record no unit, so a re-import
reads the coordinates as millimeters.

## Deviation

The summary uses measured vertices: the mean absolute deviation, the RMS, the
signed median, the 95th percentile of the absolute values, and the share with
absolute value at or below the selected tolerance. Each finite measured vertex
has weight one.
Remeshing the same surface can therefore change the summary without changing
its physical shape.

Search-candidate residual evidence uses its own area-weighted population. It is
separate from this vertex-weighted deviation summary; their RMS and percentile
values need not agree.

The maximum is the largest absolute deviation over the finite measured moving
vertices; it is not a certified continuous-surface maximum. Unmeasured vertices
are excluded and counted by cause; non-finite readings are counted as unusable.
If fewer than 32 finite measured vertices remain, the summary is absent.
Absence does not mean zero deviation or perfect alignment.

The heatmap smooths a copy of the measured field for display. Statistics retain
the raw readings. Display smoothing uses three triangle-edge neighborhood
passes after coincident positions are joined; its physical radius depends on
the tessellation. A smooth image does not establish measurement accuracy.

## Contacts

Contact area is approximate: each triangle contributes its area multiplied by
the fraction of its three corners marked as touching. A corner counts as
touching when its signed value is at or below 0.02 mm; penetration of any depth
counts. This does not clip an exact contact contour through every triangle. The
reported negative-X and positive-X portions assign each touching triangle's
whole contribution to the negative-X portion when its centroid's X is below the
mean of the subject's finite vertex positions and to the positive-X portion when
it is at or above that mean, rather than clipping at that plane or using
anatomical left/right reference. Rotating or mirroring a scan can change that
split.

Positive gaps use Euclidean closest-point distance. Negative penetration uses
the displacement projected onto the closest triangle's normal; near an edge,
its magnitude can be smaller than the Euclidean distance. A normal offset inside
the 0.001 mm sign tolerance reads as a gap, so only deeper penetration is
negative. It is a local normal-depth estimate, not a signed distance field.

Contact color is a display ramp over the signed field. Stops are defined in
sRGB, converted to Oklab, and interpolated in Oklab; the field is interpolated
linearly across each triangle and the ramp is applied per fragment. Contacts
mode paints only the contact band; Approach mode paints the wider proximity
band. The penetration-depth control rescales the depth side only; the gap side
keeps its band.

Penetration and contact colors describe geometry in millimeters. They do not
measure physical force. Comparisons require known units, a consistent pose and
sampling policy, and a suitable reference for the intended use.
