use ktory_bridge::{self as bridge, array, optional, StateJson};
use ktory_core::{json::Json, runtime::*};

pub fn turn(seq: &Sequencer, turn: &TurnResult) -> Result<Json, String> {
    let shape = StateJson::new(seq.script());
    let deliveries = array(&turn.deliveries, |d| {
        let i = d.index;
        let value = match d.kind {
            TurnDeliveryKind::Output => shape.output(&turn.outputs[i]),
            TurnDeliveryKind::LaneTags => shape.lane_tags(&turn.lane_tag_dispatches[i]),
            TurnDeliveryKind::Diagnostic => bridge::diagnostic(&turn.diagnostics[i]),
            TurnDeliveryKind::ClockReset => bridge::clock_reset(&turn.clock_reset_requests[i]),
        };
        Json::object([("kind", (d.kind as u32).into()), ("value", value)])
    });
    shape.finish(Json::object([
        ("deliveries", deliveries),
        (
            "evaluations",
            array(&turn.evaluation_requests, bridge::evaluation),
        ),
    ]))
}

pub fn state(seq: &Sequencer) -> Result<Json, String> {
    let shape = StateJson::new(seq.script());
    let state = Json::object([
        ("status", bridge::status_name(seq.status()).into()),
        ("token", bridge::token(&seq.current_presentation_token())),
        (
            "payload",
            optional(seq.current_payload(), |p| shape.payload(p)),
        ),
        (
            "choice",
            optional(seq.current_choice(), |p| shape.choice(p)),
        ),
        (
            "active",
            array(&seq.get_active_presentations(), |p| shape.presentation(p)),
        ),
        (
            "retained",
            array(&seq.get_retained_presentations(), |p| shape.presentation(p)),
        ),
        (
            "requestedLanguage",
            optional(seq.requested_language(), Json::from),
        ),
        (
            "secondaryLanguage",
            optional(seq.secondary_language(), Json::from),
        ),
        (
            "defaultLanguage",
            optional(seq.default_language(), Json::from),
        ),
        (
            "visited",
            array(seq.visited_item_ids(), |id| id.as_str().into()),
        ),
        (
            "evaluations",
            array(seq.get_pending_evaluations(), bridge::evaluation),
        ),
    ]);
    shape.finish(state)
}

pub fn timing(p: &PresentationController, seq: &Sequencer) -> Json {
    let n = |v: f64| Json::number(if v.is_finite() { v } else { f64::MAX });
    Json::object([
        ("token", bridge::token(p.current_presentation_token())),
        ("phase", (p.phase() as i32).into()),
        ("elapsed", n(p.elapsed_in_phase())),
        ("fast", p.can_fast_forward().into()),
        ("lock", n(p.fast_forward_lock_duration())),
        ("hold", n(p.hold_duration())),
        ("auto", p.auto_advance_on_hold_end().into()),
        ("minimum", n(p.minimum_hold_duration())),
        ("autoDuration", n(p.auto_advance_duration())),
        ("autoRemaining", n(p.auto_advance_remaining())),
        ("estimatedWait", p.uses_estimated_wait().into()),
        ("estimatedAuto", p.uses_estimated_auto().into()),
        (
            "autoSource",
            match p.auto_advance_source() {
                AutoAdvanceSource::None => "None",
                AutoAdvanceSource::Directive => "#",
                AutoAdvanceSource::AutoRegion => "#AUTO",
                AutoAdvanceSource::Next => ".next",
            }
            .into(),
        ),
        ("canClick", p.can_handle_user_click(seq).into()),
    ])
}

pub fn debug(seq: &Sequencer, policy: &MultiTrackPresentationController) -> Result<Json, String> {
    Ok(Json::object([
        ("state", state(seq)?),
        ("clocks", array(&seq.get_clocks(), bridge::clock)),
        (
            "gates",
            array(&seq.get_pending_clock_gates(), bridge::clock_gate),
        ),
        ("elapsed", Json::number(seq.elapsed_seconds())),
        ("block", seq.current_block_label().into()),
        ("line", seq.current_line_number().into()),
        (
            "node",
            match seq.current_node_type() {
                "text" => "TextStep",
                "directive" => "DirectiveStep",
                "container" => "ContainerStep",
                "conditional" => "ConditionalStep",
                "controlFlow" => "ControlFlowStep",
                _ => "None",
            }
            .into(),
        ),
        (
            "stack",
            array(&seq.get_call_stack_snapshot(), |f| {
                Json::object([
                    ("block", f.block.as_str().into()),
                    ("line", f.resume_line.into()),
                    ("type", (f.frame_type as i32).into()),
                    ("returns", f.returns_to_container.into()),
                ])
            }),
        ),
        (
            "loops",
            array(&seq.get_active_loops_snapshot(), |v| {
                Json::object([
                    ("block", v.block.as_str().into()),
                    ("line", v.line_number.into()),
                    ("iteration", v.iteration.into()),
                    ("limit", v.limit.into()),
                ])
            }),
        ),
        (
            "timing",
            Json::Object(
                seq.get_active_presentations()
                    .into_iter()
                    .filter_map(|p| {
                        policy
                            .get_controller(&p.lane_id)
                            .map(|c| (p.lane_id, timing(c, seq)))
                    })
                    .collect(),
            ),
        ),
    ]))
}
