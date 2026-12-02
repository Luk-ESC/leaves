use std::fmt;
use std::fs::Metadata;
use std::io::Read;
use std::path::Component;
use std::path::Path;
use std::path::PathBuf;

use inquire::Select;

use crate::cli::Args;

struct FileToRestore {
    path: PathBuf,
    meta: Metadata,
}

impl FileToRestore {
    fn new(path: PathBuf, meta: Metadata) -> Self {
        Self { path, meta }
    }
}

impl fmt::Display for FileToRestore {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.path.to_string_lossy())
    }
}

pub fn restore(config: &crate::config::Config, args: &Args, automatic: bool, path: &str) {
    let dest = std::path::absolute(path)
        .unwrap()
        .normalize_lexically()
        .unwrap();

    if dest.exists() {
        panic!("Can't restore file, output path already exists!");
    }

    // Make path relative from root
    let suffix: PathBuf = dest
        .components()
        .skip_while(|x| matches!(x, Component::Prefix(_) | Component::RootDir))
        .collect();

    let mut finds = vec![];
    for mut file in crate::roots::get_all(config, args) {
        file.push(&suffix);

        if file.exists() {
            let meta = file.metadata().unwrap();
            finds.push(FileToRestore::new(file, meta));
        }
    }

    finds.sort_unstable_by_key(|x| std::cmp::Reverse(x.meta.created().unwrap()));

    if finds.is_empty() {
        panic!("No file to restore found!");
    }

    let chosen = if automatic || identical_files(&finds) {
        finds.swap_remove(0)
    } else {
        println!("{} finds: ", finds.len());

        Select::new("Select file to restore: ", finds)
            .prompt()
            .unwrap()
    };

    copy_recursively(&chosen.path, &dest).unwrap();

    println!("{}", chosen.path.to_string_lossy().into_owned());
}

const MAX_CONTENT_CHECK_SIZE: u64 = 512 * 1024 * 1024;

fn identical_files(files: &[FileToRestore]) -> bool {
    let Some(first) = files.first() else {
        return false;
    };

    if files.len() == 1 {
        return true;
    }

    let size = first.meta.len();
    if size > MAX_CONTENT_CHECK_SIZE
        || files
            .iter()
            .any(|file| !file.meta.is_file() || file.meta.len() != size)
    {
        return false;
    }

    files[1..]
        .iter()
        .all(|file| same_content(&first.path, &file.path).unwrap_or(false))
}

fn same_content(first: &Path, second: &Path) -> std::io::Result<bool> {
    let mut first = std::fs::File::open(first)?;
    let mut second = std::fs::File::open(second)?;
    let mut first_buf = [0; 64 * 1024];
    let mut second_buf = [0; 64 * 1024];

    loop {
        let count = first.read(&mut first_buf)?;
        if count == 0 {
            return Ok(second.read(&mut second_buf)? == 0);
        }
        second.read_exact(&mut second_buf[..count])?;
        if first_buf[..count] != second_buf[..count] {
            return Ok(false);
        }
    }
}

fn copy_recursively(src: &Path, dest: &Path) -> std::io::Result<()> {
    let mut cmd = std::process::Command::new("cp")
        .arg("-r")
        .arg(src)
        .arg(dest)
        .spawn()?;

    let status = cmd.wait()?;
    if !status.success() {
        panic!("Failed to run cp, exit code: {:?}", status.code());
    }

    Ok(())
}
