use godot::prelude::*;
use ktory_core::{ProjectBundle, Sequencer};

use crate::session::{new_sequencer, new_sequencer_from_script};

#[derive(GodotClass)]
#[class(base = Resource, init, tool)]
pub(crate) struct KtoryScript {
    #[var(usage_flags = [STORAGE])]
    pub(crate) source: GString,
    #[var(usage_flags = [STORAGE])]
    pub(crate) project_files: VarDictionary,
    #[var(usage_flags = [STORAGE])]
    pub(crate) project_titles: VarDictionary,
    #[var(usage_flags = [STORAGE])]
    pub(crate) entry_path: GString,
}

pub(crate) enum StorySource {
    Single(String),
    Project(ProjectBundle, String),
}

impl KtoryScript {
    pub(crate) fn story_source(&self) -> Result<StorySource, String> {
        if self.project_files.is_empty() {
            return Ok(StorySource::Single(self.source.to_string()));
        }
        Ok(StorySource::Project(
            crate::payload::project_bundle(&self.project_files)?,
            self.entry_path.to_string(),
        ))
    }
}

impl StorySource {
    pub(crate) fn sequencer(self, entry: Option<&str>) -> Result<Sequencer, String> {
        match self {
            Self::Single(source) => new_sequencer(&source),
            Self::Project(bundle, path) => {
                let script = bundle
                    .compile((!path.is_empty()).then_some(path.as_str()), entry)
                    .map_err(|error| {
                        error.params.path.as_ref().map_or_else(
                            || error.full_message(),
                            |path| format!("{path}: {}", error.full_message()),
                        )
                    })?;
                new_sequencer_from_script(script)
            }
        }
    }
}
