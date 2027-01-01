//! The `docs/design/dictionary.md#value-comparison-surface` export cursors: user-store rows rendered the way the
//! C ABI's export iterators yield them.
//!
//! Pure Rust over the context's user store and optional runtime — no C
//! types cross this boundary.

use crate::dictionary::ucs4::PhraseText;
use crate::dictionary::user::{MAX_KEY_TONE, UserPronunciation, UserStore};
use crate::dictionary::vocab::{NULL_TOKEN, PhraseToken, SENTENCE_START};
use crate::editor::runtime::{PhraseItemView, RuntimeDict};
use crate::input::parser::PhoneticKey;
#[cfg(test)]
use crate::marshal::phrase_text_bytes;
use crate::marshal::{for_each_stored_word_bytes, stored_words_text_len};

use std::collections::VecDeque;

use crate::editor::context::Context;
use crate::editor::flavor::Flavor;

/// The pin's `export_iterator_t` (`pinyin.cpp:124-130` at 074a2219): the
/// sub-index, the token the next call reads (`null_token` when there is
/// none) and the pronunciation it reads. `pinyin_begin_get_phrases` probes
/// the first token with a pronunciation from the range's begin (`:662-688`);
/// `pinyin_iterator_get_next_phrase` fetches that item, renders one
/// pronunciation, then either steps to the item's next pronunciation or
/// probes the next token through a fresh `get_range` (`:698-768`). Nothing
/// is buffered, so a change that reaches an item before the call that reads
/// it is read, as it is at the pin.
///
/// The probes skip a token only where the pin's do: an absent item or one
/// with no pronunciation. A present item that is malformed is read and
/// refused at the pin's assert site, where the read panics. Every read is
/// infallible, as the pin's in-memory sub-index read is.
#[derive(Default)]
pub struct PhraseExportCursor {
    index: u8,
    next_token: PhraseToken,
    next_pronunciation: usize,
    memo: Memo,
}

/// Store answers valid at one write generation.
#[derive(Default)]
struct Memo {
    generation: Option<u64>,
    /// One past the highest token of a library backed by an arena.
    user_end: u32,
}

/// The assert sites `pinyin_iterator_get_next_phrase` reaches once the probe
/// has selected a token (`pinyin.cpp:698-739` at 074a2219), in the order the
/// call meets them. The probe itself skips a token only when
/// `get_phrase_item` answers no item or the item has no pronunciation
/// (`:680-682`, `:761-763`); a present item that is malformed is selected,
/// and the read dies at one of these. With asserts enabled, `check_result`
/// is `assert` (`pinyin_utils.h:30`).
///
/// `assert(ERROR_OK == retval)` after `get_phrase_item`: no item under the
/// probed token, or no probed token at all.
const ITEM_SITE: &str = "pinyin.cpp:709";
/// `assert(nth_pronun < n_pronuns)`: the item no longer holds the
/// pronunciation the previous call left the cursor at.
const PRONUNCIATION_SITE: &str = "pinyin.cpp:721";
/// `assert(m_tone < CHEWING_NUMBER_OF_TONES)` in `get_pinyin_string`
/// (reached from `pinyin.cpp:728` for each key in turn): a reading carries
/// a tone past `MAX_KEY_TONE`.
const KEY_TONE_SITE: &str = "chewing_key.cpp:48";
/// The initial, middle and final asserts of `get_table_index` (reached from
/// `chewing_key.cpp:49` after the tone assert): a key's field lies outside
/// the table dimensions.
const KEY_FIELDS_SITE: &str = "chewing_key.cpp:30-32";

/// Why the bigram export walk has no answer.
#[derive(Clone, Copy, Debug, Eq, PartialEq, thiserror::Error)]
pub enum BigramExportError {
    /// A predecessor's user-bigram value has a partial item tail, which the pin's
    /// `retrieve_all` reads past (`ngram.cpp:133-143`). The walk ends there.
    #[error("a user bigram value has a partial item tail")]
    PartialTail,
}

/// One row the cursor is reading, borrowed from its item: the phrase, one
/// pronunciation and that pronunciation's count, as
/// `pinyin_iterator_get_next_phrase` renders them (`pinyin.cpp:712-739`).
pub struct ExportRow<'a> {
    /// The item: a system library's own or a session arena's, its phrase
    /// stored as `ucs4_t` code points.
    item: PhraseItemView<'a>,
    /// The pronunciation as packed `PhoneticKey` bytes.
    keys: &'a [u8],
    /// The pronunciation's count.
    count: u32,
}

/// `PhoneticKey::get_pinyin_string` without the allocation: the spelling
/// and the digit of a non-zero tone.
fn chewing_syllable(key: PhoneticKey) -> (&'static str, Option<u8>) {
    let digit = match key.tone {
        0 => None,
        tone @ 1..=9 => Some(b'0' + tone),
        _ => None,
    };
    (key.pinyin_spelling(), digit)
}

/// The keys of one stored reading, from its packed little-endian words.
fn packed_keys(keys: &[u8]) -> impl Iterator<Item = PhoneticKey> + Clone + '_ {
    keys.as_chunks::<2>()
        .0
        .iter()
        .map(|bytes| PhoneticKey::from_packed(u16::from_le_bytes(*bytes)))
}

/// The first `get_pinyin_string` assert the pin dies at while it renders
/// the keys of one reading in stored order, if any. Each key asserts its
/// tone (`chewing_key.cpp:48` at 074a2219) and then, in `get_table_index`,
/// its initial, middle and final (`:30-32`, from `:49`). The phrase export
/// (`pinyin.cpp:726-728`) and the bigram export (`:846`, `:859`) render
/// through the same call.
fn reading_assert(mut keys: impl Iterator<Item = PhoneticKey>) -> Option<&'static str> {
    keys.find_map(|key| {
        if key.tone > MAX_KEY_TONE {
            Some(KEY_TONE_SITE)
        } else if !key.elements_in_dims() {
            Some(KEY_FIELDS_SITE)
        } else {
            None
        }
    })
}

impl ExportRow<'_> {
    /// The row's stored phrase text. The C encoding is applied only in
    /// `Self::with_text_bytes`; [`Self::for_each_text_bytes`] hands out the
    /// same bytes without this text.
    #[cfg(test)]
    fn phrase_text(&self) -> Option<PhraseText> {
        self.item.phrase_text()
    }

    /// Lends the phrase's outward bytes, encoded once, to `with`, or answers
    /// `None` where the pin's `g_ucs4_to_utf8` hands the caller a NULL phrase
    /// (`pinyin.cpp:715-716`), the row's other fields intact.
    #[cfg(test)]
    pub(crate) fn with_text_bytes<R>(&self, with: impl FnOnce(&[u8]) -> R) -> Option<R> {
        let text = self.phrase_text()?;
        Some(with(&phrase_text_bytes(&text)))
    }

    /// The length of `Self::with_text_bytes`'s bytes, read from the item's
    /// stored words with no intermediate text, or `None` where the pin's
    /// `g_ucs4_to_utf8` hands the caller a NULL phrase (`pinyin.cpp:715-716`).
    #[must_use]
    pub fn text_len(&self) -> Option<usize> {
        stored_words_text_len(self.item.phrase_codes())
    }

    /// Hands `Self::with_text_bytes`'s bytes to `emit` straight from the
    /// item's stored words, one word at a time. Together they are
    /// [`Self::text_len`] bytes.
    pub fn for_each_text_bytes(&self, emit: impl FnMut(&[u8])) {
        for_each_stored_word_bytes(self.item.phrase_codes(), emit)
    }

    /// The `get_pinyin_string` assert the pin dies at while rendering this
    /// row's keys (`pinyin.cpp:726-728`), if any. Each key in turn asserts
    /// its tone (`chewing_key.cpp:48`) and then, in `get_table_index`, its
    /// initial, middle and final (`:30-32`, from `:49`). The pin renders a
    /// system item's keys and a user item's through the same call. A key
    /// inside the dimensions with no table row is not a site: its index is
    /// zero and the content-table assert (`:50`) holds.
    #[must_use]
    pub(crate) fn key_assert(&self) -> Option<&'static str> {
        reading_assert(packed_keys(self.keys))
    }

    /// The pronunciation's key strings, each the bytes of
    /// `_ChewingKey::get_pinyin_string` (`pinyin.cpp:726-728`) as its
    /// spelling and the digit of a non-zero tone: the elements of the pin's
    /// `g_strjoinv("'", …)` (`:733`).
    /// Each syllable is a spelling and the tone digit
    /// `PhoneticKey::get_pinyin_string` appends to it (`chewing_key.cpp:47-57`
    /// at 074a2219: the content table's pinyin, then `%d` of a non-zero tone).
    pub fn pinyin_strings(&self) -> impl Iterator<Item = (&'static str, Option<u8>)> + Clone + '_ {
        packed_keys(self.keys).map(chewing_syllable)
    }

    /// The pronunciation's stored count (`item.get_nth_pronunciation`'s
    /// `freq`, `pinyin.cpp:724`).
    #[must_use]
    pub fn count(&self) -> u64 {
        u64::from(self.count)
    }
}

/// The pronunciation the cursor moves to after reading `from - 1`:
/// `nth_pronun ++; if (nth_pronun < n_pronuns)` (`pinyin.cpp:742-746`).
/// Every stored pronunciation counts, as the pin's `n_pronuns` does; one
/// this engine cannot spell is read and refused, not skipped.
fn next_pronunciation(item: &PhraseItemView<'_>, from: usize) -> Option<usize> {
    (from < item.n_pronunciations()).then_some(from)
}

/// What the probe asks of an item (`pinyin.cpp:682`): that it holds a
/// pronunciation. The text is not looked at until the read.
fn first_pronunciation(item: &PhraseItemView<'_>) -> Option<usize> {
    next_pronunciation(item, 0)
}

/// Pronunciation `nth` of the item as a row: `get_nth_pronunciation`
/// (`pinyin.cpp:724`), `None` for an `nth` at or past the item's count.
fn export_row<'a>(item: &'a PhraseItemView<'_>, nth: usize) -> Option<ExportRow<'a>> {
    let pronunciation = item.pronunciation(nth)?;
    Some(ExportRow {
        item: *item,
        keys: pronunciation.keys,
        count: pronunciation.freq,
    })
}

struct PhraseExportRead<'a> {
    cursor: &'a mut PhraseExportCursor,
    system: RuntimeDict<'a>,
    user: &'a UserStore,
}

impl std::ops::Deref for PhraseExportRead<'_> {
    type Target = PhraseExportCursor;
    fn deref(&self) -> &Self::Target {
        self.cursor
    }
}
impl std::ops::DerefMut for PhraseExportRead<'_> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        self.cursor
    }
}

impl PhraseExportCursor {
    fn read<'a, F: Flavor>(&'a mut self, context: &'a Context<F>) -> PhraseExportRead<'a> {
        PhraseExportRead {
            cursor: self,
            system: context.runtime.dict(),
            user: context.runtime.user_store(),
        }
    }

    // pinyin_iterator_get_next_phrase, pinyin.cpp:698–768.
    /// Reads the currently probed item and pronunciation with the supplied context. The
    /// cursor calls `read` only after checking the item and keys, then advances to the next
    /// reading or token.
    ///
    /// # Panics
    ///
    /// Panics where the pin asserts: no item under the probed token (`pinyin.cpp:709`),
    /// an item that no longer holds the pronunciation (`:721`), and a reading with a
    /// tone or a field outside the tables (`chewing_key.cpp:48`, `:30-32`).
    ///
    /// [`Self::has_next`] answers `false` where no token is probed, and the first
    /// condition holds. [`Self::next_reading`] names the token and the pronunciation the
    /// read takes; its documentation gives the check of all three before the call.
    pub fn get_next_with<F: Flavor, R>(
        &mut self,
        context: &Context<F>,
        read: impl FnOnce(&ExportRow<'_>) -> R,
    ) -> R {
        self.read(context).get_next_with(read)
    }

    /// `pinyin_iterator_has_next_phrase` (`pinyin.cpp:690-695`): whether
    /// the begin or the previous call probed a token.
    #[must_use]
    pub fn has_next(&self) -> bool {
        self.next_token != NULL_TOKEN
    }

    /// The token and the pronunciation index that the next [`Self::get_next_with`]
    /// reads, or `None` when [`Self::has_next`] is `false`. The cursor holds the position
    /// and nothing more: it reads the item only when the call comes, so a change to the
    /// library since the cursor moved here can leave the position without its reading.
    ///
    /// The next read panics where the pin asserts: the token has no item, its item holds
    /// fewer pronunciations than the index, or a key of that reading has a tone or a field
    /// outside the tables. A caller rules these out with the token readers of a
    /// [`Session`](crate::editor::Session) on the same context:
    /// [`token_pronunciation_count`](crate::editor::Session::token_pronunciation_count)
    /// answers a count above the index, and every key that
    /// [`token_nth_pronunciation`](crate::editor::Session::token_nth_pronunciation)
    /// appends for the index, unpacked with [`PhoneticKey::from_packed`], answers `true`
    /// to [`PhoneticKey::tone_in_dims`] and [`PhoneticKey::elements_in_dims`]. The token
    /// readers answer no item for a library that is unloaded since the cursor moved
    /// here, where the read still finds it, so the check errs on the side of the panic
    /// there.
    #[must_use]
    pub fn next_reading(&self) -> Option<(PhraseToken, usize)> {
        self.has_next()
            .then_some((self.next_token, self.next_pronunciation))
    }
}

impl PhraseExportRead<'_> {
    /// `pinyin_iterator_get_next_phrase` (`pinyin.cpp:698-768`): reads the
    /// probed item, hands `read` the pronunciation the cursor is at, then
    /// moves to the item's next pronunciation or, when there is none,
    /// re-reads the range and probes the next token with a pronunciation
    /// (`:742-767`). The call meets the pin's assert sites in the pin's
    /// order and asserts at the first one it hits, with the cursor unmoved.
    /// The reads cannot fail, as the pin's cannot.
    pub(crate) fn get_next_with<R>(&mut self, read: impl FnOnce(&ExportRow<'_>) -> R) -> R {
        let token = self.next_token;
        assert!(token != NULL_TOKEN, "the pin asserts at {ITEM_SITE}");
        let nth = self.next_pronunciation;
        let step = self.with_item(token, |item| {
            // An item holds every reading below its count: its view is
            // sized from its own length and count bytes, as the pin's chunk
            // is (`phrase_index.cpp:199-203` at 074a2219). The row is
            // missing only past the count, the pin's `:721` assert; its
            // `:724` read cannot fail after that (`phrase_index.cpp:33-44`).
            let row = export_row(&item, nth);
            assert!(row.is_some(), "the pin asserts at {PRONUNCIATION_SITE}");
            // Not reached when there is no row: the assert above.
            let row = row.unwrap_or_else(|| std::process::abort());
            if let Some(site) = row.key_assert() {
                assert!(site.is_empty(), "the pin asserts at {site}");
            }
            (read(&row), next_pronunciation(&item, nth + 1))
        });
        assert!(step.is_some(), "the pin asserts at {ITEM_SITE}");
        // Not reached when there is no item: the assert above.
        let (out, following) = step.unwrap_or_else(|| std::process::abort());
        match following {
            Some(next) => self.next_pronunciation = next,
            None => {
                self.next_pronunciation = 0;
                self.probe_from(token + 1);
            }
        }
        out
    }

    /// Re-reads the store-derived answers when the store's write generation
    /// moved since they were taken: the session answers the range end from
    /// its arena.
    fn refresh(&mut self) {
        let user = self.user;
        let generation = user.generation();
        if self.memo.generation == Some(generation) {
            return;
        }
        let user_end = if user.originals().get(&self.index).is_none() {
            self.system
                .live_items_ignoring_mask()
                .system_range_end(self.index)
                .unwrap_or(NULL_TOKEN)
        } else {
            NULL_TOKEN
        };
        self.memo = Memo {
            generation: Some(generation),
            user_end,
        };
    }

    /// The probe `pinyin_begin_get_phrases` (`pinyin.cpp:676-687`) and the
    /// re-probe in `get_next_phrase` (`:748-767`) share: a fresh
    /// `get_range`, then the first token from `start` whose item has a
    /// pronunciation. A sub-index that is not loaded ends the iteration.
    fn probe_from(&mut self, start: u32) {
        self.next_token = NULL_TOKEN;
        self.refresh();
        if self.user.originals().get(&self.index).is_some() {
            self.probe_system(start);
        } else if self.system.library_visible(self.index) {
            self.probe_user(start);
        }
    }

    /// `FacadePhraseIndex::get_range` for a system sub-index
    /// (`phrase_index.cpp:610-622`, the trailing-zero end at `:624-646`):
    /// one past the highest nonzero offset in the current buffer; then the forward
    /// probe. An unloaded library is `ERROR_NO_SUB_PHRASE_INDEX`: no token.
    fn probe_system(&mut self, start: u32) {
        let dict = &self.system;
        if !dict.library_visible(self.index) {
            return;
        }
        let live = dict.live_items_ignoring_mask();
        let Some(end) = live.system_range_end(self.index) else {
            return;
        };
        // `get_phrase_item` fails for a token a journal REMOVE took out, and
        // finds nothing in a slot with no item: neither is selected.
        let found = (start..end).find_map(|token| {
            live.read(token, |item| first_pronunciation(&item.view()))
                .found()
                .flatten()
                .map(|nth| (token, nth))
        });
        if let Some((token, nth)) = found {
            self.next_token = token;
            self.next_pronunciation = nth;
        }
    }

    /// The same for an arena sub-index, including one made by a promotion.
    /// The pin's probe reads `n_prons` from the item's header (`:682`,
    /// `:763`), so a present item the store cannot decode is selected, not
    /// skipped; the read that follows is the assert.
    fn probe_user(&mut self, start: u32) {
        let end = self.memo.user_end;
        let found = (start..end).find_map(|token| {
            self.with_user_item(token, |item| first_pronunciation(&item))
                .flatten()
                .map(|nth| (token, nth))
        });
        if let Some((token, nth)) = found {
            self.next_token = token;
            self.next_pronunciation = nth;
        }
    }

    /// `get_phrase_item` for `token` (`phrase_index.cpp:180-206`): the
    /// session's replacement first, then the mapped chunk; a `USER_FILE`
    /// token reads the session store. `None` is `ERROR_NO_ITEM`.
    fn with_item<R>(
        &mut self,
        token: u32,
        read: impl FnOnce(PhraseItemView<'_>) -> R,
    ) -> Option<R> {
        self.refresh();
        if self.user.originals().get(&self.index).is_some() {
            return self
                .system
                .live_items_ignoring_mask()
                .read(token, |item| read(item.view()))
                .found();
        }
        self.with_user_item(token, read)
    }

    /// The `USER_FILE` item under `token`: the session's arena item, or
    /// else the item a system library's live buffer appended, read from the
    /// store on every call. `None` is no item; a session's read cannot fail.
    fn with_user_item<R>(
        &self,
        token: u32,
        read: impl FnOnce(PhraseItemView<'_>) -> R,
    ) -> Option<R> {
        self.user.with_user_item(token, read)
    }
}

impl<F: Flavor> Context<F> {
    /// `pinyin_begin_get_phrases` (`pinyin.cpp:662-688`): the iterator over
    /// sub-index `index`, probed to its first token with a pronunciation.
    /// The probe cannot fail, as the pin's in-memory one cannot.
    #[must_use]
    pub fn phrase_export_cursor(&self, index: u8) -> PhraseExportCursor {
        let mut cursor = PhraseExportCursor {
            index,
            next_token: NULL_TOKEN,
            next_pronunciation: 0,
            memo: Memo::default(),
        };
        // `range.m_range_begin`: tokens start at 1 (`phrase_index.cpp:642`),
        // made a token with `PHRASE_INDEX_MAKE_TOKEN` (`:619`).
        cursor
            .read(self)
            .probe_from(crate::dictionary::vocab::phrase_index_make_token(index, 1));
        cursor
    }

    /// The pin's bigram export iterator over this context
    /// (`pinyin_begin_get_bigram_phrases`, `pinyin.cpp:775-787`): the
    /// predecessors in the user bigram container's walk order
    /// (`get_all_items`), taken at begin. Each predecessor's gram is
    /// loaded, and each token rendered, only when the walk reaches it
    /// (`pinyin.cpp:885-890`), from the live store. `None` when the
    /// predecessor list cannot be read.
    #[must_use]
    #[cfg(test)]
    pub(crate) fn bigram_export_walk(&self) -> Option<BigramExportWalk> {
        let store = self.runtime.user_store();
        let items = store.bigram_predecessors().ok()?;
        Some(BigramExportWalk {
            items: items.into(),
            ..BigramExportWalk::default()
        })
    }

    /// `pinyin_begin_get_bigram_phrases` (`pinyin.cpp:775-787`): one
    /// `get_all_items` walk of the user bigram container (`:779`) gives
    /// `Self::bigram_export_walk`'s walk. `None` when the walk meets a key
    /// that is not a four-byte `phrase_token_t`: the pin's walk asserts
    /// (`ngram_bdb.cpp:199`; Kyoto Cabinet `:173`, tkrzw `:150`) before the
    /// begin returns. A container whose keys cannot be read gives an empty
    /// walk.
    ///
    /// # Panics
    ///
    /// Panics when the walk meets a key that is not a four-byte token: the pin's
    /// `get_all_items` asserts (`ngram_bdb.cpp:199`).
    #[must_use]
    pub fn bigram_export_begin(&self) -> BigramExportWalk {
        let predecessors = self.runtime.user_store().bigram_export_predecessors();
        assert!(
            !matches!(predecessors, Ok(None)),
            "the pin asserts at ngram_bdb.cpp:199"
        );
        match predecessors {
            Ok(Some(items)) => BigramExportWalk {
                items: items.into(),
                ..BigramExportWalk::default()
            },
            Ok(None) | Err(_) => BigramExportWalk::default(),
        }
    }
}

/// One token's item as the bigram export reads it. A token the phrase
/// index does not resolve is the default: the pin's empty `PhraseItem`.
#[derive(Clone, Default)]
struct RenderedItem {
    /// The phrase text.
    text: PhraseText,
    /// The `'`-joined spelling of each reading this engine renders.
    pinyins: Vec<String>,
    /// One entry for each stored reading, in stored order: the assert the
    /// pin dies at when it renders that reading ([`reading_assert`]).
    sites: Vec<Option<&'static str>>,
}

impl RenderedItem {
    /// An item with its stored readings checked. The text and the spellings
    /// are kept only together: an item with no text or no rendered reading
    /// gives neither.
    fn new(
        text: Option<PhraseText>,
        pinyins: Vec<String>,
        sites: Vec<Option<&'static str>>,
    ) -> Self {
        match text {
            Some(text) if !pinyins.is_empty() => Self {
                text,
                pinyins,
                sites,
            },
            _ => Self {
                sites,
                ..Self::default()
            },
        }
    }
}

/// The assert the pin dies at while it renders the readings of a pair
/// (`pinyin.cpp:839-872` at 074a2219), if any. The pin renders the first
/// item's reading `i`, then every reading of the second item, for each `i`
/// in turn. A first item with no reading renders nothing.
fn pair_assert(
    first: &[Option<&'static str>],
    second: &[Option<&'static str>],
) -> Option<&'static str> {
    let (head, rest) = first.split_first()?;
    head.or_else(|| second.iter().copied().flatten().next())
        .or_else(|| rest.iter().copied().flatten().next())
}

/// What a [`BigramExportWalk`] loads grams and renders tokens from: the
/// context's user store and its system dictionary.
#[derive(Clone)]
struct ExportSource<'a> {
    user: &'a crate::dictionary::user::UserStore,
    dict: crate::editor::runtime::RuntimeDict<'a>,
}

impl ExportSource<'_> {
    /// `load(token, gram, true)` then `retrieve_all` (`pinyin.cpp:889-890`):
    /// the gram's whole items in stored order, duplicates included, or the
    /// error for a partial item tail, which `retrieve_all`'s `cur != end`
    /// walk reads past. Asserts where `retrieve_all`'s `get_total_freq`
    /// asserts on a value too short for its total (`ngram.cpp:141`,
    /// `memory_chunk.h:390`).
    #[expect(clippy::panic_in_result_fn, reason = "the pin asserts here")]
    fn gram(&self, token: u32) -> Result<Vec<(u32, u32)>, BigramExportError> {
        assert!(
            !self.user.has_short_bigram_value_for(token),
            "the pin asserts at memory_chunk.h:390"
        );
        if self.user.has_oob_bigram_value_for(token) {
            return Err(BigramExportError::PartialTail);
        }
        Ok(self
            .user
            .bigram_successors(token)
            .unwrap_or_default()
            .into_iter()
            .map(|(cur, count)| (cur, u32::try_from(count).unwrap_or(u32::MAX)))
            .collect())
    }

    /// The item of a token: user tokens render from the user store's
    /// phrase/pronunciation tables, system tokens from the system phrase
    /// index and the pinyin index (reverse-scanned). Every stored reading
    /// is checked with [`reading_assert`], the check
    /// [`ExportRow::key_assert`] performs, whether or not it is rendered.
    fn render(&self, token: u32) -> RenderedItem {
        // `get_phrase_item` resolves a gram's token by its masked library
        // (074a2219 pinyin.cpp:812-815, phrase_index.h:647).
        let is_system = self
            .user
            .is_system_library(crate::dictionary::vocab::phrase_index_library_index(token));
        if is_system {
            return self
                .dict
                .live_items()
                .read(token, |item| {
                    let sites = item
                        .pronunciations()
                        .map(|reading| {
                            reading_assert(reading.keys.iter().map(PhoneticKey::from_packed))
                        })
                        .collect();
                    let pinyins: Vec<String> = item
                        .pronunciations()
                        .filter_map(|reading| {
                            // `get_pinyin_string` appends the digit of a
                            // non-zero tone (`chewing_key.cpp:47-58`).
                            let words: Vec<_> = reading
                                .keys
                                .iter()
                                .map(|packed| chewing_syllable(PhoneticKey::from_packed(packed)))
                                .collect();
                            (!words.is_empty() && words.iter().all(|(word, _)| !word.is_empty()))
                                .then(|| {
                                    let mut pinyin = String::new();
                                    for (index, (word, digit)) in words.iter().enumerate() {
                                        if index > 0 {
                                            pinyin.push('\'');
                                        }
                                        pinyin.push_str(word);
                                        pinyin.extend(digit.map(char::from));
                                    }
                                    pinyin
                                })
                        })
                        .collect();
                    RenderedItem::new(item.phrase_text(), pinyins, sites)
                })
                .found()
                .unwrap_or_default();
        }
        let sites = self
            .user
            .with_user_item(token, |item| {
                item.pronunciations()
                    .map(|reading| reading_assert(packed_keys(reading.keys)))
                    .collect()
            })
            .unwrap_or_default();
        let Some(phrase) = self.user.phrase(token) else {
            return RenderedItem::new(None, Vec::new(), sites);
        };
        let pinyins: Vec<String> = phrase
            .pronunciations()
            .iter()
            .filter_map(UserPronunciation::render_pinyin)
            .collect();
        RenderedItem::new(phrase.phrase_text(), pinyins, sites)
    }
}
/// One rendered bigram-export row: the `'`-joined pronunciation of the
/// pair and the scaled count. The row's phrase is the pin's `m_phrase`, the
/// conversion of the pair `has_next` loaded ([`BigramExportWalk::take_loaded_pair`]),
/// which the C adapter converts and keeps on its handle.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ExportedBigramRow {
    /// The `'`-joined pronunciation of the pair.
    pub pinyin: String,
    /// The rendered bigram count (`stored × 2`).
    pub count: i64,
}

/// The first-seed threshold the export filters on: a pair is exported
/// when its count is above `initial_seed - 1` (`pinyin.cpp:792-793`).
const EXPORT_THRESHOLD: u32 = 23 * 3 - 1;

/// `_bigram_export_iterator_t` (`pinyin.cpp:132-146`) and its two
/// operations, ported state for state over the live store
/// (`Context::bigram_export_walk`). Nothing here reorders, filters
/// or repairs what the pin does: `m_items` is the container's walk order
/// taken at begin and consumed from the front; each predecessor's gram is
/// loaded when the walk reaches it and *appended* to `m_phrase_tokens`
/// (`SingleGram::retrieve_all`), so a `sentence_start` gram, which is never
/// scanned, is scanned under the predecessor loaded after it; and the loop
/// ends as soon as loading has emptied `m_items`, so the last
/// predecessor's gram is scanned only by a further `has_next` after one
/// that answered `false`.
#[derive(Clone, Default)]
pub struct BigramExportWalk {
    items: VecDeque<u32>,
    index_token: u32,
    phrase_tokens: VecDeque<(u32, u32)>,
    /// The pair `has_next` loaded last, predecessor then successor: what
    /// the pin converts into `m_phrase` (`pinyin.cpp:810-832`). `None`
    /// before the first load and after [`Self::drop_phrase`].
    pair: Option<(PhraseText, PhraseText)>,
    /// Whether `has_next` has loaded a pair since the last
    /// [`Self::take_loaded_pair`].
    fresh: bool,
    pinyins: Vec<String>,
    pinyin_index: usize,
    count: u32,
}

impl std::fmt::Debug for BigramExportWalk {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BigramExportWalk")
            .field("items", &self.items)
            .field("index_token", &self.index_token)
            .field("phrase_tokens", &self.phrase_tokens)
            .field("pinyin_index", &self.pinyin_index)
            .finish_non_exhaustive()
    }
}

/// What one [`BigramExportWalk::get_next_with`] produced. `R` is what the caller's
/// closure made of the row.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum BigramStep<R = ExportedBigramRow> {
    /// A row, and the `has_next` the pin's `get_next` runs after it
    /// (`pinyin.cpp:910`).
    Row(R, Result<bool, BigramExportError>),
    /// No pinyin at the current position: the pin reads past `m_pinyins`
    /// (`pinyin.cpp:905`), undefined behaviour.
    NoPinyinLeft,
}

impl BigramExportWalk {
    // pinyin_bigram_iterator_has_next_phrase, pinyin.cpp:790–893; ngram.cpp:133–143.
    /// Probes for another export row. The probe can load a predecessor's gram and render a
    /// new pair before answering.
    ///
    /// # Errors
    ///
    /// Returns [`BigramExportError::PartialTail`] if the predecessor of the next pair has a
    /// partial item tail, which the pin reads past (`ngram.cpp:133-143`).
    ///
    /// # Panics
    ///
    /// Panics where the pin asserts: a predecessor value shorter than its total
    /// (`memory_chunk.h:390`, from `pinyin.cpp:889`), and a stored key of the next pair
    /// outside the table (`pinyin.cpp:846`, `:859`; `chewing_key.cpp:48`, `:30-32`). Earlier
    /// rows have already been handed out.
    pub fn has_next<F: Flavor>(&mut self, context: &Context<F>) -> Result<bool, BigramExportError> {
        let source = ExportSource {
            user: context.runtime.user_store(),
            dict: context.runtime.dict(),
        };
        self.advance(|token| source.gram(token), |token| source.render(token))
    }

    /// The walk over whatever loads a predecessor's gram and renders a
    /// token's item. `render` is called for both tokens of every pair
    /// loaded, as the pin re-reads both items then (`pinyin.cpp:812-815`).
    fn advance(
        &mut self,
        load_gram: impl Fn(u32) -> Result<Vec<(u32, u32)>, BigramExportError>,
        render: impl Fn(u32) -> RenderedItem,
    ) -> Result<bool, BigramExportError> {
        if self.pair.is_some() && self.pinyin_index < self.pinyins.len() {
            return Ok(true);
        }
        // Clean up old values.
        self.pinyin_index = 0;
        self.pinyins.clear();
        let mut retval = false;
        loop {
            if self.index_token != NULL_TOKEN && self.index_token != SENTENCE_START {
                while let Some(&(token, count)) = self.phrase_tokens.front() {
                    // Find the next item above the threshold.
                    if count > EXPORT_THRESHOLD {
                        // The pin dies inside this `has_next` (`:846`,
                        // `:859`), before it removes the item (`:874`).
                        self.load_row(token, count, &render);
                        self.phrase_tokens.pop_front();
                        retval = true;
                        break;
                    }
                    self.phrase_tokens.pop_front();
                }
            }
            if retval || self.items.is_empty() {
                break;
            }
            let Some(index_token) = self.items.pop_front() else {
                break;
            };
            self.index_token = index_token;
            // `load(…, user_gram, true)` then `retrieve_all`, which appends.
            let gram = match load_gram(index_token) {
                Ok(gram) => gram,
                Err(fault) => {
                    // The walk ends here: no later predecessor is read.
                    self.items.clear();
                    self.phrase_tokens.clear();
                    return Err(fault);
                }
            };
            self.phrase_tokens.extend(gram);
            // `} while (iter->m_items->len);`
            if self.items.is_empty() {
                break;
            }
        }
        Ok(retval)
    }

    // pinyin_bigram_iterator_get_next_phrase writes the out parameters before calling
    // has_next (pinyin.cpp:896–911). The count expression at 901,906 multiplies by a guint32
    // factor before assigning to gint.
    /// Hands the current row — count × 2 in `guint32` — to `emit` and advances the
    /// iterator, with the answer of the probe for the following row. Call
    /// [`Self::has_next`] before requesting a row. The pin writes the row before that
    /// probe (`pinyin.cpp:904-906`, `:910`), so a caller that must have the row when the
    /// probe panics takes it in `emit`.
    ///
    /// # Panics
    ///
    /// Panics where the pin asserts: a walk with no current predecessor (`pinyin.cpp:902`),
    /// and the sites of [`Self::has_next`] in the probe for the following row.
    ///
    /// The first has a check before the call: the last probe, [`Self::has_next`] or the
    /// answer of the previous row, answered `Ok(true)`. The sites of [`Self::has_next`]
    /// concern stored data.
    pub fn get_next_with<F: Flavor, R>(
        &mut self,
        context: &Context<F>,
        emit: impl FnOnce(ExportedBigramRow) -> R,
    ) -> BigramStep<R> {
        self.next_row(emit, |walk| walk.has_next(context))
    }

    fn next_row<R>(
        &mut self,
        emit: impl FnOnce(ExportedBigramRow) -> R,
        advance: impl FnOnce(&mut Self) -> Result<bool, BigramExportError>,
    ) -> BigramStep<R> {
        assert!(
            self.index_token != NULL_TOKEN && self.index_token != SENTENCE_START,
            "the pin asserts at pinyin.cpp:902"
        );
        let Some(pinyin) = self.pinyins.get(self.pinyin_index).cloned() else {
            return BigramStep::NoPinyinLeft;
        };
        let row = ExportedBigramRow {
            pinyin,
            count: i64::from(self.count.wrapping_mul(2).cast_signed()),
        };
        self.pinyin_index += 1;
        let row = emit(row);
        let more = advance(self);
        BigramStep::Row(row, more)
    }

    /// The pair that `has_next` or `get_next` has loaded since the last call,
    /// predecessor then successor, for the C adapter's conversion into the pin's
    /// `m_phrase`. `None` where no pair has been loaded since the last call.
    pub fn take_loaded_pair(&mut self) -> Option<(&PhraseText, &PhraseText)> {
        if !std::mem::take(&mut self.fresh) {
            return None;
        }
        self.pair.as_ref().map(|(first, second)| (first, second))
    }

    /// The pin's `m_phrase` NULL after a failed `g_ucs4_to_utf8` of the
    /// predecessor (`pinyin.cpp:822`, `:830`): the next `has_next` no longer
    /// answers from the loaded pair, and rows taken before then carry no
    /// phrase.
    pub fn drop_phrase(&mut self) {
        self.pair = None;
    }

    /// The row `has_next` builds for `(m_index_token, token)`
    /// (`pinyin.cpp:810-870`): the two texts concatenated, and every
    /// first-pronunciation × second-pronunciation pair joined by `'`. A
    /// token the phrase index does not resolve reads as the pin's empty
    /// `PhraseItem` — no text, no pronunciation.
    ///
    /// Asserts, with the walk unchanged, where a stored key of the pair is
    /// outside the table ([`pair_assert`]): the pin dies there
    /// (`pinyin.cpp:846`, `:859`).
    fn load_row(&mut self, token: u32, count: u32, render: &impl Fn(u32) -> RenderedItem) {
        let first = render(self.index_token);
        let second = render(token);
        if let Some(site) = pair_assert(&first.sites, &second.sites) {
            assert!(site.is_empty(), "the pin asserts at {site}");
        }
        self.pinyins = first
            .pinyins
            .iter()
            .flat_map(|first| {
                second
                    .pinyins
                    .iter()
                    .map(move |second| format!("{first}'{second}"))
            })
            .collect();
        self.pair = Some((first.text, second.text));
        self.fresh = true;
        self.count = count;
    }
}

#[cfg(test)]
mod tests;
