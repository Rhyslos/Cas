//! Reading Luau's call stack while the program is paused: which pieces of the program are
//! running, on which lines, and the values of their variables. Luau's own debug library
//! can't read a function's variables, so this uses Luau's C interface (through mlua), which
//! can, for a program compiled with names kept (debug level 2).

use std::ffi::CStr;

use mlua::{ffi, Lua, MultiValue, Value};

use crate::luau::notes::PIECES;

/// One level of Luau's stack that's part of the program.
#[derive(Clone, Debug)]
pub struct Level {
    /// Its level, counted from the debugger's own code; only good while paused in the same
    /// place.
    pub level: i32,
    /// How deep it is from the bottom of its coroutine's stack.
    pub depth: i32,
    pub file: usize,
    pub line: usize,
    /// Its `_cas`, when it's the start of a piece of Cas code: which piece and which call.
    pub cas: Option<u64>,
}

impl Level {
    /// The piece of code, by its number in the notes.
    pub fn piece(&self) -> Option<usize> {
        self.cas.map(|v| (v % PIECES) as usize)
    }
}

/// The file number of a piece of the program from Luau's name for it (`=program`, or
/// `=program2` for file 2), or `None` for the runtime's own code.
pub fn file_of(source: &str) -> Option<usize> {
    let rest = source.strip_prefix("=program")?;
    if rest.is_empty() {
        return Some(0);
    }
    rest.parse().ok()
}

/// Every level of the stack that's part of the program, the one running now first.
pub fn levels(lua: &Lua) -> Vec<Level> {
    let mut found = Vec::new();
    // SAFETY: only reads the stack of the coroutine running now, with levels Luau gives.
    let _ = unsafe {
        lua.exec_raw::<()>((), |state| {
            let depth = ffi::lua_stackdepth(state);
            let mut level = 0;
            loop {
                let mut ar: ffi::lua_Debug = std::mem::zeroed();
                if ffi::lua_getinfo(state, level, c"sl".as_ptr(), &mut ar) == 0 {
                    break;
                }
                let source = if ar.source.is_null() {
                    String::new()
                } else {
                    CStr::from_ptr(ar.source).to_string_lossy().into_owned()
                };
                if let Some(file) = file_of(&source) {
                    let mut cas = None;
                    let mut n = 1;
                    loop {
                        let name = ffi::lua_getlocal(state, level, n);
                        if name.is_null() {
                            break;
                        }
                        if CStr::from_ptr(name).to_bytes() == b"_cas" {
                            let number = ffi::lua_tonumber(state, -1);
                            if number > 0.0 {
                                cas = Some(number as u64);
                            }
                        }
                        ffi::lua_pop(state, 1);
                        n += 1;
                    }
                    found.push(Level {
                        level,
                        depth: depth - level,
                        file,
                        line: ar.currentline.max(0) as usize,
                        cas,
                    });
                }
                level += 1;
            }
        })
    };
    found
}

/// How deep the piece of the program running now is in its coroutine's stack: what stepping
/// compares.
pub fn depth_here(lua: &Lua) -> i32 {
    let mut found = 0;
    // SAFETY: as in `levels`.
    let _ = unsafe {
        lua.exec_raw::<()>((), |state| {
            let depth = ffi::lua_stackdepth(state);
            let mut level = 0;
            loop {
                let mut ar: ffi::lua_Debug = std::mem::zeroed();
                if ffi::lua_getinfo(state, level, c"s".as_ptr(), &mut ar) == 0 {
                    break;
                }
                if !ar.source.is_null()
                    && file_of(&CStr::from_ptr(ar.source).to_string_lossy()).is_some()
                {
                    found = depth - level;
                    break;
                }
                level += 1;
            }
        })
    };
    found
}

/// The variables of a level of the stack, by their Luau names, in the order they were made;
/// with `outside`, also those its function sees from outside it (upvalues).
pub fn variables(lua: &Lua, level: i32, outside: bool) -> Vec<(String, Value)> {
    let mut names: Vec<String> = Vec::new();
    // SAFETY: as in `levels`; each value read is left on the stack, and handed back by
    // `exec_raw` in order.
    let values = unsafe {
        lua.exec_raw::<MultiValue>((), |state| {
            let mut n = 1;
            loop {
                if ffi::lua_checkstack(state, 2) == 0 {
                    break;
                }
                let name = ffi::lua_getlocal(state, level, n);
                if name.is_null() {
                    break;
                }
                names.push(CStr::from_ptr(name).to_string_lossy().into_owned());
                n += 1;
            }
            if !outside {
                return;
            }
            let mut ar: ffi::lua_Debug = std::mem::zeroed();
            if ffi::lua_getinfo(state, level, c"f".as_ptr(), &mut ar) == 0 {
                return;
            }
            let function = ffi::lua_gettop(state);
            let mut n = 1;
            loop {
                if ffi::lua_checkstack(state, 2) == 0 {
                    break;
                }
                let name = ffi::lua_getupvalue(state, function, n);
                if name.is_null() {
                    break;
                }
                names.push(CStr::from_ptr(name).to_string_lossy().into_owned());
                n += 1;
            }
            ffi::lua_remove(state, function);
        })
    };
    match values {
        Ok(values) => names.into_iter().zip(values).collect(),
        Err(_) => Vec::new(),
    }
}

/// The coroutine running now, or `None` outside any (the frame loop's own code, an `update`).
pub fn coroutine(lua: &Lua) -> Option<mlua::Thread> {
    let mut main = true;
    // SAFETY: pushes the running thread to ask whether it's the main one, then takes it off.
    let _ = unsafe {
        lua.exec_raw::<()>((), |state| {
            main = ffi::lua_pushthread(state) == 1;
            ffi::lua_pop(state, 1);
        })
    };
    if main {
        None
    } else {
        Some(lua.current_thread())
    }
}
