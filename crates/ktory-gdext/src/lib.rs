use godot::prelude::*;
use ktory_core::json::Json;

mod payload;
mod player;
mod script;
mod session;

#[derive(GodotClass)]
#[class(base = RefCounted, init, tool)]
struct Ktory;

#[godot_api]
impl Ktory {
    #[func]
    fn version() -> GString {
        env!("CARGO_PKG_VERSION").into()
    }

    #[func]
    fn lint(source: GString) -> GString {
        let diagnostics = ktory_core::lint(&source.to_string(), None);
        let json = Json::Array(
            diagnostics
                .iter()
                .map(ktory_core::Diagnostic::dump)
                .collect(),
        );
        json.stringify().as_str().into()
    }

    #[func]
    fn lint_with_project_declarations(
        source: GString,
        declarations: VarDictionary,
    ) -> VarDictionary {
        payload::lint_project(&source.to_string(), &declarations)
    }

    #[func]
    fn inspect_project(
        files: VarDictionary,
        current: GString,
        #[opt(default = true)] navigation: bool,
    ) -> VarDictionary {
        match payload::project_bundle(&files) {
            Ok(bundle) => {
                let path = current.to_string();
                payload::dictionary(if navigation {
                    bundle.inspect(&path)
                } else {
                    bundle.inspect_import(&path)
                })
            }
            Err(error) => payload::error(&error),
        }
    }
}

struct KtoryExtension;

// SAFETY: Godot calls the generated entry point with its GDExtension interface.
// All object registration and engine-owned string conversions go through gdext.
#[gdextension(entry_symbol = ktory_init)]
unsafe impl ExtensionLibrary for KtoryExtension {}
