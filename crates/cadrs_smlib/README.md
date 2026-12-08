# cadrs_smlib

SMLib's ASCII model files, as NVIDIA's usd-brep (Apache-2.0) writes them, on `cadrs_kernel`.
This crate doesn't depend on Bevy.

- `smb` reads B-reps (`.smb`), parts (`.smp`: curves, surfaces and B-reps) and bare curves and
  surfaces (`.smc`, `.sms`) into the kernel's bodies, curves and surfaces: `read`, `read_brep`,
  `read_part`, `read_curve`, `read_surface`. A `Brep` also carries the file's edges' middles
  and ends and its faces' centroids, which SMLib's indices are matched by.
- `oracle::smb_text` writes a closed solid as an `.smb` file, for an oracle built on SMLib to
  run the same operations on.

It uses the kernel's internals (its `testkit` feature), so it is a tool beside the kernel, not
something the app depends on.

Tests: `cargo test -r -p cadrs_smlib`. The ignored ones read files named by environment
variables: `CADRS_USD_BREP` (a usd-brep checkout), `CADRS_SMB_DIR`, `CADRS_SMB`.

Attribution for the SMLib sources the kernel follows is in `NOTICE`.
