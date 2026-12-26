// What no connection can bring about in reasonable time (t428).

mod client_range_tests {
    use super::*;

    const RANGE: crate::XWireClientResourceRange = crate::XWireClientResourceRange { base: 0x40, mask: 0x7 };

    #[test]
    fn the_longest_unused_run_is_found_and_a_full_range_reads_as_none() {
        let longest = |ids: &[u32]| longest_unused_x11_ids(RANGE, &ids.iter().copied().collect());
        assert_eq!(longest(&[]), (0x40, 8));
        assert_eq!(longest(&[0x40]), (0x41, 7));
        assert_eq!(longest(&[0x47]), (0x40, 7));
        assert_eq!(longest(&[0x41, 0x45]), (0x42, 3));
        assert_eq!(longest(&(0x40..0x48).collect::<Vec<_>>()), (0, 1));
    }

    #[test]
    fn a_range_out_of_surface_generations_is_not_given_out_again() {
        let mut ranges = XClientRanges::default();
        let (spent, _) = ranges.take().unwrap();
        let (fresh, _) = ranges.take().unwrap();
        while ranges.take().is_some() {}
        ranges.surface_generations.insert(spent.base, u32::MAX);
        ranges.give_back(spent);
        ranges.give_back(fresh);
        assert_eq!(ranges.take(), Some((fresh, true)));
        assert_eq!(ranges.take(), None);
    }

    #[test]
    fn a_peers_own_record_of_an_old_window_goes_with_the_range() {
        let [old, other] = [0x41, 0x141].map(|id| XResourceId::new(id, 1));
        let mut selections = XCoreEventSelectionState::default();
        for window in [old, other] {
            selections.observe_mapped(window);
        }
        selections.forget_client_range(RANGE);
        assert!(!selections.mapped.contains(&old) && selections.mapped.contains(&other));

        let namespace = NamespaceId::from_raw(7);
        let mut input = crate::XInputAuthorityState::default();
        for window in [old, other] {
            input.select_xi_events(namespace, 3, window, &[(2, vec![1 << 9])]);
        }
        input.forget_client_range(RANGE);
        assert!(!input.xi_event_selected(namespace, 3, old, 2, 9));
        assert!(input.xi_event_selected(namespace, 3, other, 2, 9));
    }
}
