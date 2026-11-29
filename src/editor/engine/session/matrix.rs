//! The session's retained parse: the scan matrix and the selected path of the input.

use super::*;

impl<D, L, S: std::borrow::Borrow<SessionState>> Session<D, L, S>
where
    D: Dictionary<Syllable = SyllableKey>,
    L: LanguageModel,
{
    /// Whether the session's scan matrix carries the resplit and divided
    /// passes. zhuyin.cpp:1017-1040 omits the full-pinyin divided/resplit
    /// transforms pinyin.cpp:1521-1523 applies, and every libzhuyin reader
    /// then reads that one matrix.
    pub(super) fn scan_divided(&self) -> bool {
        self.input.full_pinyin() && self.law == Law::Pinyin
    }

    /// The selected key path and parse length of the last parse.
    pub(super) fn selected_path(&self) -> &SelectedPath {
        &self.input.parsed.selected
    }

    /// The scan matrix the last parse filled: the key list, span check,
    /// window scan, sentence and constraint laws all read it.
    pub(super) fn retained_parse(&self) -> &RetainedParse {
        &self.input.parsed.retained
    }

    /// The parse of the raw input under the current option word and
    /// collapse mode: the graph is built, read for its selected path and
    /// scan matrix, and dropped, as the pin's parser output is freed once
    /// `fill_matrix` and the matrix steps ran (`pinyin.cpp:1497-1525`).
    ///
    /// # Errors
    ///
    /// [`InputTooLong`] when the input is longer than `MAX_GRAPH_POSITION`.
    pub(super) fn build_parse(&self) -> Result<Parsed, InputTooLong> {
        let graph = self.build_graph()?;
        let edges = graph.fewest_keys(self.options);
        let parsed_len =
            apostrophe_extended(self.input.as_bytes(), edges.last().map_or(0, Edge::to));
        // The two facades have different full-pinyin parse orders:
        // pinyin.cpp:1514-1522 includes both split passes; zhuyin.cpp:
        // 1038-1040 runs fill then fuzzy only (pin 074a2219).
        let scan = ScanMatrix::from_columns(build_scan_matrix_over(
            &graph,
            &edges,
            self.options,
            self.scan_divided(),
        ));
        let matrix =
            ParsedMatrix::from_scan(&scan, graph.consumed(), self.input.physical_separators());
        Ok(Parsed {
            selected: SelectedPath { edges, parsed_len },
            retained: RetainedParse { scan, matrix },
        })
    }

    /// The whole input's graph: the exact-mode chain when the session
    /// carries pre-parsed scheme segments, the parsed graph otherwise.
    ///
    /// # Errors
    ///
    /// Returns [`InputTooLong`] for an input longer than
    /// [`crate::input::graph::MAX_GRAPH_POSITION`] bytes.
    fn build_graph(&self) -> Result<SegmentGraph, InputTooLong> {
        let raw = self.input.as_bytes();
        if raw.len() > crate::input::graph::MAX_GRAPH_POSITION {
            return Err(InputTooLong);
        }
        let graph = if self.input.exact().is_empty() {
            SegmentGraph::build_with_options(raw, self.options)
        } else {
            SegmentGraph::build_exact(raw, self.input.exact())
        };
        // The length is in range, and only this crate's parsers produce the
        // exact segments, in order and inside the input. A refused build
        // cannot happen.
        Ok(graph.unwrap_or_else(|| std::process::abort()))
    }
}

impl<D, L, S: std::borrow::BorrowMut<SessionState>> Session<D, L, S>
where
    D: Dictionary<Syllable = SyllableKey>,
    L: LanguageModel,
{
    /// Parses the raw input and keeps the result: every parse seam calls
    /// this after it changes the input. A failed build leaves the empty
    /// parse.
    ///
    /// # Errors
    ///
    /// As [`Self::build_parse`].
    pub(super) fn reparse(&mut self) -> Result<(), InputTooLong> {
        match self.build_parse() {
            Ok(parsed) => {
                self.input.parsed = parsed;
                Ok(())
            }
            Err(error) => {
                self.input.parsed = Parsed::default();
                Err(error)
            }
        }
    }
}
