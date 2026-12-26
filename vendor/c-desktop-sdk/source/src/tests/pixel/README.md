# Experimental shared pixel records (Sophia t444)

The [version 1 contract](../../../spec/sophia-shared-pixel-memory.md) and
[KDL](../../../spec/sophia-shared-pixel-memory-v1.kdl) define the records.
The shared files in `spec/golden/` contain 1,755 records, 35 layouts and
86 admissions. The [draft 3 manifest](manifest.md) and three files in this
directory preserve the earlier independent C fixtures. Both sets run.

Run `make check-pixel-codec` or the regular `make check`. The tests use
only the private archive. No SDK header, connection negotiation, grant,
mapping, release or publication path depends on these records.

- `pixel-records.tsv` has 70 valid records and 634 refusals. Literal
  bytes were packed from the draft fields independently of the C codec.
  The separate decimal columns supply expected field values and encoder
  inputs. The test checks every valid prefix for truncation, compares
  each field on decode, compares all bytes on encode and checks that
  failure preserves outputs. Only applications can reuse storage.
- `pixel-layout.tsv` gives wire slot extents and source lengths, before
  host allocation or accounting rounding. Do not round wire offsets to
  the source charge unit.
- `pixel-admission.tsv` isolates image size, damage and generation checks.
  A valid record may still fail these checks. Live grant limits, ownership,
  serial order, settlement and Engine withdrawal require state elsewhere.

For a separately authored set with the same columns, run
`build/pixel_codec_test records.tsv layout.tsv admission.tsv external`.
This skips only the fixed corpus counts. Record tests must still match
both ways. The C and Rust implementations are independent. Compare both
against both sets before drawing a conclusion about interoperability.

For Sophia's shared version 1 tables, use
`build/pixel_codec_test records.tsv layout.tsv admission.tsv shared`.
The layout table marks a refusal with `reject` and `-` in its last two
columns. The admission table uses `reject` in its last column. Success
requires positive byte counts. The original draft 3 and external tables
keep their numeric zero convention.

## Application channel

Sophia 769925c1e adds the read-only file `pixel-channel-v1`. Select
`PX_CHANNEL_FILE` on an application connection. The 160-byte Channel,
Ready and Closed records use SAW1 framing. Channel contains fixed image
grant ceilings. It carries no live balance or access rights. The endpoint
is a single ASCII name with an explicit length and zero padding. A
64-byte name has no trailing NUL. The codec copies it into the record.
It does not open the endpoint or track the current state across reads.

The Rust codec in `sophia_shell_protocol::pixel_ring` uses
`Family::Channel`. Both codecs check the same Sophia tables in shared
mode, including 541 new rows (29 accepted and 512 refused). The local
test also has three literal controls for builds without Sophia's tables.
There is no change to the pinned role protocols or host admission.
