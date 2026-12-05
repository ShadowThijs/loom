use std::path::Path;

use loom::db::Database;

fn main() {
    let db = Database::init(Path::new(".loom"));
    println!("{:?}", db);
}
