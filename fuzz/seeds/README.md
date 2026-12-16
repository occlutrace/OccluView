# Fuzz seeds

The ordinary seeds are at least one minimal valid file for each seeded reader
(STL, PLY, OBJ, GLB, and OFF), small enough that libFuzzer can mutate every byte
and structured enough to start past the header check.

Without seeds, sixty seconds of mutation from random bytes spends its whole
budget rediscovering magic numbers. The formats that most need coverage are the
ones furthest behind a gate: GLB needs the `glTF` magic, a parseable JSON chunk
and a coherent accessor table before `gltf/accessor.rs` does any arithmetic at
all.

Each ordinary mesh seed is a valid file that `occluview-cli info` reports as 3
vertices and 1 triangle. Resource-limit seeds deliberately claim counts that
exceed the import budget and must be refused before allocation.

`fuzz/corpus/` is the accumulating working corpus libFuzzer writes into. It is
generated, gitignored, and cached between CI runs so an opt-in deep run feeds the
next one; these seeds are the floor it starts from.
