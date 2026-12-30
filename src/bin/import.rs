use light_dict::catalog::{IMPORTS, Library};
use std::{env, fs, path::PathBuf};
const USAGE: &str = "import <ecdict.csv> [dict.sqlite [en_UK.txt en_US.txt]] 或 import --source <cambridge|oxford|merriam-webster> <file.csv>";
fn main() -> Result<(), &'static str> {
    let mut args = env::args_os().skip(1);
    let first = args.next().ok_or(USAGE)?;
    if first == "--source" {
        let source = args.next().ok_or(USAGE)?;
        let book = IMPORTS
            .into_iter()
            .find(|b| source == b.id())
            .ok_or(USAGE)?;
        let csv = args.next().ok_or(USAGE)?;
        if args.next().is_some() {
            return Err(USAGE);
        }
        let file = fs::File::open(csv).map_err(|_| "无法打开 CSV")?;
        let mut library = Library::open(light_dict::data_dir()?.join("dictionaries"), None)?;
        library.import_csv(book, file)?;
        println!(
            "已导入 {}，共 {} 个词条",
            book.name(),
            library.database(book)?.count()?
        );
        return Ok(());
    }
    let file = fs::File::open(first).map_err(|_| "无法打开 CSV")?;
    let path = match args.next() {
        Some(p) => PathBuf::from(p),
        None => light_dict::data_dir()?.join("dict.sqlite"),
    };
    let ipa = match (args.next(), args.next()) {
        (None, None) => None,
        (Some(uk), Some(us)) => Some([
            fs::File::open(uk).map_err(|_| "无法打开英式 IPA")?,
            fs::File::open(us).map_err(|_| "无法打开美式 IPA")?,
        ]),
        _ => return Err(USAGE),
    };
    light_dict::dictionary::import_with_ipa(file, &path, ipa)?;
    println!("已导入 {}", path.display());
    Ok(())
}
