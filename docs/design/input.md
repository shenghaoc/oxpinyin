# Input: keys, parsers and the key matrix

Status: **reference** · Pin: libpinyin `074a2219` (2.11.92)

The `input` module turns typed bytes into phonetic keys.
This file describes its structures and algorithms and how each one relates to the pin.
Pin citations are `file:line` under `src/` at `074a2219` unless another root is named.
oxpinyin citations name items.
Differences from the pin follow the [compatibility policy](../findings/compatibility-policy.md).

```mermaid
flowchart TB
    bytes[typed bytes] --> mode{parse mode}
    mode -->|full pinyin| sg[SegmentGraph<br/>all admissible keys]
    sg --> pick[fewest_keys<br/>selected path]
    mode -->|double pinyin, zhuyin| scheme[scheme parser<br/>greedy longest key]
    scheme --> exact[SegmentGraph::build_exact<br/>one Exact chain]
    exact --> pick
    pick --> scan[ScanMatrix<br/>keys per byte column]
    scan --> split{full pinyin?}
    split -->|yes| rs[resplit_step, then inner_split_step]
    split -->|no| fz
    rs --> fz[fuzzy initials, then finals]
    fz --> placed[ParsedMatrix<br/>placed view for lookup]
```

## Keys

**`ChewingKey`** is the pin's 16-bit key (`storage/chewing_key.h:41-48`).
It packs initial, middle, final and tone in 5, 2, 5 and 3 bits; the last bit is zero padding.
It is the C ABI and on-disk layout, so `input::chewing_key::ChewingKey` keeps it bit for bit.
The table bounds are 24 initials, 4 middles, 18 finals and 6 tones (`storage/chewing_enum.h`).

**`SyllableKey`** is the key that the parsers and the decoder share (`input::syllable_key`).
It is a 16-bit dense ID over four inventories, in this order:

| IDs | Inventory | Count |
|---|---|---|
| 0–404 | Complete full-pinyin syllables | 405 |
| 405–427 | Initial-only keys | 23 |
| 428–429 | Option-only targets `eng` and `nun` | 2 |
| 430–439 | Zhuyin-only syllables | 10 |

A fuzzy matrix alternative that has no table row holds packed key fields instead of a dense ID.
Tone is a separate value, not part of the ID.

The 405 complete syllables are the active keys of `PINYIN_DICT` in the pin's `scripts2/fullpinyin.py`, in source ID order.
They include `ng`, `lv`, `lve`, `nv` and `nve`.
The longest has 6 bytes.
The inventory is recorded as a transformation of that GPL-2.0-or-later source, not as model data ([model provenance](../findings/model-provenance.md)).

The 23 initial-only keys are the non-empty proper prefixes of a complete syllable that contain no vowel byte (`a e i o u v`) and are not complete themselves:
`b c ch d f g h j k l m n p q r s sh t w x y z zh`.
`input::syllables` asserts this derivation against the complete inventory.

The pin produces `eng` and `nun` only through correction spellings (`egn`, `emg`, `nuen`).
The 10 Zhuyin-only syllables (`chua den din fe kei len nia rua yai zhei`) are `content_table` rows with no `pinyin_index` spelling.
`SyllableKey::from_canonical_text` resolves them; `from_text` does not, so the full-pinyin surface does not change.

An incomplete key matches a stored key by phonetic initial, not by string prefix.
`ChewingKey::matches_with_tones` keeps the pin's three comparisons (`storage/pinyin_phrase3.h:80-105`).
A stored tone of zero matches any query tone.

## Syllable lookup

The pin finds a spelling in sorted tables with `equal_range`.
oxpinyin uses perfect-hash maps (`phf`) that `build.rs` generates from the same tables, and relocation-free string tables (`util::static_strings::StringTable`).
Each pin table is sorted and has no repeated spelling, so a hash probe and `equal_range` select the same row.

**Decision.**
`fst` was rejected: for these small fixed sets it is slower than binary search.

The pin's `pinyin_index` has 662 rows.
Each row carries flags and a distance (`storage/pinyin_parser_table.h:9-673`).
The distance is 1 on the 232 `PINYIN_CORRECT_*` rows and on the two ambiguity rows `sua` and `zua`, and 0 elsewhere.
`SyllableKey::from_option_text_with_distance` returns the same distance: 0 for an exact spelling and 1 for an admitted alias.

## Full pinyin: the segment graph

The pin's `FullPinyinParser2::parse` is a forward dynamic program with one value per byte (`storage/pinyin_parser2.cpp:217-344`).
A span covers at most 7 bytes, tone included (`max_full_pinyin_length`, `:82`).
At each byte it keeps the step with the longest parsed length, then the fewest keys, then the lowest total distance (`:296-310`).
`final_step` backtracks the result (`:346-380`).

oxpinyin splits that program in two:

1. `SegmentGraph::build_with_options` builds every admissible key as an edge (`emit_edges`).
2. `SegmentGraph::fewest_keys` selects one path.

**Shape.**
Nodes are byte positions `0..=len`.
Every edge runs forward, so the graph is acyclic by construction.
Edges are a flat vector; `starts[node]` delimits the outgoing range of a node.
Edges refer to nodes by index, not by reference.

```mermaid
classDiagram
    class SegmentGraph {
        edges: Vec~Edge~
        starts: Vec~u32~
        build_with_options(input, options)
        build_exact(input, segments)
        fewest_keys(options) Vec~Edge~
        consumed() usize
    }
    class Edge {
        from: u32
        to: u32
        syllable_start: u32
        key: SyllableKey
        kind: EdgeKind
    }
    class EdgeKind {
        <<enumeration>>
        Exact
        Segmentation
        Incomplete
    }
    SegmentGraph "1" *-- "many" Edge
    Edge --> EdgeKind
```

**Edge kinds.**
`Exact` is the longest complete syllable at a position.
`Segmentation` is a shorter complete syllable where a longer one also matches.
`Incomplete` is an initial-only key, admitted only under `PINYIN_INCOMPLETE`, at any position and any number of times (`storage/pinyin_parser2.cpp:43-45,266-284`).
Both splits of an ambiguous spelling are edges, but `fewest_keys` keeps one path, and only its keys fill the matrix.
The other split reaches the decoder only through the resplit or divided pass ([the key matrix](#the-key-matrix)).
For `fangan` the selected path is `fan gan`, and the resplit pair `fan + gan` → `fang + an` (`storage/special_table.h:47`) adds the other split, so the pin's first two candidates are 方案 and 反感:

```mermaid
flowchart LR
    n0((0)) -->|fang · Exact| n4((4))
    n0 -->|fan · Segmentation| n3((3))
    n0 -->|fa · Segmentation| n2((2))
    n4 -->|an · Exact| n6((6))
    n3 -->|gan · Exact| n6
    n2 -->|ng · Exact| n4
```

The figure shows only the complete-syllable paths from node 0 to node 6.

**Decision.**
Enumerating every path was rejected: chained initial-only keys make the path count exponential.
The graph has O(7n) edges, and no component enumerates the graph's paths.
`EdgeKind` declares no `Fuzzy`, `Typo` or `Abbrev` variant, because a variant that nothing produces is a promise the decoder must keep.
It is not `#[non_exhaustive]`, so every in-tree match lists every variant.

**Emission order.**
For each node in ascending order, edges are emitted by key length, descending.
The complete and initial-only inventories are disjoint sets of exact spellings, so a node has at most one edge per length.
Edge IDs follow this order, which makes the first-found tie-break of `fewest_keys` well defined.

**Separators.**
An apostrophe run at a node is one separator.
A key may begin after the run, and its edge starts at the separator: `from` can be one byte before `syllable_start`.
`chang'an` gives an edge 5 → 8 whose reported segment is `an@6:8`.
This holds at node 0 too, so `'ni` and `ni''hao` parse as at the pin (`storage/pinyin_parser2.cpp:237-250`).
A separator run with no key after it has no edge.

**Selection.**
`fewest_keys` ranks a path by (key count, total distance) and replaces a step only when the new rank is strictly less.
This is the pin's three rules: a value from an unreachable step never wins, because a reachable one has the longer parsed length, and separator propagation never competes with an edge.
The distance decides `chong'a`, `chong'an` and `zhong'e` for `chonga`, `chongan` and `zhonge` under `PINYIN_CORRECT_ON_ONG`.

**Consumed length.**
`consumed()` is the furthest node reachable from node 0, before incomplete edges are filtered; it bounds the matrix.
The full-pinyin length that `pinyin_get_parsed_input_length` reports is the end of the `fewest_keys` path, extended over a trailing apostrophe run (`build_parse`); `full_parsed_len` (`editor::engine::session::offsets`) reads it.
Any bytes build a graph, possibly with no edges.
The graph refuses input longer than `MAX_GRAPH_POSITION` (`u32::MAX - 1`); the decoder reserves `u32::MAX` for its seed step.
The pin's signed 16-bit parse steps are a registered divergence ([16-bit steps](../findings/upstream-divergences.md#the-full-pinyin-parses-16-bit-steps)).

**Single-key parse.**
`FullPinyinParser::parse_one_key` probes a whole spelling and refuses a prefix match (`storage/pinyin_parser2.cpp:164-214`).
Under `USE_TONE`, a trailing digit 1–5 becomes the tone.
`FORCE_TONE`, tested only inside `USE_TONE`, refuses a toneless spelling (`:176-190`).

**Test data.**
`fixtures/w4/oracle-paths.txt` holds the pin's selected path for 1,788 corpus records: every record with an initial-only segment or a short consumed length, plus one witness per other path shape.
Each line has three TAB-separated fields: escaped input, consumed length, and the path in `pinyin-capture-v1` notation (`-` for none).
A reader finds records by their TABs, because some inputs start with `#`.
The fixture has no regenerator ([goldens and pins](../runbooks/goldens-and-pins.md)).

## Double pinyin

`pinyin_set_double_pinyin_scheme` selects one of six compiled schemes on the context parser and returns `true` (`pinyin.cpp:1155-1159`).
The values are ZRM 1, MS 2 (the default), Ziguang 3, ABC 4, PYJJ 5 and Xiaohe 6 (`storage/pinyin_custom2.h:108-117`).
`set_scheme` first clears the fallback table (`storage/pinyin_parser2.cpp:580`).
`CUSTOMIZED` (30) aborts (`:610-611`); another out-of-enum value keeps the tables, so only the fallback is cleared.
Instances read the context parser on each parse, so a scheme change reaches existing instances at their next parse.

The scheme tables are in the pin's generated `storage/double_pinyin_table.h`.
Each scheme has a 27-entry initial table and a 27-entry final table indexed by `a`–`z` then `;`, with two finals per key.
ZRM, PYJJ and Xiaohe also have a fallback table of two-byte spellings.

`parse_one_key` (`input::scheme`; pin `storage/pinyin_parser2.cpp:405-528`):

- With `PINYIN_INCOMPLETE`, one key maps through the initial table; the zero-initial marker `'` is refused.
- Two keys: the correction and ambiguity bits are cleared and `PINYIN_CORRECT_UE_VE | PINYIN_CORRECT_V_U` is forced.
  The first key is the initial.
  The first final is tried, then the second.
  An empty first final goes straight to the fallback table without the second (`:475-479`).
  The fallback compares the two bytes exactly.
- A third byte 1–5 is the tone only under `USE_TONE`; `FORCE_TONE` refuses a key that is not three bytes (`:412,439-445`).
  The `FORCE_TONE` zero-tone check at `:448` is dead code.
  The batch and one-key seams share this law, because both pass the context option word.

`parse` probes lengths 3, 2, then 1 from each position and keeps the first success (`:531-574`).
This is a greedy longest match per key, not a global program.

The pin feeds the keys to `fill_matrix` and runs only the fuzzy step: no resplit, no inner split (`pinyin.cpp:1516-1518,1540-1563`).
A two-key spelling is one decoder key.
oxpinyin keeps that through the [exact seam](#the-exact-seam).

`pinyin_get_double_pinyin_auxiliary_text` renders the middle key as initial `|` final, without apostrophes (`pinyin.cpp:3440-3516`).
A cursor 1 byte into a key renders `initial|final `; 2 bytes renders `initialfinal| `.
Other interior cuts abort (`:3479-3488`).

## Zhuyin

`pinyin_set_zhuyin_scheme` deletes the old parser and builds one of three classes (`pinyin.cpp:1161-1192`):

| Class | Schemes (value) | Window |
|---|---|---|
| Simple | STANDARD 1, IBM 3, GINYIEH 4, ETEN 5 | 4 keys |
| Discrete | HSU 2, ETEN26 6, HSU_DVORAK 8 | 4 keys |
| DaChen CP26 | DACHEN_CP26 9 | 12 keys |

STANDARD_DVORAK (7) aborts: its `set_scheme` arm has no `return` and falls into `default: abort()` (`storage/zhuyin_parser2.cpp:291-295`).
Out-of-enum values abort too.
The keyboards are in the pin's generated `storage/zhuyin_table.h`.

Every class probes the longest run of keys that the keyboard accepts, then takes the longest key that parses (`storage/zhuyin_parser2.cpp:216-268,408-460,718-795`).
After the longest match, `is_valid_zhuyin` checks the tone against `valid_zhuyin_table` (`chewing_key.cpp:38-45`).
A failure stops the whole parse; it does not retry a shorter key.

- **Simple** maps each key through one symbol table, strips a tone key, and looks the Zhuyin string up in the global index.
  `set_scheme` always adds `ZHUYIN_CORRECT_SHUFFLE` (`:272`).
- **Discrete** probes by position: initial table, middle table, final table, then tone table under `USE_TONE`.
  A failed initial probe lets the middle probe read position 0.
  A key parses only if it is consumed fully and hits the keyboard's own index.
  A key that appears twice in a table (HSU `c j v`) parses as the first row.
  `pinyin_in_chewing_keyboard` reports both, at most three strings with the tone mark.
  HSU_DVORAK shares `hsu_zhuyin_index`.
- **DaChen CP26** has no keyboard correction bit and searches the global index.
  A run of one key cycles the rows it maps to and is consumed whole: `(count - 1) % 2` for dual keys and `m`, `(count - 1) % 3` for `u` (middle ㄧ, final ㄚ, both); `j` is always middle ㄨ (`:573-716`).
  Under `USE_TONE` the last byte is probed in the tone table first, so `e r d y` resolve by position.

**Indexes.**
The global `zhuyin_index` has 1,493 rows: 417 plain, 1,062 `ZHUYIN_CORRECT_SHUFFLE` and 14 `ZHUYIN_INCOMPLETE` (`storage/pinyin_parser_table.h:1492`).
The shuffle rows are every non-canonical order of each multi-symbol plain row: 227 × 1 + 167 × 5.
`hsu_zhuyin_index` has 500 rows and `eten26_zhuyin_index` 482; their extra rows remap the layout under `ZHUYIN_CORRECT_HSU` or `ZHUYIN_CORRECT_ETEN26`.
oxpinyin holds each as a `ZhuyinIndex`: a `StringTable` of spellings, a `u16` key array and a `u32` flag array (`input::zhuyin_map`).
`search_zhuyin_index` finds the row by binary search.
Each table is strictly sorted in byte order, so this selects the pin's single `equal_range` row.
The auxiliary text renders the row's canonical spelling, so ㄅㄝㄧ displays as ㄅㄧㄝ; tones 2–5 append their mark (`chewing_key.cpp:74-89`).

**Options.**
`pinyin_parse_more_chewings` clears `ZHUYIN_CORRECT_ALL` from the caller's word (`pinyin.cpp:1589`); libzhuyin forwards the whole word.
The parsers clear `PINYIN_AMB_ALL` on entry.
`USE_TONE`, `FORCE_TONE` and `ZHUYIN_INCOMPLETE` reach them.

## The exact seam

The scheme parsers hand the decoder their keys unchanged.
`SegmentGraph::build_exact` builds one `Exact` chain over the keys joined as `'`-separated full-pinyin text, and `Session::replace_raw_exact` drives the session with it.
`build_scan_matrix` adds resplit and divided keys only in full-pinyin mode.
Any other edit of the raw input clears the chain.
The scheme bytes stay on the C instance for the auxiliary text and offsets.

**Decision.**
Driving the session with the joined text alone was rejected.
The full-pinyin graph would re-segment it: `bie` would also walk `bi e`, Zhuyin-only syllables would split into wrong keys (`ㄉㄣˋ` → 的), and the split tables would add candidates that the pin does not offer.

## Direct and table-text parsers

`PinyinDirectParser2::parse` and `ZhuyinDirectParser2::parse` probe whole segments, skip separator runs and stop at the first failure (`storage/pinyin_parser2.cpp:623-715`, `storage/zhuyin_parser2.cpp:858-960`).
Direct Zhuyin defaults to tone 1.
`input::direct::parse` is the shared walk.
`gen_binary_files` reads table text through it with `USE_TONE`, resolving each segment through the pinyin index.
A leading `'` reads `input[-1]` at the pin (`:637`); both sides then fail the empty segment.

## The key matrix

The pin's `PhoneticKeyMatrix` pairs a key array and a span array at each byte column (`storage/phonetic_key_matrix.h:65-168`).
`fill_matrix` places the parser's keys and adds zero keys after real keys and at the terminal column (`storage/phonetic_key_matrix.cpp:30-84`).
A column is a bag: `PhoneticTable::append` pushes without collapse (`phonetic_key_matrix.h:92-100`).

oxpinyin has two views (`input::matrix`):

- `ScanMatrix`: one ordered key buffer with column offsets.
  An empty column has equal adjacent offsets.
- `ParsedMatrix`: the placed view.
  It shares the scan buffer and records each placed column's run and its zero flag.
  A zero-only column is a hop to the next byte.

Traversal keeps the pin's order and multiplicity, and the C API reads the first key and span as a pair.
The empty, terminal and out-of-range checks are at the C consumers.

**Decision.**
The pin's paired arrays per column were rejected: one buffer with offsets needs one allocation and lets the placed view borrow it.

The full-pinyin order is fill, resplit, divided, fuzzy (`pinyin.cpp:1497-1524`).
`build_scan_matrix` runs the same order.
Each pass only adds keys, so the selected path stays available.

- **Resplit** (`resplit_step`; pin `phonetic_key_matrix.cpp:87-157`).
  It runs only under `USE_RESPLIT_TABLE` (`:89`).
  A pair (first, second), where first ends at second's column, admits (left, right) over the same bytes.
  The pin's `resplit_table` has 85 pairs (`storage/special_table.h:32-118`), such as `xia + nan` → `xian + an`; `editor::engine::session::split_tables` holds them.
  Columns are visited in byte order, each over a snapshot of its keys.
  Right halves added by earlier columns are visited, so resplits chain: `ba nan gang` admits `ban an gang`, then `ban ang ang`.
  The zero key in an apostrophe gap matches no pair, so a pair never crosses a separator.
  The first key after a separator starts at its own `m_raw_begin`, after the apostrophe, and a resplit is measured from there (`pinyin_parser2.cpp:282`). So `lia` in `chui'lianai` becomes `lian` + `ai`.
- **Divided** (`inner_split_step`; pin `phonetic_key_matrix.cpp:169-224`).
  It runs only under `USE_DIVIDED_TABLE` (`:171`).
  A key also splits into two parts that start at its own text start.
  The pin's `divided_table` has 20 entries, such as `tian` → `ti + an` (`storage/special_table.h:9-30`).
  It applies to keys that resplit added, and a preceding apostrophe does not block it: `bu'tian` offers 补体.
- **Fuzzy** (`extend_matrix`, `parse_time_keys`; pin `fuzzy_syllable_step`, `phonetic_key_matrix.cpp:226-316`).
  It runs only when a `PINYIN_AMB_*` bit is set.
  The initials pass adds `c↔ch z↔zh s↔sh l↔r l↔n f↔h g↔k` when the result has a table index.
  The finals pass then runs over the grown column and adds `an↔ang en↔eng in↔ing`, so the two compose: `can` gives `chan`, `cang` and `chang`.
  A final swap with no table row keeps its packed key.

Both tables compare the full key, tone included, against zero-tone entries.

## Option bits

The values are in `storage/pinyin_custom2.h:31-92`, mirrored in `capi/pinyin.h`:

| Class | Bits |
|---|---|
| `PINYIN_INCOMPLETE` | `1 << 3` |
| `DYNAMIC_ADJUST` | `1 << 9` ([conversion](conversion.md#dynamic-adjustment)) |
| `PINYIN_AMB_*` | `1 << 10` to `1 << 19` |
| `PINYIN_CORRECT_*` | `1 << 21` to `1 << 28` |

**Correction bits** gate parser-table rows.
`check_pinyin_options` requires every flag of a row to be set in the options (`storage/pinyin_parser2.cpp:38-58`).
A correction row maps to the canonical `content_table` key, so `lue` parses to the key of `lve`.
The 232 correction rows are GN_NG 80, MG_NG 80, IOU_IU 7, UEI_UI 12, UEN_UN 18, UE_VE 2, V_U 16 and ON_ONG 17.
`correction_canonical` (`input::syllables`) rejects an empty stem, so bare `gn`, `mg` and `on` invent no key.

**Ambiguity bits** act in two places: the parser-table rows `sua` → `shua` and `zua` → `zhua`, and the fuzzy matrix pass above.

**The parity profile.**
ibus-libpinyin 1.16.5 maps its GSettings keys to bits in `src/PYPConfig.cc` and adds `USE_RESPLIT_TABLE | USE_DIVIDED_TABLE` (`src/PYLibPinyin.cc:195-197`).
Its default word is `0x1fe00198`: `PINYIN_INCOMPLETE | ZHUYIN_INCOMPLETE | PINYIN_CORRECT_ALL | USE_DIVIDED_TABLE | USE_RESPLIT_TABLE`.
`fuzzy-pinyin` defaults to off, so the option mask clears every ambiguity bit.
The mask never gains `DYNAMIC_ADJUST`, so that bit is clear although its schema key defaults to true.

## Constants

| Value | Pin | oxpinyin |
|---|---|---|
| Full-pinyin span | 7 bytes with tone (`storage/pinyin_parser2.cpp:82`) | `input::graph`, `input::full_pinyin_index` |
| Double-pinyin window | 3 bytes (`:84`) | `input::scheme` |
| Zhuyin windows | 4 keys; 12 for CP26 (`storage/zhuyin_parser2.cpp:37-39`) | `input::scheme` |
| Tone digits | 1–5 | `input::full_pinyin_index`, `input::scheme` |
| Key positions | wrap modulo 65536 at the C API (`storage/chewing_key.h:102-103`) | [key-position ruling](../findings/upstream-divergences.md#key-positions-past-byte-65535) |
