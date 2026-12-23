//! Rust for windows-gnu calls `dlltool`, which in turn needs the assembler `as`, and that one does
//! not come with Rust. This program takes the same arguments
//! (`-m i386:x86-64 -d file.def -D name.dll -l output.lib`) but writes the import library by itself.

use implib::{Flavor, ImportLibrary, MachineType};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::{env, error::Error, fs, io::Cursor};

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = env::args().collect();
    let value = |flag: &str| {
        let i = args.iter().position(|a| a == flag).ok_or(format!("the argument {flag} is missing"))?;
        args.get(i + 1).ok_or(format!("{flag} has no value"))
    };
    let machine = match value("-m")?.as_str() {
        "i386:x86-64" => MachineType::AMD64,
        other => return Err(format!("unsupported architecture {other}").into()),
    };
    // rustc passes the name of the DLL separately, not inside the .def file.
    let definition = format!("LIBRARY \"{}\"\n{}", value("-D")?, fs::read_to_string(value("-d")?)?);
    let path = value("-l")?;
    // Several crates use the same DLL. If the names inside their libraries were the same, the linker would mix the
    // libraries up and sometimes lose functions, and such a program ends before it begins.
    let mut id = DefaultHasher::new();
    path.hash(&mut id);
    let library = ImportLibrary::new(&definition, machine, Flavor::Gnu)?.with_gnu_import_id(id.finish().into());
    let mut output = Cursor::new(Vec::new());
    library.write_to(&mut output)?;
    fs::write(path, output.into_inner())?;
    Ok(())
}
