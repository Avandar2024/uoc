//! Numerical API errors: invalid input, unresolved conventions, and incomplete kernels.
use thiserror::Error;
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
pub enum FieldError {
    #[error("height field computation is not implemented")]
    NotImplemented,
    #[error("invalid field shape")]
    InvalidShape,
    #[error("position field requires exactly three components")]
    NotThreeComponents,
    #[error("coordinate convention has not been verified")]
    UnverifiedCoordinates,
    #[error("non-finite field sample")]
    NonFiniteSample,
    #[error("sample index is outside field")]
    OutOfBounds,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
pub enum GeometryError {
    #[error("geometry transform is not implemented")]
    NotImplemented,
    #[error("degenerate geometry")]
    Degenerate,
    #[error("coordinate convention has not been verified")]
    UnverifiedCoordinates,
    #[error("non-invertible geometry transform")]
    NonInvertibleTransform,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
pub enum DenseError {
    #[error("dense operation is not implemented")]
    NotImplemented,
    #[error("incompatible matrix dimensions")]
    InvalidDimensions,
    #[error("matrix is singular")]
    SingularMatrix,
    #[error("non-finite matrix input")]
    NonFiniteInput,
}
pub type FieldResult<T> = Result<T, FieldError>;
pub type GeometryResult<T> = Result<T, GeometryError>;
pub type DenseResult<T> = Result<T, DenseError>;
