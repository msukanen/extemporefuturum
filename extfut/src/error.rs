//! Various Error related… errors.

pub enum StatError {
    NoNegativeAllowed,
    NoZeroAllowed,
    TooLargeForDrydock,
    UtterlyDestroyed,
}
