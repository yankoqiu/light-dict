use std::{env, fs, path::PathBuf};
fn main() -> Result<(), &'static str> {
    let mut args = env::args_os().skip(1);
    let file = fs::File::open(args.next().ok_or("import <ecdict.csv> [dict.sqlite]")?)
        .map_err(|_| "无法打开 CSV")?;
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
        _ => return Err("import <ecdict.csv> [dict.sqlite [en_UK.txt en_US.txt]]"),
    };
    light_dict::dictionary::import_with_ipa(file, &path, ipa)?;
    println!("已导入 {}", path.display());
    Ok(())
}
