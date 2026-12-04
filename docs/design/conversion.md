# Conversion: sentences, constraints and candidates

Status: **reference** · Pin: libpinyin `074a2219` (2.11.92)

The `conversion` module turns a key matrix into sentences and candidate lists.
The `editor` session runs it per guess ([editor](editor.md)).
Pin citations are `file:line` under `src/` at `074a2219`; oxpinyin citations name items.
The differences that the rulings S1, S2 and S3 permit are defined in the [compatibility policy](../findings/compatibility-policy.md#algorithm-precondition-violations).

## Sentence decoding

The pin decodes with `PhoneticLookup<nstore, nbest>`: `<2, 3>` for libpinyin (`pinyin.cpp:55,406`) and `<1, 1>` for libzhuyin (`zhuyin.cpp:50,348`).
`NbestShape` selects the same pair per instance.
Both satisfy `nstore <= nbest` (`lookup/phonetic_lookup.h:715`).

### The trellis

```mermaid
classDiagram
    class Trellis {
        steps: Vec~Step~
        with_seeds(bound, seeds, shape)
        candidates(position) Vec~BeamEntry~
        beam(position) Vec~BeamEntry~
        tails() Vec~Value~
        extract(tail) Vec~#40;usize, u32#41;~
    }
    class Step {
        nodes: token -> Node
        order: Vec~u32~
    }
    class Node {
        values: [Value; NSTORE]
        len: usize
        keep(value, nstore)
    }
    class Value {
        poss: f32
        length: u32
        previous: #40;step, token, slot#41;
    }
    class BeamEntry {
        value: Value
        batch_position: u32
    }
    Trellis "1" *-- "many" Step
    Step "1" *-- "many" Node
    Node "1" *-- "1..2" Value
    BeamEntry --> Value
```

A step is a matrix column.
A node is keyed by the token of the phrase that ends at that step.
`Step` holds a token → node map and the insertion order of its nodes; iteration follows the insertion order, never the hash order (`conversion::nbest`).

**Decision.**
Iterating the map in hash order was rejected: the pin's batch order is node creation order (`lookup/phonetic_lookup.h:272-297`), and S2 breaks ties by batch position.

**Node store.**
`Node::keep` keeps at most `nstore` values and replaces the front when a newcomer beats it, as `trellis_node::eval_item` does (`lookup/phonetic_lookup_heap.h:56-81`).
An explicit occupancy count replaces the pin's empty-score sentinel (`FLT_MAX`, or `-FLT_MAX` for the one-slot store).
For the one-slot store, the length-0 seed occupies step 0, and expansion always adds a phrase of nonzero length, so the sentinel never replaces an occupied node; the two forms decide alike.

**Seeds.**
Each prefix token seeds its own node at step 0, including repeats; the token index points to the last occurrence (`:244-265`).
`Trellis::with_seeds` keeps both rules.
The decoder reserves step `u32::MAX` for the seed.

### One decoder step

```mermaid
flowchart TD
    batch[candidates: every value of every node<br/>in node creation order, then slot order] --> sel[select_top: keep 32<br/>quickselect, then sort the kept prefix]
    sel --> span{next span end<br/>while the table reports SEARCH_CONTINUED}
    span --> bi[bigram branch:<br/>every beam value × merged successors]
    span --> uni[unigram branch:<br/>beam head only × every token of the span]
    bi --> price[price token once per slot<br/>Pricing::price, OnceCell]
    uni --> price
    price --> keep[Node::keep at the span's end step]
    keep --> span
```

`get_nbest_match` walks the steps in order (`lookup/phonetic_lookup.h:736-841`).
At each step it takes the best `nbeam` (32) values across all nodes (`get_top_results`, `:143`).
For each span that the pinyin table continues, `search_bigram2` expands every beam value over the merged system and user successors of its last token (`:578`), and `search_unigram2` expands only the beam head over every token the span spells (`:540`).
`expand_entries`, `expand_unigram_entries` and `widen_free_span` follow the same order.
Each span loads and merges both bigram rows per beam value, as the pin does; there is no row cache ([native-read ruling](../findings/compatibility-policy.md#sentence-start-bigram-caching)).

**Beam selection.**
`select_top` runs `select_nth_unstable_by`, then sorts the kept prefix.
The key is total: the possibility through `poss_key` (NaN last), then the batch position, packed into one `u128` (`selection_key`).
For Pinyin the possibility is the adjusted score `poss − length · ln 1.2f` (`adjusted_poss`, rulings S1 and S2); for Zhuyin it is the raw score under the pin's predicate (`zhuyin_loses_to`).

**Decision.**
A transcription of libstdc++'s `make_heap` and `pop_heap` was rejected.
The pin's comparator is not a strict weak order across lengths, and the order of equal heap elements is not a contract guarantee ([internal language artefacts](../findings/compatibility-policy.md#internal-language-artefacts)).

**Tails.**
At the last step, `Trellis::tails` selects `nbest` values with `select_top`, then `tail_merge` sorts them stably by raw possibility, best first, NaN last (ruling S3).
The pin truncates the difference to `gint` (`trellis_value_compare`, `:174-178`).
If the last step has fewer values, the tails are fewer; if it has none, there is no row, and there is no fallback to an earlier step (`get_tails`, `:330-340`).
A zero-sized matrix returns false before it clears earlier results (`:743-748`).
`Trellis::extract` backtracks each tail into its spans (`extract_result`, `:370`).

### Scores

A sentence score is an `f32` running sum of natural logs, as the pin's `gfloat m_poss` is.
The pin's C fixes the types and conversion points, and oxpinyin keeps each one (`expand_one`; `data::lm`):

- the unigram weight is `(gfloat)(1. - λ)`, computed in `double` (`lookup/phonetic_lookup.h:713`);
- unigram step: `elem_poss · pinyin_poss · unigram_λ` in `double`, then `log`, then the `float` sum widened, added in `double` and rounded to `float` (`:650-663`);
- bigram step: `bigram_λ · bigram_poss` in `float`, `unigram_λ · unigram_poss` in `double`, their sum times `pinyin_poss` in `double`, then the same log, widen, add and round (`:679-693`);
- `LONG_SENTENCE_PENALTY` is `log(1.2f)`, the `f32` constant `0x3e3ab283`, added and compared in single precision.

The unigram branch is cut when the unigram is below `DBL_EPSILON`.
The bigram branch is cut when the bigram is below `FLT_EPSILON` and the unigram is below `DBL_EPSILON` (`:652,680`).
The pin calls the platform's `log`; oxpinyin calls `f64::ln`.
Their precision differences are class (a) under the [maths rule](../findings/compatibility-policy.md#a-maths-platform-dependent-floating-point-accumulation).

### Pronunciation probability

`compute_pronunciation_possibility` sums, over every matrix path of a span, the matched pronunciation frequency over the item's total, in `f32` and in matrix order (`storage/phonetic_key_matrix.cpp:534-600`).
Both step branches test the whole-span sum against `FLT_EPSILON` (`lookup/phonetic_lookup.h:643-697`); no single path is gated.
`GenerationView::sum_paths` enumerates the same leaves in the same order.
Each path compares query tones with stored tones; a stored tone of zero matches any.

`Pricing::price` prices a range slot once and keeps its entry in the slot's `OnceCell` for the span's steps.
A ONESTEP token outside the returned ranges is priced directly over the same paths (`:552-554,601-612`).

**Decision.**
The pin's recomputation of the sum for each predecessor was rejected; one price per slot gives the same value.

### Constraints

`ConstraintStore` holds one cell per column (`conversion::constraint`):

```mermaid
stateDiagram-v2
    [*] --> Unconstrained
    Unconstrained --> OneStep: choose writes token, end
    OneStep --> NoSearch: columns inside the forced span
    OneStep --> Unconstrained: clear, or revalidation fails
    NoSearch --> Unconstrained: owning OneStep cleared
```

A `OneStep` cell forces a token over `[start, end)`; the cells inside it are `NoSearch` and point back at it.
The decoder skips `NoSearch` columns and runs a single search for a `OneStep` span (`lookup/phonetic_lookup.cpp:61-118`).

Each guess revalidates the store first (`validate_constraint`, `:120-165`).
`ConstraintSpelling::spells` reads each forced item and sums its pronunciations over the current matrix with `sum_paths`, using wrapping `u32` frequency sums and an `f32` division.
A forcing is kept when the sum is at least `FLT_EPSILON`.
It is cleared when it overruns the matrix, when its start or end column is empty, or when its item is missing.
An incomplete key matches by initial on both sides, with no expansion.

`diff_result` writes the constraints that differ between row 0 and a chosen n-best row, in chosen-row order; the next start or the result tail is the end (`:172-205`).
A refused write aborts at the pin, and so it does in the C crates.

### Rows and the sentence surface

`pinyin_guess_sentence` resets the prefixes to `[sentence_start]` and fills the n-best results.
`pinyin_guess_candidates` sorts the phrase candidates and, unless the sort word has `SORT_WITHOUT_SENTENCE_CANDIDATE` (0x1), prepends one `NBEST_MATCH_CANDIDATE` per result in reverse index order, so index 0 is first (`pinyin.cpp:1934-1951`).
In the text dedup an n-best row beats a phrase row of the same text, and the lower index beats a higher one (`:2103-2126`).
The index a row reports is its original tail rank.

`pinyin_get_sentence` renders the row at an index, answers false before any guess, and aborts past the last row (`pinyin.cpp:1463-1482`).
Choosing an n-best row writes `diff_result` and returns the matrix size minus one (`:2511-2519`).
The choose does not validate or resize the constraints; the last guess sized them (`phonetic_lookup.cpp:120-138`). A shorter reparse without a guess keeps the old store, so the write can land. An empty-matrix guess shrinks the store to zero but keeps the decoded rows (`phonetic_lookup.h:746-754`), so choosing a retained differing row then aborts in `check_result`, as at the pin.
The selection record finds a chosen row by its tail rank, never by list position; dedup can shift positions.
A guess decodes the whole matrix under the constraint store, so a row already carries the chosen prefix.

The sentence and candidate surfaces share no arithmetic: candidates rank on the amplified frequency, sentences on step costs.
The measured sentence residual and its ruling are in [sentence surface](../findings/sentence-surface.md).

## Phrase segmentation

`pinyin_phrase_segment` runs `PhraseLookup`: one value per (step, token), replaced only by a strictly better one, then backtracked (`lookup/phrase_lookup.cpp:119-382`).
This is Viterbi dynamic programming over a text.
`conversion::phrase::phrase_segment` (`Step::relax`, `Step::best`) keeps it, with `f32` scores and std `ln`.

## The candidate list

```mermaid
flowchart TD
    off[lookup offset] --> win[expanding window:<br/>end moves outward over every byte]
    win --> paths[every key path through the scan matrix<br/>at most 16 keys]
    paths --> def[search default tables]
    paths --> add[search addon tables]
    def --> tail[order_window_tail:<br/>library order, first occurrence]
    add --> tail
    tail -->|no rows, or SEARCH_CONTINUED| win
    tail --> freq[candidate_frequencies:<br/>amplified u32 frequency]
    freq --> rank[rank_by_frequency:<br/>length, span, frequency]
    rank --> longer[LONGER candidate]
    longer --> dedup[dedup_ranked_by_text]
    dedup --> nbest[prepend n-best rows]
    nbest --> list[candidate list]
```

### Window scan

`pinyin_guess_candidates` fixes the start at the lookup offset and moves the window end outward over every byte (`pinyin.cpp:2184-2308`).
For each window it searches every key path through the matrix, in the default tables and in the addon tables, and ORs the continuation bits.
`collect_window_scan` and `scan_parsed_paths` (`editor::engine::session::lookup`) do the same.
Widening stops at the first window that finds rows with no path reporting `SEARCH_CONTINUED`; a window that finds no rows widens.
Apostrophe bytes are skipped.
Pooling across segmentations is a result of the scan, so `xian` lists 西安 before 县.
An empty scan gives the engine a fallback row: the remaining raw input, with no token. Choosing it forces nothing. The C crates do not publish it, so their list is empty, as at the pin.

`_append_items` lays each window's rows down by library, in ascending order, then by range (`pinyin.cpp:1769-1791`).
`order_window_tail` does a stable library sort with first-occurrence dedup.
It skips both when every row has a token and the tokens strictly increase, because then both operations are identities.

### Frequency

`_compute_frequency_of_items` gives each row a `u32` frequency (`pinyin.cpp:1794-1868`):

| Row | Frequency |
|---|---|
| Normal, predicted bigram | `(λ · bigram · 0.1 + (1 − λ) · unigram / total) · 2²⁴` |
| Addon | `(1 − λ) · unigram / addon_total · 2²⁴` |
| Predicted prefix | `(1 − λ) · unigram / total · 2²⁴` |

`total` is the default facade total, so a user phrase raises its own numerator and the shared denominator.
The bigram term is zero unless [dynamic adjustment](#dynamic-adjustment) supplies one.
Libzhuyin has no 0.1 discount.
The expression is `gfloat` in C order, then truncated to `guint32`; the pinned x86-64 build converts through a 64-bit integer and keeps the low 32 bits, so large scores wrap.
`candidate_frequencies` and `amplified_frequency` reproduce this, including the low bits of the invalid-conversion value.
The truncation makes near-ties equal keys.

### Sort

The sort word selects up to three keys, each descending: phrase length (`SORT_BY_PHRASE_LENGTH`, 0x4), pinyin span (`SORT_BY_PINYIN_LENGTH`, 0x8) and frequency (`SORT_BY_FREQUENCY`, 0x10) (`compare_item_with_sort_option`, `pinyin.cpp:1678-1709`).
GLib's sort is stable, so equal rows keep their window order.

The pin compares frequencies by wrapping subtraction: `(int)(b − a)`.
That relation is consistent only on values that fit a circular interval narrower than 2³¹.
`rank_by_frequency` (`conversion::candidate`) sorts stably by length and span, then sorts each group with the wrapping comparison when the group passes `frequency_order_is_consistent`, and by plain descending value otherwise ([candidate-frequency ruling](../findings/compatibility-policy.md#no-ported-external-library-internals)).
`RankKey` carries the three keys.

### LONGER candidate

`_prepend_longer_candidates` searches phrases longer than the prefix with `search_suggestion_with_matrix`, up to `2 · prefix_len + 1` characters and `min(16, 2 · prefix_len)` keys (`pinyin.cpp:1870-1928`).
It keeps the token with the largest unigram; on a tie the earlier library wins, then the earlier path and token (`storage/phrase_large_table3.h:77-97`).
The row has only a unigram frequency.
`longer_candidate` evaluates each path at its depth-first leaf and keeps one current path, as the pin does (`storage/phonetic_key_matrix.cpp:443-529`).

### Text dedup

`_remove_duplicated_items_by_phrase_string` sorts row indexes by `strcmp` and keeps one row per run of equal strings: an n-best row first, then the lower n-best index, then the larger frequency, then the earlier row (`pinyin.cpp:2058-2160`; `zhuyin.cpp:1348-1416`).
`dedup_ranked_by_text` hashes each row's text and keeps the winner in its sorted position.
It runs after the LONGER row joins and covers every before-cursor slice in Zhuyin.

**Decision.**
The pin's `strcmp` sort was rejected for a hash map.
The survivor depends only on the runs of equal strings and on list order, so both give the same list.

For malformed stored text, GLib stops at the first zero word and returns NULL for a word at or above `0x80000000` (`g_ucs4_to_utf8`).
`PhraseText::from_stored_words` refuses the same words, and equality covers the words before the first zero.
GLib's encoding of the other words is one-to-one and has no zero byte, so `strcmp` equality is Rust equality.
A NULL string among two or more rows makes `strcmp` undefined (policy rows 80 and 106).

### Retained candidates

A reparse replaces the matrix but keeps the candidate list and its strings (`pinyin.cpp:1497-1609`; `zhuyin.cpp:1017-1081`).
A guess, a reset or a prediction frees the list.
A normal choose after a reparse uses the retained token and span, not a new decode.
A retained span longer than the new matrix is refused without a write (`add_constraint`, `lookup/phonetic_lookup.cpp:61-65`): Pinyin returns `offset + 0`, Zhuyin the candidate's original begin or end.
Zhuyin keeps its list after a successful choose.

## Dynamic adjustment

`DYNAMIC_ADJUST` (bit 9) adds the bigram term to candidate frequency, and nothing else: the unigram term, sentence decoding and training ignore it.
It acts at three gates:

| Gate | Pin | oxpinyin | Runs |
|---|---|---|---|
| 1. Previous token | `_get_previous_token` (`pinyin.cpp:1711-1767`) | `Session::previous_token` | once per guess |
| 2. Merged gram | system and user rows loaded and merged (`:2210-2216`) | `LanguageModel::merged_successors` → `MergedGram` | once per guess |
| 3. Bigram probability | `get_total_freq`, `get_freq` (`:1845-1853`) | `MergedGram::total`, `MergedGram::get_freq` | once per candidate |

**Previous token.**
At offset 0 the pin starts from `sentence_start` (1) and takes the longest readable prefix token, the first on ties.
`sentence_start` is not `null_token`, so the bit is not inert at offset 0.
Above 0 it reads row 0 of the n-best result: if a phrase starts exactly at the offset, it walks back to the nearest token; otherwise there is no previous token.
Sentence guesses and Pinyin prediction replace the prefix tokens, a parse keeps them, and a full reset clears them.

**Placement.**
The gram is merged once per guess.
A merge per candidate would give the same numbers with more loads, so a session test counts the merges.

**One truncation.**
The bigram term joins inside the frequency expression, before its single truncation (`pinyin.cpp:1862-1865`).
`trunc(a) + trunc(b)` can differ from `trunc(a + b)` by one unit and move a row between tie classes.
With a zero bigram the term is exactly 0.0, so the bit-clear path equals the unigram law.

ibus-libpinyin never sets the bit by default ([option bits](input.md#option-bits)).
libzhuyin has its own sites (`zhuyin.cpp:1247-1577`), reproduced in `zhuyin-capi`.

## Addon candidates

The pin has two facades (`pinyin.cpp:351-435`):

- the default facade: system libraries 1–4 and `USER_FILE` libraries 5–7, searched through the system and user pinyin tables;
- the addon facade: empty at init, loaded per library by `pinyin_load_addon_phrase_library` (`:477-495`), searched through `addon_pinyin_index.bin`.

Addon rows are `ADDON_CANDIDATE`; their frequency uses the addon total and no bigram.
`RuntimeDict` is the default union (`SystemDictionary` plus `UserLookup`), and `AddonDictionary` stays apart, so addon index 4 never mixes with `merged`.
Each row carries its C candidate type from the point where it is built.

### Addon promotion

Choosing an `ADDON_CANDIDATE` copies its item into default library 5 (`ADDON_DICTIONARY`) under a new token, the library's `range_end` (`pinyin.cpp:2534-2563`).
The whole item is copied, with every reading and its unigram, and each reading is indexed.
The candidate becomes a `NORMAL_CANDIDATE` at the new token, and the normal constraint path follows.
If a later list shows the addon row and it is chosen, it is copied again under another new token.
`UserStore::promote_addon_phrase` copies the stored bytes; no spelling is rendered and parsed back.
If library 5 is not loaded, the pin reads an unwritten range; oxpinyin skips the promotion (policy row 121).

In a later list the addon row and the promoted normal row have the same text, and the [text dedup](#text-dedup) keeps the one with the larger [frequency](#frequency).

## Prediction

`pinyin_guess_predicted_candidates` builds the list from the committed prefix (`pinyin.cpp:2413-2453`):

1. `_compute_prefixes` searches the phrase table for each suffix of the prefix, lengths 1 to 16 (`:1389-1424`).
2. Bigram rows: the prefix tokens are walked backwards; the first with a user bigram row supplies its successors with count at least 10, phrase length 2 first, then 1 (`:2311-2370`).
   Only the user bigram is read.
3. Prefix rows: `search_suggestion` on the whole prefix, phrases of at most `2 · prefix_len + 1` characters (`:2372-2411`).

The list is sorted by phrase length and frequency, with no previous token, then deduplicated.
`pinyin_guess_predicted_candidates_with_punctuations` prepends the `punct.bin` rows of each prefix token (`:2456-2500`).
A bigram prediction with a zero facade total aborts (`:2432-2438`).
`editor::predict` computes the prefixes; `capi::predict` builds the rows.
Training on a predicted choice is in [dictionary](dictionary.md#training-and-edits).

## Constants

| Value | Pin | oxpinyin |
|---|---|---|
| `nbeam` | 32 (`lookup/phonetic_lookup.h:37`) | `conversion::nbest::NBEAM` |
| Node store × rows | 2 × 3 Pinyin, 1 × 1 Zhuyin | `NbestShape` |
| `LONG_SENTENCE_PENALTY` | `log(1.2f)` (`:39`) | `adjusted_poss` |
| Pronunciation cutoff | `FLT_EPSILON` = 2⁻²³ | `sum_paths` callers |
| Unigram cutoff | `DBL_EPSILON` = 2⁻⁵² | `data::lm` |
| `BIGRAM_FREQUENCY_DISCOUNT` | 0.1f Pinyin, 1 Zhuyin (`pinyin.cpp:33`) | `editor::engine::session` |
| Candidate frequency scale | 2²⁴ | `amplified_frequency` |
| LONGER keys and length | `min(16, 2n)` keys, `2n + 1` characters | `longer_candidate` |
| Predicted bigram lengths and minimum count | 2 then 1; 10 (`pinyin.cpp:2312-2359`) | `capi::predict` |
| Phrase-token reduction | at most 4 tokens (`storage/phrase_large_table3.h:77-106`) | `editor::predict`, `editor::import` |
