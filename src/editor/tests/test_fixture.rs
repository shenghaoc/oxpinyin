//! The committed `fixtures/w3` contexts and instances the instance, parse
//! and cursor tests share.

use crate::editor::flavor::Flavor;
use crate::editor::flavor::sealed::Sealed as _;
use crate::editor::{Context, Instance, Pinyin, Zhuyin};
use std::path::{Path, PathBuf};

/// The committed fixture directory the compiled backend opens.
pub(crate) fn fixture_dir() -> PathBuf {
    native_fixture::system_dir()
}

/// Writes `event` to stderr in its `Debug` form, one line for each. A test passes it as
/// the sink of an operation, so the stderr of a child holds the events that the
/// operation gave, in order with the lines that the library writes itself.
pub(crate) fn print_event(event: crate::editor::Event<'_>) {
    // Not `eprintln!`: the test harness captures it, and a parent reads the stream.
    use std::io::Write as _;
    std::io::stderr()
        .write_all(event_line(event).as_bytes())
        .expect("stderr");
}

/// The line that [`print_event`] writes for `event`.
pub(crate) fn event_line(event: crate::editor::Event<'_>) -> String {
    format!("{event:?}\n")
}

/// Opens a context of the flavour `F` and stores `option_word`.
pub(crate) fn open_with<F: Flavor>(
    system: &Path,
    user: Option<&Path>,
    option_word: crate::input::OptionBits,
) -> Result<Context<F>, crate::editor::OpenError> {
    let mut context = Context::<F>::open(
        system,
        user,
        &mut crate::editor::tests::test_fixture::print_event,
    )?;
    context.set_options(option_word);
    Ok(context)
}

/// Opens the committed fixture set the compiled backend reads.
pub(crate) fn open_context<F: Flavor>(option_word: crate::input::OptionBits) -> Context<F> {
    open_with(&fixture_dir(), None, option_word).expect("committed backend fixtures")
}

pub(crate) fn pinyin_instance() -> (Context<Pinyin>, Instance<Pinyin>) {
    (open_context(Pinyin::DEFAULT_OPTIONS), Instance::default())
}

pub(crate) fn zhuyin_instance() -> (Context<Zhuyin>, Instance<Zhuyin>) {
    (open_context(Zhuyin::DEFAULT_OPTIONS), Instance::default())
}

#[cfg(feature = "tkrzw")]
pub(crate) use crate::dictionary::user::contract_data;
pub(crate) use crate::dictionary::user::native_fixture;

use crate::editor::engine::{CandidateKind, RowText, Selection};
use crate::input::OptionBits;

pub(crate) fn native_context<F: Flavor>(system: &Path, user: &Path) -> Context<F> {
    Context::open(
        system,
        Some(user),
        &mut crate::editor::tests::test_fixture::print_event,
    )
    .unwrap()
}

pub(crate) fn native_keys(reading: &str) -> Vec<crate::dictionary::user::PinyinKey> {
    if !reading.is_ascii() {
        return crate::input::parser::parse_zhuyin_direct(reading, OptionBits::USE_TONE)
            .into_iter()
            .map(|(key, tone)| crate::dictionary::user::toned_key(key.index(), tone).unwrap())
            .collect();
    }
    let graph = crate::input::graph::SegmentGraph::build_with_options(
        reading.as_bytes(),
        OptionBits::USE_TONE,
    )
    .unwrap();
    assert_eq!(graph.consumed(), reading.len());
    graph
        .fewest_keys(OptionBits::empty())
        .iter()
        .map(|edge| crate::dictionary::user::toned_key(edge.key().index(), edge.tone()).unwrap())
        .collect()
}

pub(crate) fn plan<F: Flavor>(
    context: &Context<F>,
    library: u8,
    text: &str,
    reading: &str,
) -> crate::editor::import::ImportPlan {
    context.plan_add(library, text.into(), native_keys(reading))
}

pub(crate) fn import_native<F: Flavor>(
    context: &mut Context<F>,
    library: u8,
    rows: &[(&str, &str, u64)],
) -> Vec<bool> {
    let result = rows
        .iter()
        .map(|&(text, reading, count)| {
            let crate::editor::import::ImportPlan::Add {
                phrase,
                keys,
                original,
            } = plan(context, library, text, reading)
            else {
                return false;
            };
            context.commit_import(library, &phrase, &keys, original, Some(count))
        })
        .collect();
    context.end_import();
    result
}

pub(crate) fn tokens<F: Flavor>(context: &Context<F>, text: &str) -> Vec<u32> {
    let instance = Instance::<F>::default();
    let mut tokens = Vec::new();
    context
        .read_instance(&instance)
        .phrase_tokens(&text.into(), &mut tokens);
    tokens
}

pub(crate) fn unigram<F: Flavor>(context: &Context<F>, token: u32) -> Option<u64> {
    let instance = Instance::<F>::default();
    context
        .read_instance(&instance)
        .token_unigram_frequency(token)
}

pub(crate) fn guess<F: Flavor>(context: &Context<F>, instance: &mut Instance<F>) -> bool {
    let mut view = context.bind_instance(instance);
    let has_keys = view.mode_has_keys();
    view.guess_sentence_with_matrix(has_keys).unwrap()
}

pub(crate) fn sentence<F: Flavor>(
    context: &Context<F>,
    instance: &Instance<F>,
    rank: u8,
) -> Option<String> {
    context
        .read_instance(instance)
        .sentence_phrases(rank)
        .map(|parts| {
            parts
                .filter_map(|part| part.text())
                .map(|part| part.as_str().unwrap().to_owned())
                .collect()
        })
}

/// The stored phrase/sentence rows; the C fallback conversion has its own tests.
pub(crate) fn native_window<F: Flavor>(
    context: &Context<F>,
    instance: &mut Instance<F>,
    offset: usize,
) -> Vec<crate::editor::engine::Candidate> {
    let offset = native_offset(context, instance, offset);
    let mut view = context.bind_instance(instance);
    view.session.set_sort_options(0x1e);
    view.session
        .candidates_at_for_abi(offset, false)
        .unwrap()
        .iter()
        .filter(|row| row.kind() != CandidateKind::Fallback)
        .cloned()
        .collect()
}

fn native_offset<F: Flavor>(context: &Context<F>, instance: &Instance<F>, offset: usize) -> usize {
    let view = context.read_instance(instance);
    let offset = view.validate_lookup_offset(offset);
    if let Some(parse) = view.double_parse() {
        crate::editor::offsets::double_session_offset(parse, offset)
    } else if let Some(parse) = view.zhuyin_parse() {
        crate::editor::offsets::zhuyin_session_offset(parse, offset)
    } else {
        offset
    }
}

pub(crate) fn native_instance<F: Flavor>(_context: &Context<F>) -> Instance<F> {
    Instance::default()
}

pub(crate) fn published<F: Flavor>(
    context: &Context<F>,
    instance: &mut Instance<F>,
    offset: usize,
    text: &str,
) -> crate::editor::instance::PublishedRow {
    let window = native_window(context, instance, offset);
    let row = window
        .iter()
        .find(|row| row.kind() == CandidateKind::Phrase && row.text().as_str() == Some(text))
        .expect("normal row");
    let end = row.span_end_at(native_offset(context, instance, offset));
    let images = context.bind_instance(instance).abi_key_images();
    let mapper = |offset| {
        images.as_ref().map_or(offset, |images| {
            crate::editor::instance::published_bound(images, offset)
        })
    };
    crate::editor::instance::PublishedRow {
        begin: u16::try_from(offset).unwrap(),
        end: u16::try_from(mapper(end)).unwrap(),
        token: row.token().unwrap(),
        text: RowText::Resolve,
    }
}

pub(crate) fn choose<F: Flavor>(
    context: &Context<F>,
    instance: &mut Instance<F>,
    row: &crate::editor::instance::PublishedRow,
) -> Selection {
    context
        .bind_instance(instance)
        .select_published(row)
        .unwrap()
}

pub(crate) fn export_native<F: Flavor>(
    context: &Context<F>,
    library: u8,
) -> Vec<(String, String, u64)> {
    let mut cursor = context.phrase_export_cursor(library);
    let mut result = Vec::new();
    while cursor.has_next() {
        let row = cursor.get_next_with(context, |row| {
            let text = row
                .with_text_bytes(|bytes| String::from_utf8(bytes.to_vec()).unwrap())
                .unwrap();
            let pinyin = row
                .pinyin_strings()
                .map(|(syllable, tone)| {
                    tone.map_or_else(|| syllable.to_owned(), |tone| format!("{syllable}{tone}"))
                })
                .collect::<Vec<_>>()
                .join("'");
            (text, pinyin, row.count())
        });
        result.push(row);
    }
    result
}

pub(crate) fn saved_user_phrase(user: &std::path::Path) -> u32 {
    let mut context = native_context::<crate::editor::Pinyin>(&fixture_dir(), user);
    assert_eq!(
        import_native(&mut context, 7, &[("龘龘", "da2'da2", 5)]),
        [true]
    );
    let token = tokens(&context, "龘龘")[0];
    assert_eq!(
        context.save_user(&mut crate::editor::tests::test_fixture::print_event),
        Ok(())
    );
    context.finish();
    token
}

#[cfg(feature = "tkrzw")]
pub(crate) fn train_once<F: Flavor>(context: &mut Context<F>) {
    let mut instance = Instance::<F>::default();
    assert_eq!(
        context
            .bind_instance(&mut instance)
            .parse_full_more("nihao"),
        Ok(5)
    );
    assert!(guess(context, &mut instance));
    assert!(context.train(&instance, 0).unwrap());
}

pub(crate) fn files_of(dir: &std::path::Path) -> std::collections::BTreeMap<String, Vec<u8>> {
    std::fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap())
        .filter(|entry| entry.file_type().unwrap().is_file())
        .map(|entry| {
            (
                entry.file_name().to_str().unwrap().to_owned(),
                std::fs::read(entry.path()).unwrap(),
            )
        })
        .collect()
}

/// The caller keeps the scratch directory while it checks child output and files.
pub(crate) fn child(
    name: &str,
    body: impl FnOnce(&std::path::Path),
) -> Option<(tempfile::TempDir, std::path::PathBuf, std::process::Output)> {
    const KEY: &str = "OXPINYIN_FACADE_NATIVE_CHILD";
    if let Some(user) = std::env::var_os(KEY) {
        body(std::path::Path::new(&user));
        return None;
    }
    let scratch = tempfile::tempdir().unwrap();
    let user = scratch.path().join("user");
    std::fs::create_dir(&user).unwrap();
    let output =
        crate::dictionary::user::tests::test_child::run_exact(name, [(KEY, user.as_os_str())]);
    assert!(output.status.success(), "{output:?}");
    Some((scratch, user, output))
}
