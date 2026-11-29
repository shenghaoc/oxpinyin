//! `gen_ngram` (`utils/training/gen_ngram.cpp` at libpinyin 074a2219).
//!
//! Reads segmented lines from standard input, adds one unigram count to
//! each line's token, and raises the system bigram's
//! `last_token → cur_token` frequency and row total. The first token of a
//! sentence follows `sentence_start` unless `--skip-pi-gram-training`
//! clears the training flag. The default `SYSTEM_FILE` chunks are saved at
//! the end.
//!
//! `gen_deleted_ngram` is the same loop over `deleted_bigram.db` without
//! the unigram count or the chunk save; [`crate::training::gen_deleted_ngram`]
//! calls `run` with `deleted` set.

use std::ffi::OsString;

use oxpinyin::__internal::data::FileType;
use oxpinyin_tool_support::input as tool;

use crate::storage::Hash;
use crate::storage::{Libraries, token_to_string};
use crate::training::{
    load_gram, load_table_conf, parse_segmented_line, path_of, skip_pi_gram_entry, store_gram,
};
use oxpinyin::__internal::vocab::SENTENCE_START;
use oxpinyin::dictionary::NULL_TOKEN;

/// `main` (`gen_ngram.cpp:45-124`).
pub fn main(args: impl IntoIterator<Item = OsString>) {
    run(args, Trainer::Ngram);
}

/// Which of the two n-gram trainers runs: `gen_ngram`, which also trains
/// the unigrams and saves the libraries, or `gen_deleted_ngram`, which
/// trains the deleted bigram only.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Trainer {
    /// `gen_ngram`.
    Ngram,
    /// `gen_deleted_ngram`.
    DeletedNgram,
}

/// The shared body of `gen_ngram` and `gen_deleted_ngram`.
pub(crate) fn run(args: impl IntoIterator<Item = OsString>, trainer: Trainer) {
    let _ = tool::set_locale_from_environment();
    let (parameter_string, entries): (&'static std::ffi::CStr, Vec<_>) =
        if trainer == Trainer::DeletedNgram {
            (
                c"- generate deleted n-gram",
                vec![
                    skip_pi_gram_entry(),
                    crate::training::deleted_bigram_entry(),
                ],
            )
        } else {
            (
                c"- generate n-gram",
                vec![skip_pi_gram_entry(), crate::training::bigram_entry()],
            )
        };
    let parsed = tool::parse_options_or_exit(parameter_string, &entries, args);
    let train_pi_gram = parsed.flag(0);
    let bigram_name = parsed.filename(1);

    let conf = load_table_conf();
    let mut libraries = Libraries::load_rows(
        &conf,
        crate::utils_helper::TableSet::Default,
        &[FileType::SystemFile],
        if trainer == Trainer::DeletedNgram {
            // `gen_deleted_ngram.cpp:72-73`.
            tool::ENODATA
        } else {
            // `gen_ngram.cpp:71-72`.
            tool::ENOENT
        },
    );

    // `bigram.attach(name, ATTACH_CREATE|ATTACH_READWRITE)`: the answer is
    // ignored, and a failed attach leaves every load and store a no-op.
    let bigram = bigram_name.map(|name| {
        Hash::create_or_missing(&path_of(name))
            .unwrap_or_else(|error| oxpinyin_tool_support::input::exit_on_store_error(&error))
    });

    train(&mut libraries, bigram.as_ref(), train_pi_gram, trainer);
    if trainer == Trainer::Ngram {
        libraries.save_rows(
            &conf,
            crate::utils_helper::TableSet::Default,
            FileType::SystemFile,
        );
    }
}

/// The `std::getline(std::cin, linebuf)` loop (`gen_ngram.cpp:77-118`,
/// `gen_deleted_ngram.cpp:78-116`).
fn train(libraries: &mut Libraries, bigram: Option<&Hash>, train_pi_gram: bool, trainer: Trainer) {
    let mut reader = oxpinyin_tool_support::input::LineReader::stdin();
    let mut cur_token = NULL_TOKEN;
    let mut last_token;
    while reader.getline() {
        let token = parse_segmented_line(reader.c_str(), |token| token_to_string(libraries, token));
        last_token = cur_token;
        cur_token = token;

        // `/* skip null_token in second word. */`
        if cur_token == NULL_TOKEN {
            continue;
        }

        // `/* training uni-gram */`: `gen_ngram` only.
        if trainer == Trainer::Ngram {
            libraries.add_unigram(cur_token, 1);
        }

        // `/* skip pi-gram training. */`
        if last_token == NULL_TOKEN {
            if !train_pi_gram {
                continue;
            }
            last_token = SENTENCE_START;
        }

        // `/* train bi-gram */`
        let mut gram = load_gram(bigram, last_token).unwrap_or_else(|| crate::training::Gram {
            total: 0,
            records: Vec::new(),
        });
        if let Some(freq) = gram.get_freq(cur_token) {
            // `check_result(single_gram->set_freq(cur_token, freq + 1))`.
            if !gram.set_freq(cur_token, freq.wrapping_add(1)) {
                tool::abort();
            }
        } else if !gram.insert_freq(cur_token, 1) {
            // `check_result(single_gram->insert_freq(cur_token, 1))`.
            tool::abort();
        }
        // `/* increase total freq */`
        gram.total = gram.total.wrapping_add(1);
        store_gram(bigram, last_token, &gram);
    }
}
