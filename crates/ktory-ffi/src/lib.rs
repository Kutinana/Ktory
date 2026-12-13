//! UTF-8 C ABI for Unity. Each returned non-null buffer belongs to the caller until freed.
#![deny(unsafe_op_in_unsafe_fn)]

mod managed_script;
mod player;
mod projection;
use ktory_core::{json::Json, lint, Diagnostic};
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
};
use std::{panic::catch_unwind, ptr, slice, str};

#[repr(C)]
pub struct KtoryBuffer {
    pub ptr: *mut u8,
    pub len: usize,
    pub code: i32,
}

impl KtoryBuffer {
    fn new(text: String, code: i32) -> Self {
        let bytes = text.into_bytes().into_boxed_slice();
        let len = bytes.len();
        Self {
            ptr: Box::into_raw(bytes).cast(),
            len,
            code,
        }
    }
}

#[no_mangle]
pub extern "C" fn ktory_version() -> KtoryBuffer {
    KtoryBuffer::new(ktory_core::VERSION.to_owned(), 0)
}

/// # Safety
/// For nonzero length, `source` must point to `len` readable bytes in one
/// allocation. The caller retains the input, unmodified, until return.
#[no_mangle]
pub unsafe extern "C" fn ktory_lint(source: *const u8, len: usize) -> KtoryBuffer {
    // SAFETY: this entry forwards its documented input range.
    let script = match unsafe { utf8(source, len) } {
        Ok(s) => s,
        Err(e) => return KtoryBuffer::new(e, 1),
    };
    match catch_unwind(|| {
        Json::Array(lint(script, None).iter().map(Diagnostic::dump).collect()).stringify()
    }) {
        Ok(json) => KtoryBuffer::new(json, 0),
        Err(_) => KtoryBuffer::new("Rust lint panicked".into(), 2),
    }
}

/// # Safety
/// Pass the unmodified result of one call to this library exactly once.
#[no_mangle]
pub unsafe extern "C" fn ktory_buffer_free(buffer: KtoryBuffer) {
    if !buffer.ptr.is_null() {
        let bytes = ptr::slice_from_raw_parts_mut(buffer.ptr, buffer.len);
        // SAFETY: ownership of the original boxed slice is returned by the caller.
        drop(unsafe { Box::from_raw(bytes) });
    }
}

/// Caller guarantees a readable range for the duration of the borrow.
unsafe fn utf8<'a>(source: *const u8, len: usize) -> Result<&'a str, String> {
    if len == 0 {
        return Ok("");
    }
    if source.is_null() || len > isize::MAX as usize {
        return Err("Invalid source buffer".into());
    }
    // SAFETY: the public entry documents the caller's lifetime and range obligation.
    str::from_utf8(unsafe { slice::from_raw_parts(source, len) })
        .map_err(|_| "Source must be UTF-8".into())
}
type Reply = Result<Option<Json>, String>;
fn boundary(f: impl FnOnce() -> Reply) -> KtoryBuffer {
    match catch_unwind(std::panic::AssertUnwindSafe(|| {
        f().map(|j| j.map(|v| v.stringify()))
    })) {
        Ok(Ok(Some(text))) => KtoryBuffer::new(text, 0),
        Ok(Ok(None)) => KtoryBuffer {
            ptr: ptr::null_mut(),
            len: 0,
            code: 0,
        },
        Ok(Err(message)) => KtoryBuffer::new(message, 1),
        Err(_) => KtoryBuffer::new("Rust player panicked".into(), 2),
    }
}
struct Registry {
    last: u32,
    players: BTreeMap<u32, Arc<Mutex<player::Player>>>,
}
static REGISTRY: Mutex<Registry> = Mutex::new(Registry {
    last: 0,
    players: BTreeMap::new(),
});
fn with_player(handle: u32, f: impl FnOnce(&mut player::Player) -> Reply) -> Reply {
    let player = REGISTRY
        .lock()
        .map_err(|_| "Player registry unavailable")?
        .players
        .get(&handle)
        .cloned()
        .ok_or("Invalid player handle")?;
    let mut player = player
        .lock()
        .map_err(|_| "Player unavailable after panicking")?;
    f(&mut player)
}
/// # Safety
/// Both input ranges must remain readable and unmodified for the call.
#[no_mangle]
pub unsafe extern "C" fn ktory_lint_project(
    source: *const u8,
    len: usize,
    files: *const u8,
    files_len: usize,
) -> KtoryBuffer {
    boundary(|| {
        // SAFETY: both ranges are borrowed from the caller.
        let (source, files) = unsafe { (utf8(source, len)?, utf8(files, files_len)?) };
        let result = ktory_bridge::lint_project(source, files);
        if let Some(message) = result.get("error").and_then(Json::as_str) {
            return Err(message.into());
        }
        Ok(Some(result))
    })
}
fn syntax_error(error: ktory_core::SyntaxError) -> String {
    let message = error.params.path.as_ref().map_or_else(
        || error.message.clone(),
        |path| format!("{path}: {}", error.message),
    );
    Json::object([
        ("message", message.into()),
        ("line", error.line.into()),
        ("column", error.column.into()),
    ])
    .stringify()
}
/// # Safety
/// Source must remain readable and unmodified for the call.
#[no_mangle]
pub unsafe extern "C" fn ktory_parse(source: *const u8, len: usize) -> KtoryBuffer {
    boundary(|| {
        // SAFETY: source is borrowed only while parsing the script.
        let source = unsafe { utf8(source, len)? };
        let script = ktory_core::parse(source).map_err(syntax_error)?;
        Ok(Some(managed_script::encode(&script)))
    })
}
/// # Safety
/// Source must remain readable and unmodified for the call.
#[no_mangle]
pub unsafe extern "C" fn ktory_player_create(source: *const u8, len: usize) -> KtoryBuffer {
    boundary(|| {
        // SAFETY: source is borrowed only while parsing the script.
        let source = unsafe { utf8(source, len)? };
        create_player(|handle| player::Player::new(source, handle))
    })
}

/// # Safety
/// The UTF-8 project JSON must remain readable and unmodified for the call.
#[no_mangle]
pub unsafe extern "C" fn ktory_player_create_project(
    request: *const u8,
    len: usize,
) -> KtoryBuffer {
    boundary(|| {
        let request =
            Json::parse(unsafe { utf8(request, len)? }).map_err(|error| error.to_string())?;
        create_player(|handle| player::Player::from_project(&request, handle))
    })
}

/// # Safety
/// The UTF-8 project JSON must remain readable and unmodified for the call.
#[no_mangle]
pub unsafe extern "C" fn ktory_project_inspect(request: *const u8, len: usize) -> KtoryBuffer {
    boundary(|| {
        let request =
            Json::parse(unsafe { utf8(request, len)? }).map_err(|error| error.to_string())?;
        let bundle = ktory_core::ProjectBundle::from_json(
            request.get("files").ok_or("Expected project files.")?,
        )?;
        let path = request
            .get("entryPath")
            .and_then(Json::as_str)
            .ok_or("Expected a source path.")?;
        Ok(Some(
            if request.get("navigation") == Some(&Json::Bool(false)) {
                bundle.inspect_import(path)
            } else {
                bundle.inspect(path)
            },
        ))
    })
}

fn create_player(
    build: impl FnOnce(u32) -> Result<player::Player, String>,
) -> Result<Option<Json>, String> {
    let handle = {
        let mut registry = REGISTRY.lock().map_err(|_| "Player registry unavailable")?;
        registry.last = registry
            .last
            .checked_add(1)
            .ok_or("Player handle limit reached")?;
        registry.last
    };
    let player = build(handle)?;
    REGISTRY
        .lock()
        .map_err(|_| "Player registry unavailable")?
        .players
        .insert(handle, Arc::new(Mutex::new(player)));
    Ok(Some(handle.into()))
}
#[no_mangle]
pub extern "C" fn ktory_player_destroy(handle: u32) -> KtoryBuffer {
    boundary(|| {
        REGISTRY
            .lock()
            .map_err(|_| "Player registry unavailable")?
            .players
            .remove(&handle)
            .ok_or("Invalid player handle")?;
        Ok(None)
    })
}
/// # Safety
/// Request must remain readable and unmodified for the call.
#[no_mangle]
pub unsafe extern "C" fn ktory_player_invoke(
    handle: u32,
    request: *const u8,
    len: usize,
) -> KtoryBuffer {
    boundary(|| {
        // SAFETY: the caller supplies the request range.
        let request = Json::parse(unsafe { utf8(request, len)? }).map_err(|e| e.to_string())?;
        with_player(handle, |p| p.invoke(&request).map(Some))
    })
}
/// # Safety
/// Optional UTF-8 JSON clock samples must remain readable for the call.
/// A zero length supplies no external samples. An idle tick returns {NULL,0,0}.
#[no_mangle]
pub unsafe extern "C" fn ktory_player_tick(
    handle: u32,
    delta: f64,
    sources: *const u8,
    len: usize,
    phase: u32,
) -> KtoryBuffer {
    boundary(|| {
        let phase = match phase {
            0 => player::TickPhase::All,
            1 => player::TickPhase::Displays,
            2 => player::TickPhase::Session,
            _ => return Err("Invalid tick phase".into()),
        };
        if len == 0 {
            return with_player(handle, |p| p.tick(delta, &[], phase));
        }
        // SAFETY: the caller supplies the samples range.
        let samples = player::samples(
            &Json::parse(unsafe { utf8(sources, len)? }).map_err(|e| e.to_string())?,
        )?;
        with_player(handle, |p| p.tick(delta, &samples, phase))
    })
}
#[no_mangle]
pub extern "C" fn ktory_player_debug_state(handle: u32) -> KtoryBuffer {
    boundary(|| with_player(handle, |p| p.debug().map(Some)))
}

#[cfg(test)]
mod tests {
    mod player_tests;
    use super::*;

    fn take(buffer: KtoryBuffer) -> (i32, String) {
        let code = buffer.code;
        if buffer.ptr.is_null() {
            assert_eq!(buffer.len, 0);
            return (code, String::new());
        }
        // SAFETY: tests pass a fresh result, copy its data, then free it once.
        unsafe {
            let value = str::from_utf8(slice::from_raw_parts(buffer.ptr, buffer.len))
                .unwrap()
                .to_owned();
            ktory_buffer_free(buffer);
            (code, value)
        }
    }

    #[test]
    fn call_copy_release() {
        assert_eq!(take(ktory_version()), (0, ktory_core::VERSION.into()));
        for (input, code) in [(&b""[..], 0), (": 海".as_bytes(), 0), (&[0xff], 1)] {
            // SAFETY: the borrowed input lives through the call.
            let (actual, message) = take(unsafe { ktory_lint(input.as_ptr(), input.len()) });
            assert_eq!(actual, code);
            if code == 0 {
                assert_eq!(message, "[]");
            }
        }
        // SAFETY: null/zero is the ABI spelling of an empty script.
        assert_eq!(
            take(unsafe { ktory_lint(ptr::null(), 0) }),
            (0, "[]".into())
        );
    }
}
