//! The pin's training utilities on the committed `fixtures/w3` data set
//! (`utils/training/*.cpp` at libpinyin 074a2219).
//!
//! Every test copies the compiled backend's directory
//! (`fixtures/w3/<DEFAULT_STORE_EXT>`) to a private temporary directory and
//! runs the binary in it, so the cwd-relative names are the pin's. The
//! expectations are derived from the pin's source and the frozen fixture
//! values.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use crate::fixtures::w3;
use oxpinyin::__internal::data::row_format::encode_token_key;
use oxpinyin::__internal::store::{DefaultStore, RawReadStore};
use oxpinyin_tool_support::data::decode_single_gram;

/// The binary named `name`, built for this feature set.
fn binary(name: &str) -> PathBuf {
    match name {
        "gen_unigram" => env!("CARGO_BIN_EXE_gen_unigram").into(),
        "gen_ngram" => env!("CARGO_BIN_EXE_gen_ngram").into(),
        "gen_deleted_ngram" => env!("CARGO_BIN_EXE_gen_deleted_ngram").into(),
        "estimate_interpolation" => env!("CARGO_BIN_EXE_estimate_interpolation").into(),
        "eval_correction_rate" => env!("CARGO_BIN_EXE_eval_correction_rate").into(),
        "import_interpolation" => env!("CARGO_BIN_EXE_import_interpolation").into(),
        other => panic!("no such utility: {other}"),
    }
}

/// Runs `binary` in `dir` with `args` and `stdin`.
fn run(name: &str, dir: &Path, args: &[&str], stdin: &[u8]) -> Output {
    let mut child = Command::new(binary(name))
        .args(args)
        .current_dir(dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn utility");
    child
        .stdin
        .take()
        .expect("stdin")
        .write_all(stdin)
        .expect("write stdin");
    child.wait_with_output().expect("utility output")
}

/// `outcome.exit` as a status word: the exit code, or `-signal` for a
/// signal (the pin's shell status).
fn exit_word(outcome: &Output) -> i32 {
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt as _;
        outcome
            .status
            .code()
            .unwrap_or_else(|| -outcome.status.signal().unwrap_or(0))
    }
    #[cfg(windows)]
    {
        outcome.status.code().expect("Windows process exit code")
    }
}

fn expected_text(text: &str) -> String {
    text.replace('\n', crate::support::TEXT_NEWLINE)
}
/// One `SingleGram` row as `(total, records)`; the row must exist.
fn bigram_row(path: &Path, token: u32) -> (u32, Vec<(u32, u32)>) {
    let store = DefaultStore::open_hash_read_only(path).expect("bigram opens");
    let mut value = Vec::new();
    assert!(
        store
            .get_bigram_raw(&encode_token_key(token), &mut value)
            .expect("bigram read"),
        "bigram row {token} is present"
    );
    decode_single_gram(&value).expect("single gram")
}

/// Whether the row exists at all.
fn has_bigram_row(path: &Path, token: u32) -> bool {
    let store = DefaultStore::open_hash_read_only(path).expect("bigram opens");
    let mut value = Vec::new();
    store
        .get_bigram_raw(&encode_token_key(token), &mut value)
        .expect("bigram read")
}

const A: u32 = 0x0100_0003; // 阿
const AH: u32 = 0x0100_0004; // 啊
const START: u32 = 1;
// The pin's rows for this input (utility/<cell>/gen-deleted-ngram, identical on every backend):
// a blank line restarts at sentence_start, and 啊 → 阿 crosses it, so 啊 gets no row.

#[test]
fn gen_deleted_ngram_restarts_after_a_blank_line_as_the_pin_does() {
    let dir = w3();
    let outcome = run(
        "gen_deleted_ngram",
        dir.path(),
        &["--deleted-bigram-file", "deleted.db"],
        "16777219 阿\n16777220 啊\n\n16777219 阿\n".as_bytes(),
    );
    assert_eq!(exit_word(&outcome), 0, "stderr: {:?}", outcome.stderr);
    assert!(outcome.stdout.is_empty() && outcome.stderr.is_empty());
    let deleted = dir.path().join("deleted.db");
    assert_eq!(bigram_row(&deleted, START), (2, vec![(A, 2)]));
    assert_eq!(bigram_row(&deleted, A), (1, vec![(AH, 1)]));
    assert!(!has_bigram_row(&deleted, AH));
}
// Moved from the evaluator's removed test-only dump parser to the real
// import_interpolation entry: preserve its 100, 40, 1 and zero-count checks
// in the native phrase chunk and bigram rows (074a2219
// utils/storage/import_interpolation.cpp:124-232).
#[test]
fn interpolation2_parses_to_the_expected_counts() {
    use assert_cmd::cargo::cargo_bin_cmd;
    use oxpinyin::__internal::data::phrase_library::{ChunkItem, build_chunk};

    let dir = w3();
    let items: Vec<_> = [(10, '中'), (20, '钟'), (30, '国')]
        .into_iter()
        .map(|(slot, text)| {
            (
                slot,
                ChunkItem {
                    phrase: vec![text as u32],
                    unigram: 0,
                    prons: vec![],
                },
            )
        })
        .collect();
    let items: Vec<_> = items.iter().map(|(slot, item)| (*slot, item)).collect();
    let chunk = build_chunk(&items).unwrap();
    let path = dir.path().join("gb_char.bin");
    std::fs::write(&path, &chunk).unwrap();
    std::fs::remove_file(dir.path().join("bigram.db")).unwrap();
    cargo_bin_cmd!("import_interpolation")
        .current_dir(dir.path())
        .write_stdin("\\data model interpolation\n\\1-gram\n\\item 16777226 中 count 100\n\\item 16777236 钟 count 10\n\\item 16777246 国 count 50\n\\2-gram\n\\item 1 <start> 16777226 中 count 30\n\\item 1 <start> 16777236 钟 count 1\n\\item 16777226 中 16777246 国 count 40\n\\end\n".as_bytes())
        .assert().success().stdout("").stderr("");
    let library = oxpinyin_tool_support::data::load_heap(&path).unwrap();
    assert_eq!(library.item(0x0100_000a).unwrap().unigram(), 100);
    assert_eq!(library.item(0x0100_0014).unwrap().unigram(), 10);
    assert_eq!(library.item(0x0100_001e).unwrap().unigram(), 50);
    assert_eq!(
        bigram_row(&dir.path().join("bigram.db"), 1),
        (31, vec![(0x0100_000a, 30), (0x0100_0014, 1)])
    );
    assert_eq!(
        bigram_row(&dir.path().join("bigram.db"), 0x0100_000a),
        (40, vec![(0x0100_001e, 40)])
    );

    // The same token also accepts a zero count, as the old dump test did.
    drop(library);
    std::fs::write(&path, &chunk).unwrap();
    cargo_bin_cmd!("import_interpolation")
        .current_dir(dir.path())
        .write_stdin(
            "\\data model interpolation\n\\1-gram\n\\item 16777226 中 count 0\n\\end\n".as_bytes(),
        )
        .assert()
        .success()
        .stdout("")
        .stderr("");
    let library = oxpinyin_tool_support::data::load_heap(&path).unwrap();
    assert_eq!(library.item(0x0100_000a).unwrap().unigram(), 0);
}

#[test]
fn eval_correction_rate_refuses_an_unknown_token() {
    let dir = w3();
    std::fs::write(dir.path().join("evals2.text"), "999999 阿\n").expect("corpus");
    let outcome = run("eval_correction_rate", dir.path(), &[], b"");
    // The pin's `strcmp(NULL, phrase)` reads the NULL (class (b)); oxpinyin
    // writes the helper's own line and exits 1.
    assert_eq!(exit_word(&outcome), 1);
    assert_eq!(
        outcome.stderr,
        expected_text("error: unknown token:999999.\n").as_bytes()
    );
}

/// `taglib_token_to_string` prints the `guint32` token through `%d`
/// (`tag_utility.cpp:384-405`): a token above `G_MAXINT` prints as its
/// two's-complement value. `import_interpolation` reaches the helper for
/// its `\item` token and aborts where the validation fails.
#[test]
fn import_interpolation_prints_a_negative_unknown_token() {
    let dir = w3();
    let outcome = run(
        "import_interpolation",
        dir.path(),
        &[],
        b"\\data model interpolation\n\\1-gram\n\\item -5 \xe7\x94\xb2 count 1\n\\end\n",
    );
    assert!(!outcome.status.success(), "the validation aborts");
    assert_eq!(
        outcome.stderr,
        expected_text("error: unknown token:-5.\n").as_bytes()
    );
}
// Unix only: the frozen pin runs are Linux and macOS observations (signal statuses, Unix paths and line endings).
#[cfg(unix)]
mod frozen {
    use crate::support::CELL;

    fn bigram_db_not_berkeley_db() -> &'static [u8] {
        match CELL {
            "bdb" => b"BDB0004 fop_read_meta: bigram.db: unexpected file type or format\n",
            "kc" | "tkrzw" => b"",
            _ => unreachable!("unknown cell {CELL}"),
        }
    }

    mod estimate_interpolation {
        use crate::support::expected::*;
        use crate::support::{inventory, mask_glib_prefix, snapshot_inputs};
        use assert_cmd::cargo::cargo_bin_cmd;
        use assert_fs::{TempDir, prelude::*};
        use rstest::rstest;

        use super::bigram_db_not_berkeley_db;
        use crate::fixtures::w3;
        use crate::support::CELL;

        fn w3_lambdas() -> Stdout {
            match CELL {
                "bdb" => Exact(b"token:16777219 lambda:0.999892\ntoken:1 lambda:0.000000\naverage lambda:0.499946\n"),
                "kc" | "tkrzw" => Exact(b"token:1 lambda:0.000000\ntoken:16777219 lambda:0.999892\naverage lambda:0.499946\n"),
                _ => unreachable!("unknown cell {CELL}"),
            }
        }

        // Pin source citations and platform notes remain beside each observation.
        // Only these case arguments choose setup; the ID selects expectations only.
        #[rstest]
        // estimate_interpolation-family-e-truncated-first-chunk:
        // utils/training/estimate_interpolation.cpp:104; utils/utils_helper.h:73-94;
        // src/include/memory_chunk.h:420-463 at 074a2219.
        #[case::estimate_interpolation_family_e_truncated_first_chunk(
            w3(),
            &[],
            b"",
            &[("gb_char.bin", b"\x04\0\0\0\0\0\0\0\x01".as_slice()), ("gbk_char.bin", b"\0".as_slice())],
            Run {
                status: Exit(2),
                stdout: Exact(b""),
                stderr: LOAD_GB_CHAR_BIN_FAILED,
                files: &[],
            },
        )]
        // estimate_interpolation-help: utils/training/estimate_interpolation.cpp at 074a2219:
        // 90-142 (no g_option_context: an option is an ignored argument).
        // The program reads no argument: --help is one witness for every argument list.
        #[case::estimate_interpolation_help(
            w3(),
            &["--help"],
            b"",
            &[],
            Run {
                status: Exit(0),
                stdout: w3_lambdas(),
                stderr: b"",
                files: &[],
            },
        )]
        // estimate_interpolation-layout-refusal-total:
        // src/storage/phrase_index.cpp:237-248,335-356;
        // utils/training/estimate_interpolation.cpp:65-71,104 at 074a2219.
        // Policy-accepted on bdb, kc, tkrzw:
        // docs/findings/upstream-divergences.md#phrase-library-layout-faults-write-no-critical;
        // only the pin writes GLib's layout critical.
        #[case::estimate_interpolation_layout_refusal_total(
            w3(),
            &[],
            b"",
            &[("gbk_char.bin", b"\x11\0\0\0H\xca\x9a;\0\xca\x9a;\x11\0\0\0\x16\0\0\0\x17\0\0\0X".as_slice())],
            Run {
                status: Exit(0),
                stdout: w3_lambdas(),
                stderr: b"",
                files: &[],
            },
        )]
        // estimate_interpolation-missing-bigram-file:
        // utils/training/estimate_interpolation.cpp at 074a2219: 107-111 (both attaches are
        // ignored) and 56-63 (a missing system row leaves the numerator zero).
        // Policy-accepted on bdb:
        // docs/findings/upstream-divergences.md#berkeley-db-handles-whose-open-failed-policy-row-113;
        // only the pin writes Berkeley DB's BDB1565 lines.
        #[case::estimate_interpolation_missing_bigram_file(
            w3(),
            &[],
            b"",
            &[("bigram.db", b"".as_slice())],
            Run {
                status: Exit(0),
                stdout: match CELL {
                    "bdb" => Exact(b"token:16777219 lambda:0.000000\ntoken:1 lambda:0.000000\naverage lambda:0.000000\n"),
                    "kc" | "tkrzw" => Exact(b"token:1 lambda:0.000000\ntoken:16777219 lambda:0.000000\naverage lambda:0.000000\n"),
                    _ => unreachable!("unknown cell {CELL}"),
                },
                stderr: bigram_db_not_berkeley_db(),
                files: &[],
            },
        )]
        // estimate_interpolation-missing-deleted-bigram:
        // utils/training/estimate_interpolation.cpp at 074a2219: 113-114 (get_all_items on a
        // failed attach answers empty) and 139 (0.0/0 prints the host NaN).
        // Policy-accepted on bdb:
        // docs/findings/upstream-divergences.md#berkeley-db-handles-whose-open-failed-policy-row-113;
        // only the pin writes Berkeley DB's BDB1565 lines.
        // Platform exception, aarch64, x86_64: a default NaN prints nan on aarch64 and -nan on
        // x86_64.
        #[case::estimate_interpolation_missing_deleted_bigram(
            w3(),
            &[],
            b"",
            &[("deleted_bigram.db", b"".as_slice())],
            Run {
                status: Exit(0),
                stdout: AVERAGE_LAMBDA_NAN,
                stderr: match CELL {
                    "bdb" => b"BDB0004 fop_read_meta: deleted_bigram.db: unexpected file type or format\n",
                    "kc" | "tkrzw" => b"",
                    _ => unreachable!("unknown cell {CELL}"),
                },
                files: &[],
            },
        )]
        // estimate_interpolation-missing-table-conf: utils/training/estimate_interpolation.cpp
        // at 074a2219: 93-97.
        #[case::estimate_interpolation_missing_table_conf(
            TempDir::new().expect("empty directory"),
            &[],
            b"",
            &[],
            Run {
                status: Exit(2),
                stdout: Exact(b""),
                stderr: OPEN_TABLE_CONF_FAILED,
                files: &[],
            },
        )]
        // estimate_interpolation-ordinary: utils/training/estimate_interpolation.cpp at
        // 074a2219: 30-88 and 119-139 over the committed deleted_bigram.db rows.
        #[case::estimate_interpolation_ordinary(
            w3(),
            &[],
            b"",
            &[],
            Run {
                status: Exit(0),
                stdout: w3_lambdas(),
                stderr: b"",
                files: &[],
            },
        )]
        fn captured_cases(
            #[case] directory: TempDir,
            #[case] args: &[&str],
            #[case] stdin: &[u8],
            #[case] files: &[(&str, &'static [u8])],
            #[case] expected: Run,
        ) {
            for (name, content) in files {
                directory
                    .child(name)
                    .write_binary(content)
                    .expect("input bytes");
            }
            let inputs = snapshot_inputs(directory.path());
            let mut output = cargo_bin_cmd!("estimate_interpolation")
                .current_dir(directory.path())
                .env("LC_ALL", "C")
                .args(args)
                .write_stdin(stdin)
                .output()
                .expect("run estimate_interpolation");
            output.stderr = mask_glib_prefix(&output.stderr);
            for (name, content) in files {
                directory.child(name).assert(*content);
            }
            check(
                output,
                &inventory(directory.path(), &inputs, &[], &[], &[]),
                &inputs,
                &expected,
            );
        }
    }
    mod eval_correction_rate {
        use crate::support::expected::*;
        use crate::support::{inventory, mask_glib_prefix, snapshot_inputs};
        use assert_cmd::cargo::cargo_bin_cmd;
        use assert_fs::{TempDir, prelude::*};
        use oxpinyin::input::PhoneticKey;
        use rstest::rstest;

        use super::bigram_db_not_berkeley_db;
        use crate::fixtures::w3;

        const CANT_OPEN_EVALS2_TEXT: &[u8] = b"Can't open file:evals2.text\n";
        const CORRECTION_RATE_NAN: Stdout = if cfg!(target_arch = "aarch64") {
            Exact(b"correction rate:nan\n")
        } else {
            Exact(b"correction rate:-nan\n")
        };
        const CORRECTION_RATE_ONE: &[u8] = b"correction rate:1.000000\n";

        // No decode is reached: construction stores pointers and does not
        // enumerate bigram keys (074a2219 eval_correction_rate.cpp:154-170,
        // phonetic_lookup.h:707-728). Test both corpus-open outcomes with
        // an extra key in each database.
        #[test]
        fn an_extra_bigram_key_is_not_read_by_evaluation() {
            use oxpinyin::__internal::store::{DefaultStore, WriteStore};

            let directory = w3();
            {
                let store = DefaultStore::create_hash(&directory.path().join("bigram.db")).unwrap();
                store.set_raw(b"extra", b"unreached").unwrap();
            }
            captured_cases(
                directory,
                &[],
                b"",
                &[("evals2.text", b"")],
                Run {
                    status: Exit(0),
                    stdout: CORRECTION_RATE_NAN,
                    stderr: b"",
                    files: &[],
                },
            );
            let directory = w3();
            {
                let store = DefaultStore::create_hash(&directory.path().join("bigram.db")).unwrap();
                store.set_raw(b"extra", b"unreached").unwrap();
            }
            captured_cases(
                directory,
                &[],
                b"",
                &[],
                Run {
                    status: Exit(2),
                    stdout: Exact(b""),
                    stderr: CANT_OPEN_EVALS2_TEXT,
                    files: &[],
                },
            );
        }

        // Reduced packed data for the real utility. The source token is
        // deliberately absent from some index rows: the decoded probe text
        // identifies the winning key without calling a private helper.
        fn readings_fixture(
            readings: &[(oxpinyin::input::PhoneticKey, u32)],
            other_key: oxpinyin::input::PhoneticKey,
            index: &[(u32, oxpinyin::input::PhoneticKey)],
        ) -> TempDir {
            use oxpinyin::__internal::data::phrase_library::{ChunkItem, build_chunk};
            use oxpinyin::__internal::data::row_format::pinyin_index::{
                encode_complete_key, encode_item,
            };
            use oxpinyin::__internal::store::{DefaultStore, WriteStore};

            let directory = w3();
            let source = ChunkItem {
                phrase: vec!['你' as u32],
                unigram: 1,
                prons: readings
                    .iter()
                    .map(|(key, freq)| (vec![key.to_packed()], *freq))
                    .collect(),
            };
            let other = ChunkItem {
                phrase: vec!['尼' as u32],
                unigram: 100,
                prons: vec![(vec![other_key.to_packed()], 100)],
            };
            let zero = ChunkItem {
                phrase: vec!['你' as u32],
                unigram: 1,
                prons: vec![(vec![0], 1)],
            };
            std::fs::write(
                directory.path().join("gb_char.bin"),
                build_chunk(&[(3, &source), (4, &other), (5, &zero)]).unwrap(),
            )
            .unwrap();
            let index_path = directory.path().join("pinyin_index.bin");
            std::fs::remove_file(&index_path).unwrap();
            {
                let store = DefaultStore::create(&index_path).unwrap();
                let mut rows = std::collections::BTreeMap::<Vec<u8>, Vec<u8>>::new();
                for &(token, key) in index {
                    rows.entry(encode_complete_key(&[key]))
                        .or_default()
                        .extend(encode_item(token, &[key]));
                }
                for (key, value) in rows {
                    store.set_raw(&key, &value).unwrap();
                }
            }
            let bigram_path = directory.path().join("bigram.db");
            std::fs::remove_file(&bigram_path).unwrap();
            drop(DefaultStore::create_hash(&bigram_path).unwrap());
            directory
        }

        #[rstest]
        // eval_correction_rate-bad-segmented-line: utils/training/eval_correction_rate.cpp at
        // 074a2219: 178 and utils/utils_helper.h:57-59 (g_strv_length != 2 aborts).
        #[case::eval_correction_rate_bad_segmented_line(
            w3(),
            &[],
            b"",
            &[("evals2.text", b"abc\n".as_slice())],
            Run {
                status: Signal(6),
                stdout: Exact(b""),
                stderr: b"",
                files: &[],
            },
        )]
        // eval_correction_rate-empty-corpus: utils/training/eval_correction_rate.cpp at
        // 074a2219: 202-203 (0/0 prints the host NaN).
        // Platform exception, aarch64, x86_64: a default NaN prints nan on aarch64 and -nan on
        // x86_64.
        #[case::eval_correction_rate_empty_corpus(
            w3(),
            &[],
            b"",
            &[("evals2.text", b"".as_slice())],
            Run {
                status: Exit(0),
                stdout: CORRECTION_RATE_NAN,
                stderr: b"",
                files: &[],
            },
        )]
        // eval_correction_rate-family-e-truncated-first-chunk:
        // utils/training/eval_correction_rate.cpp:151; utils/utils_helper.h:73-94;
        // src/include/memory_chunk.h:420-463 at 074a2219.
        #[case::eval_correction_rate_family_e_truncated_first_chunk(
            w3(),
            &[],
            b"",
            &[("gb_char.bin", b"\x04\0\0\0\0\0\0\0\x01".as_slice()), ("gbk_char.bin", b"\0".as_slice())],
            Run {
                status: Exit(2),
                stdout: Exact(b""),
                stderr: LOAD_GB_CHAR_BIN_FAILED,
                files: &[],
            },
        )]
        // eval_correction_rate-help: utils/training/eval_correction_rate.cpp at 074a2219:
        // 132-170 (no g_option_context; print_help is dead and an option is an ignored
        // argument, then the missing evals2.text ends the run).
        // The program reads no argument: --help is one witness for every argument list.
        #[case::eval_correction_rate_help(
            w3(),
            &["--help"],
            b"",
            &[],
            Run {
                status: Exit(2),
                stdout: Exact(b""),
                stderr: CANT_OPEN_EVALS2_TEXT,
                files: &[],
            },
        )]
        // eval_correction_rate-mismatch: utils/training/eval_correction_rate.cpp at 074a2219:
        // 112-125 (two tokens; the decode answers 阿阿).
        #[case::eval_correction_rate_mismatch(
            w3(),
            &[],
            b"",
            &[("evals2.text", b"16777219 \xe9\x98\xbf\n16777220 \xe5\x95\x8a\n\n".as_slice())],
            Run {
                status: Exit(0),
                stdout: Exact(b"correction rate:0.000000\n"),
                stderr: "test sentence:阿啊\nguessed sentence:阿阿\nthe result mis-matches.\n".as_bytes(),
                files: &[],
            },
        )]
        // eval_correction_rate-missing-bigram-file: utils/training/eval_correction_rate.cpp at
        // 074a2219: 154-155 (attach's answer is ignored; the decode falls back to the unigram
        // term).
        // Policy-accepted on bdb:
        // docs/findings/upstream-divergences.md#berkeley-db-handles-whose-open-failed-policy-row-113;
        // only the pin writes Berkeley DB's BDB1565 lines.
        #[case::eval_correction_rate_missing_bigram_file(
            w3(),
            &[],
            b"",
            &[("bigram.db", b"".as_slice()), ("evals2.text", b"16777219 \xe9\x98\xbf\n".as_slice())],
            Run {
                status: Exit(0),
                stdout: Exact(CORRECTION_RATE_ONE),
                stderr: bigram_db_not_berkeley_db(),
                files: &[],
            },
        )]
        // eval_correction_rate-missing-corpus: utils/training/eval_correction_rate.cpp at
        // 074a2219: 166-170.
        #[case::eval_correction_rate_missing_corpus(
            w3(),
            &[],
            b"",
            &[],
            Run {
                status: Exit(2),
                stdout: Exact(b""),
                stderr: CANT_OPEN_EVALS2_TEXT,
                files: &[],
            },
        )]
        // eval_correction_rate-missing-table-conf: utils/training/eval_correction_rate.cpp at
        // 074a2219: 135-141.
        #[case::eval_correction_rate_missing_table_conf(
            TempDir::new().unwrap(),
            &[],
            b"",
            &[],
            Run {
                status: Exit(2),
                stdout: Exact(b""),
                stderr: OPEN_TABLE_CONF_FAILED,
                files: &[],
            },
        )]
        // eval_correction_rate-pass: utils/training/eval_correction_rate.cpp at 074a2219:
        // 36-130 and 177-203 (one token decodes back to itself).
        #[case::eval_correction_rate_pass(
            w3(),
            &[],
            b"",
            &[("evals2.text", b"16777219 \xe9\x98\xbf\n".as_slice())],
            Run {
                status: Exit(0),
                stdout: Exact(CORRECTION_RATE_ONE),
                stderr: b"",
                files: &[],
            },
        )]
        // The pre-existing pass/mismatch cases below reach main ->
        // do_one_test -> correction_rate -> sentence_keys ->
        // LibraryPhraseSource::best_keys. Fold the packed-reading partitions
        // into that same real-evaluator test (pin eval_correction_rate.cpp:47-60).
        #[case::partial_winner(
            readings_fixture(&[(PhoneticKey { tone: 3, ..oxpinyin::__internal::chewing_key_from_pinyin("ni").unwrap() }, 1), (oxpinyin::__internal::chewing_key_from_pinyin("n").unwrap(), 2)], oxpinyin::__internal::chewing_key_from_pinyin("n").unwrap(), &[(0x0100_0004, oxpinyin::__internal::chewing_key_from_pinyin("n").unwrap())]),
            &[], b"", &[("evals2.text", "16777219 你\n".as_bytes())],
            Run { status: Exit(0), stdout: Exact(b"correction rate:0.000000\n"), stderr: "test sentence:你\nguessed sentence:尼\nthe result mis-matches.\n".as_bytes(), files: &[] },
        )]
        #[case::unspellable_winner(
            readings_fixture(&[(PhoneticKey { tone: 3, ..oxpinyin::__internal::chewing_key_from_pinyin("ni").unwrap() }, 1), (PhoneticKey { initial: 1, middle: 3, final_: 31, tone: 4 }, 2)], PhoneticKey { initial: 1, middle: 3, final_: 31, tone: 4 }, &[(0x0100_0004, PhoneticKey { initial: 1, middle: 3, final_: 31, tone: 4 })]),
            &[], b"", &[("evals2.text", "16777219 你\n".as_bytes())],
            Run { status: Exit(0), stdout: Exact(b"correction rate:0.000000\n"), stderr: "test sentence:你\nguessed sentence:尼\nthe result mis-matches.\n".as_bytes(), files: &[] },
        )]
        #[case::first_reading_on_tie(
            readings_fixture(&[(oxpinyin::__internal::chewing_key_from_pinyin("n").unwrap(), 2), (PhoneticKey { tone: 3, ..oxpinyin::__internal::chewing_key_from_pinyin("ni").unwrap() }, 2)], oxpinyin::__internal::chewing_key_from_pinyin("n").unwrap(), &[(0x0100_0004, oxpinyin::__internal::chewing_key_from_pinyin("n").unwrap())]),
            &[], b"", &[("evals2.text", "16777219 你\n".as_bytes())],
            Run { status: Exit(0), stdout: Exact(b"correction rate:0.000000\n"), stderr: "test sentence:你\nguessed sentence:尼\nthe result mis-matches.\n".as_bytes(), files: &[] },
        )]
        #[case::index_zero_when_frequencies_are_zero(
            readings_fixture(&[(PhoneticKey { initial: 1, middle: 3, final_: 31, tone: 4 }, 0), (PhoneticKey { tone: 3, ..oxpinyin::__internal::chewing_key_from_pinyin("ni").unwrap() }, 0)], PhoneticKey { initial: 1, middle: 3, final_: 31, tone: 4 }, &[(0x0100_0004, PhoneticKey { initial: 1, middle: 3, final_: 31, tone: 4 })]),
            &[], b"", &[("evals2.text", "16777219 你\n".as_bytes())],
            Run { status: Exit(0), stdout: Exact(b"correction rate:0.000000\n"), stderr: "test sentence:你\nguessed sentence:尼\nthe result mis-matches.\n".as_bytes(), files: &[] },
        )]
        #[case::later_valid_winner(
            readings_fixture(&[(oxpinyin::__internal::chewing_key_from_pinyin("n").unwrap(), 1), (PhoneticKey { tone: 3, ..oxpinyin::__internal::chewing_key_from_pinyin("ni").unwrap() }, 2)], PhoneticKey { tone: 3, ..oxpinyin::__internal::chewing_key_from_pinyin("ni").unwrap() }, &[(0x0100_0004, PhoneticKey { tone: 3, ..oxpinyin::__internal::chewing_key_from_pinyin("ni").unwrap() })]),
            &[], b"", &[("evals2.text", "16777219 你\n".as_bytes())],
            Run { status: Exit(0), stdout: Exact(b"correction rate:0.000000\n"), stderr: "test sentence:你\nguessed sentence:尼\nthe result mis-matches.\n".as_bytes(), files: &[] },
        )]
        #[case::zero_winner(
            readings_fixture(&[(PhoneticKey { tone: 3, ..oxpinyin::__internal::chewing_key_from_pinyin("ni").unwrap() }, 1), (PhoneticKey::default(), 2)], PhoneticKey { tone: 3, ..oxpinyin::__internal::chewing_key_from_pinyin("ni").unwrap() }, &[(0x0100_0004, PhoneticKey { tone: 3, ..oxpinyin::__internal::chewing_key_from_pinyin("ni").unwrap() })]),
            &[], b"", &[("evals2.text", "16777219 你\n".as_bytes())],
            Run { status: Signal(6), stdout: Exact(b""), stderr: b"", files: &[] },
        )]
        #[case::eng_winner(
            readings_fixture(&[(PhoneticKey { tone: 3, ..oxpinyin::__internal::chewing_key_from_pinyin("ni").unwrap() }, 1), (oxpinyin::__internal::chewing_key_from_pinyin("eng").unwrap(), 2)], oxpinyin::__internal::chewing_key_from_pinyin("eng").unwrap(), &[(0x0100_0004, oxpinyin::__internal::chewing_key_from_pinyin("eng").unwrap())]),
            &[], b"", &[("evals2.text", "16777219 你\n".as_bytes())],
            Run { status: Exit(0), stdout: Exact(b"correction rate:0.000000\n"), stderr: "test sentence:你\nguessed sentence:尼\nthe result mis-matches.\n".as_bytes(), files: &[] },
        )]
        #[case::nun_winner(
            readings_fixture(&[(PhoneticKey { tone: 3, ..oxpinyin::__internal::chewing_key_from_pinyin("ni").unwrap() }, 1), (oxpinyin::__internal::chewing_key_from_pinyin("nun").unwrap(), 2)], oxpinyin::__internal::chewing_key_from_pinyin("nun").unwrap(), &[(0x0100_0004, oxpinyin::__internal::chewing_key_from_pinyin("nun").unwrap())]),
            &[], b"", &[("evals2.text", "16777219 你\n".as_bytes())],
            Run { status: Exit(0), stdout: Exact(b"correction rate:0.000000\n"), stderr: "test sentence:你\nguessed sentence:尼\nthe result mis-matches.\n".as_bytes(), files: &[] },
        )]
        #[case::den_winner(
            readings_fixture(&[(PhoneticKey { tone: 3, ..oxpinyin::__internal::chewing_key_from_pinyin("ni").unwrap() }, 1), (oxpinyin::__internal::chewing_key_from_pinyin("den").unwrap(), 2)], oxpinyin::__internal::chewing_key_from_pinyin("den").unwrap(), &[(0x0100_0004, oxpinyin::__internal::chewing_key_from_pinyin("den").unwrap())]),
            &[], b"", &[("evals2.text", "16777219 你\n".as_bytes())],
            Run { status: Exit(0), stdout: Exact(b"correction rate:0.000000\n"), stderr: "test sentence:你\nguessed sentence:尼\nthe result mis-matches.\n".as_bytes(), files: &[] },
        )]
        // Index filtering and pronunciation pricing independently exclude
        // the much more frequent wrong-tone item (chewing_large_table2.h:102-104,
        // phrase_index.h:149 at 074a2219).
        #[case::stored_tone_filters_index(
            readings_fixture(&[(PhoneticKey { tone: 3, ..oxpinyin::__internal::chewing_key_from_pinyin("ni").unwrap() }, 1)], PhoneticKey { tone: 2, ..oxpinyin::__internal::chewing_key_from_pinyin("ni").unwrap() }, &[(0x0100_0003, PhoneticKey { tone: 3, ..oxpinyin::__internal::chewing_key_from_pinyin("ni").unwrap() }), (0x0100_0004, PhoneticKey { tone: 2, ..oxpinyin::__internal::chewing_key_from_pinyin("ni").unwrap() })]),
            &[], b"", &[("evals2.text", "16777219 你\n".as_bytes())],
            Run { status: Exit(0), stdout: Exact(CORRECTION_RATE_ONE), stderr: b"", files: &[] },
        )]
        // Index filtering and pronunciation pricing independently exclude
        // the much more frequent wrong-tone item (chewing_large_table2.h:102-104,
        // phrase_index.h:149 at 074a2219).
        #[case::stored_tone_prices_readings(
            readings_fixture(&[(PhoneticKey { tone: 3, ..oxpinyin::__internal::chewing_key_from_pinyin("ni").unwrap() }, 1)], PhoneticKey { tone: 2, ..oxpinyin::__internal::chewing_key_from_pinyin("ni").unwrap() }, &[(0x0100_0003, PhoneticKey { tone: 3, ..oxpinyin::__internal::chewing_key_from_pinyin("ni").unwrap() }), (0x0100_0004, PhoneticKey { tone: 3, ..oxpinyin::__internal::chewing_key_from_pinyin("ni").unwrap() })]),
            &[], b"", &[("evals2.text", "16777219 你\n".as_bytes())],
            Run { status: Exit(0), stdout: Exact(CORRECTION_RATE_ONE), stderr: b"", files: &[] },
        )]
        // Preserve the zero-cell mismatch, the 16 nonzero-key bound and
        // the all-zero no-cover refusal (phonetic_key_matrix.cpp:389-393,567-574).
        #[case::zero_cells_extend_past_sixteen_raw_cells(
            readings_fixture(&[(PhoneticKey { tone: 3, ..oxpinyin::__internal::chewing_key_from_pinyin("ni").unwrap() }, 1)], PhoneticKey { tone: 2, ..oxpinyin::__internal::chewing_key_from_pinyin("ni").unwrap() }, &[(0x0100_0003, PhoneticKey { tone: 3, ..oxpinyin::__internal::chewing_key_from_pinyin("ni").unwrap() })]),
            &[], b"", &[("evals2.text", "16777219 你\n16777221 你\n16777221 你\n16777221 你\n16777221 你\n16777221 你\n16777221 你\n16777221 你\n16777221 你\n16777221 你\n16777221 你\n16777221 你\n16777221 你\n16777221 你\n16777221 你\n16777221 你\n16777221 你\n16777221 你\n".as_bytes())],
            Run { status: Exit(0), stdout: Exact(b"correction rate:0.000000\n"), stderr: "test sentence:你你你你你你你你你你你你你你你你你你\nguessed sentence:你\nthe result mis-matches.\n".as_bytes(), files: &[] },
        )]
        #[case::all_zero_keys_have_no_phrase_cover(
            readings_fixture(&[(PhoneticKey { tone: 3, ..oxpinyin::__internal::chewing_key_from_pinyin("ni").unwrap() }, 1)], PhoneticKey { tone: 2, ..oxpinyin::__internal::chewing_key_from_pinyin("ni").unwrap() }, &[(0x0100_0003, PhoneticKey { tone: 3, ..oxpinyin::__internal::chewing_key_from_pinyin("ni").unwrap() })]),
            &[], b"", &[("evals2.text", "16777221 你\n".as_bytes())],
            Run { status: Signal(6), stdout: Exact(b""), stderr: b"", files: &[] },
        )]
        fn captured_cases(
            #[case] directory: TempDir,
            #[case] args: &[&str],
            #[case] stdin: &[u8],
            #[case] files: &[(&str, &[u8])],
            #[case] expected: Run,
        ) {
            for (name, content) in files {
                directory
                    .child(name)
                    .write_binary(content)
                    .expect("input bytes");
            }
            let inputs = snapshot_inputs(directory.path());
            let mut output = cargo_bin_cmd!("eval_correction_rate")
                .current_dir(directory.path())
                .env("LC_ALL", "C")
                .args(args)
                .write_stdin(stdin)
                .output()
                .expect("run eval_correction_rate");
            output.stderr = mask_glib_prefix(&output.stderr);
            check(
                output,
                &inventory(directory.path(), &inputs, &[], &[], &[]),
                &inputs,
                &expected,
            );
        }
    }
    mod gen_deleted_ngram {
        use crate::support::expected::*;
        use crate::support::{inventory, mask_glib_prefix, snapshot_inputs};
        use assert_cmd::cargo::cargo_bin_cmd;
        use assert_fs::{TempDir, prelude::*};
        use rstest::rstest;

        use crate::fixtures::w3;

        #[rstest]
        // gen_deleted_ngram-bad-segmented-line: utils/training/gen_deleted_ngram.cpp at
        // 074a2219: 81 and utils/utils_helper.h:57-59 (g_strv_length != 2 aborts).
        #[case::gen_deleted_ngram_bad_segmented_line(
            w3(),
            &["--deleted-bigram-file", "absent/deleted.db"],
            b"abc\n",
            &[],
            Run {
                status: Signal(6),
                stdout: Exact(b""),
                stderr: b"",
                files: &[],
            },
        )]
        // gen_deleted_ngram-empty-stdin: utils/training/gen_deleted_ngram.cpp at 074a2219:
        // 80-118 (no line, then return 0).
        // Policy-accepted on bdb:
        // docs/findings/upstream-divergences.md#berkeley-db-handles-whose-open-failed-policy-row-113;
        // only the pin writes Berkeley DB's BDB1565 lines.
        #[case::gen_deleted_ngram_empty_stdin(
            w3(),
            &["--deleted-bigram-file", "absent/deleted.db"],
            b"",
            &[],
            Run {
                status: Exit(0),
                stdout: Exact(b""),
                stderr: b"",
                files: &[],
            },
        )]
        // gen_deleted_ngram-family-e-truncated-first-chunk:
        // utils/training/gen_deleted_ngram.cpp:72-73; utils/utils_helper.h:73-94;
        // src/include/memory_chunk.h:420-463 at 074a2219.
        // Platform exception, macos: exit(ENODATA) is 96 on macOS and 61 on Linux.
        // An absent chunk takes the same load failure and the same ENODATA exit.
        #[case::gen_deleted_ngram_family_e_truncated_first_chunk(
            w3(),
            &[],
            b"",
            &[("gb_char.bin", b"\x04\0\0\0\0\0\0\0\x01".as_slice()), ("gbk_char.bin", b"\0".as_slice())],
            Run {
                status: if cfg!(target_os = "macos") {
                    Exit(96)
                } else {
                    Exit(61)
                },
                stdout: Exact(b""),
                stderr: LOAD_GB_CHAR_BIN_FAILED,
                files: &[],
            },
        )]
        // gen_deleted_ngram-help: utils/training/gen_deleted_ngram.cpp at 074a2219: 46-57
        // (GLib --help).
        // Platform exception, stdout.glib-*: GLib spells the help placeholder [OPTION?],
        // [OPTION…] or [OPTION...] by version and locale; the case accepts any of them.
        #[case::gen_deleted_ngram_help(
            TempDir::new().unwrap(),
            &["--help"],
            b"",
            &[],
            Run {
                status: Exit(0),
                stdout: GlibOption(include_str!("../fixtures/gen_deleted_ngram/help.txt")),
                stderr: b"",
                files: &[],
            },
        )]
        // gen_deleted_ngram-missing-bigram-file: utils/training/gen_deleted_ngram.cpp at
        // 074a2219: 75-76 (attach's answer is ignored) and 118 (no chunk save).
        // Policy-accepted on bdb:
        // docs/findings/upstream-divergences.md#berkeley-db-handles-whose-open-failed-policy-row-113;
        // only the pin writes Berkeley DB's BDB1565 lines.
        #[case::gen_deleted_ngram_missing_bigram_file(
            w3(),
            &["--deleted-bigram-file", "absent/deleted.db"],
            b"16777219 \xe9\x98\xbf\n",
            &[],
            Run {
                status: Exit(0),
                stdout: Exact(b""),
                stderr: b"",
                files: &[],
            },
        )]
        // gen_deleted_ngram-ordinary: utils/training/gen_deleted_ngram.cpp at 074a2219: 80-116
        // (sentence_start after a null token, deleted bi-gram rows; no chunk save).
        // Policy-accepted on bdb:
        // docs/findings/upstream-divergences.md#berkeley-db-handles-whose-open-failed-policy-row-113;
        // only the pin writes Berkeley DB's BDB1565 lines.
        #[case::gen_deleted_ngram_ordinary(
            w3(),
            &["--deleted-bigram-file", "absent/deleted.db"],
            b"16777219 \xe9\x98\xbf\n16777220 \xe5\x95\x8a\n\n16777219 \xe9\x98\xbf\n",
            &[],
            Run {
                status: Exit(0),
                stdout: Exact(b""),
                stderr: b"",
                files: &[],
            },
        )]
        // gen_deleted_ngram-too-many-arguments: utils/training/gen_deleted_ngram.cpp at
        // 074a2219: 54-118 (g_option_context_parse leaves extra arguments; main never reads
        // argc).
        // Policy-accepted on bdb:
        // docs/findings/upstream-divergences.md#berkeley-db-handles-whose-open-failed-policy-row-113;
        // only the pin writes Berkeley DB's BDB1565 lines.
        #[case::gen_deleted_ngram_too_many_arguments(
            w3(),
            &["--deleted-bigram-file", "absent/deleted.db", "first", "second"],
            b"",
            &[],
            Run {
                status: Exit(0),
                stdout: Exact(b""),
                stderr: b"",
                files: &[],
            },
        )]
        fn captured_cases(
            #[case] directory: TempDir,
            #[case] args: &[&str],
            #[case] stdin: &[u8],
            #[case] files: &[(&str, &[u8])],
            #[case] expected: Run,
        ) {
            for (name, content) in files {
                directory
                    .child(name)
                    .write_binary(content)
                    .expect("input bytes");
            }
            let inputs = snapshot_inputs(directory.path());
            let mut output = cargo_bin_cmd!("gen_deleted_ngram")
                .current_dir(directory.path())
                .env("LC_ALL", "C")
                .args(args)
                .write_stdin(stdin)
                .output()
                .expect("run gen_deleted_ngram");
            output.stderr = mask_glib_prefix(&output.stderr);
            check(
                output,
                &inventory(directory.path(), &inputs, &[], &[], &[]),
                &inputs,
                &expected,
            );
        }
    }
    mod gen_ngram {
        use crate::support::expected::*;
        use crate::support::{inventory, mask_glib_prefix, snapshot_inputs};
        use assert_cmd::cargo::cargo_bin_cmd;
        use assert_fs::{TempDir, prelude::*};
        use rstest::rstest;

        use crate::fixtures::w3;

        #[rstest]
        // gen_ngram-bad-segmented-line: utils/training/gen_ngram.cpp at 074a2219: 80 and
        // utils/utils_helper.h:57-59 (g_strv_length != 2 aborts).
        #[case::gen_ngram_bad_segmented_line(
            w3(),
            &["--bigram-file", "absent/bigram.db"],
            b"abc\n",
            &[],
            Run {
                status: Signal(6),
                stdout: Exact(b""),
                stderr: b"",
                files: &[],
            },
        )]
        // gen_ngram-bogus-option: utils/training/gen_ngram.cpp at 074a2219: 53-56.
        // gen_deleted_ngram runs the same gen_ngram::run, so this case covers both programs.
        #[case::gen_ngram_bogus_option(
            TempDir::new().unwrap(),
            &["--bogus"],
            b"",
            &[],
            Run {
                status: Exit(22),
                stdout: Exact(UNKNOWN_OPTION_BOGUS),
                stderr: b"",
                files: &[],
            },
        )]
        // gen_ngram-empty-stdin: utils/training/gen_ngram.cpp at 074a2219: 79-121 (no line,
        // then save_phrase_index).
        // Policy-accepted on bdb:
        // docs/findings/upstream-divergences.md#berkeley-db-handles-whose-open-failed-policy-row-113;
        // only the pin writes Berkeley DB's BDB1565 lines.
        #[case::gen_ngram_empty_stdin(
            w3(),
            &["--bigram-file", "absent/bigram.db"],
            b"",
            &[],
            Run {
                status: Exit(0),
                stdout: Exact(b""),
                stderr: b"",
                files: &[],
            },
        )]
        // gen_ngram-family-e-truncated-first-chunk: utils/training/gen_ngram.cpp:71;
        // utils/utils_helper.h:73-94; src/include/memory_chunk.h:420-463 at 074a2219.
        #[case::gen_ngram_family_e_truncated_first_chunk(
            w3(),
            &[],
            b"",
            &[("gb_char.bin", b"\x04\0\0\0\0\0\0\0\x01".as_slice()), ("gbk_char.bin", b"\0".as_slice())],
            Run {
                status: Exit(2),
                stdout: Exact(b""),
                stderr: LOAD_GB_CHAR_BIN_FAILED,
                files: &[],
            },
        )]
        // gen_ngram-help: utils/training/gen_ngram.cpp at 074a2219: 45-56 (GLib --help).
        // Platform exception, stdout.glib-*: GLib spells the help placeholder [OPTION?],
        // [OPTION…] or [OPTION...] by version and locale; the case accepts any of them.
        #[case::gen_ngram_help(
            TempDir::new().unwrap(),
            &["--help"],
            b"",
            &[],
            Run {
                status: Exit(0),
                stdout: GlibOption(include_str!("../fixtures/gen_ngram/help.txt")),
                stderr: b"",
                files: &[],
            },
        )]
        // gen_ngram-missing-bigram-file: utils/training/gen_ngram.cpp at 074a2219: 74-75
        // (attach's answer is ignored; a failed attach leaves every load and store a no-op)
        // and 120-121 (the chunks are still saved).
        // Policy-accepted on bdb:
        // docs/findings/upstream-divergences.md#berkeley-db-handles-whose-open-failed-policy-row-113;
        // only the pin writes Berkeley DB's BDB1565 lines.
        #[case::gen_ngram_missing_bigram_file(
            w3(),
            &["--bigram-file", "absent/bigram.db"],
            b"16777219 \xe9\x98\xbf\n",
            &[],
            Run {
                status: Exit(0),
                stdout: Exact(b""),
                stderr: b"",
                files: &[
                    ("gb_char.bin", Sha256("3082af7a8ab157fb989678295f5986e365b5b52d183955d567aafd704171a80d", 167681)),
                ],
            },
        )]
        // gen_ngram-missing-table-conf: utils/training/gen_ngram.cpp at 074a2219: 58-64.
        // gen_deleted_ngram runs the same gen_ngram::run, so this case covers both programs.
        #[case::gen_ngram_missing_table_conf(
            TempDir::new().unwrap(),
            &[],
            b"",
            &[],
            Run {
                status: Exit(2),
                stdout: Exact(b""),
                stderr: OPEN_TABLE_CONF_FAILED,
                files: &[],
            },
        )]
        // gen_ngram-ordinary: utils/training/gen_ngram.cpp at 074a2219: 79-121 (uni-gram +1,
        // sentence_start after a null token, bi-gram rows, chunk save).
        // Policy-accepted on bdb:
        // docs/findings/upstream-divergences.md#berkeley-db-handles-whose-open-failed-policy-row-113;
        // only the pin writes Berkeley DB's BDB1565 lines.
        #[case::gen_ngram_ordinary(
            w3(),
            &["--bigram-file", "absent/bigram.db"],
            b"16777219 \xe9\x98\xbf\n16777220 \xe5\x95\x8a\n\n16777219 \xe9\x98\xbf\n",
            &[],
            Run {
                status: Exit(0),
                stdout: Exact(b""),
                stderr: b"",
                files: &[
                    ("gb_char.bin", Sha256("ca909032383990e6a99b8866a3855700c7b731c7a2b7fc1ca6ff658b7a5053ab", 167681)),
                ],
            },
        )]
        // gen_ngram-too-many-arguments: utils/training/gen_ngram.cpp at 074a2219: 53-123
        // (g_option_context_parse leaves extra arguments; main never reads argc).
        // Policy-accepted on bdb:
        // docs/findings/upstream-divergences.md#berkeley-db-handles-whose-open-failed-policy-row-113;
        // only the pin writes Berkeley DB's BDB1565 lines.
        #[case::gen_ngram_too_many_arguments(
            w3(),
            &["--bigram-file", "absent/bigram.db", "first", "second"],
            b"",
            &[],
            Run {
                status: Exit(0),
                stdout: Exact(b""),
                stderr: b"",
                files: &[],
            },
        )]
        // gen_ngram-skip-pi-gram: utils/training/gen_ngram.cpp at 074a2219: 40
        // (G_OPTION_FLAG_REVERSE) and 93-98.
        // Policy-accepted on bdb:
        // docs/findings/upstream-divergences.md#berkeley-db-handles-whose-open-failed-policy-row-113;
        // only the pin writes Berkeley DB's BDB1565 lines.
        #[case::gen_ngram_skip_pi_gram(
            w3(),
            &["--skip-pi-gram-training", "--bigram-file", "absent/bigram.db"],
            b"16777219 \xe9\x98\xbf\n16777220 \xe5\x95\x8a\n",
            &[],
            Run {
                status: Exit(0),
                stdout: Exact(b""),
                stderr: b"",
                files: &[
                    ("gb_char.bin", Sha256("3eade373d5ddf341c36adc53bba914c606176811d5b2bfd5e5380738281aae48", 167681)),
                ],
            },
        )]
        fn captured_cases(
            #[case] directory: TempDir,
            #[case] args: &[&str],
            #[case] stdin: &[u8],
            #[case] files: &[(&str, &[u8])],
            #[case] expected: Run,
        ) {
            for (name, content) in files {
                directory
                    .child(name)
                    .write_binary(content)
                    .expect("input bytes");
            }
            let inputs = snapshot_inputs(directory.path());
            let mut output = cargo_bin_cmd!("gen_ngram")
                .current_dir(directory.path())
                .env("LC_ALL", "C")
                .args(args)
                .write_stdin(stdin)
                .output()
                .expect("run gen_ngram");
            output.stderr = mask_glib_prefix(&output.stderr);
            check(
                output,
                &inventory(directory.path(), &inputs, &[], &[], &[]),
                &inputs,
                &expected,
            );
        }
    }
    mod gen_unigram {
        use crate::support::expected::*;
        use crate::support::{inventory, mask_glib_prefix, snapshot_inputs};
        use assert_cmd::cargo::cargo_bin_cmd;
        use assert_fs::{TempDir, prelude::*};
        use rstest::{fixture, rstest};
        use std::path::Path;

        use crate::fixtures::w3;

        const UNIGRAM_W3_CHUNK_FILES: &[(&str, File)] = &[
            (
                "art.bin",
                Sha256(
                    "d1d290503566daa14f159719b2e882893da7379743aceb5b7b1e06431b8d1fdb",
                    151,
                ),
            ),
            ("gb_char.bin", UNIGRAM_W3_GB_CHAR_BIN),
            ("gbk_char.bin", UNIGRAM_W3_GBK_CHAR_BIN),
            ("opengram.bin", UNIGRAM_W3_OPENGRAM_BIN),
        ];
        const UNIGRAM_W3_GBK_CHAR_BIN: File = Sha256(
            "7bab65cb960148f16e8b557907eff1fcfe9fb51524a16093c7d9c5810a712749",
            70241,
        );
        const UNIGRAM_W3_GB_CHAR_BIN: File = Sha256(
            "f4b30b2d0e1837d3d851c61c57abdd1b60e63ab17c0b23f3904d30bed1df899b",
            167681,
        );
        const UNIGRAM_W3_OPENGRAM_BIN: File = Sha256(
            "a9bee67e87d126ab6908550327d5d4f8fec462c0caf87b6a74ec6f68d0ebb548",
            4915,
        );

        #[fixture]
        fn db_chunks() -> TempDir {
            let directory = TempDir::new().expect("scratch directory");
            directory
                .copy_from(
                    Path::new(env!("CARGO_MANIFEST_DIR")).join("../fixtures/w3/db"),
                    &[
                        "table.conf",
                        "gb_char.bin",
                        "gbk_char.bin",
                        "opengram.bin",
                        "merged.bin",
                        "art.bin",
                    ],
                )
                .expect("original chunk inputs");
            directory
        }

        fn art_only_table_conf() -> &'static [u8] {
            let config = include_str!("../../../fixtures/w3/tkt/table.conf");
            let (with_art, _) = config.split_once("addon 5 ").expect("first unused addon");
            with_art.as_bytes()
        }

        #[rstest]
        // gen_unigram-bogus-option: utils/training/gen_unigram.cpp at 074a2219: 89-92.
        #[case::gen_unigram_bogus_option(
            TempDir::new().unwrap(),
            &["--bogus"],
            b"",
            &[],
            Run {
                status: Exit(22),
                stdout: Exact(UNKNOWN_OPTION_BOGUS),
                stderr: b"",
                files: &[],
            },
        )]
        // gen_unigram-default-chunks-then-missing-addon: utils/training/gen_unigram.cpp at
        // 074a2219: 103-110 (the default sweep saves its chunks before the addon sweep fails
        // at the first absent addon chunk).
        #[case::gen_unigram_default_chunks_then_missing_addon(
            db_chunks(),
            &[],
            b"",
            &[],
            Run {
                status: Exit(2),
                stdout: Exact(b""),
                stderr: b"load culture.bin failed!\n",
                files: &[
                    ("gb_char.bin", UNIGRAM_W3_GB_CHAR_BIN),
                    ("gbk_char.bin", UNIGRAM_W3_GBK_CHAR_BIN),
                    ("opengram.bin", UNIGRAM_W3_OPENGRAM_BIN),
                ],
            },
        )]
        // gen_unigram-empty-stdin: utils/training/gen_unigram.cpp at 074a2219: 35-79
        // (gen_unigram reads no stdin; this is the successful sweep).
        #[case::gen_unigram_empty_stdin(
            db_chunks(),
            &[],
            b"",
            &[("table.conf", art_only_table_conf())],
            Run {
                status: Exit(0),
                stdout: Exact(b""),
                stderr: b"",
                files: UNIGRAM_W3_CHUNK_FILES,
            },
        )]
        // gen_unigram-family-e-truncated-first-chunk: utils/training/gen_unigram.cpp:53-58;
        // utils/utils_helper.h:73-94; src/include/memory_chunk.h:420-463 at 074a2219.
        // An absent chunk takes the same load failure and the same exit.
        #[case::gen_unigram_family_e_truncated_first_chunk(
            w3(),
            &[],
            b"",
            &[("gb_char.bin", b"\x04\0\0\0\0\0\0\0\x01".as_slice()), ("gbk_char.bin", b"\0".as_slice())],
            Run {
                status: Exit(2),
                stdout: Exact(b""),
                stderr: LOAD_GB_CHAR_BIN_FAILED,
                files: &[],
            },
        )]
        // gen_unigram-help: utils/training/gen_unigram.cpp at 074a2219: 81-92 (GLib --help;
        // the static table_dir is never read).
        // Platform exception, stdout.glib-*: GLib spells the help placeholder [OPTION?],
        // [OPTION…] or [OPTION...] by version and locale; the case accepts any of them.
        #[case::gen_unigram_help(
            TempDir::new().unwrap(),
            &["--help"],
            b"",
            &[],
            Run {
                status: Exit(0),
                stdout: GlibOption("Usage:\n  gen_unigram [OPTION?] - increase uni-gram\n\nHelp Options:\n  -h, --help       Show help options\n\nApplication Options:\n  --table-dir      table directory\n\n"),
                stderr: b"",
                files: &[],
            },
        )]
        // gen_unigram-missing-table-conf: utils/training/gen_unigram.cpp at 074a2219: 94-101.
        #[case::gen_unigram_missing_table_conf(
            TempDir::new().unwrap(),
            &[],
            b"",
            &[],
            Run {
                status: Exit(2),
                stdout: Exact(b""),
                stderr: OPEN_TABLE_CONF_FAILED,
                files: &[],
            },
        )]
        // gen_unigram-too-many-arguments: utils/training/gen_unigram.cpp at 074a2219: 89-112
        // (g_option_context_parse leaves extra arguments; main never reads argc).
        #[case::gen_unigram_too_many_arguments(
            db_chunks(),
            &["first", "second"],
            b"",
            &[("table.conf", art_only_table_conf())],
            Run {
                status: Exit(0),
                stdout: Exact(b""),
                stderr: b"",
                files: UNIGRAM_W3_CHUNK_FILES,
            },
        )]
        fn captured_cases(
            #[case] directory: TempDir,
            #[case] args: &[&str],
            #[case] stdin: &[u8],
            #[case] files: &[(&str, &[u8])],
            #[case] expected: Run,
        ) {
            for (name, content) in files {
                directory
                    .child(name)
                    .write_binary(content)
                    .expect("input bytes");
            }
            let inputs = snapshot_inputs(directory.path());
            let mut output = cargo_bin_cmd!("gen_unigram")
                .current_dir(directory.path())
                .env("LC_ALL", "C")
                .args(args)
                .write_stdin(stdin)
                .output()
                .expect("run gen_unigram");
            output.stderr = mask_glib_prefix(&output.stderr);
            check(
                output,
                &inventory(directory.path(), &inputs, &[], &[], &[]),
                &inputs,
                &expected,
            );
        }
    }
}
