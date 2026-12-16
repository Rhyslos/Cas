//! Gets Cas's runtime ready before Cas is built.
//!
//! The runtime is kept in fourteen files in `src/luau`; they're joined into one here, in the
//! order below, as `runtime.luau` (which `cas::luau::RUNTIME` is). With the `run` feature, the
//! joined runtime is also turned into Luau's bytecode here, once, at optimisation level 2
//! (0.32, decision 199): starting a program then loads it ready-made rather than reading 8,500
//! lines of Luau every time.

use std::path::Path;

/// The runtime's files, in the order they're joined.
const FILES: &[&str] = &[
    "runtime", "letters", "arrays", "maths", "data", "kinds", "work", "events", "react", "time",
    "problems", "saves", "json", "host",
];

fn main() {
    println!("cargo:rerun-if-changed=src/luau");
    println!("cargo:rerun-if-changed=build.rs");
    let mut runtime = String::new();
    for (i, file) in FILES.iter().enumerate() {
        let path = format!("src/luau/{file}.luau");
        println!("cargo:rerun-if-changed={path}");
        if i > 0 {
            runtime.push('\n');
        }
        let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
        runtime.push_str(&text);
    }
    // The helpers, then what only Cas's own extras (the debugger's and reloading's sides) use:
    // an engine takes the first and needn't know of the second.
    runtime.push_str(
        "\nINSIDE.W, INSIDE.NONE, INSIDE.HOLE, INSIDE.show = W, NONE, HOLE, show\nreturn V, INSIDE\n",
    );
    let out = std::env::var("OUT_DIR").expect("cargo gives a build script OUT_DIR");
    let out = Path::new(&out);
    write_if_changed(&out.join("runtime.luau"), runtime.as_bytes());
    #[cfg(feature = "run")]
    write_if_changed(&out.join("runtime.luauc"), &bytecode(&runtime));
}

/// The runtime as Luau's bytecode: optimised at level 2, with the lines kept, so a problem
/// inside it names the same line as before.
#[cfg(feature = "run")]
fn bytecode(runtime: &str) -> Vec<u8> {
    use mlua::chunk::Compiler;
    Compiler::new()
        .set_optimization_level(2)
        .set_debug_level(1)
        .compile(runtime)
        .unwrap_or_else(|e| panic!("Cas's runtime isn't Luau that Luau can read: {e}"))
}

fn write_if_changed(path: &Path, bytes: &[u8]) {
    if std::fs::read(path).ok().as_deref() != Some(bytes) {
        std::fs::write(path, bytes).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    }
}
