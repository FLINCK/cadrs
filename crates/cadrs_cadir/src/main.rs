//! `cadrs-cadir <file>…`: imports each file's design history through cadmpeg and prints what
//! became of each feature, and whether the history builds the saved body. `--cadir <dir>` also
//! writes each file's CADIR document there, as `<stem>.cadir.json`.

fn main() {
    let mut files = 0;
    let mut builds = 0;
    let (mut built, mut total) = (0, 0);
    let mut args = std::env::args().skip(1);
    let mut dump = None;
    while let Some(path) = args.next() {
        if path == "--cadir" {
            dump = args.next();
            continue;
        }
        files += 1;
        let bytes = match std::fs::read(&path) {
            Ok(b) => b,
            Err(e) => {
                println!("{path}: {e}");
                continue;
            }
        };
        if let Some(dir) = &dump {
            let out = format!("{dir}/{}.cadir.json", cadrs_cadir::stem_of(&path));
            match cadrs_cadir::cadir(&path, &bytes) {
                Ok(json) => {
                    if let Err(e) = std::fs::write(&out, json) {
                        println!("{out}: {e}");
                    }
                }
                Err(e) => println!("{path}: {e}"),
            }
        }
        match cadrs_cadir::import(&path, &bytes) {
            Ok(i) => {
                print!("{}", i.report.text());
                built += i
                    .report
                    .count(|o| !matches!(o, cadrs_cadir::Outcome::Skipped(_)));
                total += i.report.rows.len();
                if i.report.matches() {
                    builds += 1;
                }
            }
            Err(e) => println!("{path}: {e}"),
        }
    }
    println!(
        "{builds} of {files} files: the history builds the part; {built} of {total} features built"
    );
}
