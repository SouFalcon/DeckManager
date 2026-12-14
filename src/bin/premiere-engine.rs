use std::{
    fs,
    path::{Path, PathBuf},
};
type R<T> = Result<T, Box<dyn std::error::Error>>;
#[path = "../premiere.rs"]
mod premiere;
fn guard() -> R<()> {
    Ok(())
}
struct Stage(PathBuf);
impl Drop for Stage {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn stage(dest: &Path) -> R<Stage> {
    let path = dest.join(format!(
        ".deckmanager-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_nanos()
    ));
    fs::create_dir(&path)?;
    Ok(Stage(path))
}

fn main() {
    let args = std::env::args_os().collect::<Vec<_>>();
    if args.len() != 3 {
        std::process::exit(2)
    }
    match premiere::downgrade(Path::new(&args[1]), Path::new(&args[2])) {
        Ok(message) => println!("{message}"),
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(1)
        }
    }
}
