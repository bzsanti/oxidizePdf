# JPX oracle data (#950, P1)

Dev-side verification data for the in-house JPEG 2000 (JPX) decoder. **No corpus
bytes are committed here** — `data/` is gitignored; regenerate it with:

```sh
dev-tools/jpx/download.sh        # 76 files, each verified against manifest.json
```

## What this is

| Kind | Files | Role |
| --- | --- | --- |
| Conformance codestreams | `data/input/p0_01..16.j2k`, `p1_01..07.j2k` | T.803 / ISO 15444-4 electronic-attachment bitstreams (Profile-0 = reversible 5/3 wavelet) |
| Committee references | `data/baseline/c1p0_*_N.pgx`, `c1p1_*_N.pgx` | Class-1 expected decodes (PGX, one file per component) |
| Tolerance tables | `data/T-REC-T.803-202402-I.pdf` | Annex C tables C.1–C.7 (peak/MSE bounds) |

Sources and provenance are pinned in `manifest.json`: upstream mirror
`uclouvain/openjpeg-data` at commit
`39524bd3a601d90ed8e0177559400d23945f96a9`, whose conformance files are the
committee attachment of Rec. ITU-T T.803 (V3, 02/2024)
([handle](https://handle.itu.int/11.1002/2000/6179)), licensed for JPEG 2000
conformance testing (see `input/conformance/COPYRIGHT` upstream). ITU's download
surface is a login-gated SPA, so the mirror commit is the stable fetch target
and the ITU handle is the authority of record.

Naming note: T.803 text writes references as `c1p0_01-0.pgx`; the upstream repo
corrected the attachment filenames to `c1p0_01_0.pgx`. This directory uses the
repo spelling (verified against `openjpeg-data` `VERSION.txt`).

## P1 acceptance set

Table C.6 (Class 1, Profile-0) marks 13 codestreams bit-exact
(Peak = 0, MSE = 0 for every component). Feature analysis with `opj_dump`
(2026-12-23, re-verified field by field 2026-12-24 against T.800 Tables
A.13–A.28) showed those 13 collectively demand progression orders beyond
RLCP, up to 256 tiles, 257 components and the EBCOT options
SBYS/RESET/VSC/BTNS — beyond the "single tile, full EBCOT" P1 scope agreed
in #950. The maintainer decision (2026-12-23, revised 2026-12-24) therefore
gates **P1** on the five committee streams that exercise the agreed scope —
single tile, lossless 5/3 (no-quantization reversible steps), LRCP/RLCP,
1–3 layers, one RCT case, plus the bounded EBCOT/packet options they carry
(SOP/EPH markers, TERM, SEGSYM, explicit precinct sizes, the `NL=0`
no-DWT path):

`p0_01, p0_11, p0_12, p0_14, p0_16`

Re-verification corrections to the original record: `p0_09` left the gate —
it carries the irreversible 9/7 transform (`qmfbid=0`) and expounded
quantization, so it is P2 territory regardless of its bit-exact tolerance;
`p0_01`/`p0_16` are RLCP (not LRCP), `p0_11` is PRT+EPH with `SEGSYM` and
`NL=0` (not SOP/FPF), `p0_12` is SOP with code-block `TERM` (not EPH).

The other eight bit-exact streams (each one's blocking feature is listed in
`deferred_p2_features` in `manifest.json`) join P2 acceptance. `p0_04`,
`p0_05`, `p0_06` carry nonzero Cclass-1 tolerances (lossy 5/3 quantization /
RROI content) and `p1_*` are irreversible 9/7: all P2 territory regardless.

## P2 acceptance set (2026-12-29)

Implemented in `oxidize-pdf-core/src/parser/filter_impls/jpx/` on branch
`feat/issue-950-jpx-p2-97` (dev-side decision 2026-12-29: full Part-1 core,
order 9-7 -> multi-tile -> progressions; gate = `p0_09` bit-exact + T.803
tolerances on `p1_*`, OpenJPEG 2.5.0 as dev-side adjudicator only).

Bit-exact against C.6/C.7 committee references:

- `p0_09` (9-7 irreversible + expounded quantization), `p0_03` (PCRL + POC +
  4x4 sub-sampling + RGN + TLM/CRG), `p0_07` (256 tiles + POC across two
  tile-parts), `p0_10` (2x2 tiles + RCT + 4x4 sub-sampling + header-only
  tile-part), `p0_15` (RPCL + POC + RGN + signed + QCC + COM).
- `p1_02`, `p1_04`, `p1_06` (Profile-1 9-7 + ICT + PPT/TLM, within T.803 C.7
  peak/MSE bounds).
- Real-world `pdfium-123-rlcp-97.jp2`, `pdfium-frc-10-view-c-rlcp-97.jp2`
  and `preserve-balloon-a1b-rpcl-97.jp2` (pinned raster SHA-256 in
  `oxidize-pdf-core/tests/jpx_adversarial_test.rs`).

Adjudicator-gated exception: `p0_06` (12-bit, sub-sampled, RGN in main and
tile-part headers) decodes byte-exact to OpenJPEG 2.5.0's output, but
OpenJPEG itself differs from the C.6 reference PGX on that stream (peak 367 /
MSE 2645.8 on comp 0), so its raster is pinned against the OpenJPEG digest.

Remaining Unsupported in Part-1 core: `LAZY` selective arithmetic coding
bypass (T.800 D.6) — blocks `p1_03` and `p1_05`, both marked `#[ignore]` with
that reason in `decoder.rs` tests — and high-throughput Part-15 (`cblksty`
bits 6/7), Part-2 (`Rsiz` high bit) and non-implied ROI styles (`Srgn != 0`).

## OpenJPEG binary (Tier 1 adjudicator)

`sudo apt-get install libopenjp2-tools` (2.5.0 on noble). The Ubuntu build ships
`opj_decompress` (not the `j2k_to_image` alias of the wiki). Reference
comparison recipe:

```sh
opj_decompress -i data/input/p0_01.j2k -o out_%d.pgx
cmp <(tail -n +2 'out_%d_0.pgx') <(tail -n +2 data/baseline/c1p0_01_0.pgx)
```

Verified 2026-12-23 on this machine: OpenJPEG 2.5.0 reproduces the committee
references bit-exactly for `p0_01` and `p0_03` (signed 4-bit), so Tier-1 and the
attachment agree before our own decoder is judged against them. OpenJPEG is a
**dev/CI-side binary adjudicator** only — never a crate dependency, same policy
as qpdf/pdfium in T1/T3 and the `no-native-dependencies` gate.

## Relation to the other tiers

- **Tier 2** (differential, pure-Rust cross-check): `hayro-jpeg2000` and peers as
  dev-dependencies of the harness under this directory (M4), disagreements
  arbitrated here.
- **Tier 3** (constructed ground truth): known-pixel synthetic streams; expected
  output is a priori, the only tier where that is true.
