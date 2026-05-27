//! Various Error related… errors.

#[derive(Debug, Clone, Copy)]
pub enum StatError {
    NoNegativeAllowed,
    NoZeroAllowed,
    TooLargeForDrydock,
    UtterlyDestroyed,
}
