//! The order of amounts, by one function for all that is put in order.

pub(crate) fn from_the_least(amounts: &[f64]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..amounts.len()).collect();
    order.sort_by(|one, other| amounts[*one].total_cmp(&amounts[*other]));
    order
}
