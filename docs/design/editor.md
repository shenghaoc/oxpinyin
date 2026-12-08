# Editor

Status: **reference** · Pin: libpinyin `074a2219` (2.11.92)

The editor layer is the library's API under the two C crates.
It holds the context and instance state machines, the candidate list, the error enums and the engine session.
It is part of the supported Rust API, which is pre-1.0 ([interface ruling](../constitution.md#external-interfaces)).

## Core types

```mermaid
classDiagram
    class Flavor {
        <<sealed trait>>
        CandidateKind
        LAW
        DICTIONARY_LAW
        DEFAULT_OPTIONS
        Schemes
    }
    class Pinyin {
        <<uninhabited>>
    }
    class Zhuyin {
        <<uninhabited>>
    }
    class Context~F~ {
        runtime: Runtime
        options: OptionBits
        schemes: F::Schemes
        session(instance) Session
        set_options()
        save_user()
        mask_out()
    }
    class Instance~F~ {
        session: SessionState
        state: InstanceState
        candidates: Candidates~F~
    }
    class Session~'a, F~ {
        context: &mut Context~F~
        instance: &mut Instance~F~
        parse()
        guess_sentence()
        guess_candidates()
        choose_candidate()
        train()
    }
    class Runtime {
        system tables
        unigram model, lambda
        addons, punctuation
    }
    class UserStore
    class Candidates~F~ {
        rows: Vec~Candidate~
        text: Vec~u8~
    }
    Flavor <|.. Pinyin
    Flavor <|.. Zhuyin
    Context~F~ *-- Runtime
    Runtime *-- UserStore
    Instance~F~ *-- Candidates~F~
    Session~'a, F~ o-- Context~F~
    Session~'a, F~ o-- Instance~F~
```

- `Flavor` is sealed. `Pinyin` and `Zhuyin` are uninhabited markers: they exist only as type arguments.
  The sealed half carries the engine's `Law`, the dictionary layer's `DictionaryLaw`, the option word that init stores and the scheme storage.
- `Context<F>` is the pin's context.
  It owns the `Runtime` (the system tables and the context's one `UserStore`), the option word and the schemes.
- `Instance<F>` is the pin's instance.
  It holds the composition (`SessionState`), the parse-mode state (`InstanceState`) and the rows of the last guess.
- `Session<'a, F>` borrows a context and one of its instances for one operation.
  Every instance operation is a method of `Session`.
  A method that only one library has is inherent on that flavour, for example `Session<'_, Pinyin>::guess_predicted`.
- `Live` is the option word and the schemes, copied out of the context when an operation binds.
  The pin's instance reads `instance->m_context->m_options` in every parse and guess (`pinyin.cpp:1500`, `:2189`; `zhuyin.cpp:1020`, `:1464` at 074a2219), and `pinyin_set_options` only stores the word (`pinyin.cpp:1299-1307`).
  So an option change reaches every instance at its next operation, and the instance keeps no word of its own.

`Law` selects the libpinyin or libzhuyin rule wherever the two libraries differ: the candidate comparator, the n-best shape (`<2, 3>` against `<1, 1>`, [conversion](conversion.md#the-trellis)), the cursor walks and the character-offset walk.

Decisions:

- **One engine with a sealed flavour.** The pin compiles one engine into two libraries, each with its own glue file. Two copies of the Rust API, one per library, were rejected: every fix would need two edits. The flavour is a type parameter so that a call that one library lacks does not compile for the other.
- **Decoder state per instance.** The pin keeps one `PhoneticLookup` in the context and shares it between instances. Here the decoder scratch and the n-best rows are in each instance's `SessionState`. The result is the same, because the pin's lookup clears its working state at the start of each call, so no instance sees another's state. A session borrows the context mutably for one operation, so no lock is needed.
- **`InputPos` and `Column` are distinct types.** `InputPos` is a byte position in the raw input. `Column` is an index into the columns of the key matrix. The pin uses `size_t` for both. The session methods take and return the typed values, and only the C boundary converts a number into one.

## Instance lifecycle

```mermaid
stateDiagram-v2
    [*] --> Empty: alloc_instance
    Empty --> Parsed: parse_more_*
    Parsed --> Parsed: parse_more_*
    Parsed --> Guessed: guess_sentence / guess_candidates
    Guessed --> Guessed: guess_candidates (other offset)
    Guessed --> Chosen: choose_candidate (input remains)
    Chosen --> Guessed: guess_sentence / guess_candidates
    Guessed --> Committed: choose_candidate (all input chosen)
    Committed --> Trained: train
    Trained --> Predicted: guess_predicted_*
    Predicted --> Empty: choose_predicted_candidate
    Trained --> Empty: reset
    Parsed --> Empty: reset
    Guessed --> Empty: reset
    Chosen --> Empty: reset
    Empty --> [*]: free_instance
```

A full reset (`pinyin_reset`) clears the input, the selection record, the constraints, the n-best rows, the prefix tokens and the phrase-segment result.
It keeps the sort word, as the pin's reset does.
A parse keeps the constraints, as the pin's instance-level `m_constraints` survive `pinyin_parse_more_full_pinyins`.
The context changes independently: a context call (options, schemes, addon loads, `pinyin_save`, import and export) reaches every instance of the context.

The ibus-libpinyin frontend drives the instance as the diagram shows. It passes the chosen candidate's n-best index to `pinyin_get_sentence` and, when that index is non-zero, to `pinyin_train`.
Its save pattern is in [the frontend's call pattern](dictionary.md#the-frontends-call-pattern).

## One keystroke

```mermaid
sequenceDiagram
    participant FE as Frontend
    participant C as C entry (capi)
    participant S as Session
    participant P as input parser
    participant N as conversion::nbest
    participant D as RuntimeDict / RuntimeLm
    participant St as store
    FE->>C: pinyin_parse_more_full_pinyins(instance, text)
    C->>S: context.session(instance).parse(text)
    S->>P: segment graph, key matrix
    P-->>S: parsed length
    FE->>C: pinyin_guess_sentence(instance)
    C->>S: guess_sentence()
    S->>N: decode over the matrix and constraints
    N->>D: trellis ranges, step items, bigram rows
    D->>St: point reads (system, user)
    St-->>D: rows
    N-->>S: n-best rows
    FE->>C: pinyin_guess_candidates(instance, offset, sort)
    C->>S: guess_candidates(offset, sort)
    S->>D: window scan at offset
    S-->>C: Candidates (rows + text buffer)
    C-->>FE: lookup_candidate_t pointers into the rows
```

The parse, the sentence guess, a choose and an option or sort-word change build no candidate list.
Only `guess_candidates` and `guess_predicted` build a list: the first at one lookup offset (`pinyin.cpp:2184-2308`), the second from the prefix ([prediction](conversion.md#prediction)).
The sort word is an argument of that guess (`pinyin.cpp:2198`), and the instance keeps the last one for the next choose.

## The candidate list

`Candidates<F>` keeps the rows of one guess in one `Vec` and the text of every row in one byte buffer, each text followed by a NUL.
A row holds its kind, a `Copy` `CandidateKey` (token, span begin and end, n-best rank) and the address of its text.
`Candidate::text_c_str` gives the C string from the row alone, and `Candidate::text` reads that string as `&str`.
The C crates return pointers to the rows as `lookup_candidate_t`.

A guess clears both buffers and fills them again, keeping their capacity, so a guess of the same size allocates nothing.
A row is valid until the next candidate guess, prediction, reset or free on its instance.
A choose reads the row's own key and acts on the instance it is passed, whichever instance published the row, as the pin does.

Decision: rows that own or share their text (a `String` or an `Rc<str>` per row) were rejected. Each costs an allocation or a reference count per row per guess.
The cost of this choice is one method with unsafe code, `text_c_str` in `editor::candidates::c_text`, the only unsafe code of `editor`.

## Errors

Each session operation that can fail has its own error enum:
`ParseError`, `SegmentError`, `GuessError`, `CandidatesError`, `ChooseError`, `ChoosePredictedError`, `RemoveError`, `RememberError`, `TrainError` and `CharacterOffsetError` in `editor::error`.
`SaveError`, `MaskOutError`, `AddonLoadError` and `AddUnigramError` are in `context`, `ImportError` is in `import`, and `BigramExportError` is in `export_rows`.
An enum holds only the failures that the pin returns and the registered refusals.
An event that does not end the call goes to a sink that the operation borrows (`editor::Event`), and `OpenError` carries a failed open's cause and path.

The library decides each failure: it panics where the pin asserts and returns the operation's error where the pin returns failure ([failure behaviour](../findings/compatibility-policy.md#failure-behaviour)).
A C entry point maps an `Err` to the pin's failure result and classifies nothing.

Decision: one error type for every operation, and classification in the C crates, were rejected. With one type, a caller cannot see which failures an operation has. With classification in the C crates, the two crates would repeat the same decisions.

The pin's C convention is `false`, `NULL` or 0 on failure, with no error codes.
ibus-libpinyin checks few return values and asserts in three places, so a call that succeeds at the pin for in-range input in a valid state succeeds here too.

## The engine session

`editor::engine` is the storage-free engine under `Session`.
Its internal `Session<D, L, S = SessionState>` is one operation over a dictionary `D`, a language model `L` and the composition `S`.
An instance keeps the `SessionState` and binds it to the context's `RuntimeDict` and `RuntimeLm` for each operation.

`SessionState` groups the fields that change together, so an operation reaches only the state it needs:

| Field | Holds |
|---|---|
| `law` | `Law::Pinyin` or `Law::Zhuyin`. It survives every reset. |
| `input` | The raw input and its parsed scheme chain. No length limit ([16-bit steps](../findings/upstream-divergences.md#the-full-pinyin-parses-16-bit-steps)). |
| `record` | The chosen text, the cursor and the token history. |
| `constraints` | One constraint cell per raw-input byte ([constraints](conversion.md#constraints)). |
| `sort_word` | The last sort word, the pin's `m_sort_option`. |
| `sentence` | The n-best rows of the last sentence guess. |
| `candidate_prefixes` | The prefix tokens, excluding the implicit sentence start. |
| `scratch` | Scan buffers that one window scan borrows and returns. They are never observable. |

A choose returns a `Selection`: `Refused` (the retained span overruns the constraint array), `Continued` (input remains) or `Completed`.

The input reaches the decoder byte for byte, with no character filter.

The engine's vocabulary types are `SyllableKey` in `input::syllable_key`, a dense id over the 440-key inventory ([keys](input.md#keys)), and two types in `dictionary::vocab`: `PhraseToken`, a `u32` as the pin's `phrase_token_t`, and `PhraseEntry`, a token with its text, pronunciation and unigram.

The engine receives everything as data.
It has no key type and no key dispatch, no settings store, no path discovery, no `cfg(target_os)`, no clock, no locale and no environment reads.
It has no threading requirement: `Session` need not be `Send` or `Sync`.
Output is a function of (input, user state, options).

## The trait seam

The engine reads dictionaries and models only through the traits in `dictionary::model`.
They impose no `Send`, `Sync`, `'static` or serialization bound.
Associated types keep the engine independent of the concrete data, user and platform types.
Implementations are deterministic for the same input and state.
A `Dictionary` or `PhraseList` method does not fail: a failed read is a miss, as at the pin.
Every fallible method of the other traits returns `Result`.

### Dictionary

`Dictionary` has exactly the 12 methods that the engine calls, all required:

| Group | Methods | Callers |
|---|---|---|
| Sentence trellis | `trellis_ranges_continued`, `trellis_step_item`, `trellis_step_text` | `conversion::nbest` |
| Candidate window | `candidate_search_into`, `search_addon_into`, `checked_extension_tokens`, `phrase_text_for_token`, `phrase_length_for_token` | `engine::session::lookup`, `engine::session::selection` |
| Phrase segmentation | `tokens_for_ucs4`, `phrase_span_searches_are_observable`, `phrase_span_continues` | `conversion::phrase`, `engine::char_offset` |
| Forcing | `read_phrase_item` | `conversion::nbest`, `engine::char_offset` |

An empty search is `Ok` with no entries, and entries come in a stable order.
`trellis_step_item` prices a token with the `PathMemo` of the key path it was found on.
The memo lives for one span search and keeps only what the dictionary would otherwise compute again for each token of the path; the answer does not depend on it.
`RuntimeDict` keeps the path's user lookup and toned keys there.

`RuntimeDict` (system table, then user table, with the addon facade beside them) and `SystemDictionary` implement `Dictionary` directly.

A new engine method is a new required method of `Dictionary`, with one derived body in the `PhraseList` blanket implementation.

### PhraseList

`PhraseList` is the adapter for a dictionary that lists entries: the fixture doubles and the evaluation tool's `EvalDictionary`.
`lookup` is its one required method; every other method is a hook with a default.
`impl<T: PhraseList> Dictionary for T` derives every `Dictionary` method from the hooks, with `PathMemo = ()`.
A dictionary that overrides no hook gets answers weaker than the pin's:

| `Dictionary` method | Derived answer |
|---|---|
| `trellis_ranges_continued` | The tokens of `trellis_records` (default `lookup`), then `phrase_prefix_exists`. |
| `trellis_step_item`, `trellis_step_text` | The last `trellis_records` entry for the token. |
| `candidate_search_into` | `lookup_into_flagged` (default `lookup`). Tones are ignored. |
| `search_addon_into` | `lookup_addon` (default empty), no continuation bit. |
| `checked_extension_tokens` | `Some(suggest_extension_tokens)` (default empty): no LONGER candidate. |
| `tokens_for_ucs4` | `tokens_for_text` for an all-scalar span, else empty. |
| `phrase_span_searches_are_observable`, `phrase_span_continues` | `false`, `true`. |
| `phrase_text_for_token`, `read_phrase_item` | `None`. |

`phrase_prefix_exists` defaults to `true`, so the window scan searches to the end of the input.
Where both traits are in scope, a call names its trait, for example `PhraseList::phrase_text_for_token(&inner, token)`.

### UserModel and LanguageModel

`UserModel::observe` is the learning boundary. Callers do not call it in learning-off modes.
`observe_with_keys` defaults to `observe`.

`LanguageModel::amplification_lambda` is required. Every other method defaults to a model with no frequency table: each candidate ranks at frequency zero and no bigram term applies.
The defaulted methods are the unigram reads, the merged bigram row (`merged_successors`, [dynamic adjustment](conversion.md#dynamic-adjustment)) and the n-best step pricing (`nbest_successors_in_row`, `nbest_token_costs`, `nbest_step_costs`).
New methods of `UserModel` and `LanguageModel` get defaults that keep the earlier behaviour, so the fixture doubles compile unchanged.

## C glue

Each C crate holds its own glue: C string and file-name decoding, the binding of C `stderr`, the text of each line that the pin's glue writes, the getter buffers and the static key slots.
The `capi` and `zhuyin-capi` source trees share one module split (`candidates`, `config`, `context`, `cursor`, `dict`, `ffi`, `instance`, `iterators`, `keys`, `live`, `parse`, `phrase`, `sentence`, `state`, `types`), as the pin has one glue file per library. `capi` adds `predict`, `text` and `user_data` for the calls that only libpinyin has.
A C entry point calls one library method; the engine logic stays in `oxpinyin`.
The C crates use only the public modules; their fuzz probes (`cfg(fuzzing)`) call the library's public checks, such as `Session::can_train` and `Context::can_import`.

Decision: a shared ABI crate for both C crates was rejected. The two glue files of the pin differ in their diagnostics and failure shapes, and a shared crate would need a flag for each difference.

Ownership of what the C APIs return is in five classes. [`capi/libpinyin.alloc`](../../capi/libpinyin.alloc) and [`zhuyin-capi/libzhuyin.alloc`](../../zhuyin-capi/libzhuyin.alloc) assign each symbol to a class, and the [allocator-pairing register](../findings/abi-allocator-pairing.md) is the contract:

| Class | The caller |
|---|---|
| Handle | passes it to the matching `free`, `end` or `fini` call |
| Caller-owned (`g_free`) | frees the string with `g_free` |
| Caller-owned (`g_strfreev`) | frees the array with `g_strfreev` |
| Instance-borrowed | uses it until the next mutating call on the instance, and never frees it |
| Out-parameter | reads a scalar written to its pointer |

| Opaque type | Created by | Ended by |
|---|---|---|
| `pinyin_context_t` | `pinyin_init` | `pinyin_fini` |
| `pinyin_instance_t` | `pinyin_alloc_instance` | `pinyin_free_instance` |
| `lookup_candidate_t` | `pinyin_get_candidate` (borrowed) | the next candidate guess, prediction, reset or free |
| `ChewingKeyRest` | `pinyin_get_pinyin_key_rest` (borrowed) | the next successful `pinyin_get_pinyin_key_rest` call on any instance |
| `import_iterator_t` | `pinyin_begin_add_phrases` | `pinyin_end_add_phrases` |
| `export_iterator_t` | `pinyin_begin_get_phrases` | `pinyin_end_get_phrases` |
| `bigram_export_iterator_t` | `pinyin_begin_get_bigram_phrases` | `pinyin_end_get_bigram_phrases` |

The signatures are in [`capi/pinyin.h`](../../capi/pinyin.h) and [`zhuyin-capi/zhuyin.h`](../../zhuyin-capi/zhuyin.h); the export sets are [`capi/libpinyin.ver`](../../capi/libpinyin.ver) and [`zhuyin-capi/libzhuyin.ver`](../../zhuyin-capi/libzhuyin.ver), the same sets as the pin's ([ABI scope](../findings/compatibility-policy.md#scope)).
The header also carries the aliases and constants that the ibus-libpinyin fork's translation units use, with the pin's values: `PinyinKey`, `PinyinKeyPos`, the option bits, the scheme defaults, `PHRASE_INDEX_MAKE_TOKEN`, the dictionary library ids and `null_token`.
The [threat model](../architecture.md#threat-model) states the callers' safety rules, including the shared static key slots.
