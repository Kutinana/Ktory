use ktory_core::runtime::{
    LaneTagDispatch, StoryOutputKind, TurnDelivery, TurnDeliveryKind, TurnResult,
};

/// Walk the actual deliveries backwards to attach contiguous dispatches to
/// their content. An intervening reset or auxiliary output splits a Main
/// beat into ordered groups with the same output index. Never cross turns.
pub fn delivery_groups_rev(
    turn: &TurnResult,
) -> impl Iterator<Item = (usize, TurnDelivery, &[LaneTagDispatch])> {
    use TurnDeliveryKind::*;
    let mut deliveries = turn
        .deliveries
        .iter()
        .copied()
        .enumerate()
        .rev()
        .filter(|(_, d)| d.kind != Diagnostic)
        .peekable();
    let mut start = turn.lane_tag_dispatches.len();
    let mut main = None;
    std::iter::from_fn(move || {
        let (i, mut d) = *deliveries.peek()?;
        let end = start;
        let mut target = main;
        if d.kind != LaneTags {
            deliveries.next();
            if d.kind == Output {
                let out = &turn.outputs[d.index];
                target = (out.kind == StoryOutputKind::Content).then_some((
                    d,
                    out.payload
                        .as_ref()
                        .map(|p| p.tags.as_slice())
                        .or_else(|| out.choice.as_ref().map(|c| c.tags.as_slice()))
                        .unwrap_or_default(),
                ));
                if out.is_main {
                    main = target;
                }
            } else {
                target = None;
            }
        }
        if let Some((output, mut remaining)) = target {
            let out = &turn.outputs[output.index];
            while let Some((_, prev)) = deliveries.peek().filter(|(_, prev)| prev.kind == LaneTags)
            {
                let group = &turn.lane_tag_dispatches[prev.index];
                if group.lane_id != out.track_id {
                    break;
                }
                // Consume the suffix once, including intervening Core controls.
                let Some(pos) = remaining
                    .iter()
                    .rposition(|t| Some(t) == group.tags.first())
                else {
                    break;
                };
                remaining = &remaining[..pos];
                d = output;
                start = prev.index;
                deliveries.next();
            }
            if out.is_main {
                main = Some((output, remaining));
            }
        }
        if d.kind == LaneTags {
            start = d.index;
            deliveries.next();
        }
        Some((i, d, &turn.lane_tag_dispatches[start..end]))
    })
}
