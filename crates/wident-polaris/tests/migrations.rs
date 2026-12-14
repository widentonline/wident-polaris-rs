//! The migrations must run on every database Polaris ships a driver for, not only on the SQLite the
//! other tests use. MySQL refuses a column comment with a backslash or a NUL in it, which SQLite and
//! PostgreSQL accept, so a comment like `App\Models\Order` passes every test here and fails the
//! first `migrate` on MySQL.

use std::fs;

#[test]
fn no_column_comment_has_a_character_mysql_refuses() {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/database/migrations");
    let mut checked = 0;

    for entry in fs::read_dir(folder).expect("the migrations folder") {
        let path = entry.expect("a migration").path();
        let source = fs::read_to_string(&path).expect("a readable migration");

        for (index, line) in source.lines().enumerate() {
            let Some(start) = line.find(".comment(\"") else {
                continue;
            };
            let comment = &line[start + ".comment(\"".len()..];
            checked += 1;
            assert!(
                !comment.contains('\\') && !comment.contains("\\0"),
                "{}:{}: MySQL refuses a column comment with a backslash or NUL: {}",
                path.display(),
                index + 1,
                line.trim(),
            );
        }
    }

    assert!(
        checked > 0,
        "no column comments found: the check looks for `.comment(\"`"
    );
}
