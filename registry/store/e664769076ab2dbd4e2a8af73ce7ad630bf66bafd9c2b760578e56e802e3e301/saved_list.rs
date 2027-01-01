//! One item per line, with newlines and backslashes escaped.
use std::path::{Path, PathBuf};
use std::{env, fs, io};

fn config_dir() -> Option<PathBuf> {
    let var = |name: &str| env::var_os(name).map(PathBuf::from).filter(|p| p.is_absolute());
    var("XDG_CONFIG_HOME").or_else(|| var("APPDATA")).or_else(|| var("HOME").map(|home| home.join(".config")))
}

/// A name that stays inside its folder.
fn plain(name: &str) -> String {
    name.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).collect()
}

fn file(root: &Path, app: &str, list: &str) -> PathBuf {
    root.join(plain(app)).join(format!("{}.list", plain(list)))
}

fn encode(items: &[String]) -> String {
    items.iter().map(|item| item.replace('\\', "\\\\").replace('\n', "\\n").replace('\r', "\\r") + "\n").collect()
}

fn decode(text: &str) -> Vec<String> {
    text.lines()
        .map(|line| {
            let mut out = String::new();
            let mut chars = line.chars();
            while let Some(c) = chars.next() {
                out.push(match (c, if c == '\\' { chars.next() } else { None }) {
                    ('\\', Some('n')) => '\n',
                    ('\\', Some('r')) => '\r',
                    (_, Some(escaped)) => escaped,
                    (c, None) => c,
                });
            }
            out
        })
        .collect()
}

/// What was saved, or nothing if there is none or it cannot be read.
pub fn load(app: &str, list: &str) -> Vec<String> {
    let text = config_dir().and_then(|root| fs::read_to_string(file(&root, app, list)).ok());
    decode(&text.unwrap_or_default())
}

pub fn save(app: &str, list: &str, items: &[String]) -> io::Result<()> {
    let root = config_dir().ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no config folder"))?;
    write(&file(&root, app, list), items)
}

/// Writes beside the file and renames, so a crash cannot leave half a list.
fn write(to: &Path, items: &[String]) -> io::Result<()> {
    if let Some(folder) = to.parent() {
        fs::create_dir_all(folder)?;
    }
    let next = to.with_extension("tmp");
    fs::write(&next, encode(items))?;
    fs::rename(next, to)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn awkward_items_round_trip() {
        let items: Vec<String> = ["a b", "two\nlines", "C:\\x\\n", "", "end\r"].map(String::from).into();
        assert_eq!(decode(&encode(&items)), items);
    }

    #[test]
    fn names_cannot_leave_the_folder() {
        assert_eq!(file(Path::new("/c"), "../x", "a/b"), Path::new("/c/___x/a_b.list"));
    }

    #[test]
    fn writes_and_reads_a_file() {
        let root = env::temp_dir().join(format!("saved-list-{}", std::process::id()));
        let to = file(&root, "app", "l");
        write(&to, &["one".into()]).unwrap();
        assert_eq!(decode(&fs::read_to_string(&to).unwrap()), ["one"]);
        fs::remove_dir_all(root).unwrap();
    }
}
