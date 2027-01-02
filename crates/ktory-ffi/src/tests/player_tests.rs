use super::*;

// Count allocations on the test thread only; other tests may run concurrently.
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
thread_local! { static ALLOCS: Cell<Option<usize>> = const { Cell::new(None) }; }
struct TestAllocator;
#[global_allocator]
static TEST_ALLOCATOR: TestAllocator = TestAllocator;
unsafe impl GlobalAlloc for TestAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ALLOCS.with(|count| {
            if let Some(n) = count.get() {
                count.set(Some(n + 1));
            }
        });
        // SAFETY: forward the allocator's original layout unchanged.
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: the corresponding allocation was obtained from System.
        unsafe { System.dealloc(ptr, layout) }
    }
}

// Exercise the exported ABI, including copying and releasing each owned result.
struct Handle(u32);
impl Handle {
    fn new(source: &str) -> Self {
        let (code, text) = take(unsafe { ktory_player_create(source.as_ptr(), source.len()) });
        assert_eq!(code, 0, "{text}");
        Self(text.parse().unwrap())
    }
    fn response(&self, request: &str) -> Json {
        let (code, text) =
            take(unsafe { ktory_player_invoke(self.0, request.as_ptr(), request.len()) });
        assert_eq!(code, 0, "{text}");
        Json::parse(&text).unwrap()
    }
    fn invoke(&self, request: &str) -> Json {
        let j = self.response(request);
        if let Some(error) = j.get("error") {
            assert_eq!(error, &Json::Null, "{j:?}");
        }
        j
    }
    fn debug(&self) -> Json {
        let (code, text) = take(ktory_player_debug_state(self.0));
        assert_eq!(code, 0, "{text}");
        Json::parse(&text).unwrap()
    }
    fn token_command(&self, method: &str, state: &Json) -> Json {
        let mut token = state.get("token").unwrap().clone();
        if let Json::Object(fields) = &mut token {
            fields.push(("method".into(), method.into()));
        }
        self.invoke(&token.stringify())
    }
}
impl Drop for Handle {
    fn drop(&mut self) {
        assert_eq!(take(ktory_player_destroy(self.0)), (0, String::new()));
    }
}
fn state(j: &Json) -> &Json {
    j.get("state").unwrap()
}
fn content(j: &Json) -> &str {
    state(j)
        .get("payload")
        .unwrap()
        .get("content")
        .unwrap()
        .as_str()
        .unwrap()
}

#[test]
fn managed_parameterized_values_roundtrip_as_data() {
    let source = r#": Hello .cue(point(12, 24), animation=fade(from=0.5, to=1), label="point(1)")"#;
    let (code, ast) = take(unsafe { ktory_parse(source.as_ptr(), source.len()) });
    assert_eq!(code, 0, "{ast}");
    let p = Handle::new("");
    p.invoke(&format!(r#"{{"method":"initializeAst","script":{ast}}}"#));
    let started = p.invoke(r#"{"method":"start"}"#);
    let direct = Handle::new(source).invoke(r#"{"method":"start"}"#);
    let tags = |response: &Json| {
        state(response)
            .get("payload")
            .unwrap()
            .get("tags")
            .unwrap()
            .clone()
    };
    let values = tags(&started);
    assert_eq!(values, tags(&direct));
    let tag = &values.as_array().unwrap()[0];
    let named = tag.get("namedArgs").unwrap();
    assert_eq!(named.get("label").and_then(Json::as_str), Some("point(1)"));
    assert_eq!(
        named.get("animation"),
        Some(
            &Json::parse(r#"{"name":"fade","positionalArgs":[],"namedArgs":{"from":0.5,"to":1}}"#)
                .unwrap()
        )
    );
    assert_eq!(
        tag.get("positionalArgs"),
        Some(
            &Json::parse(r#"[{"name":"point","positionalArgs":[12,24],"namedArgs":{}}]"#).unwrap()
        )
    );
    for invalid in [
        r#""from":{"name":"x","positionalArgs":[],"namedArgs":{}}"#,
        r#""from":{"number":"Infinity"}"#,
        r#""from":1,"FROM":2"#,
        r#""not a key":1"#,
    ] {
        let edited = ast.replace(r#""from":0.5"#, invalid);
        assert_ne!(edited, ast);
        assert!(crate::managed_script::decode(&Json::parse(&edited).unwrap()).is_err());
    }
}

#[test]
fn parsed_managed_ast_retains_inline_segments_when_it_is_reimported() {
    let source = concat!(
        "@defaultLang: en\n",
        "@speaker actor: en=Ac<.wait(0)>tor\n",
        "actor: <.wait(0.25)>One<.wait(seconds=0)> two\n",
        "#choice\n  + [Go<.wait(0)> now]"
    );
    let (code, ast) = take(unsafe { ktory_parse(source.as_ptr(), source.len()) });
    assert_eq!(code, 0, "{ast}");
    let p = Handle::new("");
    p.invoke(&format!(r#"{{"method":"initializeAst","script":{ast}}}"#));
    let started = p.invoke(r#"{"method":"start"}"#);
    let direct = Handle::new(source).invoke(r#"{"method":"start"}"#);
    let roundtrip = state(&started).get("payload").unwrap();
    let direct = state(&direct).get("payload").unwrap();
    for key in ["speakerName", "text"] {
        assert_eq!(roundtrip.get(key), direct.get(key));
    }
    assert_eq!(content(&started), "One two");
    assert_eq!(
        roundtrip.get("speaker").and_then(Json::as_str),
        Some("Actor")
    );
    let text = roundtrip.get("text").unwrap().get("primary").unwrap();
    let expected = Json::parse(
        r#"[
          {"kind":"tag","name":"wait","positionalArgs":[0.25],"namedArgs":{}},
          {"kind":"text","content":"One","isLiteral":false},
          {"kind":"tag","name":"wait","positionalArgs":[],"namedArgs":{"seconds":0}},
          {"kind":"text","content":" two","isLiteral":false}
        ]"#,
    )
    .unwrap();
    assert_eq!(text.get("segments"), Some(&expected));
    let menu = p.token_command("step", state(&started));
    let choice = state(&menu).get("choice").unwrap();
    let options = choice.get("options").unwrap().as_array().unwrap();
    assert_eq!(
        options[0].get("label").and_then(Json::as_str),
        Some("Go now")
    );
}

#[test]
fn edited_managed_ast_checks_inline_tags_and_canonicalizes_aliases() {
    let source = ": <.b>word</.b>";
    let (code, ast) = take(unsafe { ktory_parse(source.as_ptr(), source.len()) });
    assert_eq!(code, 0, "{ast}");
    let alias = ast.replace(r#""name":"b""#, r#""name":"strong""#).replace(
        r#""kind":"endTag","name":"strong""#,
        r#""kind":"endTag","name":"STRONG""#,
    );
    let mut script = crate::managed_script::decode(&Json::parse(&alias).unwrap()).unwrap();
    assert!(script.tags.iter().any(|tag| tag.name == "b"));
    assert!(!crate::managed_script::encode(&script)
        .stringify()
        .contains("strong"));

    let edit = script.tags.iter_mut().find(|tag| tag.name == "b").unwrap();
    edit.name = "unknown".into();
    let invalid = crate::managed_script::encode(&script);
    let error = crate::managed_script::decode(&invalid).unwrap_err();
    assert!(error.contains("Unknown inline tag '<.unknown>'"), "{error}");

    let crossed = ast.replace(
        r#""kind":"endTag","name":"b""#,
        r#""kind":"endTag","name":"i""#,
    );
    let error = crate::managed_script::decode(&Json::parse(&crossed).unwrap()).unwrap_err();
    assert!(error.contains("opened at line 1, column 3"), "{error}");

    let mixed = ast.replace(
        r#""kind":"endTag","name":"b""#,
        r#""kind":"endTag","name":"strong""#,
    );
    let error = crate::managed_script::decode(&Json::parse(&mixed).unwrap()).unwrap_err();
    assert!(
        error.contains("'</.strong>' crosses '<.b>' opened at line 1, column 3"),
        "{error}"
    );
}

#[test]
fn editable_ast_retries_inline_validation_with_a_shared_opening_tag() {
    use ktory_core::ast::{StepKind, TextSegment};

    let mut script = ktory_core::parse(": <.b>word</.b>").unwrap();
    script.tags[0].name = "strong".into();
    let set_closing = |fragments: &mut [TextSegment]| {
        *fragments.last_mut().unwrap() = TextSegment::EndTag {
            name: "STRONG".into(),
        };
    };
    let StepKind::Text {
        text_variant_segments,
        ..
    } = &mut script.steps[0].kind
    else {
        panic!("Expected dialogue");
    };
    text_variant_segments.push(("en".into(), text_variant_segments[0].1.clone()));
    set_closing(&mut text_variant_segments[0].1);
    assert!(script.validate_bound_script().is_err());

    let StepKind::Text {
        text_variant_segments,
        ..
    } = &mut script.steps[0].kind
    else {
        panic!("Expected dialogue");
    };
    set_closing(&mut text_variant_segments[1].1);
    script.validate_bound_script().unwrap();
    assert_eq!(script.tags[0].name, "b");
}

#[test]
fn rejects_null_and_destroyed_handles() {
    let owned = Handle::new(": one");
    let stale = owned.0;
    drop(owned);
    for id in [0, stale] {
        assert_ne!(take(ktory_player_debug_state(id)).0, 0);
        assert_ne!(take(ktory_player_destroy(id)).0, 0);
        let request = br#"{"method":"start"}"#;
        assert_ne!(
            take(unsafe { ktory_player_invoke(id, request.as_ptr(), request.len()) }).0,
            0
        );
        assert_ne!(
            take(unsafe { ktory_player_tick(id, 0.0, ptr::null(), 0, 0) }).0,
            0
        );
    }
}
#[test]
fn rejects_invalid_utf8_and_null_nonempty_ranges() {
    let p = Handle::new(": valid");
    let bad = [0xff];
    for input in [bad.as_ptr(), ptr::null()] {
        assert_ne!(take(unsafe { ktory_player_create(input, 1) }).0, 0);
        assert_ne!(take(unsafe { ktory_player_invoke(p.0, input, 1) }).0, 0);
        assert_ne!(
            take(unsafe { ktory_player_tick(p.0, 0.0, input, 1, 0) }).0,
            0
        );
        assert_ne!(
            take(unsafe { ktory_lint_project(ptr::null(), 0, input, 1) }).0,
            0
        );
    }
    assert_eq!(content(&p.invoke(r#"{"method":"start"}"#)), "valid");
}
#[test]
fn idle_tick_returns_no_buffer_but_advances_elapsed_time() {
    let p = Handle::new(": waiting");
    let started = p.invoke(r#"{"method":"start"}"#);
    p.invoke(r#"{"method":"sync"}"#);
    p.token_command("printed", state(&started));
    for _ in 0..3 {
        ALLOCS.with(|n| n.set(Some(0)));
        let empty = unsafe { ktory_player_tick(p.0, 0.25, ptr::null(), 0, 0) };
        assert_eq!(ALLOCS.with(|n| n.replace(None)), Some(0));
        assert!(empty.ptr.is_null());
        assert_eq!((empty.code, empty.len), (0, 0));
        unsafe { ktory_buffer_free(empty) };
    }
    assert_eq!(p.debug().get("elapsed"), Some(&Json::number(0.75)));
}
#[test]
fn snapshot_round_trip_renews_tokens_and_preserves_position() {
    let source = ": first\n: second";
    let p = Handle::new(source);
    let first = p.invoke(r#"{"method":"start"}"#);
    let second = p.token_command("step", state(&first));
    let snapshot = p.invoke(r#"{"method":"snapshot"}"#);
    let q = Handle::new(source);
    let restored =
        q.invoke(&Json::object([("method", "restore".into()), ("snapshot", snapshot)]).stringify());
    assert_eq!(content(&restored), "second");
    assert_ne!(state(&restored).get("token"), state(&second).get("token"));
    assert_eq!(content(&q.token_command("step", state(&second))), "second");
}
#[test]
fn clearing_a_language_request_sends_null_in_full_and_incremental_state() {
    let p = Handle::new("@speaker saki: zh=祥子\nsaki: Original\n  @en: Translation");
    let start = p.invoke(r#"{"method":"start"}"#);
    let full = state(&start);
    assert_eq!(full.get("defaultLanguage"), Some(&Json::Null));
    assert_eq!(full.get("requestedLanguage"), Some(&Json::Null));
    let payload = full.get("payload").unwrap();
    assert_eq!(payload.get("actualLanguage"), Some(&Json::Null));
    assert_eq!(payload.get("speakerActualLanguage"), Some(&"zh".into()));

    let reset = p.invoke(r#"{"method":"observe"}"#);
    let fields = reset.get("fields").unwrap();
    assert_eq!(fields.get("requestedLanguage"), Some(&Json::Null));
    let switched = p.invoke(r#"{"method":"languages","primary":"en"}"#);
    let fields = state(&switched).get("fields").unwrap();
    assert_eq!(fields.get("requestedLanguage"), Some(&"en".into()));
    assert_eq!(
        fields.get("payload").unwrap().get("content"),
        Some(&"Translation".into())
    );

    let cleared = p.invoke(r#"{"method":"languages","primary":null}"#);
    let fields = state(&cleared).get("fields").unwrap();
    assert_eq!(fields.get("requestedLanguage"), Some(&Json::Null));
    assert_eq!(fields.get("payload"), Some(payload));
    assert!(fields.get("defaultLanguage").is_none());
    let debug = p.debug();
    assert_eq!(state(&debug).get("requestedLanguage"), Some(&Json::Null));
    assert_eq!(state(&debug).get("token"), full.get("token"));
}

#[test]
fn refreshing_languages_keeps_token_and_does_not_dispatch_tags() {
    let p = Handle::new("@defaultLang: zh\n: 海 .signal\n  @en: Sea");
    let before = p.invoke(r#"{"method":"start"}"#);
    let refreshed = p.invoke(r#"{"method":"languages","primary":"en","secondary":"zh"}"#);
    assert_eq!(content(&refreshed), "Sea");
    let text = state(&refreshed)
        .get("payload")
        .unwrap()
        .get("text")
        .unwrap();
    assert_eq!(
        text.get("secondary")
            .unwrap()
            .get("content")
            .unwrap()
            .as_str(),
        Some("海")
    );
    assert_eq!(state(&before).get("token"), state(&refreshed).get("token"));
    for e in refreshed.get("events").unwrap().as_array().unwrap() {
        for d in e
            .get("value")
            .unwrap()
            .get("deliveries")
            .unwrap()
            .as_array()
            .unwrap()
        {
            assert_ne!(d.get("kind"), Some(&Json::number(1)));
        }
    }
    let cleared = p.invoke(r#"{"method":"languages","primary":null}"#);
    assert_eq!(state(&cleared).get("requestedLanguage"), Some(&"zh".into()));
    assert_eq!(content(&cleared), "海");
}
#[test]
fn external_reset_and_debug_snapshot_keep_source_gate_and_timing() {
    let p=Handle::new("#play .clock(name=cue, source=music.position)\n#sync .resetClock(cue)\n: ready .at(3, clock=cue)");
    let first = p.invoke(r#"{"method":"start"}"#);
    let reset = p.token_command("step", state(&first));
    let events = reset.get("events").unwrap().as_array().unwrap();
    let reset = events[0]
        .get("value")
        .unwrap()
        .get("deliveries")
        .unwrap()
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r.get("kind") == Some(&Json::number(3)))
        .unwrap();
    assert_eq!(
        reset
            .get("value")
            .unwrap()
            .get("sourceName")
            .unwrap()
            .as_str(),
        Some("music.position")
    );
    let debug = p.debug();
    p.token_command("step", state(&debug));
    let gate = p.debug();
    assert_eq!(gate.get("gates").unwrap().as_array().unwrap().len(), 1);
    let samples = br#"{"music.position":3}"#;
    let (code, text) =
        take(unsafe { ktory_player_tick(p.0, 1.0, samples.as_ptr(), samples.len(), 0) });
    assert_eq!(code, 0);
    assert_eq!(content(&Json::parse(&text).unwrap()), "ready");
    p.invoke(r#"{"method":"sync"}"#);
    let debug = p.debug();
    assert!(debug.get("timing").unwrap().get("root").is_some());
    assert_eq!(
        debug.get("clocks").unwrap().as_array().unwrap()[0].get("position"),
        Some(&Json::number(3))
    );
    assert!(debug.get("stack").unwrap().as_array().unwrap().is_empty());
}

#[test]
fn split_tick_delivers_final_hide_before_host_handlers_and_counts_time_once() {
    let p = Handle::new(": last .duration(1)");
    let start = p.invoke(r#"{"method":"start"}"#);
    p.invoke(r#"{"method":"sync"}"#);
    p.token_command("displayFinished", state(&start));
    p.token_command("printed", state(&start));
    let end = p.token_command("advance", state(&start));
    assert_eq!(
        state(&end).get("status").unwrap().as_str(),
        Some("Completed")
    );
    for phase in [1, 2] {
        assert_eq!(
            take(unsafe { ktory_player_tick(p.0, 0.75, ptr::null(), 0, phase) }),
            (0, String::new())
        );
    }
    let (code, text) = take(unsafe { ktory_player_tick(p.0, 0.25, ptr::null(), 0, 1) });
    assert_eq!(code, 0);
    let expired = Json::parse(&text).unwrap();
    let hide = &expired.get("events").unwrap().as_array().unwrap()[0];
    assert_eq!(hide.get("kind").unwrap().as_str(), Some("hide"));
    assert_eq!(hide.get("value"), state(&start).get("token"));
    assert_eq!(
        take(unsafe { ktory_player_tick(p.0, 0.25, ptr::null(), 0, 2) }),
        (0, String::new())
    );
}

#[test]
fn replacing_a_line_cancels_its_display_lifetime() {
    let p = Handle::new(": first .duration(1)\n: next");
    let start = p.invoke(r#"{"method":"start"}"#);
    p.token_command("displayFinished", state(&start));
    let next = p.token_command("step", state(&start));
    assert_eq!(content(&next), "next");
    assert_eq!(
        take(unsafe { ktory_player_tick(p.0, 2.0, ptr::null(), 0, 1) }),
        (0, String::new())
    );
}

#[test]
fn import_navigation_is_opt_out_on_the_existing_inspection_abi() {
    for (option, expected) in [("", true), (r#","navigation":false"#, false)] {
        let request = format!(
            r#"{{"files":{{"main.ktr":"-> missing.ktr"}},"entryPath":"main.ktr"{option}}}"#
        );
        // SAFETY: the request lives through the call, and take releases the response.
        let (code, text) = take(unsafe { ktory_project_inspect(request.as_ptr(), request.len()) });
        assert_eq!(code, 0, "{text}");
        let report = Json::parse(&text).unwrap();
        assert_eq!(report.get("files").is_some(), expected);
        assert_eq!(report.get("definitions").is_some(), expected);
        assert_eq!(
            report.get("diagnostics").unwrap().as_array().unwrap().len(),
            1
        );
    }
}

#[test]
fn release_restore_fails_closed_before_applying_the_right_map() {
    let original = Handle::new(": Head\n: Saved\n: Tail");
    let baseline = original.invoke(r#"{"method":"releaseBaseline"}"#);
    let first = original.invoke(r#"{"method":"start"}"#);
    original.token_command("step", state(&first));
    let snapshot = original.invoke(r#"{"method":"snapshot"}"#);
    let current = Handle::new(": Inserted\n: Head\n: Saved\n: Tail");
    let start = current.invoke(r#"{"method":"start"}"#);
    let load = |migration: Json| {
        current.response(
            &Json::object([
                ("method", "restoreRelease".into()),
                ("snapshot", snapshot.clone()),
                ("migration", migration),
            ])
            .stringify(),
        )
    };
    let refused = load(Json::Null);
    assert_eq!(
        refused.get("error").unwrap().get("kind"),
        Some(&"Snapshot".into())
    );
    assert_eq!(state(&refused).get("token"), state(&start).get("token"));
    let map = current.invoke(
        &Json::object([("method", "buildMigration".into()), ("baseline", baseline)]).stringify(),
    );
    let restored = load(map);
    assert_eq!(content(&restored), "Saved");
    let updated = current.invoke(r#"{"method":"snapshot"}"#);
    assert_eq!(
        Json::parse(updated.as_str().unwrap())
            .unwrap()
            .get("scriptFingerprint"),
        Some(&current.invoke(r#"{"method":"scriptFingerprint"}"#))
    );
}
