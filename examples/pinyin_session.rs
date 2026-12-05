//! Converts one full-pinyin input with libpinyin's rules: opens a context, parses the
//! keystrokes, prints the best sentence and the candidates for the first column,
//! chooses the first candidate, trains the result and saves the user profile.
//!
//! ```text
//! cargo run --example pinyin_session -- SYSTEM_DIR USER_DIR KEYSTROKES
//! ```
//!
//! `SYSTEM_DIR` holds libpinyin's system data (`table.conf` and the phrase
//! libraries); `USER_DIR` is where the user profile is read and saved. The
//! `database format:` line of `table.conf` names the storage backend that wrote the
//! data, and the build's backend feature must be that one.

use std::error::Error;
use std::path::PathBuf;

use oxpinyin::editor::{
    Context, Event, Instance, Pinyin, PinyinCandidateKind, PinyinInputMode, SaveError,
    SentencePhrase, SortOptions,
};
use oxpinyin::input::Column;

/// How many candidates the program prints.
const SHOWN_CANDIDATES: usize = 10;

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args_os().skip(1);
    let (Some(system_dir), Some(user_dir), Some(keys)) = (args.next(), args.next(), args.next())
    else {
        return Err("usage: pinyin_session SYSTEM_DIR USER_DIR KEYSTROKES".into());
    };
    let (system_dir, user_dir) = (PathBuf::from(system_dir), PathBuf::from(user_dir));
    let keys = keys.into_string().map_err(|_| "KEYSTROKES must be UTF-8")?;

    let mut events = |event: Event<'_>| eprintln!("note: {event:?}");
    let mut context = Context::<Pinyin>::open(&system_dir, Some(&user_dir), &mut events)?;
    let mut instance = Instance::<Pinyin>::default();
    {
        let mut session = context.session(&mut instance);
        let consumed = session.parse(PinyinInputMode::FullPinyin, keys.as_bytes())?;
        println!("parsed {consumed} of {} bytes", keys.len());

        session.guess_sentence()?;
        println!(
            "sentence: {}",
            sentence(session.sentence_phrases(0).into_iter().flatten())
        );

        let sort = SortOptions::BY_PHRASE_LENGTH | SortOptions::BY_FREQUENCY;
        session.guess_candidates(Column::new(0), sort)?;
        for (rank, candidate) in session
            .candidates()
            .iter()
            .take(SHOWN_CANDIDATES)
            .enumerate()
        {
            println!("{rank}: {}", candidate.text().unwrap_or("<no text>"));
        }

        // A choose reads the row's key and kind; the row stays in the list. The choose of
        // an n-best row panics where libpinyin asserts, and `can_choose_nbest` answers
        // that before the call.
        let first = session
            .candidates()
            .first()
            .map(|row| (row.key(), row.kind()));
        if let Some((key, kind)) = first
            && (kind != PinyinCandidateKind::NbestMatch
                || session.can_choose_nbest(key.nbest_index))
        {
            let chosen = session.choose_candidate(Column::new(0), key, kind);
            if let (Some(rewrite), Some(row)) = (chosen.rewrite, session.candidates().first()) {
                row.apply(rewrite);
            }
            println!("chose: {:?}", chosen.choice?);
            session.guess_sentence()?;
            println!(
                "sentence: {}",
                sentence(session.sentence_phrases(0).into_iter().flatten())
            );
            // `can_train` answers the training's argument and state panics before the call.
            if session.can_train(0) {
                session.train(0)?;
            }
        }
    }

    match context.save_user(&mut events) {
        Ok(()) | Err(SaveError::NotModified) => Ok(()),
        Err(error) => Err(error.into()),
    }
}

/// The text of a sentence row, with `?` for a phrase that has no UTF-8 text.
fn sentence(phrases: impl Iterator<Item = SentencePhrase>) -> String {
    phrases.fold(String::new(), |mut text, phrase| {
        text.push_str(phrase.text_str().as_deref().unwrap_or("?"));
        text
    })
}
