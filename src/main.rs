use loom::hash::{ObjectId, hash};

fn main() {
    let test: ObjectId = hash("Shadow".as_bytes());
    println!("{test}");
}
