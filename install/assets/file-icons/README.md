# File-type icon sources

`occluview-3d.ico` is what the Windows installers ship: the multi-resolution
icon for `.stl`, `.ply`, `.obj`, `.glb` and `.off` files.

`occluview-3d.svg` is the drawing and the source of the per-type MIME icons the
Debian package installs. `occluview-3d-master.png` is the render the `.ico` is
built from. Nothing builds the master PNG, so it exists to regenerate the icon
at another size or color.
