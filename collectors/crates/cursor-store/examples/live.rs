//! Live check of `FlussStore` against a real Fluss (run it in the cluster):
//!
//! `FLUSS_BOOTSTRAP=... FLUSS_DB=scratch live save <source> <value>`  then, in a NEW process,
//! `FLUSS_BOOTSTRAP=... FLUSS_DB=scratch live load <source>`
//!
//! `load` prints the value and the saved time, or `none`.

use cursor_store::{Cursor, CursorStore, FlussStore};
use event_model::Timestamp;

#[tokio::main]
async fn main() {
    let bootstrap = std::env::var("FLUSS_BOOTSTRAP").expect("FLUSS_BOOTSTRAP");
    let database = std::env::var("FLUSS_DB").unwrap_or_else(|_| "scratch".into());
    let args: Vec<String> = std::env::args().skip(1).collect();
    let store = FlussStore::new(bootstrap, database);
    match args
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .as_slice()
    {
        ["save", source, value] => {
            let cursor = Cursor {
                value: value.parse().expect("a number"),
                updated_at: Timestamp::now(),
            };
            store.save(source, cursor).await.expect("saved");
            println!("saved {source} = {value}");
        }
        ["load", source] => match store.load(source).await.expect("loaded") {
            Some(c) => println!(
                "{source} = {} (saved at {} ms)",
                c.value,
                c.updated_at.as_millis()
            ),
            None => println!("{source} = none"),
        },
        _ => eprintln!("usage: live save <source> <value> | live load <source>"),
    }
}
