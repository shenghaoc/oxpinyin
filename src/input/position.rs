//! Positions in one input, as two types that do not mix.

/// A byte position in the raw keys that the parser read.
///
/// The value 0 is the start of the input. The position after the last consumed byte is
/// the parsed length.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct InputPos(usize);

/// An index into the columns of the parsed key matrix.
///
/// The matrix has one column for each consumed byte and one column after the last. A
/// lookup, a cursor move and a candidate span use columns.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct Column(usize);

macro_rules! position {
    ($name:ident) => {
        impl $name {
            /// The first position.
            pub const START: Self = Self(0);

            /// The position as a number.
            #[must_use]
            pub const fn get(self) -> usize {
                self.0
            }

            /// The position that a C caller gave as a number. The C interface does not
            /// keep the two position types apart. Without the `unstable-abi` feature a
            /// caller has only the positions that the library returns, so a cursor inside
            /// a key has no position yet.
            #[must_use]
            #[cfg(any(test, feature = "unstable-abi"))]
            pub const fn from_abi(value: usize) -> Self {
                Self(value)
            }

            /// The position for a number that this crate computed.
            pub(crate) const fn new(value: usize) -> Self {
                Self(value)
            }
        }
    };
}

position!(InputPos);
position!(Column);
