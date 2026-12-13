use ktory_core::{Sequencer, runtime::MultiTrackPresentationController};

#[test]
fn only_main_accepts_input_and_restarting_invalidates_the_old_token() {
    let mut session = Sequencer::new(
        ktory_core::parse(
            "#.track(source=Aside)\n: Main\n: Next\n=== Aside ===\n  : Echo\n  -> end",
        )
        .unwrap(),
    );
    let mut policy = MultiTrackPresentationController::default();
    let turn = session.start(None, None, None).unwrap();
    let aux = turn
        .outputs
        .iter()
        .find(|out| !out.is_main && out.payload.is_some())
        .unwrap();
    policy.synchronize(&mut session).unwrap();
    assert!(policy.get_controller(&aux.track_id).is_none());
    let old = session.current_presentation_token();
    assert_eq!(
        policy
            .get_controller("root")
            .unwrap()
            .current_presentation_token(),
        &old
    );
    policy
        .notify_printing_finished(&mut session, &aux.token)
        .unwrap();
    assert_eq!(session.current_presentation_token(), old);

    session.start(None, None, None).unwrap();
    policy.synchronize(&mut session).unwrap();
    let new = session.current_presentation_token();
    assert_ne!(old, new);
    policy.handle_user_click(&mut session, &old).unwrap();
    policy.notify_printing_finished(&mut session, &old).unwrap();
    policy.request_advance(&mut session, &old).unwrap();
    policy.update_presentation(&mut session, 1.0, &old).unwrap();
    assert_eq!(session.current_presentation_token(), new);
    assert_eq!(
        policy.get_controller("root").unwrap().phase(),
        ktory_core::runtime::PresentationPhase::Printing
    );
    session.step(None).unwrap();
    session.step(None).unwrap();
    policy.synchronize(&mut session).unwrap();
    assert!(policy.get_controller("root").is_none());
}
