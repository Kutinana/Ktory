use crate::ast::{
    eq_ci, get_ci, BlockId, FlowType, Script, SectionIndex, StepId, StepKind, TagValue,
};

/// Reports sections that cannot be entered from the root. Treat unknown
/// conditions and every choice outcome as possible, including a skipped menu.
pub(super) fn unreachable_sections<'a>(
    file: &'a Script,
    sections: &SectionIndex,
) -> Vec<(u32, &'a str)> {
    if file.blocks.len() < 2 {
        return Vec::new();
    }
    let targets = file
        .steps
        .iter()
        .map(|step| match &step.kind {
            StepKind::Flow {
                flow_type: FlowType::Jump | FlowType::Call,
                target_label: Some(name),
            } => sections.find(name),
            _ => None,
        })
        .collect::<Vec<_>>();

    let main_returns = returnable_sections(file, sections, &targets, false);
    let mut auxiliary_returns = None;
    let root_resumes = crate::runtime::section_root_resumes(file);
    let root = &file.blocks[0].steps;
    let mut root_steps_seen = [vec![false; root.len()], vec![false; root.len()]];
    let mut reached = [
        vec![false; file.blocks.len()],
        vec![false; file.blocks.len()],
    ];
    let mut pending = vec![Visit {
        block: BlockId(0),
        offset: 0,
        auxiliary: false,
    }];
    while let Some(visit) = pending.pop() {
        let block = visit.block.0 as usize;
        let lane = usize::from(visit.auxiliary);
        let returns = if visit.auxiliary {
            auxiliary_returns
                .get_or_insert_with(|| returnable_sections(file, sections, &targets, true))
        } else {
            &main_returns
        };
        let mut inspect = Inspect {
            file,
            sections,
            targets: &targets,
            returns,
            auxiliary: visit.auxiliary,
            pending: Some(&mut pending),
        };
        if block == 0 {
            for (&id, seen) in root[visit.offset..]
                .iter()
                .zip(&mut root_steps_seen[lane][visit.offset..])
            {
                if std::mem::replace(seen, true) || !inspect.step(id).continues {
                    break;
                }
            }
        } else if !std::mem::replace(&mut reached[lane][block], true) {
            let outcome = inspect.sequence(&file.blocks[block].steps);
            if !visit.auxiliary && (outcome.continues || outcome.ends_section) {
                if let Some(&Some(offset)) = root_resumes.get(block) {
                    pending.push(Visit {
                        block: BlockId(0),
                        offset,
                        auxiliary: false,
                    });
                }
            }
        }
    }

    file.blocks
        .iter()
        .enumerate()
        .skip(1)
        .filter(|&(i, _)| !reached[0][i] && !reached[1][i])
        .map(|(_, block)| (block.start_line_number, block.label.as_str()))
        .collect()
}

fn returnable_sections(
    file: &Script,
    sections: &SectionIndex,
    targets: &[Option<BlockId>],
    auxiliary: bool,
) -> Vec<bool> {
    fn collect_callers(
        file: &Script,
        targets: &[Option<BlockId>],
        callers: &mut [Vec<usize>],
        caller: usize,
        steps: &[StepId],
    ) {
        for &id in steps {
            let step = &file[id];
            match &step.kind {
                StepKind::Flow {
                    flow_type: FlowType::Call,
                    ..
                } => {
                    if let Some(block) = targets[id.0 as usize] {
                        callers[block.0 as usize].push(caller);
                    }
                }
                StepKind::Container { items, .. } => {
                    for &item in items {
                        let item = &file[item];
                        collect_callers(file, targets, callers, caller, &item.inline_steps);
                        if let Some(jump) = item.target_jump {
                            collect_callers(file, targets, callers, caller, &[jump]);
                        }
                    }
                }
                StepKind::Conditional { branches } => {
                    for branch in branches {
                        collect_callers(file, targets, callers, caller, &branch.steps);
                    }
                }
                _ => {}
            }
        }
    }

    let size = file.blocks.len();
    let mut callers = vec![Vec::new(); size];
    for (caller, block) in file.blocks.iter().enumerate() {
        collect_callers(file, targets, &mut callers, caller, &block.steps);
    }
    let mut returns = vec![false; size];
    let mut queued = vec![true; size];
    let mut pending: Vec<_> = (0..size).collect();
    while let Some(block) = pending.pop() {
        queued[block] = false;
        let mut inspect = Inspect {
            file,
            sections,
            targets,
            returns: &returns,
            auxiliary,
            pending: None,
        };
        if inspect.sequence(&file.blocks[block].steps).returns {
            returns[block] = true;
            for &caller in &callers[block] {
                if !returns[caller] && !std::mem::replace(&mut queued[caller], true) {
                    pending.push(caller);
                }
            }
        }
    }
    returns
}

#[derive(Clone, Copy)]
struct Visit {
    block: BlockId,
    offset: usize,
    auxiliary: bool,
}

#[derive(Default)]
struct Outcome {
    continues: bool,
    returns: bool,
    ends_section: bool,
}

impl Outcome {
    fn advance() -> Self {
        Self {
            continues: true,
            ..Self::default()
        }
    }

    fn include_branch(&mut self, branch: Self) {
        self.continues |= branch.continues;
        self.returns |= branch.returns;
        self.ends_section |= branch.ends_section;
    }
}

struct Inspect<'a, 'pending> {
    file: &'a Script,
    sections: &'a SectionIndex,
    targets: &'a [Option<BlockId>],
    returns: &'a [bool],
    auxiliary: bool,
    pending: Option<&'pending mut Vec<Visit>>,
}

impl Inspect<'_, '_> {
    fn sequence(&mut self, steps: &[StepId]) -> Outcome {
        let mut outcome = Outcome::advance();
        for &id in steps {
            let next = self.step(id);
            outcome.returns |= next.returns;
            outcome.ends_section |= next.ends_section;
            outcome.continues = next.continues;
            if !outcome.continues {
                break;
            }
        }
        outcome
    }

    fn visit(&mut self, block: BlockId, auxiliary: bool) {
        if let Some(pending) = &mut self.pending {
            pending.push(Visit {
                block,
                offset: 0,
                auxiliary,
            });
        }
    }

    fn step(&mut self, id: StepId) -> Outcome {
        let step = &self.file[id];
        match &step.kind {
            StepKind::Flow { flow_type, .. } => {
                let target = self.targets[id.0 as usize];
                if let Some(block) = target {
                    self.visit(block, self.auxiliary);
                }
                Outcome {
                    continues: *flow_type == FlowType::Call
                        && target.is_some_and(|block| self.returns[block.0 as usize]),
                    returns: *flow_type == FlowType::Return,
                    ends_section: *flow_type == FlowType::End,
                }
            }
            StepKind::Conditional { branches } => {
                let mut outcome = Outcome {
                    continues: !branches.iter().any(|branch| branch.expression.is_none()),
                    ..Outcome::default()
                };
                for branch in branches {
                    outcome.include_branch(self.sequence(&branch.steps));
                }
                outcome
            }
            StepKind::Container { items, .. } if !self.auxiliary => {
                let mut outcome = Outcome::advance();
                for &item in items {
                    let item = &self.file[item];
                    let branch = match item.target_jump {
                        Some(jump) => self.step(jump),
                        None => self.sequence(&item.inline_steps),
                    };
                    outcome.include_branch(branch);
                }
                outcome
            }
            StepKind::Directive { .. } if !self.auxiliary && self.pending.is_some() => {
                for &id in &step.tags {
                    let tag = &self.file[id];
                    if eq_ci(&tag.name, "track") {
                        if let Some(TagValue::String(name)) = get_ci(&tag.named_args, "source") {
                            if let Some(block) = self.sections.find(name) {
                                self.visit(block, true);
                            }
                        }
                    }
                }
                Outcome::advance()
            }
            _ => Outcome::advance(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unreachable(source: &str) -> Vec<String> {
        let file = crate::parse(source).unwrap();
        unreachable_sections(&file, &SectionIndex::new(&file))
            .into_iter()
            .map(|(_, label)| label.to_owned())
            .collect()
    }

    #[test]
    fn finds_unreachable_cycles_and_continues_after_a_returning_call() {
        let source = "=> Ask\n-> Seen\n-> Never\n\
                      === Ask ===\n  => Next\n  -> return\n\
                      === Next ===\n  -> return\n\
                      === Seen ===\n  : visible\n\
                      === Left ===\n  -> Right\n\
                      === Right ===\n  -> Left\n\
                      === Never ===\n  : never";
        assert_eq!(unreachable(source), ["Left", "Right", "Never"]);
    }

    #[test]
    fn a_named_end_resumes_at_the_following_root_step() {
        let source = "-> Milestone\n-> Skipped\n\
                      === Milestone ===\n  -> end\n\
                      -> Reached\n\
                      === Skipped ===\n  : skipped\n\
                      === Reached ===\n  : reached";
        assert_eq!(unreachable(source), ["Skipped"]);
    }

    #[test]
    fn tracks_reach_sections_without_following_auxiliary_choices() {
        let source = "#.track(Worker)\n-> end\n\
                      === Worker ===\n  #choice\n    + [Ignored] -> Hidden\n  -> AuxSeen\n\
                      === AuxSeen ===\n  : reached\n\
                      === Hidden ===\n  : unreachable";
        assert_eq!(unreachable(source), ["Hidden"]);
    }

    #[test]
    fn an_auxiliary_callee_cannot_return_through_a_skipped_choice() {
        let source = "#.track(Worker)\n-> end\n\
                      === Worker ===\n  => Menu\n  -> Unreachable\n\
                      === Menu ===\n  #choice\n    + [Main can pick] -> return\n\
                      === Unreachable ===\n  : not reached";
        assert_eq!(unreachable(source), ["Unreachable"]);
    }
}
