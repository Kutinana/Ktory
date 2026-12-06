#![cfg(any(target_arch = "wasm32", test))]
use ktory_core::{json::Json, lint as analyze, Diagnostic, TagDeclarations};

#[cfg(target_arch = "wasm32")]
mod session;

fn diagnostics(items: &[Diagnostic]) -> Json {
    Json::Array(items.iter().map(Diagnostic::dump).collect())
}

fn plain(script: &str) -> Json {
    diagnostics(&analyze(script, None))
}

fn with_declarations(script: &str, json: &str) -> Json {
    let parsed = TagDeclarations::parse(json);
    Json::object([
        (
            "scriptDiagnostics",
            diagnostics(&analyze(script, parsed.declarations.as_ref())),
        ),
        ("declarationErrors", diagnostics(&parsed.errors)),
    ])
}

fn with_project_declarations(script: &str, json: &str) -> Json {
    let mut files = Vec::<(String, String)>::new();
    let invalid = |message: &str| Json::object([("error", message.into())]);
    let Ok(input) = Json::parse(json) else {
        return invalid("Invalid project declaration JSON.");
    };
    let entries = match input {
        Json::Null => Vec::new(),
        Json::Object(entries) => entries,
        _ => return invalid("Expected an object of declaration paths and JSON strings."),
    };
    for (path, value) in entries {
        let source = match value {
            Json::String(source) => source,
            // The C# dictionary deserializer allows null values; declaration
            // parsing treats a null source as an empty JSON string.
            Json::Null => String::new(),
            _ => return invalid("Expected a declaration JSON string or null."),
        };
        if let Some((_, previous)) = files.iter_mut().find(|(key, _)| key == &path) {
            *previous = source;
        } else {
            files.push((path, source));
        }
    }
    let merged = TagDeclarations::merge(&files);
    Json::object([
        (
            "scriptDiagnostics",
            diagnostics(&analyze(script, merged.declarations.as_ref())),
        ),
        (
            "declarationDiagnostics",
            Json::Array(
                merged
                    .diagnostics
                    .iter()
                    .map(|d| {
                        Json::object([
                            ("path", d.path.clone().into()),
                            ("diagnostic", d.diagnostic.dump()),
                        ])
                    })
                    .collect(),
            ),
        ),
    ])
}

// ABI: the host writes UTF-8 to alloc(len), invokes an export, reads the
// result from the returned i64 (low 32 bits = pointer, high 32 bits = length),
// then deallocates both input and output. Keep buffers owned here so untrusted
// pointer/length pairs never become unchecked Rust slices.
#[cfg(target_arch = "wasm32")]
mod abi {
    use super::*;
    use std::cell::RefCell;
    use std::collections::BTreeMap;

    #[derive(Default)]
    struct Sessions {
        last_handle: u32,
        entries: BTreeMap<u32, session::Session>,
    }

    thread_local! {
        static BUFFERS: RefCell<Vec<Vec<u8>>> = const { RefCell::new(Vec::new()) };
        static SESSIONS: RefCell<Sessions> = RefCell::default();
    }

    fn retain(mut buffer: Vec<u8>) -> u32 {
        if buffer.is_empty() {
            buffer.reserve_exact(1);
        }
        let ptr = buffer.as_mut_ptr() as u32;
        BUFFERS.with(|buffers| buffers.borrow_mut().push(buffer));
        ptr
    }

    #[no_mangle]
    pub extern "C" fn alloc(len: u32) -> u32 {
        retain(vec![0; len as usize])
    }

    #[no_mangle]
    pub extern "C" fn dealloc(ptr: u32, len: u32) {
        BUFFERS.with(|buffers| {
            let mut buffers = buffers.borrow_mut();
            if let Some(index) = buffers
                .iter()
                .position(|b| b.as_ptr() as u32 == ptr && b.len() == len as usize)
            {
                buffers.swap_remove(index);
            }
        });
    }

    fn read(ptr: u32, len: u32) -> String {
        BUFFERS.with(|buffers| {
            let buffers = buffers.borrow();
            buffers
                .iter()
                .find(|b| b.as_ptr() as u32 == ptr && b.len() == len as usize)
                .and_then(|b| std::str::from_utf8(b).ok())
                .unwrap_or("")
                .to_owned()
        })
    }

    fn reply(json: Json) -> u64 {
        let bytes = json.stringify().into_bytes();
        let len = bytes.len() as u64;
        u64::from(retain(bytes)) | (len << 32)
    }

    #[no_mangle]
    pub extern "C" fn session_create() -> u32 {
        SESSIONS.with(|sessions| {
            let mut sessions = sessions.borrow_mut();
            let Some(handle) = sessions.last_handle.checked_add(1) else {
                return 0;
            };
            sessions.last_handle = handle;
            sessions.entries.insert(handle, session::Session::default());
            handle
        })
    }

    #[no_mangle]
    pub extern "C" fn session_dispose(handle: u32) {
        SESSIONS.with(|sessions| sessions.borrow_mut().entries.remove(&handle));
    }

    // Session commands carry a method name and positional arguments in JSON.
    // A caller owns the handle until it explicitly disposes it.
    #[no_mangle]
    pub extern "C" fn session_invoke(handle: u32, ptr: u32, len: u32) -> u64 {
        let request = read(ptr, len);
        let result = SESSIONS.with(|sessions| {
            sessions
                .borrow_mut()
                .entries
                .get_mut(&handle)
                .ok_or_else(|| "Invalid session handle.".to_owned())?
                .invoke(handle, &request)
        });
        reply(result.unwrap_or_else(|error| Json::object([("error", error.into())])))
    }

    #[no_mangle]
    pub extern "C" fn lint(ptr: u32, len: u32) -> u64 {
        reply(plain(&read(ptr, len)))
    }

    #[no_mangle]
    pub extern "C" fn lint_with_declarations(
        ptr: u32,
        len: u32,
        decl_ptr: u32,
        decl_len: u32,
    ) -> u64 {
        reply(with_declarations(
            &read(ptr, len),
            &read(decl_ptr, decl_len),
        ))
    }

    #[no_mangle]
    pub extern "C" fn lint_with_project_declarations(
        ptr: u32,
        len: u32,
        decl_ptr: u32,
        decl_len: u32,
    ) -> u64 {
        reply(with_project_declarations(
            &read(ptr, len),
            &read(decl_ptr, decl_len),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bridge_shapes() {
        assert_eq!(plain("").stringify(), "[]");
        assert!(with_declarations("", r#"{"tags":{}}"#)
            .get("declarationErrors")
            .is_some());
        assert!(with_project_declarations("", "{}")
            .get("declarationDiagnostics")
            .is_some());
    }
}
