use super::*;

#[test]
fn hash_is_stable_across_runs_and_key_widths() {
    let mut map = FxHashMap::<(u32, u32), u32>::default();
    map.insert((7, 9), 1);
    map.insert((9, 7), 2);
    assert_eq!(map.get(&(7, 9)), Some(&1));
    let mut a = FxHasher::default();
    a.write_usize(0xDEAD_BEEF);
    let mut b = FxHasher::default();
    b.write_u64(0xDEAD_BEEF);
    assert_eq!(a.finish(), b.finish());
}
