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

// ABI: the host writes UTF-8 to alloc(len), invokes an export, reads the
// result from the returned i64 (low 32 bits = pointer, high 32 bits = length),
// then deallocates both input and output. Keep buffers owned here so untrusted
// pointer/length pairs never become unchecked Rust slices.
#[cfg(target_arch = "wasm32")]
mod abi {
    use super::*;
    use std::cell::RefCell;
    use std::collections::HashMap;

    struct Sessions<T> {
        last_handle: u32,
        entries: HashMap<u32, T>,
    }

    impl<T> Default for Sessions<T> {
        fn default() -> Self {
            Self {
                last_handle: 0,
                entries: HashMap::new(),
            }
        }
    }

    impl<T: Default> Sessions<T> {
        fn create(&mut self) -> u32 {
            let Some(handle) = self.last_handle.checked_add(1) else {
                return 0;
            };
            self.last_handle = handle;
            self.entries.insert(handle, T::default());
            handle
        }
    }

    thread_local! {
        static BUFFERS: RefCell<Vec<Vec<u8>>> = const { RefCell::new(Vec::new()) };
        static SESSIONS: RefCell<Sessions<session::Session>> = RefCell::default();
        #[cfg(feature = "incremental-lint")]
        static LINT_SESSIONS: RefCell<Sessions<ktory_core::IncrementalLint>> = RefCell::default();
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

    fn find_text(buffers: &[Vec<u8>], ptr: u32, len: u32) -> &str {
        buffers
            .iter()
            .find(|b| b.as_ptr() as u32 == ptr && b.len() == len as usize)
            .and_then(|b| std::str::from_utf8(b).ok())
            .unwrap_or("")
    }

    fn with_text<T>(ptr: u32, len: u32, f: impl FnOnce(&str) -> T) -> T {
        BUFFERS.with(|buffers| {
            let buffers = buffers.borrow();
            f(find_text(&buffers, ptr, len))
        })
    }

    fn with_two_texts<T>(
        first_ptr: u32,
        first_len: u32,
        second_ptr: u32,
        second_len: u32,
        f: impl FnOnce(&str, &str) -> T,
    ) -> T {
        BUFFERS.with(|buffers| {
            let buffers = buffers.borrow();
            f(
                find_text(&buffers, first_ptr, first_len),
                find_text(&buffers, second_ptr, second_len),
            )
        })
    }

    #[cfg(feature = "incremental-lint")]
    fn read(ptr: u32, len: u32) -> String {
        with_text(ptr, len, str::to_owned)
    }

    fn reply(json: Json) -> u64 {
        let bytes = json.stringify().into_bytes();
        let len = bytes.len() as u64;
        u64::from(retain(bytes)) | (len << 32)
    }

    #[no_mangle]
    pub extern "C" fn session_create() -> u32 {
        SESSIONS.with(|sessions| sessions.borrow_mut().create())
    }

    #[no_mangle]
    pub extern "C" fn session_dispose(handle: u32) {
        SESSIONS.with(|sessions| sessions.borrow_mut().entries.remove(&handle));
    }

    #[no_mangle]
    pub extern "C" fn session_has_snapshots() -> u32 {
        u32::from(cfg!(feature = "snapshots"))
    }

    // Session commands carry a method name and positional arguments in JSON.
    // A caller owns the handle until it explicitly disposes it.
    #[no_mangle]
    pub extern "C" fn session_invoke(handle: u32, ptr: u32, len: u32) -> u64 {
        session_call(handle, |s| {
            with_text(ptr, len, |request| s.invoke(handle, request))
        })
    }

    #[no_mangle]
    pub extern "C" fn session_start_source(
        handle: u32,
        ptr: u32,
        len: u32,
        options: u32,
        options_len: u32,
    ) -> u64 {
        session_call(handle, |s| {
            with_two_texts(ptr, len, options, options_len, |source, options| {
                s.start_source(handle, source, options)
            })
        })
    }

    #[cfg(feature = "multi-file-projects")]
    #[no_mangle]
    pub extern "C" fn session_start_project(handle: u32, ptr: u32, len: u32) -> u64 {
        session_call(handle, |s| {
            with_text(ptr, len, |request| s.start_project(handle, request))
        })
    }

    #[cfg(feature = "multi-file-projects")]
    #[no_mangle]
    pub extern "C" fn inspect_project(ptr: u32, len: u32, path: u32, path_len: u32) -> u64 {
        let result = with_two_texts(ptr, len, path, path_len, |files_json, path| {
            Json::parse(files_json)
                .map_err(|error| error.to_string())
                .and_then(|files| ktory_core::ProjectBundle::from_json(&files))
                .map(|bundle| bundle.inspect(path))
        });
        reply(result.unwrap_or_else(|error| Json::object([("error", error.into())])))
    }

    fn session_call(
        handle: u32,
        f: impl FnOnce(&mut session::Session) -> Result<Json, String>,
    ) -> u64 {
        let result = SESSIONS.with(|sessions| {
            let mut sessions = sessions.borrow_mut();
            f(sessions
                .entries
                .get_mut(&handle)
                .ok_or_else(|| "Invalid session handle.".to_owned())?)
        });
        reply(result.unwrap_or_else(|error| Json::object([("error", error.into())])))
    }

    #[cfg(feature = "incremental-lint")]
    #[no_mangle]
    pub extern "C" fn session_refresh_source(handle: u32, cursor: u32, ptr: u32, len: u32) -> u64 {
        session_call(handle, |s| {
            with_text(ptr, len, |source| s.refresh_source(source, cursor))
        })
    }

    #[no_mangle]
    pub extern "C" fn lint(ptr: u32, len: u32) -> u64 {
        let result = with_text(ptr, len, plain);
        reply(result)
    }

    #[no_mangle]
    pub extern "C" fn lint_with_declarations(
        ptr: u32,
        len: u32,
        decl_ptr: u32,
        decl_len: u32,
    ) -> u64 {
        let result = with_two_texts(ptr, len, decl_ptr, decl_len, with_declarations);
        reply(result)
    }

    #[cfg(feature = "project-lint")]
    #[no_mangle]
    pub extern "C" fn lint_with_project_declarations(
        ptr: u32,
        len: u32,
        decl_ptr: u32,
        decl_len: u32,
    ) -> u64 {
        let result = with_two_texts(ptr, len, decl_ptr, decl_len, ktory_bridge::lint_project);
        reply(result)
    }

    #[cfg(feature = "project-lint")]
    #[no_mangle]
    pub extern "C" fn inspect_declarations(decl_ptr: u32, decl_len: u32) -> u64 {
        let result = with_text(decl_ptr, decl_len, ktory_bridge::inspect_declarations);
        reply(result)
    }

    #[cfg(feature = "incremental-lint")]
    #[no_mangle]
    pub extern "C" fn lint_session_create() -> u32 {
        LINT_SESSIONS.with(|sessions| sessions.borrow_mut().create())
    }

    #[cfg(feature = "incremental-lint")]
    #[no_mangle]
    pub extern "C" fn lint_session_dispose(handle: u32) {
        LINT_SESSIONS.with(|sessions| sessions.borrow_mut().entries.remove(&handle));
    }

    #[cfg(feature = "incremental-lint")]
    fn lint_update(update: ktory_core::LintUpdate<'_>) -> Json {
        Json::object([
            ("diagnostics", diagnostics(update.diagnostics)),
            ("incremental", update.incremental.into()),
        ])
    }

    #[cfg(feature = "incremental-lint")]
    fn lint_session_call(
        handle: u32,
        call: impl FnOnce(&mut ktory_core::IncrementalLint) -> Result<Json, &'static str>,
    ) -> u64 {
        let result = LINT_SESSIONS.with(|sessions| {
            let mut sessions = sessions.borrow_mut();
            call(
                sessions
                    .entries
                    .get_mut(&handle)
                    .ok_or("Invalid lint session handle.")?,
            )
        });
        reply(result.unwrap_or_else(|message| Json::object([("error", message.into())])))
    }

    #[cfg(feature = "incremental-lint")]
    #[no_mangle]
    pub extern "C" fn lint_session_reset(
        handle: u32,
        ptr: u32,
        len: u32,
        decl_ptr: u32,
        decl_len: u32,
    ) -> u64 {
        let source = read(ptr, len);
        let declarations = with_text(decl_ptr, decl_len, ktory_bridge::merge_project_declarations);
        lint_session_call(handle, |session| {
            Ok(lint_update(
                session.reset(source, declarations?.declarations),
            ))
        })
    }

    #[cfg(feature = "incremental-lint")]
    #[no_mangle]
    pub extern "C" fn lint_session_edit_line(handle: u32, line: u32, ptr: u32, len: u32) -> u64 {
        let source = read(ptr, len);
        lint_session_call(handle, |session| {
            session
                .edit_line(line as usize, source)
                .map(lint_update)
                .ok_or("Expected an existing line and replacement without a newline.")
        })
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
        #[cfg(feature = "project-lint")]
        assert!(ktory_bridge::lint_project("", "{}")
            .get("declarationDiagnostics")
            .is_some());
    }
}
