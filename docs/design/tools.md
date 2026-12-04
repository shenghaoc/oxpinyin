# Tools

Status: **reference** · Pin: libpinyin `074a2219` (2.11.92)

`oxpinyin-utils` provides the libpinyin utilities under their libpinyin names, options, messages, inputs and outputs.
They read and write the backend's own files, as a libpinyin build of each utility does.
The libpinyin trainer's Python scripts are not libpinyin code; they stay external and drive the staged utilities unchanged ([trainer utility layout](../packaging.md#trainer-utility-layout)).
The per-utility compatibility cases are described in [testing](../testing/README.md#utility-compatibility-cases).

Trainer lines are at the [trainer pin](../packaging.md#trainer-utility-layout).

## Training pipeline

```mermaid
flowchart TD
    corpus[(raw UTF-8 corpus,<br/>one file per document)] --> seg{segment.py}
    seed[(existing bigram model)] -.scores.-> seg
    seg -->|default| ngseg[ngseg<br/>bigram Viterbi]
    seg -->|--fast| spseg[spseg<br/>running span count]
    ngseg --> segd[(segmented token lines)]
    spseg --> segd
    segd --> gen[gen_k_mixture_model<br/>per-document counts]
    gen --> est[estimate_k_mixture_model<br/>EM score per candidate]
    est --> merge[merge_k_mixture_model<br/>top 10 candidates]
    merge --> val1[validate]
    val1 --> prune[prune_k_mixture_model<br/>-k 3 --CDF 0.99]
    prune --> val2[validate]
    val2 --> exp[export_k_mixture_model]
    exp --> k2i[k_mixture_model_to_interpolation]
    k2i --> text[(interpolation2.text)]
    text --> sys
    subgraph sys [System data pipeline]
        gbf[gen_binary_files] --> imp[import_interpolation] --> gu[gen_unigram]
    end
    sys --> data[(table.conf, chunks, DBMs, bigram.db)]
    data --> lam[estimate_interpolation<br/>lambda into table.conf]
    lam --> eval[eval_correction_rate]
```

The trainer gates each stage with an epoch in a `.status` file.
`mergeseq` prepares a corpus for word recognition; the trainer refuses the KMM `generate` stage on a tree where `mergeseq` ran (`generate.py:26-27`).
The segmenter needs a bigram, and the corpus it segments trains that bigram, so an existing model seeds it: the shipped system bigram or the model of an earlier epoch.

`gen_ngram`, `gen_deleted_ngram`, `export_interpolation`, `import_k_mixture_model` and `gen_zhuyin_table` are not called by the trainer. They are part of the pin's utility set, so `oxpinyin-utils` provides them.
The word-recognition and punctuation scripts are Python and SQLite and call no libpinyin program.
The punctuation table that `genpunct.py` writes does not reach `gen_binary_files --gen-punct-table` ([upstream defect 18](../findings/upstream-defects.md#18-the-trainers-punctuation-table-name-does-not-match-gen_binary_files)).

### System data pipeline

The pin's `data/Makefile.am:60-62` runs `gen_binary_files`, then `import_interpolation`, then `gen_unigram`.
`oxpinyin-utils` runs its programs of the same names in the same order.
The committed `fixtures/w3` sets are this sequence's output over the mini subset of the model.

- `gen_binary_files` loads the table text through the pin's two text loaders with `USE_TONE`. Each loader compares only the key count with the phrase length and skips a mismatched line with a diagnostic. Both use the direct parser (`input::direct`, [direct parsers](input.md#direct-and-table-text-parsers)), which resolves each segment through the pinyin index.
- `import_interpolation` reads `interpolation2.text` through the tagger ([below](#the-interpolation-text)). It adds the `\1-gram` counts to the phrase-library chunks and the `\2-gram` rows to `bigram.db`.
- `gen_unigram` adds 1 to the unigram frequency of every token in the `SYSTEM_FILE` and `DICTIONARY` libraries, default and addon. So no token's frequency is zero, and the unigram total includes the floor.

## Segmenters

`ngseg` and `spseg` read UTF-8 lines and write the segmented format: one `{token} {text}` line per word, with `0` (`null_token`) lines between sentences.
They share the line framing and the unknown-run handling; only the scorer of a dictionary run differs.

- Each character is classified as segmentable (a one-character phrase-table hit) or unknown. A run of one class is passed to the scorer or printed as `0 {raw}`.
- An empty or invalid line prints a `0` line. `--generate-extra-enter` adds a `0` line after each input line. A final `0` line always ends the output.
- `ngseg` scores a segmentable run with the bigram Viterbi of the pin's `PhraseLookup::get_best_match` (`phrase_lookup.cpp:119-157`), under λ from `table.conf`. Its implementation is `segment::trellis` in `oxpinyin-utils`; the engine's [phrase segmentation](conversion.md#phrase-segmentation) runs the same algorithm.
- `spseg` scores a run by an O(n²) dynamic program over span ends (`spseg.cpp:86-168`). From each start, the spans are tried shortest first. A span counts if the phrase table finds it, or if it is one character long (then with `null_token`). Each span that counts adds 1 to a counter that starts at the start's score, and the counter is the cost of reaching that span's end. So a span's cost also counts the shorter spans before it from the same start. A step is replaced only on a strict improvement, so the first path wins a tie. A multi-character span that does not count goes on to the next length. After a span that counts, the inner loop stops if the search is not `SEARCH_CONTINUED`.
- `mergeseq` reads the segmented format. It queues tokens and, at a separator or when the queued length reaches 16 characters, replaces the longest queue prefix that is a known phrase with that phrase's token (`mergeseq.cpp:78-126`). The prefix shrinks from the end; the lowest token of a multi-token hit is taken.

## Counting

`gen_ngram` reads one segmented line at a time and keeps the previous and current tokens (`gen_ngram.cpp:78-118`):

1. The token is the text before the first space or tab. An empty line gives `null_token`.
2. A `null_token` line is skipped.
3. Every other token adds 1 to its unigram frequency, on top of the `gen_unigram` floor.
4. After a `null_token`, the pair is counted against `sentence_start`, unless `--skip-pi-gram-training` skips it.
5. The pair `(prev → cur)` adds 1 to the previous token's `SingleGram` row and to the row's total.

The stored bigram value is the raw count. Probabilities exist only when a row is read ([bigram](dictionary.md#bigram)).
`gen_deleted_ngram` counts the held-out slice the same way into `DELETED_BIGRAM`, adds no unigram frequency and does not save the phrase index.

## Lambda estimation

`estimate_interpolation` estimates the weight λ of λ·P_bi + (1−λ)·P_uni by deleted-interpolation expectation-maximisation over the held-out bigram (`estimate_interpolation.cpp:30-88`).
For each held-out predecessor it iterates from λ = 0.6 until the change is at most 0.001:

λ′ = (1 / total) · Σ count(w) · λ·P_bi(w) / (λ·P_bi(w) + (1−λ)·P_uni(w))

The sum is over the held-out successors w with their counts. P_bi is `freq / total_freq` of the system row, and P_uni is the token's unigram frequency over the phrase index's total frequency, the floor included.
A term with a zero denominator is skipped.
The program prints the arithmetic mean of the per-predecessor values, not one global estimate.
The trainer writes that value into `table.conf` (`make modify LAMBDA_PARAMETER=…`); `interpolation2.text` does not carry it.

The pin's test of `get_phrase_item` reads `if (!get_phrase_item(...))`, which is true on success because `ERROR_OK` is 0 (`:68`). The port keeps that reading.

## K-mixture model

The K-mixture model (KMM) keeps the same counts as `gen_ngram` in a different store, with the statistics that pruning needs.
The `k_mixture_model` module of `oxpinyin-utils` uses the pin's `FlexibleBigram` container on the backend's own files.
Values are `f64` (the pin's `parameter_t`) and counts are `u32`.

```mermaid
erDiagram
    MAGIC ||--o{ W1_HEADER : "one per predecessor"
    W1_HEADER ||--o{ PAIR : "one per successor"
    MAGIC {
        u32 WC "instances of all words"
        u32 N "documents"
        u32 total_freq "sum of unigram frequencies"
    }
    W1_HEADER {
        u32 WC "instances of W1 as predecessor"
        u32 freq "unigram frequency of W1"
    }
    PAIR {
        u32 WC "pair instances (T)"
        u32 N_n_0 "documents with the pair"
        u32 n_1 "documents with exactly one"
        u32 Mr "most instances in one document"
    }
```

With N documents, T = `WC`, n₀ = N − `N_n_0` and n₁ = `n_1`, the model is (`k_mixture_model.h:45-118`):

- α = 1 − n₀/N, γ = 1 − n₁/(N − n₀), B = (T − n₁)/(N − n₀ − n₁), and B = 2 when both differences are zero;
- Pr(0) = 1 − α, Pr(1) = α(1 − γ), Pr(k > 1) = (αγ/(B − 1)) · (1 − 1/(B − 1))^(k−2).

| Program | Function |
|---|---|
| `gen_k_mixture_model` | Each input file is one document. It counts the document's unigrams and pairs with `gen_ngram`'s boundary rules, then folds them into the model. A pair whose count exceeds max(20, ⌈Mr · 3.0⌉) (20 for a new pair; the defaults of `--maximum-occurs-allowed` and `--maximum-increase-rates-allowed`) is skipped and its count is taken back from the unigram counts. Otherwise `WC`, `N_n_0`, `n_1` and `Mr` are updated. After each document the magic header's `N` goes up by one. |
| `estimate_k_mixture_model` | The λ estimation above, per predecessor of the held-out model, with P_bi = pair `WC` / header `WC` and P_uni = header `freq` / magic `total_freq`. It prints the mean as `average lambda`. The trainer sorts the candidates by it, highest first. |
| `merge_k_mixture_model` | A merge of two models. Matching fields add (`Mr` takes the maximum); array headers add field by field and wrap; a magic-header `WC` or `total_freq` sum that would wrap stops the merge with `EOVERFLOW`. For an existing predecessor the first record for each successor wins, because the pin ignores the refused insert of a duplicate. |
| `validate_k_mixture_model` | Checks magic `WC` = magic `total_freq` (non-zero), the header sums against the magic header and the pair sums against each header. It exits `ENODATA` on a failure. |
| `prune_k_mixture_model` | Removes a pair when Pr(at least K occurrences) = 1 − Σ_{k<K} Pr(k) is below the CDF threshold, and subtracts its `WC` from the header and the magic header. Then it drops every all-zero header. |
| `export_k_mixture_model`, `import_k_mixture_model` | The KMM text form: a `\data model "k mixture model" count … N … total_freq …` header, `\1-gram` items with `count` and `freq`, and `\2-gram` items with `count`, `T`, `N_n_0`, `n_1` and `Mr`. Import is the reverse. |
| `k_mixture_model_to_interpolation` | Converts KMM text to interpolation text. The `\1-gram` count is the KMM `freq`; `sentence_start` and zero frequencies are dropped. The `\2-gram` count is the KMM `count`. |

Within one document the result does not depend on hash order: each update is commutative.
Across documents the order matters through `Mr` and the cap, so the utilities take documents in the order the trainer passes them.

## The interpolation text

`interpolation2.text` and the KMM text are tagged text. The pin reads every line with `taglib_read` (`tag_utility.cpp:171-264`); `oxpinyin-utils` has one port of it, `utils_helper::taglib`.
Its character steps and warnings are GLib's calls through the tool boundary ([external I/O boundary](../findings/external-io-boundary.md)).

```text
\data model interpolation
\1-gram
\item <token> <phrase> count <freq>
\2-gram
\item <t1> <w1> <t2> <w2> count <count>
\end
```

A line is `<tag> <positional values> <key> <value> …`.
After the positional values, the tail is read in pairs. An ignored tag is skipped with the token after it. A tag that is not registered is warned about and skipped with the token after it. A required tag takes the token after it as its value.
A line is refused when a required tag is missing or has no value:

| Line | Result |
|---|---|
| `\item 10 甲 count 5` | token 10, word 甲, count 5 |
| `\item 10 a b c count 5` | word `a`; `b` and `c` are dropped |
| `\item 10 甲 乙 count 5` | refused: `乙` takes `count` with it, so `count` is missing |
| `\item 10 甲 count 5 foo` | count 5; `foo` is warned about and dropped |
| `\item 10 甲` | refused: `count` missing |
| `\data` | refused: `model` missing |
| `\item 10 "a b" count 5` | quotes make one token |

Each caller reads the `\data` line without `check_result` and fails on a refused or wrong header. It wraps every later `taglib_read` in `check_result`, an `assert` that the pin's build keeps, so a refused body line aborts the utility.
A blank line and a quoted token that ends in a backslash dereference a null pointer at the pin. The port answers them as `taglib::Undefined` and the utilities refuse them (class (b), [algorithm precondition violations](../findings/compatibility-policy.md#algorithm-precondition-violations)).
A repeated `\1-gram` token adds, and a zero count changes nothing, because `import_interpolation` calls `add_unigram_frequency` (`import_interpolation.cpp:141`).
A missing or wrong `\data` header makes `import_interpolation` exit `ENODATA`.

## Evaluation

`eval_correction_rate` decodes each test sentence of `evals2.text` from its pronunciations and compares the result with the source (`eval_correction_rate.cpp:36-208`).
Each token takes its highest-frequency pronunciation (the first on a tie, index 0 when all are zero), so each sentence gives one key per character.
The decoder is a term-for-term port of the pin's `PhoneticLookup<1,1>::get_nbest_match` in `utils::training::eval`: a beam of 32, the bigram branch before the unigram branch, and log((λ·P_bi + (1−λ)·P_uni) · P_pron) at the pin's float widths.
It reads only the unigrams and rows that a step asks for.
It prints `correction rate:%f`, the passed count over the tested count.

Decision: the evaluator does not use the engine's decoder. The engine's sentence scoring includes the rulings in [conversion](conversion.md#scores), which give a different rate.

## Table generators

`gen_pinyin_table` and `gen_zhuyin_table` build the system table text from dictionary sources.
`gen_pinyin_table::Table` holds the shared phrase tree, stable sort and output loop; each utility supplies its parser and renderer.

- `gen_pinyin_table` reads rows with `fscanf("%1023s %1023s %u")` and `feof` (`gen_pinyin_table.cpp:134-157`), so a last row whose frequency ends at end of file is dropped. It parses full pinyin with `PINYIN_CORRECT_ALL | USE_TONE`.
- `gen_zhuyin_table` reads with C++ `getline`, splits at most twice on single spaces and parses direct zhuyin with `USE_TONE | FORCE_TONE`, tone 1 by default (`gen_zhuyin_table.cpp:140-195`).
- A phrase of 16 or more characters is refused.
- The phrase tree orders by length, then by native-endian UCS-4 bytes. A `BTreeMap` keyed on `to_ne_bytes` gives the pin's `memcmp` order. Readings keep insertion order; a duplicate reading adds its frequency with `u32` wrap.
- Each length group is sorted stably by the first reading's key order (`exact_compare2`, field by field the pin's `pinyin_exact_compare2`).
- Output opens after every input is read. Each phrase gets one token, and every frequency below 3 is raised to 3.

## Determinism

- The KMM export and merge walk the container in the backend's native order, as the pin does. Within one predecessor, the export lists successors in token order.
- `f64` operations keep the pin's order in the KMM math and the λ estimation.
- The utilities make the pin's `setlocale(LC_ALL, "")` call through the tool boundary.
- `gen_ngram`, `gen_k_mixture_model` and `eval_correction_rate` read with `std::getline`, so a last line without a newline is counted.

## Comparison surface

The pin's training corpus is not documented, so parity is algorithmic: the same output for the same input.
Reproducing the shipped `interpolation2.text` and redistributing a corpus are out of scope ([model provenance](../findings/model-provenance.md)).

| Stage | Compared output |
|---|---|
| `ngseg`, `spseg`, `mergeseq` | the token stream, byte for byte |
| `gen_unigram`, `gen_ngram`, `gen_deleted_ngram` | the `export_interpolation` dump, and the backend's own chunk and DBM files |
| KMM generate, merge, prune | the KMM export text |
| KMM estimate, `estimate_interpolation` | `average lambda:%f` |
| `k_mixture_model_to_interpolation` | `interpolation2.text` |
| `eval_correction_rate` | `correction rate:%f` |

## Constants

| Name | Value | Pin |
|---|---|---|
| `MAX_PHRASE_LENGTH` | 16 | `novel_types.h:119` |
| `null_token` | 0 | `novel_types.h:121` |
| `sentence_start` | 1 | `novel_types.h:122` |
| `parameter_t` | `double` | `novel_types.h:130` |
| KMM maximum occurs, increase rate | 20, 3.0 | `gen_k_mixture_model.cpp` |
| λ seed, tolerance | 0.6, 0.001 | `estimate_interpolation.cpp:34-35` |
| Generated table frequency floor | 3 | `gen_zhuyin_table.cpp:267-334` |
