use godot::prelude::*;

#[derive(GodotClass)]
#[class(base = Resource, init, tool)]
pub(crate) struct KtoryScript {
    #[var(usage_flags = [STORAGE])]
    pub(crate) source: GString,
}
