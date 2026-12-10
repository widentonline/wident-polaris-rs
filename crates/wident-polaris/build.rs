// Recompile when a migration is added, edited or renamed, or the dashboard is built again:
// `laravel::db::migrations!` and `laravel::embed!` read their folders at compile time, and Cargo
// does not watch them on its own.
fn main() {
    for folder in ["database/migrations", "tests/migrations", "../../apps/desktop/dist"] {
        println!("cargo::rerun-if-changed={folder}");
    }

    // A checkout that has not built the dashboard yet still compiles, and serves a page that says
    // how to build it.
    let dist = std::path::Path::new("../../apps/desktop/dist");
    if !dist.join("index.html").exists() {
        let _ = std::fs::create_dir_all(dist);
        let _ = std::fs::write(
            dist.join("index.html"),
            "<!doctype html><title>Polaris</title><p>The dashboard is not built. Run <code>npm run build</code> in <code>apps/desktop</code>, then build Polaris again.</p>",
        );
    }
}
