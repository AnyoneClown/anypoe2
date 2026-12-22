//! Rust для windows-gnu викликає `dlltool`, а той потребує асемблера `as`,
//! якого немає в комплекті Rust. Ця програма приймає ті самі аргументи
//! (`-d файл.def -D ім'я.dll -l вихід.lib`), але створює бібліотеку імпорту сама.

use implib::{Flavor, ImportLibrary, MachineType};
use std::{env, error::Error, fs, io::Cursor};

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = env::args().collect();
    let value = |flag: &str| {
        let i = args.iter().position(|a| a == flag).ok_or(format!("немає аргументу {flag}"))?;
        args.get(i + 1).ok_or(format!("немає значення для {flag}"))
    };
    let machine = match value("-m")?.as_str() {
        "i386:x86-64" => MachineType::AMD64,
        other => return Err(format!("непідтримувана архітектура {other}").into()),
    };
    // rustc передає ім'я DLL окремо, а не всередині .def.
    let definition = format!("LIBRARY \"{}\"\n{}", value("-D")?, fs::read_to_string(value("-d")?)?);
    let library = ImportLibrary::new(&definition, machine, Flavor::Gnu)?;
    let mut output = Cursor::new(Vec::new());
    library.write_to(&mut output)?;
    fs::write(value("-l")?, output.into_inner())?;
    Ok(())
}
