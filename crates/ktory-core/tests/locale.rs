use ktory_core::runtime::{PreparedScript, PresentationController, TraceKind};

const SCRIPT: &str = r#"
@defaultLang: en_us
@speaker reader: zh_hant="讀者" | zh-hans="读者" | en_US="Reader"
reader: Baseline.
  @zh_hant: 繁體。
  @zh_tw: 臺灣。
  @zh-hans: 简体。
  @zh: 中文。
  @en: English.
"#;

#[test]
fn primary_locale_resolves_exact_regional_then_language_fallbacks() {
    let mut session = PreparedScript::parse(SCRIPT).unwrap().into_sequencer(1);
    for (requested, normalized, text, actual, name) in [
        ("ZH_tw", "zh-TW", "臺灣。", "zh-TW", "讀者"),
        ("zh_HK", "zh-HK", "繁體。", "zh-Hant", "讀者"),
        ("zh-MO", "zh-MO", "繁體。", "zh-Hant", "讀者"),
        ("zh-Hant-TW", "zh-Hant-TW", "繁體。", "zh-Hant", "讀者"),
        ("zh_SG", "zh-SG", "简体。", "zh-Hans", "读者"),
        ("zh-CN", "zh-CN", "简体。", "zh-Hans", "读者"),
        ("en_GB", "en-GB", "English.", "en", "Reader"),
    ] {
        let turn = session.start(None, Some(requested), Some("en_US")).unwrap();
        let payload = session.current_payload().unwrap();
        assert_eq!(
            payload.text.primary.requested_language.as_deref(),
            Some(normalized)
        );
        assert_eq!(
            payload.text.primary.actual_language.as_deref(),
            Some(actual)
        );
        assert_eq!(payload.content(), text);
        assert_eq!(payload.speaker_name.as_ref().unwrap().primary.content, name);
        let secondary = payload.text.secondary.as_ref().unwrap();
        assert_eq!(secondary.content, "Baseline.");
        assert_eq!(secondary.actual_language.as_deref(), Some("en-US"));
        assert!(!turn
            .diagnostics
            .iter()
            .any(|trace| trace.kind == TraceKind::Warning));
    }

    session
        .set_language_output(Some("zh-HK"), Some("zh-MO"))
        .unwrap();
    assert!(session.current_payload().unwrap().text.secondary.is_none());
}

#[test]
fn secondary_locale_reports_the_translation_selected_by_its_fallback_chain() {
    let mut session = PreparedScript::parse(SCRIPT).unwrap().into_sequencer(1);
    session.start(None, Some("en"), Some("zh_TW")).unwrap();
    let payload = session.current_payload().unwrap();
    let text = payload.text.secondary.as_ref().unwrap();
    assert_eq!(text.content, "臺灣。");
    assert_eq!(text.actual_language.as_deref(), Some("zh-TW"));
    let name = payload
        .speaker_name
        .as_ref()
        .unwrap()
        .secondary
        .as_ref()
        .unwrap();
    assert_eq!(name.content, "讀者");
    assert_eq!(name.requested_language.as_deref(), Some("zh-TW"));
    assert_eq!(name.actual_language.as_deref(), Some("zh-Hant"));

    session.set_secondary_language(Some("zh_MO")).unwrap();
    let text = session
        .current_payload()
        .unwrap()
        .text
        .secondary
        .as_ref()
        .unwrap();
    assert_eq!(text.content, "繁體。");
    assert_eq!(text.requested_language.as_deref(), Some("zh-MO"));
    assert_eq!(text.actual_language.as_deref(), Some("zh-Hant"));

    let source = "@defaultLang: zh_hant\n: 原文。\n  @en: Source.";
    let mut session = PreparedScript::parse(source).unwrap().into_sequencer(1);
    session.start(None, Some("en"), Some("zh_HK")).unwrap();
    let text = session
        .current_payload()
        .unwrap()
        .text
        .secondary
        .as_ref()
        .unwrap();
    assert_eq!(text.content, "原文。");
    assert_eq!(text.actual_language.as_deref(), Some("zh-Hant"));
    session.set_secondary_language(Some("ja-JP")).unwrap();
    assert!(session.current_payload().unwrap().text.secondary.is_none());
}

#[test]
fn choices_use_the_traditional_branch_and_then_the_script_baseline() {
    let script = r#"
@defaultLang: en
#choice
  * [Baseline]
    [@zh-hans: 简体]
    [@zh: 中文]
    : Selected.
  * [Another choice]
    [@zh_hant: 繁體]
    : Selected.
"#;
    let mut session = PreparedScript::parse(script).unwrap().into_sequencer(1);
    let turn = session.start(None, Some("zh_MO"), None).unwrap();
    let options = &session.current_choice().unwrap().options;
    assert_eq!(options[0].label(), "Baseline");
    assert_eq!(
        options[0].text.primary.actual_language.as_deref(),
        Some("en")
    );
    assert_eq!(options[1].label(), "繁體");
    assert_eq!(
        options[1].text.primary.actual_language.as_deref(),
        Some("zh-Hant")
    );
    assert!(!turn
        .diagnostics
        .iter()
        .any(|trace| trace.kind == TraceKind::Warning));

    session
        .set_language_output(Some("en"), Some("zh_MO"))
        .unwrap();
    let options = &session.current_choice().unwrap().options;
    assert!(options[0].text.secondary.is_none());
    let translation = options[1].text.secondary.as_ref().unwrap();
    assert_eq!(translation.content, "繁體");
    assert_eq!(translation.actual_language.as_deref(), Some("zh-Hant"));

    session.set_language(Some("zh-SG")).unwrap();
    assert_eq!(session.current_choice().unwrap().options[0].label(), "简体");
    let source = script.replace("    [@zh-hans: 简体]\n", "");
    let mut session = PreparedScript::parse(&source).unwrap().into_sequencer(1);
    session.start(None, Some("zh_CN"), None).unwrap();
    assert_eq!(session.current_choice().unwrap().options[0].label(), "中文");
}

#[test]
fn lint_accepts_related_translations_for_both_fixed_languages() {
    let script = "@defaultLang: en\n@primaryLang: zh_TW\n@secondaryLang: zh-hk\n: Baseline.\n  @zh_hant: 繁體。\n: Missing Traditional.\n  @zh_hans: 简体。";
    let gaps: Vec<_> = ktory_core::lint(script, None)
        .into_iter()
        .filter(|diagnostic| diagnostic.message.contains("fixed"))
        .map(|diagnostic| diagnostic.message)
        .collect();
    assert_eq!(gaps.len(), 2, "{gaps:?}");
    assert!(gaps.iter().all(|message| message.contains("at line 6")));
}

#[test]
fn estimated_wait_counts_characters_for_chinese_and_japanese_locales() {
    for (tag, expected) in [
        ("zh-Hant", 2.0),
        ("zh_tw", 2.0),
        ("ja-JP", 2.0),
        ("en-US", 1.0),
    ] {
        let source = format!("@defaultLang: {tag}\n: 一二三四五六七八九十一二三四\n  .wait\n");
        let mut session = PreparedScript::parse(&source).unwrap().into_sequencer(1);
        session.start(None, None, None).unwrap();
        let mut presentation = PresentationController::new(None);
        presentation.setup_for_current_beat(&mut session).unwrap();
        assert!(presentation.uses_estimated_wait(), "{tag}");
        assert_eq!(presentation.hold_duration(), expected, "{tag}");
    }
}

#[test]
fn unknown_source_and_speaker_locales_are_independent() {
    let source = "@speaker saki: zh=丰川 祥子\n\nsaki: bla bla";
    let mut session = PreparedScript::parse(source).unwrap().into_sequencer(1);
    assert!(session.script().has_localization);
    assert_eq!(session.default_language(), None);
    assert_eq!(session.requested_language(), None);
    let turn = session.start(None, None, None).unwrap();
    assert!(!turn
        .diagnostics
        .iter()
        .any(|t| t.kind == TraceKind::Warning));
    let line = session.current_payload().unwrap();
    assert_eq!(line.speaker_id.as_deref(), Some("saki"));
    assert_eq!(line.text.primary.actual_language, None);
    assert_eq!(line.text.primary.requested_language, None);
    let name = &line.speaker_name.as_ref().unwrap().primary;
    assert_eq!(name.content, "丰川 祥子");
    assert_eq!(name.actual_language.as_deref(), Some("zh"));
    assert_eq!(name.requested_language, None);

    let turn = session.set_language(Some("de")).unwrap();
    let warning = turn
        .diagnostics
        .iter()
        .find(|t| t.kind == TraceKind::Warning)
        .unwrap();
    assert!(warning.message.contains("requested language 'de'"));
    assert!(!warning.message.contains("default language ''"));
    session.set_language(Some("  ")).unwrap();
    assert_eq!(session.requested_language(), None);
    assert_eq!(
        session
            .current_payload()
            .unwrap()
            .text
            .primary
            .requested_language,
        None
    );
}

#[test]
fn automatic_choice_preserves_unlabelled_text_and_uses_source_order_without_it() {
    let source = r#"#choice
  * [Go]
    [@zh: 走]
  * [@ja: 次へ]
    [@zh: 下一步]"#;
    let mut session = PreparedScript::parse(source).unwrap().into_sequencer(1);
    let turn = session.start(None, None, Some("zh")).unwrap();
    assert!(!turn
        .diagnostics
        .iter()
        .any(|t| t.kind == TraceKind::Warning));
    let options = &session.current_choice().unwrap().options;
    assert_eq!(options[0].label(), "Go");
    assert_eq!(options[0].text.primary.actual_language, None);
    assert_eq!(options[0].text.secondary.as_ref().unwrap().content, "走");
    assert_eq!(options[1].label(), "次へ");
    assert_eq!(
        options[1].text.primary.actual_language.as_deref(),
        Some("ja")
    );
    assert_eq!(options[1].text.primary.requested_language, None);
    assert_eq!(
        options[1].text.secondary.as_ref().unwrap().content,
        "下一步"
    );
    session.set_language(Some("zh")).unwrap();
    let options = &session.current_choice().unwrap().options;
    assert_eq!(options[0].label(), "走");
    assert!(options.iter().all(|o| o.text.secondary.is_none()));
    session.set_language(None).unwrap();
    assert_eq!(session.current_choice().unwrap().options[1].label(), "次へ");
    assert!(!ktory_core::lint(source, None)
        .iter()
        .any(|d| d.code == "KTR_W003"));
}

#[test]
fn metadata_never_selects_reading_speed_for_an_unlabelled_line() {
    for header in ["", "@speaker other: en=Other"] {
        let source = format!("{header}\n: We will meet at the station tomorrow.\n  .wait");
        let mut session = PreparedScript::parse(&source).unwrap().into_sequencer(1);
        session.start(None, None, None).unwrap();
        let mut presentation = PresentationController::new(None);
        presentation.setup_for_current_beat(&mut session).unwrap();
        assert_eq!(presentation.hold_duration(), 2.0);
    }
}

#[cfg(feature = "snapshots")]
#[test]
fn automatic_language_survives_snapshot_restore_and_refresh() {
    let source = "@speaker saki: en=Sakiko | zh=祥子\nsaki: Hello .voice(v)\n  @zh: 你好";
    let mut session = PreparedScript::parse(source).unwrap().into_sequencer(1);
    session.start(None, Some("zh"), None).unwrap();
    assert_eq!(session.current_payload().unwrap().content(), "你好");
    let saved = session.export_snapshot().unwrap();
    let turn = session.set_language(None).unwrap();
    assert!(turn.tag_dispatches.is_empty());
    session.restore_snapshot(&saved).unwrap();
    let line = session.current_payload().unwrap();
    assert_eq!(line.content(), "Hello");
    assert_eq!(
        line.speaker_name.as_ref().unwrap().primary.content,
        "Sakiko"
    );
    assert_eq!(line.text.primary.actual_language, None);
    assert_eq!(session.requested_language(), None);
}
