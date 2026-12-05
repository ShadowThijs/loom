use loom::hash::{ObjectId, hash};
use loom::store::Store;

fn main() {
    let test: ObjectId = hash("hello".as_bytes());
    println!("{test}");
    let store = Store::new(std::path::Path::new(".loom"));
    let id = store.write(b"hello");
    println!("{}", id.unwrap());
}
