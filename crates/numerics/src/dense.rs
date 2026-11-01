//! Optional high-cost dense linear algebra capability; not used by baseline game rules.
//! No pretend SVD/QR solution or evaluation matrix has been implemented.


/// Lazy integration point. Dense numerical internals stay in this crate.
/// The alias is intentional: downstream crates must not import `faer` directly.
pub type DenseMatrix = faer::Mat<f64>;

pub trait DenseSolver {
    fn solve(&self, matrix: &DenseMatrix, rhs: &[f64]) -> Result<Vec<f64>, DenseError>;
}
