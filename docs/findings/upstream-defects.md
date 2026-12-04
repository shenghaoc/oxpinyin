# Upstream defects

Status: **register**

This register lists the libpinyin, libpinyin trainer and ibus-libpinyin defects that oxpinyin collects to report upstream.
Each entry states the defect, its location at the pin and the expected behaviour.
Lines are at libpinyin 2.11.92, `074a2219`, where each defect is present; trainer lines are at the [trainer pin](../packaging.md#trainer-utility-layout).
How oxpinyin answers each defect is in the [divergence register](upstream-divergences.md) and the [compatibility policy](compatibility-policy.md).

The assert findings assume the pin's default build: autotools' `-g -O2` without `-DNDEBUG`, so `assert()` is live.

## 1. Heap over-read in `pinyin_get_full_pinyin_auxiliary_text`

- **Defect:** the mid-key cursor branch computes `len = cursor - begin` in raw-input offsets and then calls `g_strdup(pinyin + len)` on the canonical spelling. When `begin < cursor < end` and `len > strlen(pinyin)`, it reads past the string and returns heap bytes to the frontend. Forming the pointer is undefined, so a fault is also possible. Triggers: SECONDARY_ZHUYIN `tzuei` at cursor 4; LUOMA `jhih` at cursor 3 and `rih` at cursor 2.
- **Location:** `src/pinyin.cpp:3414-3419`.
- **Expected:** clamp `len` to `strlen(pinyin)` before the split. An in-bounds result does not change.

## 2. `pinyin_get_sentence` is inconsistent on an out-of-range index

- **Defect:** an out-of-range index returns `false` on an empty result set and fails `assert(index < results.size())` on a non-empty one.
- **Location:** `src/pinyin.cpp:1463-1482`.
- **Expected:** return `false` for every index at or past the row count.

## 3. `contains_incomplete_pinyin` aborts on a toned initial-only key

- **Defect:** under `PINYIN_INCOMPLETE | USE_TONE` the parser accepts `n4`, an initial-only key with a tone. Every pinyin-table search asserts `CHEWING_ZERO_TONE == key.m_tone` for such a key, so the first search aborts.
- **Location:** `src/storage/pinyin_phrase3.h:146-156`.
- **Expected:** search the incomplete key without its tone, or refuse the toned key at parse.

## 4. Scheme setters abort or report false success

- **Defect:**
  - Zhuyin `STANDARD_DVORAK` (7), a valid scheme: the setter deletes the old parser (`src/pinyin.cpp:1163-1164`), and the dvorak arm assigns its tables and falls through into `default: abort()` (`src/storage/zhuyin_parser2.cpp:291-295`).
  - Double pinyin `CUSTOMIZED` (30): aborts inside `DoublePinyinParser2::set_scheme` after the fallback table is already cleared (`src/storage/pinyin_parser2.cpp:611-612`).
  - Double pinyin out of the enum (0, 7–29, 31 and above): the parser clears `m_fallback_table` and returns `false` (`pinyin_parser2.cpp:582`); the wrapper ignores the result and returns `true`.
- **Location:** as listed.
- **Expected:** the dvorak arm returns `true` after its assignments; `CUSTOMIZED` is validated before any change; the wrappers return the parser's result.

## 5. Tkrzw has no upstream CI coverage

- **Defect:** `configure.ac` accepts `--with-dbm=Tkrzw`, but `CMakeLists.txt` cannot select it, and neither workflow builds it: `make-check.yml` configures Berkeley DB and `cmake.yml` takes Kyoto Cabinet. CMake selects Berkeley DB when it is installed and Kyoto Cabinet otherwise, with no option to name the backend. The `--with-dbm` help string names only Berkeley DB and Kyoto Cabinet. Debian testing and unstable build the Tkrzw configuration.
- **Location:** `configure.ac`, `CMakeLists.txt`, `.github/workflows/make-check.yml`, `.github/workflows/cmake.yml`.
- **Expected:** a CI job for the Tkrzw configuration, a CMake option for the backend, and a help string that names Tkrzw.

## 6. `pinyin_init` leaves the process `LC_NUMERIC` at "C"

- **Defect:** each function saves the return value of `setlocale(LC_NUMERIC, "C")`, which is the new locale, and restores it, so the category stays "C". Every early return also skips the restore. The state remains after a failed init and after `pinyin_fini`, which saves `user.conf`.
- **Location:** `src/storage/table_info.cpp`: `SystemTableInfo2::load` (`:197`, `:291`), `UserTableInfo::load` (`:328`, `:372`), `UserTableInfo::save` (`:378`, `:394`); early returns at `:199-202`, `:330-333`, `:339-348`.
- **Expected:** query the old value with `setlocale(LC_NUMERIC, NULL)`, copy it, switch, and restore on every exit; or use a thread-local `uselocale` and leave the process locale alone.

## 7. Berkeley DB `load_db` leaks temporary handles on failure

- **Defect:** three `load_db` methods create `tmp_db` with `db_create` and return `false` after a failed `tmp_db->open` or `copy_bdb` without `tmp_db->close`. The Berkeley DB contract requires `DB->close` after a failed open. An empty user directory takes the failed-open path on every init, so the loss grows with each init and fini.
- **Location:** `src/storage/chewing_large_table2_bdb.cpp:115-130`, `src/storage/phrase_large_table3_bdb.cpp:130-145`, `src/storage/ngram_bdb.cpp:61-76`.
- **Expected:** close the temporary handle before each early return, keeping the `false` result.

## 8. Berkeley DB `save_db` syncs the in-memory handle

- **Defect:** each `save_db` calls `tmp_db->sync(m_db, 0)`, which syncs the in-memory source handle instead of the new file. There is no observable effect, because `DB->close` without `DB_NOSYNC` syncs the file.
- **Location:** `src/storage/ngram_bdb.cpp:103`, `src/storage/chewing_large_table2_bdb.cpp:157`, `src/storage/phrase_large_table3_bdb.cpp:172`, `src/storage/punct_table_bdb.cpp:133`.
- **Expected:** `tmp_db->sync(tmp_db, 0)`.

## 9. `SORT_BY_PINYIN_LENGTH` compares the span in 8 bits

- **Defect:** the comparator reads the span as `guint8 len = m_end - m_begin`, but the span is a `guint16` difference with no 255-byte bound: any run of apostrophes is accepted, and the matrix search steps over the zero keys. A span of 256 bytes or more wraps and sorts as a short one.
- **Location:** `src/pinyin.cpp:1692-1694`; the span at `:103-104` and `:2246`.
- **Expected:** compare the spans as `guint16`.

## 10. Beam and final-tail selection use a non-strict comparator

- **Defect:** `trellis_value_less_than<2>` can be true in both directions for two candidates of one selection: the longer-sentence branch lets an adjacent longer sentence win by `log(1.2f)`, and the shorter-sentence fallback wins in the reverse direction. `std::make_heap` and `std::pop_heap` require a strict weak ordering. Live cases: `jianai` at step 4 (beam) and `bian` at step 4 (final tails).
- **Location:** `src/lookup/phonetic_lookup.h:39,65-90`; selection at `:143-171`, called at `:331-335` and `:770-771`.
- **Expected:** rank by `poss − length · ln 1.2`, with an explicit tie order for batch selection ([register entry](upstream-divergences.md#pinyin-trellis-adjusted-cost--s1s2-repair)).

## 11. Tail sorting truncates score differences

- **Defect:** `trellis_value_compare` returns `-(lhs->m_poss - rhs->m_poss)` as `gint`, so two scores less than one log unit apart compare equal, and the relation is not transitive. `g_ptr_array_sort` requires a consistent total order. Live case: `qian` at step 4.
- **Location:** `src/lookup/phonetic_lookup.h:174-178`, called at `:337`.
- **Expected:** a stable descending comparison of `m_poss` without truncation.

## 12. The two-slot trellis node evicts its best resident

- **Defect:** the comments describe a worst-at-front bounded queue, but `trellis_value_comp` is an ordinary less-than with `std::push_heap` and `std::pop_heap`, so the front is the best resident. A full node admits only a newcomer better than the front and evicts the front. With residents −10 and −20, a newcomer −5 leaves {−5, −20}, and a newcomer −15 is refused.
- **Location:** `src/lookup/phonetic_lookup_heap.h:25-36,56-81`.
- **Expected:** keep the worst resident at the front with the inverse heap order, and refuse a tying newcomer.

## 13. A reloaded library's total applies logged item changes twice

- **Defect:** `pinyin_save` compacts the index, so each total already includes every item change, and `SubPhraseIndex::diff` logs that total in a `LOG_MODIFY_HEADER` record before the item records. On reload, the header sets the total, and then each ADD adds its frequency again, each REMOVE subtracts its frequency again, and each enlarging MODIFY applies its change again. The facade total divides every unigram probability.
- **Location:** `src/storage/phrase_index.cpp:393-399` (diff), `:453-512` (merge), `:215`, `:233`; `src/pinyin.cpp:1139`, `:1814-1815`.
- **Expected:** after the last item record, set `m_total_freq` to the header's new total.

## 14. Pinyin candidate frequency converts an out-of-range `gfloat` to `guint32`

- **Defect:** each candidate frequency is a `gfloat` score times 2²⁴, stored in a `guint32`. λ comes from `table.conf` with no range check and can be NaN. With λ above 1 the score can be negative; with λ far below 0 it can reach 2³²; a prefix or addon total of 0 gives infinity or NaN. The conversion is then undefined (C11 6.3.1.4).
- **Location:** `src/pinyin.cpp:1821-1824`, `:1838-1841`, `:1862-1866`, `:1919-1921`; λ at `src/storage/table_info.cpp:220`.
- **Expected:** check λ against [0, 1] at load. Store 0 for a NaN or negative score and `G_MAXUINT32` for a score of 2³² or more; convert any other score as now. A clamp between two `gfloat` bounds is not enough: NaN passes a comparison, and `G_MAXUINT32` as a `gfloat` rounds to 2³².

## 15. Zhuyin candidate frequency converts a negative `gfloat` to `guint32`

- **Defect:** the zhuyin form of item 14. With λ above 1 the scaled score can be −1 or less, and the conversion is undefined.
- **Location:** `src/zhuyin.cpp:1264-1268`; λ at `src/storage/table_info.cpp:220`.
- **Expected:** the check and the guarded store of item 14.

## 16. `pinyin_get_pinyin_key_rest_positions` dereferences a NULL key rest

- **Defect:** `pinyin_get_pinyin_key_rest` sets `*ppkey_rest = NULL` and returns `false` at an offset with no key, for example after a valid prefix of `nih`. `pinyin_get_pinyin_key_rest_positions` reads `key_rest->m_raw_begin` with no check. ibus-libpinyin passes the result on without checking the return value (`PYPLibPinyinCandidates.cc` `selectCandidate`, ibus-libpinyin issue 566), so the frontend crashes.
- **Location:** `src/pinyin.cpp:2944-2965`, `:2967-2977`.
- **Expected:** `pinyin_get_pinyin_key_rest_positions` returns `false` for a NULL key rest, and the frontend checks the result of `pinyin_get_pinyin_key_rest`.

## 17. The bigram export iterator joins an unterminated vector

- **Defect:** `pinyin_bigram_iterator_has_next_phrase` builds each pronunciation in a `GPtrArray` and passes its data to `g_strjoinv` and `g_strfreev` without the NULL terminator that the unigram export adds (`:730`). The functions read past the array. The first export after a train can fault.
- **Location:** `src/pinyin.cpp:844-850`, `:857-863`.
- **Expected:** add a NULL element before `g_ptr_array_free`, as the unigram export does.

## 18. The trainer's punctuation table name does not match `gen_binary_files`

- **Defect:** `genpunct.py` writes its punctuation table as `puncts.table` in the trainer's own `genpunct` directory, and no trainer step copies it into the libpinyin `data/` directory. `gen_binary_files --gen-punct-table` reads `punct.table` from its table directory, so the trainer's output is not read without a manual rename.
- **Location:** trainer `lib/myconfig.py:195-196`, `:210-211`; libpinyin `data/Makefile.am:24`, `:60`; `utils/storage/gen_binary_files.cpp:96`.
- **Expected:** one file name on both sides, or a trainer step that installs the table as `data/punct.table`.
