const WINDOW: usize = 4;
const MOST_GROWTH: f64 = 1.1;
const STILL_GROWING: f64 = 0.6;

#[must_use]
pub fn outgrows(points: &[(f64, f64)]) -> Option<bool> {
    let last = points.get(points.len().checked_sub(WINDOW)?..)?;
    let each: Vec<f64> = last.iter().map(|(promised, work)| work / promised).collect();
    let (first, before, end) = (each[0], each[WINDOW - 2], each[WINDOW - 1]);
    let average = (end - first) / (WINDOW - 1) as f64;
    Some(end > first * MOST_GROWTH && end - before >= STILL_GROWING * average)
}

#[cfg(test)]
mod tests {
    use super::outgrows;

    #[test]
    fn work_outgrows_a_promise_when_its_share_keeps_rising() {
        type Shape = fn(f64) -> f64;
        let verdict = |promised: Shape, work: Shape| {
            let points: Vec<_> = (4..=12)
                .map(|power| f64::from(1 << power))
                .map(|n| (promised(n), work(n)))
                .collect();
            outgrows(&points).unwrap()
        };
        let linear: Shape = |n| n;
        let sorting: Shape = |n| n * n.log2();
        let square: Shape = |n| n * n;
        assert!(!verdict(linear, |n| 50.0 * n + 900.0));
        assert!(!verdict(sorting, linear));
        assert!(!verdict(sorting, |n| n * n.log2() - 1.25 * n));
        assert!(!verdict(square, |n| n * (n - 1.0) / 2.0));
        assert!(!verdict(linear, |n| 300.0 * (n - 150.0).max(n / 2.0)));
        assert!(verdict(linear, sorting));
        assert!(verdict(linear, |n| 10.0 * n + n * n.log2()));
        assert!(verdict(sorting, square));
        assert!(verdict(sorting, |n| n * n.log2() * n.log2()));
        assert!(verdict(linear, |n| 1000.0 * n + n * n));
        assert!(verdict(|_| 1.0, f64::log2));
        assert_eq!(outgrows(&[(1.0, 1.0); 3]), None);
    }
}
