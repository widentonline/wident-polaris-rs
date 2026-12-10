// Recompile when a migration is added, edited or renamed: `laravel::db::migrations!` reads the
// folder at compile time, and Cargo does not watch it on its own.
fn main() {
    for folder in ["database/migrations", "tests/migrations", "examples/migrations"] {
        println!("cargo::rerun-if-changed={folder}");
    }
}
