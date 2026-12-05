use std::path::{self, Path};

use loom::db::{Database, InitOutcome};
use loom::error::{Error, Result};

const USAGE: &str = "\
usage: loom <command> [args]

commands:
  init                 create a new database in ./.loom
  set <key> <value>    stage a value
  del <key>            stage a deletion
  get <key>            print the current value
  log                  print the commit history
  commit <message>     record the staged changes
";

fn arg<'a>(args: &'a [String], index: usize, name: &str) -> Result<&'a str> {
    args.get(index)
        .map(String::as_str)
        .ok_or_else(|| Error::InvalidArgument(format!("missing <{name}>")))
}

fn run() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let root = Path::new(".loom");

    match args.first().map(String::as_str) {
        Some("init") => {
            let (_, outcome) = Database::init(root)?;
            let action = match outcome {
                InitOutcome::Created => "Initialised empty",
                InitOutcome::Reinitialised => "Reinitialised existing",
            };
            println!(
                "{action} Loom repository in {}/",
                path::absolute(root)?.display()
            );
        }
        Some("set") => {
            let key = arg(&args, 1, "key")?;
            let value = arg(&args, 2, "value")?;
            let mut db = Database::open(root)?;
            db.put(key, value.as_bytes())?;
        }
        Some("del") => {
            let key = arg(&args, 1, "key")?;
            let mut db = Database::open(root)?;
            db.delete(key)?;
        }
        Some("get") => {
            let key = arg(&args, 1, "key")?;
            let db = Database::open(root)?;
            match db.get(key)? {
                Some(bytes) => println!("{}", String::from_utf8_lossy(&bytes)),
                None => println!("(not found)"),
            }
        }
        Some("log") => {
            let db = Database::open(root)?;
            for (id, commit) in db.log()? {
                println!("{id}  {}", commit.message);
            }
        }
        Some("commit") => {
            let message = arg(&args, 1, "message")?;
            let mut db = Database::open(root)?;
            println!("{}", db.commit(message)?);
        }
        Some("help") | Some("-h") | Some("--help") | None => print!("{USAGE}"),
        Some(other) => {
            return Err(Error::InvalidArgument(format!(
                "unknown command '{other}', try 'loom help'"
            )));
        }
    }

    Ok(())
}

fn main() {
    if let Err(e) = run() {
        eprintln!("fatal: {e}");
        std::process::exit(1);
    }
}
