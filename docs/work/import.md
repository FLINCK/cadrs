# Import (other CAD programs' files: `cadrs_cadmpeg`, `cadrs_cadir`, `cadrs_fusion`, `cadrs_sldprt`)

## CATIA

### ☐ A CATIA part imports with no history and no solid
`cadrs-cadir target/corpus/nist/x/nist_ctc_02_asme1_rc_ct5290_ra.CATPart` (NIST's CTC-02, not in
git): 0 of 80 features built, the saved body 2 faces of 273.5 mm².

- **Wanted:** the part as a cadrs document of sketches, extrudes, holes, drafts, fillets and the
  shell, in the file's order.
- **Done when:** the document's body is within 4e-6 of the file's own STEP twin, 47106816.176
  mm³ and 2480623.935 mm² (brep-bench's `integration/nist-ctc-02`).
- **Known:** the reader is cadmpeg's CATIA codec, worked on in our fork
  (https://github.com/netrondev/cadmpeg, branch `catia`, checkout `~/work/cadmpeg`; its
  `LEGAL.md` allows only the bytes of files we may hold and public information). At `e7fc5239`
  it states the 80 features' kinds (17 extrudes, 10 holes, 9 drafts, 5 fillets, a shell, a
  split, 21 datums, 12 untyped) with every profile, pick and value unread: 0 sketches, 0
  parameters. The names are in the file's records (`EdgeFillet_Radius`, `Draft_Angle`, about
  100 of `Sketch`). `cadrs_cadir` builds sketches on planes, extrudes and revolves; holes,
  drafts, fillets, shells and splits are listed as not imported.
- **Open:** why the saved solid is not read (the part has 635 faces).
