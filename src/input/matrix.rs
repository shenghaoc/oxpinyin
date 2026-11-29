//! Retained parse topology, independent of dictionary and sentence state.
//!
//! Pin 074a2219 storage/phonetic_key_matrix.cpp:52-78: real keys occupy
//! raw begins, zero keys fill only gaps between keys and the final column.
//! In particular an initial separator gap is empty, not a zero-key path.

use crate::input::graph::Edge;
use crate::input::syllable_key::SyllableKey;

/// The placed topology of one parse: for each column up to the bound, the
/// keys the pin's matrix holds there, and the zero-key columns. The keys
/// are the scan matrix's own records, shared with it; this view holds only
/// where each placed column starts.
#[derive(Clone, Debug, Default)]
pub struct ParsedMatrix {
    keys: std::sync::Arc<[ScanKey]>,
    /// `keys[starts[column]..starts[column + 1]]` is the placed column; one
    /// more entry than there are columns, or none for the empty matrix.
    starts: Vec<usize>,
    pub(crate) zeros: Vec<bool>,
    pub(crate) bound: usize,
}

/// The scan matrix one parse fills, as the pin's `PhoneticKeyMatrix`
/// holds it (`phonetic_key_matrix.h` at 074a2219): every key in one buffer,
/// column by column, with the offset each column starts at. A column is
/// the byte a key's edge starts from. A key that rides over a separator
/// run starts its edge inside that run, so no key of a later column has a
/// smaller syllable start: the buffer is also the keys in the pin's column
/// order, which the key getters read as it stands.
#[derive(Clone, Debug, Default)]
pub struct ScanMatrix {
    keys: std::sync::Arc<[ScanKey]>,
    /// `keys[starts[column]..starts[column + 1]]` is the column; one more
    /// entry than there are columns, or none for the empty matrix.
    starts: Vec<usize>,
}

impl ScanMatrix {
    /// Lays out `columns`, keeping each column's own order.
    pub fn from_columns(columns: Vec<Vec<ScanKey>>) -> Self {
        let mut starts = Vec::with_capacity(columns.len() + 1);
        starts.push(0);
        let mut keys = Vec::with_capacity(columns.iter().map(Vec::len).sum());
        for column in columns {
            keys.extend(column);
            starts.push(keys.len());
        }
        Self {
            keys: keys.into(),
            starts,
        }
    }

    /// Column `column`, or `None` past the last one.
    pub(crate) fn get(&self, column: usize) -> Option<&[ScanKey]> {
        let start = *self.starts.get(column)?;
        let end = *self.starts.get(column + 1)?;
        Some(&self.keys[start..end])
    }

    /// The columns in order.
    pub(crate) fn iter(&self) -> impl Iterator<Item = &[ScanKey]> + '_ {
        self.starts
            .windows(2)
            .map(|bounds| &self.keys[bounds[0]..bounds[1]])
    }

    /// Every key, in column order.
    pub(crate) fn keys(&self) -> &[ScanKey] {
        &self.keys
    }
}

/// The one scan-matrix build of a parse and what is read from it: the raw
/// scan columns the sentence, constraint and key-list laws index, and the
/// placed topology the window scan walks. Which facade's topology it is
/// follows the session's `scan_divided`.
#[derive(Clone, Debug, Default)]
pub(crate) struct RetainedParse {
    pub(crate) scan: ScanMatrix,
    pub(crate) matrix: ParsedMatrix,
}

impl ParsedMatrix {
    /// Placed column `column`, or `None` past the bound.
    #[must_use]
    pub fn get(&self, column: usize) -> Option<&[ScanKey]> {
        let start = *self.starts.get(column)?;
        let end = *self.starts.get(column + 1)?;
        Some(&self.keys[start..end])
    }

    /// The number of placed columns: the bound and one more, or none.
    #[must_use]
    pub fn column_count(&self) -> usize {
        self.starts.len().saturating_sub(1)
    }

    /// Whether the placed column contains a zero key.
    #[must_use]
    pub fn has_zero(&self, column: usize) -> bool {
        self.zeros.get(column).copied().unwrap_or(false)
    }

    /// Whether the placed column holds no key, not even a zero key (no
    /// column past the bound holds one).
    #[must_use]
    pub(crate) fn column_is_empty(&self, column: usize) -> bool {
        self.get(column).is_none_or(<[ScanKey]>::is_empty) && !self.has_zero(column)
    }

    /// Places the scan's keys without copying them. A key is placed at the
    /// column its edge starts from, or, where the separators are physical
    /// and the key rides over one, at the column its own text starts at.
    /// The scan buffer is ordered by syllable start and, within one, by
    /// column ([`ScanMatrix`]), so each placed column is one run of it in
    /// the order the pin's matrix holds: the keys that ride in from earlier
    /// columns, then the column's own. A key placed past the bound is in no
    /// column.
    #[must_use]
    pub fn from_scan(scan: &ScanMatrix, bound: usize, physical: bool) -> Self {
        let placed = |key: &ScanKey| {
            if physical && key.crosses_separator {
                key.syllable_start
            } else {
                key.from
            }
        };
        let mut starts = Vec::with_capacity(bound + 2);
        let mut next = 0;
        for column in 0..=bound {
            while scan
                .keys()
                .get(next)
                .is_some_and(|key| placed(key) < column)
            {
                next += 1;
            }
            starts.push(next);
        }
        while scan
            .keys()
            .get(next)
            .is_some_and(|key| placed(key) <= bound)
        {
            next += 1;
        }
        starts.push(next);
        let mut zeros = vec![false; bound + 1];
        let first = scan.keys().iter().map(|key| key.syllable_start).min();
        let mut last_end = 0;
        for key in scan.keys() {
            if physical && key.crosses_separator {
                // A preceding real key is required: fill_matrix never fills
                // before the first key, even for several leading separators.
                let end = key.syllable_start.min(bound).min(zeros.len());
                if first.is_some_and(|start| key.from >= start)
                    && let Some(run) = zeros.get_mut(key.from..end)
                {
                    run.fill(true);
                }
            }
            last_end = last_end.max(key.to);
        }
        let end = (bound + 1).min(zeros.len());
        if physical && let Some(tail) = zeros.get_mut(last_end..end) {
            tail.fill(true);
        }
        // fill_matrix always installs its reserved zero-key end slot,
        // including exact-key schemes without physical separators
        // (phonetic_key_matrix.cpp:60-66 at pin 074a2219).
        if first.is_some() {
            zeros[bound] = true;
        }
        Self {
            keys: std::sync::Arc::clone(&scan.keys),
            starts,
            zeros,
            bound,
        }
    }
}

/// One key of the scan matrix at its byte position, with the byte position
/// it ends at and where its own text starts — the two differ from
/// `from + len` exactly when the key rides over an apostrophe separator.
#[derive(Clone, Copy, Debug)]
pub struct ScanKey {
    /// The syllable represented by this scan edge.
    pub key: SyllableKey,
    pub(crate) from: usize,
    /// The destination byte column.
    pub to: usize,
    /// The first byte of the syllable after separators.
    pub syllable_start: usize,
    pub(crate) crosses_separator: bool,
    /// The tone consumed with this key under `USE_TONE` (`Edge::tone`).
    /// Rides the fuzzy alternates and locks the resplit/divided tables,
    /// which compare full `ChewingKey` equality against zero-tone structs
    /// (`chewing_key.h:81-91`) and therefore never match a toned key.
    pub tone: u8,
}

impl ScanKey {
    pub(crate) const fn from_edge(edge: &Edge) -> Self {
        Self {
            key: edge.key(),
            from: edge.from(),
            to: edge.to(),
            syllable_start: edge.syllable_start(),
            crosses_separator: edge.crosses_separator(),
            tone: edge.tone(),
        }
    }
}
