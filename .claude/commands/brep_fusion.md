we will run this current branch against the Fusion 360 Gallery's reconstruction dataset.

the dataset is Autodesk's Fusion 360 Gallery, reconstruction r1.0.1 (8625 designs: each a
sketch-and-extrude history as JSON, with the body Fusion saved after every extrude). its
licence keeps it out of this repository and CI. it is at
~/work/cadrs_fusion_dataset/data/r1.0.1/r1.0.1/reconstruction; if it is not there, download
r1.0.1.zip from https://github.com/AutodeskAILab/Fusion360GalleryDataset (docs/reconstruction.md
has the link) into ~/work/cadrs_fusion_dataset/data and unzip it.

the replayer is the crate cadrs_fusion (`cadrs-fusion replay`, its README says what it reads
and compares). if this branch does not have crates/cadrs_fusion yet, it is on the branch
claude/issue-449 (issue #449, pull request #620) until that is merged. merge it into a scratch branch cut from this one
(`scratch/fusion-on-<branch>`), never into this branch, and say that the checkout is on the
scratch branch while the run lasts. where the merge conflicts, this branch's kernel wins: it
is what we test. switch back when done.

earlier runs are in ~/work/cadrs_fusion_dataset/results (replayN.jsonl, replayN-summary.txt,
census.md); the last one is the baseline.

build and run, in release:

cargo build -r -p cadrs_fusion
./target/release/cadrs-fusion replay ~/work/cadrs_fusion_dataset/data/r1.0.1/r1.0.1/reconstruction \
  --out target/fusion/replay.jsonl > target/fusion/replay-summary.txt

(`--jobs`, `--timeout`, `--limit n` and `--only <id>` as needed; `cadrs-fusion gallery
<design.json>` replays one design and says what became of each feature; `cadrs-fusion summary
<results.jsonl>` prints a run's summary again; `CADRS_RULES=fusion` runs the kernel at
Fusion's 1e-5 mm.)

show me the totals beside the baseline's (pass, differs, differs on the way, incomplete, other
faces, partly, and any crash or timeout), the time of the passing designs beside the
baseline's, and every design whose result changed either way, grouped by what went wrong.

for each group say whether it is our kernel, the replayer or the dataset. fix the kernel's
that are quick, on this branch, each with a test that needs no dataset file; list the rest for
the work list. rerun the designs that changed (`--only`) after a fix.

copy the run's jsonl and summary to ~/work/cadrs_fusion_dataset/results as the next replayN.
