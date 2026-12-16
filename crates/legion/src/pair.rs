//! Fusión de un par de preferencias opcionales.

/// Actualiza un par de valores opcionales de forma independiente.
///
/// - Si `reset` es `true`, ambos quedan en `None` (prevalece sobre los valores nuevos).
/// - Si no, solo se sustituyen los campos para los que llega un valor nuevo.
/// - Sin valores nuevos, ambos se conservan.
pub fn merge_pair<T>(
    left: &mut Option<T>,
    right: &mut Option<T>,
    new_left: Option<T>,
    new_right: Option<T>,
    reset: bool,
) {
    if reset {
        *left = None;
        *right = None;
        return;
    }
    if new_left.is_some() {
        *left = new_left;
    }
    if new_right.is_some() {
        *right = new_right;
    }
}

#[cfg(test)]
mod tests {
    use super::merge_pair;

    #[derive(Debug, PartialEq, Eq)]
    struct NoCopy(String);

    #[test]
    fn only_left_keeps_right() {
        let mut l = Some(1);
        let mut r = Some(2);
        merge_pair(&mut l, &mut r, Some(10), None, false);
        assert_eq!((l, r), (Some(10), Some(2)));
    }

    #[test]
    fn only_right_keeps_left() {
        let mut l = Some(1);
        let mut r = Some(2);
        merge_pair(&mut l, &mut r, None, Some(20), false);
        assert_eq!((l, r), (Some(1), Some(20)));
    }

    #[test]
    fn both_changed() {
        let mut l = None;
        let mut r = Some(2);
        merge_pair(&mut l, &mut r, Some(10), Some(20), false);
        assert_eq!((l, r), (Some(10), Some(20)));
    }

    #[test]
    fn no_new_values_keeps_both() {
        let mut l = Some(1);
        let mut r = None;
        merge_pair(&mut l, &mut r, None, None, false);
        assert_eq!((l, r), (Some(1), None));
    }

    #[test]
    fn reset_clears_both() {
        let mut l = Some(1);
        let mut r = Some(2);
        merge_pair(&mut l, &mut r, None, None, true);
        assert_eq!((l, r), (None, None));
    }

    #[test]
    fn reset_wins_over_new_values() {
        let mut l = Some(1);
        let mut r = Some(2);
        merge_pair(&mut l, &mut r, Some(10), Some(20), true);
        assert_eq!((l, r), (None, None));
    }

    #[test]
    fn works_with_non_copy_types() {
        let mut l = Some(NoCopy("a".to_owned()));
        let mut r = Some(NoCopy("b".to_owned()));
        merge_pair(&mut l, &mut r, Some(NoCopy("c".to_owned())), None, false);
        assert_eq!(l, Some(NoCopy("c".to_owned())));
        assert_eq!(r, Some(NoCopy("b".to_owned())));
        merge_pair(&mut l, &mut r, None, None, true);
        assert_eq!((l, r), (None, None));
    }
}
