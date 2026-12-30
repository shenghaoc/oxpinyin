# Dictionary: data files, store, model and user state

Status: **reference** · Pin: libpinyin `074a2219` (2.11.92)

The `dictionary` module reads the system data, keeps the user state, and gives the decoder its counts.
oxpinyin reads and writes the pin's own files on each backend, with no conversion step ([backends and user data](../findings/compatibility-policy.md#backends-and-user-data)).
Pin citations are `file:line` under `src/` at `074a2219`; the tkrzw file is cited where the three backends share the logic.
oxpinyin citations name items.

## System data files

The [system data pipeline](tools.md#system-data-pipeline) builds the system data files from the model's text tables.

```mermaid
erDiagram
    TABLE_CONF ||--|{ LIBRARY_ROW : "lists 8 default rows, 12 addon rows"
    LIBRARY_ROW ||--o| PHRASE_LIBRARY : "content file (MemoryChunk)"
    PHRASE_LIBRARY ||--|{ PHRASE_ITEM : "slot -> offset -> item"
    PHRASE_ITEM ||--|{ PRONUNCIATION : "keys + frequency"
    PINYIN_INDEX }|--|{ PHRASE_ITEM : "key -> tokens"
    PHRASE_INDEX }|--|{ PHRASE_ITEM : "UCS-4 text -> tokens"
    BIGRAM ||--|{ BIGRAM_RECORD : "previous token -> SingleGram"
    BIGRAM_RECORD }|--|| PHRASE_ITEM : "next token"
    PUNCT }o--|| PHRASE_ITEM : "token -> punctuations"
```

| File | Container | Key → value | Reader |
|---|---|---|---|
| `pinyin_index.bin`, `addon_pinyin_index.bin` | tree DBM | packed `ChewingKey[L]` → `PinyinIndexItem2<L>[]` | `data::chewing_table::ChewingTable` |
| `phrase_index.bin`, `addon_phrase_index.bin` | tree DBM | UCS-4 text → `u32` tokens | `data::phrase_table::PhraseTable` |
| `gb_char.bin`, `gbk_char.bin`, `opengram.bin`, `merged.bin`, 12 addon files | `MemoryChunk` | slot → item | `data::phrase_library::PhraseLibrary` |
| `bigram.db` | hash DBM | previous token → `SingleGram` | `data::bigram_table::BigramTable` |
| `punct.bin` | tree DBM | token → UCS-4 runs | `data::punct::PunctTable` |
| `table.conf` | text | versions, λ, formats, library rows | `data::table_info::TableConf` |

The DBM files are backend-specific; the chunk files are not.
File magic tells them apart: Kyoto Cabinet starts `4b 43 0a 00`, tkrzw starts `TkrzwHDB`, and a chunk starts with its length and checksum.
Every reader is lazy: opening attaches the DBM handles and maps the chunks, and each lookup is a point read, except `search_suggestion` in the phrase and pinyin indexes, which walks the rows under a key prefix ([phrase index](#phrase-index)).
The pin stores `u32`, `ucs4_t` and `ChewingKey` fields in host order; every supported target is little-endian, and the readers refuse to compile for big-endian targets.

### MemoryChunk phrase libraries

```text
u32 length      file size − 8; a mismatch refuses the map
u32 checksum    XOR of the payload's u32 words, tail bytes shifted in
payload:
  u32 total_freq
  u32 index_one, index_two, index_three   section offsets; index_one is 17
  '#' at [16], [index_two − 1] and [index_three − 1]
  @index_one: u32 offset[slot]            0 = no item; relative to index_two
  @index_two: items                       the first item is at 8
      u8 length, u8 n_pronunciations, u32 unigram,
      ucs4 text[length],
      { ChewingKey keys[length], u32 freq } × n_pronunciations
```

The pin writes this in `include/memory_chunk.h` and `storage/phrase_index.cpp`.
`data::chunk_format` owns the frame and checksum; `data::phrase_library` owns the payload.
The offset array gives O(1) slot → item.
Offsets are unaligned, so the reader reads `u32` values at any offset.
An item is `6 + 4L + n(2L + 4)` bytes.
`get_range` answers `1 .. range_end`, with trailing empty slots removed.
Both length fields are 8-bit, so the 256th distinct pronunciation wraps the count to zero (`storage/phrase_index.h:100-114`).
Checking the checksum pages the whole file in.

**Edits.**
The pin maps a chunk `PROT_READ|PROT_WRITE, MAP_PRIVATE` and edits items in place (`include/memory_chunk.h:505-506`).
oxpinyin maps the chunk read-only and applies edits as [journal replay](#journal-replay) into a private copy.

### Tokens and libraries

A `phrase_token_t` is a 4-bit library index (bits 24–27) and a 24-bit slot (`PHRASE_MASK`, `include/novel_types.h:41-46`).
The facade has 16 library slots (`PHRASE_INDEX_LIBRARY_COUNT`).

`table.conf` lists the libraries:

| Index | Default library | Content file | Type |
|---|---|---|---|
| 0 | RESERVED | — | not used |
| 1 | GB_DICTIONARY | `gb_char.bin` | SYSTEM_FILE |
| 2 | GBK_DICTIONARY | `gbk_char.bin` | SYSTEM_FILE |
| 3 | OPENGRAM_DICTIONARY | `opengram.bin` | SYSTEM_FILE |
| 4 | MERGED_DICTIONARY | `merged.bin` | SYSTEM_FILE |
| 5 | ADDON_DICTIONARY | `addon.bin` | USER_FILE |
| 6 | NETWORK_DICTIONARY | `network.bin` | USER_FILE |
| 7 | USER_DICTIONARY | `user.bin` | USER_FILE |

A `SYSTEM_FILE` library has a system chunk and a `.dbin` journal in the user directory.
A `USER_FILE` library exists only in the user directory.
The addon space uses indexes 4–15 for `art.bin` to `technology.bin`.
Index 4 means `merged` in the default facade and `art` in the addon facade; the facade that holds a token decides.
`data::dict` has `SystemDictionary` and `AddonDictionary` for the two spaces.

`data::phrase_libraries::PhraseLibraries` holds the 16 slots and the facade total.
`user::library_table::LibraryTable` and `data::library_set::LibrarySet` describe which libraries a session loads.
Library order breaks ties in several places, such as `reduce_tokens` and the LONGER candidate.

`table.conf` holds the binary format version (7), the model data version, λ, the source table format and the database format (`BerkeleyDB`, `KyotoCabinet` or `Tkrzw`).
The pin reads it with `fscanf` (`storage/table_info.cpp:194-294`): 6 conversions per library row and at most 255 bytes per `%s` field.
`io::native` makes the same libc calls with the same format strings, so stream position, return counts and the dropped short last row match.

**Decision.**
A Rust parser for `table.conf` was rejected under the [external I/O ruling](../findings/external-io-boundary.md).

### Pinyin index

Two key spaces share one DBM (`storage/pinyin_phrase3.h:160-178`):

- The **complete** key is the packed `ChewingKey[L]` with each tone zeroed.
- The **incomplete** key keeps only each initial.

They cannot collide: an incomplete key has middle and final zero, and a complete key keeps them.

The value is an array of `PinyinIndexItem2<L>`: a `u32` token, then `L` keys with their tones (`:181-196`).
Each item is padded to 4 bytes: `stride = (4 + 2L + 3) & ~3`.
The pin's writer leaves the padding uninitialized; oxpinyin writes zeros ([padding record](../findings/upstream-divergences.md#the-pinyin-index-dbms-carry-uninitialized-struct-padding)).
Items keep `gen_binary_files` insertion order, which is library order.

For a new key of length L, `add_index` also writes an empty value for each shorter prefix until one exists (`storage/chewing_large_table2_tkrzwdb.cpp:261-313`).
A search answers `SEARCH_NONE` for an absent key, `SEARCH_CONTINUED` for a present key, and `SEARCH_OK` as well when an item matches.

The pin takes the `equal_range` of the items under `phrase_less_than_with_tones` (`storage/chewing_large_table2.h:136-153`).
Every item of a row compares equal to the row's key, so that range is the whole row filtered in stored order.
`visit_matching_items` is that linear filter: it borrows the row and visits only the matching tokens.
A failed first read of a row is a miss on both sides.

### Phrase index

The key is the phrase as `ucs4_t[]`; the value is a flat `u32` token array (`PhraseLargeTable3`, `storage/phrase_large_table3.cpp:29-102`).
Prefix markers are written as for the pinyin index.
A value whose length is not a multiple of 4 is a parse error.

`RuntimeDict::tokens_for_ucs4` reads the system row, then the live user row.
Its stable library sort is the pin's `reduce_tokens` (`storage/phrase_large_table3.h:77-91`): it keeps stored order within each library.

`search_suggestion` requires the prefix key, jumps to it, steps past it, and decodes entries while their keys continue the prefix (`storage/phrase_large_table3_tkrzwdb.cpp:155-191`).
`PhraseTable::search_suggestion` walks the same cursor, so prediction order is the DBM's key order.

### Bigram

`bigram.db` is the one hash container.
The key is the previous token's 4 bytes.
The value is a `SingleGram`: a `u32` total, then `{u32 next, u32 count}` records sorted by token (`storage/ngram.cpp:31-70`).

`dictionary::single_gram` operates on those bytes: `lower_bound`, `insert_freq`, `mask_out` and `merge_single_gram`.
`lower_bound` is libstdc++'s algorithm, which gives a deterministic result on an unsorted row.
That result reaches output, so the byte-level shape is kept ([unsorted record search](../findings/upstream-divergences.md#flexiblebigram-unsorted-record-search)).
Each decoder step loads the row natively; there is no row cache ([native-read ruling](../findings/compatibility-policy.md#sentence-start-bigram-caching)).

### Punctuation

`punct.bin` maps a token to concatenated zero-terminated UCS-4 runs (`storage/punct_table.cpp:41-94`).
`row_format::punct::decode_puncts` walks whole `u32` words ([whole-word record](../findings/upstream-divergences.md#punctuation-values-contain-whole-words)).
`pinyin_init` ignores a failed attach, and so does oxpinyin.

## The store seam

`dictionary::store` is an ordered byte key-value store in two tiers:

```mermaid
classDiagram
    class RawReadStore {
        <<trait>>
        open_read_only(path)
        open_hash_read_only(path)
        get_raw(key)
        range_raw(lo, hi, visit)
        scan_raw(visit)
        native_keys()
    }
    class WriteStore {
        <<trait>>
        create(path)
        create_hash(path)
        create_in_memory()
        set_raw(key, value)
        remove_raw(key)
        rewrite_raw(key, edit)
        flush()
    }
    class UserBigramDb {
        <<trait>>
        load_db(path)
        save_db(path)
        load(token)
        store(token, gram)
        remove(token)
        keys()
    }
    RawReadStore <|-- WriteStore
    WriteStore <|.. TkrzwStore
    WriteStore <|.. KcStore
    WriteStore <|.. BdbStore
    UserBigramDb <|.. TkrzwUserBigramDb
    UserBigramDb <|.. KcUserBigramDb
    UserBigramDb <|.. BdbUserBigramDb
    class DefaultStore {
        <<type alias, chosen by cfg>>
    }
    DefaultStore ..> TkrzwStore : feature tkrzw
    DefaultStore ..> KcStore : feature kyotocabinet
    DefaultStore ..> BdbStore : feature bdb
```

Each store file is one raw keyspace, as each pin DBM file is one database with no subdatabase name.

**The one ordering rule.**
Keys are ordered by `memcmp` on the stored bytes, shorter key first on a shared prefix.
The raw walks and range bounds use this order and nothing else; the store never decodes a key.
Each backend keeps its default comparator, as the pin does: tkrzw `LexicalKeyComparator` (the `TuningParameters` argument is omitted), Kyoto Cabinet `LEXICALCOMP` (no `rcomp`), Berkeley DB `memcmp` (no `set_bt_compare`).
A different comparator would reorder files the pin wrote.
`store::tests::key_ordering` checks the rule with key sets that cross 256 and hold both `0x00` and `0xFF` lead bytes; a set below 256 cannot tell byte order from integer order, and the `0xFF` keys catch a signed-char compare.

**Containers.**

| Use | tkrzw | Kyoto Cabinet | Berkeley DB 5.3 |
|---|---|---|---|
| System index trees | `TreeDBM` | `TreeDB` | `DB_BTREE` |
| `bigram.db` | `HashDBM` | `HashDB` | `DB_HASH` |
| User bigram in memory | `TinyDBM` | `StashDB`, saved as a `KCSS` snapshot | in-memory `DB_HASH` |
| User indexes in memory | `BabyDBM` | `ProtoTreeDB` | in-memory `DB_BTREE` |

On Kyoto Cabinet the user bigram is not the system bigram's container class: opening `user_bigram.db` through the hash path answers `kcdbopen: missing magic data of the file`.

**Decisions.**

- The backend is chosen at compile time by one Cargo feature, and `DefaultStore` is a cfg alias ([backend selection](../architecture.md#backend-selection)).
  Runtime dispatch, fallback between backends and a pure-Rust database were rejected.
- tkrzw and Kyoto Cabinet are reached through CXX bridges over the pin's concrete classes.
  Kyoto Cabinet's `PolyDB` C API was rejected because it keeps more of the library resident.
- Berkeley DB is reached through bindgen over the system `db.h`; the allowlist is `db_create`, `db_strerror`, `db_version`, `DB`, `DBT`, `DBC`, `DBTYPE` and `DB_*`.
  The pin finds libdb without pkg-config, so the build sets `SYSTEM_DEPS_BDB_NO_PKG_CONFIG` and `SYSTEM_DEPS_BDB_LIB=db`.
- Only libdb 5.3 opens: `check_runtime_version` refuses another major.minor.
  The context open calls it before the profile check, so a refusal writes nothing in the user directory.
  5.3.28 is the last Sleepycat-licensed line, so the profiles this backend writes open in the user's own libpinyin.
- Store handles are neither `Send` nor `Sync` and take no lock.
  The pin opens without `DB_THREAD`, and the C contract allows one call at a time on a context and its handles.
  Cursor reads use caller-owned buffers, so a visitor can call the store again.

**Known gap.**
`create_hash` and `open_hash_read_only` return `Self`, the same type as the ordered tree constructors.
That a hash handle is never asked for an ordered walk holds by call-site convention only; Berkeley DB's `range_raw` sends a hash handle to `range_raw_unordered`.
Each fix (separate hash types, a sealed marker parameter, or a separate unordered trait) changes the store trait and needs a maintainer decision.

### The training container

`tool-support`'s `flexible_ngram` carries the pin's `FlexibleBigram` training container (`storage/flexible_ngram*.h`) on all three backends.
It is a hash container and has no order contract.
The magic record has an 8-byte zero key and holds a 4-byte magic number, then a `MagicHeader`; a gram record has a 4-byte token key and holds an `ArrayHeader`, then items sorted by numeric token.
Berkeley DB reads and writes the headers with `DB_DBT_PARTIAL`; Kyoto Cabinet and tkrzw read the whole value.
`get_all_items` follows each backend's native walk (`RawReadStore::native_keys`): the BDB cursor, Kyoto Cabinet `iterate`, and tkrzw `ProcessEach`, whose bucket order the tkrzw iterator does not reproduce.
Writes are synced once on close, in the pin's `reset()` order.

## The language model

The decoder scores with an interpolated bigram:

P(w | v) = λ · P<sub>bi</sub>(w | v) + (1 − λ) · P<sub>uni</sub>(w)

λ comes from `table.conf`; the stock value is 0.312699.
The pin scans it as `%f` into a `gfloat` under `LC_NUMERIC="C"` (`storage/table_info.cpp:197,220-224`) and derives the unigram weight as `(gfloat)(1. - λ)` (`lookup/phonetic_lookup.h:712-713`).
`data::lm` reads the scanned value through the same scanner.

The user bigram is merged into the system bigram by adding counts before the probability is computed (`merge_single_gram`, `storage/ngram.cpp:277-347`): totals add, shared tokens add, and other tokens carry through.
λ blends the merged bigram with the unigram, not user with system, and there is no separate user weight.
An item-less user gram still adds its total.
The merge is `BigramLanguageModel` in `data::lm`, which answers `MergedGram` and `NbestTokenCosts` (`dictionary::model`).
`UserModel` only records accepted tokens (`observe`, `observe_with_keys`) and adds no score, because a score added after the blend would be a new weighting.

A unigram probability is the item's `u32` count over the facade total.
The pin wraps both at `u32`, and so does oxpinyin.
The floating-point steps are in [conversion](conversion.md#scores).

## The user store

The user directory holds the pin's own file set on each backend:

```mermaid
erDiagram
    USER_CONF ||--|| PROFILE : "versions, database format, open counter"
    PROFILE ||--o| USER_BIGRAM : "user_bigram.db"
    PROFILE ||--o| USER_PINYIN_INDEX : "user_pinyin_index.bin"
    PROFILE ||--o| USER_PHRASE_INDEX : "user_phrase_index.bin"
    PROFILE ||--o{ USER_FILE_CHUNK : "user.bin, addon.bin, network.bin"
    PROFILE ||--o{ DBIN_JOURNAL : "gb_char.dbin, ..., one per SYSTEM_FILE library"
    DBIN_JOURNAL }o--|| SYSTEM_CHUNK : "diff against the shipped chunk"
    USER_PINYIN_INDEX }|--|{ USER_FILE_CHUNK : "key -> user tokens"
    USER_PHRASE_INDEX }|--|{ USER_FILE_CHUNK : "text -> user tokens"
```

A profile written by oxpinyin or by the pin on the same backend opens in the other.
A profile from another backend fails the `database format` check and is wiped, as the pin's `check_format` does.
The user files carry no version beyond the backend's own header.
A damaged file degrades that file alone at load.
The one exception is a `database format:` token that the pin does not know: `user_files.rs` aborts on it, as the pin does (`storage/table_info.cpp:122-133`; [G11](../findings/glib-libc-inventory.md#g11--numeric-parsing-and-locale)).

### Session state

A session keeps the profile in process memory, opened by `UserStore::open_session`: the library arenas, the two user indexes, the user bigram container, the live system items and each library's stored-total offset.
Every value operation runs against that state, and a save writes it back.
The pin also holds the profile in its context and opens no temporary file.
Every open is its own session: two contexts on one directory are independent, and the later save wins.

- **User bigram.**
  The session holds the pin's own in-memory container, loaded once by `load_db` (`store::UserBigramDb`).
  Training, predicted training, prediction, the export walk and `Bigram::mask_out` run the pin's sequences on the raw grams, and `save_db` writes the file.
  Its walk order is therefore the pin's.
- **User indexes.**
  The packed records and their prefix markers live in the backend's in-memory ordered tree (`user::user_index`, `user::user_phrase_table`).
  A reading merged into an existing phrase is never indexed (`pinyin.cpp:569-582`), so the records are saved as they are.
  `user_phrase_index.bin` is read back only as exact (token, text) pairs for removal (`pinyin.cpp:3750`).
- **Library arena.**
  `user::user_library::UserLibrary` keeps one byte extent per slot in a sorted map.
  Loading scans the offset words, sorts the occupied offsets to find item boundaries, and copies the content once.
  Two slots that share an original offset get separate bodies when either is first edited.
  `UserLibrary::store` writes the pin's header offsets, the eight zero bytes before the first item, the bodies in order and the 32-bit total.

**Decision.**
A Rust map for the user indexes was rejected: the native tree's order and its duplicate handling are behaviour.

### Journal replay

A `SYSTEM_FILE` library's edits are a journal of ADD, REMOVE and MODIFY records (`PhraseIndexLogger`, `storage/phrase_index_logger.h`), replayed by `SubPhraseIndex::merge` (`storage/phrase_index.cpp:439-517`).
REMOVE publishes the removal before it compares.
MODIFY compares the old item first, overwrites in place when the payload fits, and otherwise removes and appends.
A failed record stops the replay and keeps the applied prefix.

`user::replay::Merge` keeps the sub-index as the pin does: one offset table and one content buffer, read in place from the library's private copy-on-write mapping until a write must grow them.
A removal writes a zero offset; an add appends and writes the offset.
Content offsets are `u32` and wrap.
`compact` rebuilds both buffers at the pin's points (`:648-675`) and skips a library that no write changed.
`user::system_items::SystemItems` caches decoded items on first use.

**Cost.**
Replay sorts the changed slot IDs once at the end.
For B journal bytes, R touching records and M relocated slots, replay takes O(B + R log R + R log(M+1)) time, where the pin's mapped walk takes O(B + R).
The sort lets later reads find a changed slot by binary search instead of keeping a per-slot flag array for every library.

### Training and edits

`pinyin_train` delegates to `train_result3` (`lookup/phonetic_lookup.h:844-936`).
It trains only positions that hold a ONESTEP constraint, or that follow one:

```text
last = sentence_start                          token 1
train_next = false
for each position i with a token:
    if train_next or constraint[i] is ONESTEP:
        train_next = constraint[i] is ONESTEP
        seed = 69
        if last != 0:
            gram = user_bigram[last] or empty
            if token in gram:  seed = min(max(freq, 69) × 2 wrapping in u32, 22080)
            if gram.total + seed does not wrap:
                if token not in gram:  insert token with count 0
                gram.total += seed;  gram[token] += seed
                store gram as user_bigram[last]
        pronunciation possibility of token += seed × 1
        unigram of token += seed × 7
    last = token
```

While the gram total does not wrap, each repeat adds a seed of twice the old count, so the stored count triples: 69, 207, 621, 1863, 5589, 16767. After that the seed stays at 22080.
`user::seed` holds the constants.
A unigram increment goes to the library that owns the token, so a system token's increment is saved in that library's `.dbin`.

Other edits:

- `pinyin_choose_candidate` writes a constraint for a normal candidate and trains nothing.
  LONGER and SORT_WITHOUT_SENTENCE candidates add 69 × 7 = 483 to the unigram.
  An addon candidate is promoted first ([conversion](conversion.md#addon-promotion)).
- `pinyin_choose_predicted_candidate` adds 483 to the unigram; a bigram row also adds 69 to the bigram (`pinyin.cpp:2591-2640`).
  Neither sets the modified flag.
- `_add_phrase` (`pinyin.cpp:514-612`) merges a new reading into an existing item of the same library, or allocates a new token.
  A new token is the library's `range_end`, past slot 0; after the last slot (`0x00ffffff`) import wraps to slot 1 and addon promotion to slot 0.
  The default count is 5, and the unigram starts at count × 3.
  `user::phrase` and `user::store_arena` implement it.
- `pinyin_remove_user_candidate` removes the item, its text and readings from both indexes, and masks it out of the user bigram (`pinyin.cpp:3724-3767`).
- `pinyin_mask_out` masks the user tables and bigrams, reloads each library and merges its filtered journal, then compacts (`pinyin.cpp:1224-1295`).
  `dictionary::packed_records` removes matching records in one pass, moving each survivor at most once.

Only training and the end of an import set the modified flag, so a save before either does nothing.

### Library transitions

`pinyin_unload_phrase_library` unloads only GBK (`pinyin.cpp:464-475`); `zhuyin_unload_phrase_library` unloads every library but TSI (`zhuyin.cpp:379-390`).
Each flavour's `Context::unload_phrase_library` holds its refusal and answers `bool`, and the C crates forward it.
A context that unloaded the libraries the pin keeps could reach a facade total of zero, and the next ranking would assert on it (`pinyin.cpp:1859`, `zhuyin.cpp:1261`).
Unload removes the sub-index and its share of the facade total.
Load maps the system chunk and merges the `.dbin`, or loads the `USER_FILE` chunk, or creates an empty one.
A save skips an unloaded library and leaves its file on disk.
oxpinyin keeps these transitions in session memory and the runtime's visibility mask, and adds no failure of its own.

### Init and the library loop

```mermaid
flowchart TD
    start([init]) --> conf[read user.conf<br/>check_format]
    conf -->|unknown database format| refuse([refuse open])
    conf -->|other backend, or counter past 6| wipe[wipe profile files]
    conf -->|conforms| loop
    wipe --> loop
    loop{next default row<br/>in index order} -->|SYSTEM_FILE| sys[map system chunk<br/>replay .dbin]
    loop -->|USER_FILE| usr[read user chunk<br/>or create empty]
    loop -->|no more rows| bigram[attach bigram<br/>load user bigram]
    sys -->|fault| stop([stop at first fault])
    usr -->|fault| stop
    sys --> loop
    usr --> loop
    bigram --> ready([session ready])
```

The pin judges each default row, maps its chunk and merges its log, or reads its `USER_FILE` chunk, then moves to the next row; the bigram attaches after the loop (`pinyin.cpp:254-397`; `zhuyin.cpp:198-339`).
`user::library_loop::run` walks `TableConf::default_row_steps` in the same order and asserts or returns at the first fault; nothing after that row is touched.

**Open counter.**
libpinyin raises the counter in `user.conf` at init, writes it back at save, and lowers it at fini (`pinyin.cpp:185-187,1143,1194-1200`).
libzhuyin only reads it at init, writes a fresh marker with counter 0 at save, and writes nothing at fini (`zhuyin.cpp:126-176,741-757`).
`persistence::DictionaryLaw` names the law a session follows.
A process that dies before fini leaves the counter raised, so the init that reads it past `OPEN_COUNTER_LIMIT` (6) wipes the profile, as the pin does.
`UserTableInfo::load` is the pin's four `fscanf` calls (`storage/table_info.cpp:338-359`), byte for byte.

**Directories.**
An empty user directory is the working directory at each file operation, because `g_build_filename` drops an empty element.
Only NULL means no directory: the session keeps its state in memory, and train and save refuse (`UserStore::open_transient`).

### The save cycle

`pinyin_save` returns false without a user directory or without the modified flag (`pinyin.cpp:1132-1147`).
`save_reporting` (`user::persistence`) keeps the pin's file set and order:

```mermaid
sequenceDiagram
    participant C as caller
    participant P as libpinyin law
    participant Z as libzhuyin law
    participant FS as user directory
    C->>P: pinyin_save
    P->>P: compact libraries
    loop each library, then indexes, then bigram
        P->>FS: write name.tmp
    end
    loop same order
        P->>FS: rename name.tmp to name
    end
    P->>FS: mark_version (user.conf with counter)
    C->>Z: zhuyin_save
    Z->>Z: compact libraries
    loop library, indexes, bigram
        Z->>FS: write name.tmp
        Z->>FS: rename name.tmp to name
    end
    Z->>FS: write fresh user.conf (counter 0)
```

A `SYSTEM_FILE` library is saved as a journal: the diff between the live sub-index and the shipped chunk (`pinyin.cpp:944-976`).
A `USER_FILE` library is saved whole.
The diff appends item bytes to one buffer with the chunk header reserved, and checks each `u16` item length before the bulk-copy limit.
The open counter's fini write belongs to the store handle that raised it.
Nothing is durable between saves; `pinyin_fini` does not save.

## The frontend's call pattern

ibus-libpinyin 1.16.5 drives the store this way:

- On a selection it calls `pinyin_choose_candidate`; when the sentence completes, `pinyin_train`; with `remember-every-input`, `pinyin_remember_user_input`; then it arms a save timer (`src/PYPLibPinyinCandidates.cc:95-178`).
- The timer saves 300 s after the last change (`src/PYLibPinyin.cc:216-225,406-431`).
  Focus-out does not save, and shutdown does not flush.
- An import saves at once (`src/PYLibPinyin.cc:275`); clearing user data uses `pinyin_mask_out`.

## Value comparison surface

The export iterators give (phrase, pinyin, count) triples for a library and for the user bigram (`pinyin_begin_get_phrases`, `pinyin_begin_get_bigram_phrases`, `pinyin.h:173-254`).
The bigram export walks pairs whose count is above 68 and doubles the count (`pinyin.cpp:775-910`).
Training is exact integer arithmetic, so after the same C call sequence both sides export the same triples, with no tolerance, wherever the pin's export completes ([bigram export over-read](../findings/upstream-divergences.md#bigram-export-iterators-pinyin-buffer)).
The files themselves are a second comparison surface.

A harness diffs one renderer over one data set, or diffs the raw containers.
It does not compare two renderers or two trainers that carry registered divergences, such as the bigram export's unterminated pinyin array (policy row 1).
A per-backend claim is checked on each backend.

## Constants

| Value | Pin | oxpinyin |
|---|---|---|
| Training seed, factor, ceiling | 69, × 2, 22080 (`lookup/phonetic_lookup.h:847-851`) | `user::seed` |
| Training unigram and pinyin factors | 7 and 1 | `user::seed`, `user::store` |
| `_add_phrase` count and unigram factor | 5 and 3 (`pinyin.cpp:521-523`) | `user::phrase` |
| Bigram export threshold and multiplier | count > 68, × 2 (`pinyin.cpp:791-906`) | `editor::export_rows` |
| `OPEN_COUNTER_LIMIT` | 6 (`storage/table_info.cpp:32`) | `data::user_files` |
| `MAX_PHRASE_LENGTH` | 16 keys; import and remember accept 1–15 (`include/novel_types.h:119`) | `dictionary::vocab`, `editor::import` |
| Journal record payload | 16-bit length, wraps at the pin | refused above 65535 ([record](../findings/upstream-divergences.md#oversized-journal-record-payloads-policy-row-123)) |
| Backend versions | — | Berkeley DB 5.3, Kyoto Cabinet 1.2 (`store::bdb::ffi`, `store::kyotocabinet::ffi`) |
| Kyoto Cabinet transfer | — | at most `0x3fffffff` bytes per region (`MEMMAXSIZ`) |
