use super::*;

#[test]
fn history_handles_tabs_branches_and_deleted_tracks() {
    let mut n = Navigation::default();
    n.visit(0, 1);
    n.visit(9, 0);
    n.visit(10, 0);
    n.visit(10, 0);
    n.back();
    assert_eq!(n.current.page, 9);
    n.discard_custom(Some(9));
    n.forward();
    assert_eq!(n.current.page, 9);
    n.back();
    n.back();
    assert_eq!(n.current.tab, 1);
    n.visit(7, 0);
    n.forward();
    assert_eq!(n.current.page, 7);
    n.back();
    n.back();
    assert_eq!(n.current, Location::default());
}
