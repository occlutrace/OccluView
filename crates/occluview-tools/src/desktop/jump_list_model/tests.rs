use super::*;

fn utf16(value: &str) -> Vec<u16> {
    value.encode_utf16().collect()
}

#[test]
fn jump_list_items_keep_recent_order_and_grouped_scene_arguments() {
    let mut recent = RecentFiles::new(4);
    recent.push_paths(&[
        PathBuf::from(r"C:\cases\upper scan.stl"),
        PathBuf::from(r"C:\cases\lower scan.ply"),
    ]);
    recent.push(PathBuf::from(r"C:\cases\single.obj"));

    let items = recent.jump_list_items(4);

    assert_eq!(items.len(), 2);
    assert_eq!(items[0].title, "single.obj");
    assert_eq!(items[0].arguments, utf16(r#""C:\cases\single.obj""#));
    assert_eq!(items[1].title, "upper scan.stl +1");
    assert_eq!(
        items[1].arguments,
        utf16(r#""C:\cases\upper scan.stl" "C:\cases\lower scan.ply""#)
    );
    assert_eq!(
        items[1].tooltip,
        r"C:\cases\upper scan.stl
C:\cases\lower scan.ply"
    );
}

#[test]
fn jump_list_items_respect_limit() {
    let mut recent = RecentFiles::new(8);
    recent.push("a.stl");
    recent.push("b.stl");
    recent.push("c.stl");

    let items = recent.jump_list_items(2);

    assert_eq!(
        items
            .iter()
            .map(|item| item.title.as_str())
            .collect::<Vec<_>>(),
        vec!["c.stl", "b.stl"]
    );
}

#[test]
fn windows_command_line_quote_escapes_quotes_and_trailing_backslashes() {
    let quoted = quote_windows_arg(&utf16(r#"C:\cases\scan "A"\"#));

    assert_eq!(quoted, utf16(r#""C:\cases\scan \"A\"\\""#));
}

#[test]
fn unicode_path_fixture_keeps_command_arguments_in_utf16() {
    let mut recent = RecentFiles::new(1);
    let path = PathBuf::from(r"C:\cases\Müller 🦷.stl");
    recent.push(path);

    let items = recent.jump_list_items(1);

    assert_eq!(items[0].arguments, utf16(r#""C:\cases\Müller 🦷.stl""#));
}

#[test]
fn wide_command_arguments_preserve_unpaired_utf16_units() {
    let path = vec![
        u16::from(b'C'),
        u16::from(b':'),
        u16::from(b'\\'),
        0xD800,
        u16::from(b'.'),
        u16::from(b's'),
        u16::from(b't'),
        u16::from(b'l'),
    ];

    let mut expected = vec![u16::from(b'"')];
    expected.extend_from_slice(&path);
    expected.push(u16::from(b'"'));

    let command_line = windows_command_line_for_wide_paths([path]);

    assert_eq!(command_line, expected);
}

#[test]
fn recent_scans_category_follows_the_active_catalog() {
    let english = LocaleManager::for_tests();
    assert_eq!(recent_scans_category(&english), "Recent scans");
    let russian = LocaleManager::for_tests_in(&["ru"]);
    assert_eq!(recent_scans_category(&russian), "Недавние сканы");
}
