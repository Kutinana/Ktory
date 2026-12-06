use std::fs;
use std::path::Path;

fn scan(path: &Path) {
    for entry in fs::read_dir(path).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            scan(&path);
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            let source = fs::read_to_string(&path).unwrap();
            for forbidden in ["Rc<", "RefCell", "Arc<", "Weak<", "Cell<", "Box<dyn"] {
                assert!(!source.contains(forbidden), "{} contains {forbidden}: store objects in Script's flat arenas and refer to them using Copy newtype IDs instead", path.display());
            }
        }
    }
}

#[test]
fn no_shared_reference_wrappers() {
    scan(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"));
}

#[test]
fn no_core_dependencies() {
    let manifest = include_str!("../Cargo.toml");
    let mut dependency_section = false;
    for line in manifest.lines() {
        let line = line.split('#').next().unwrap().trim();
        if line.starts_with('[') {
            dependency_section = line.contains("dependencies");
            assert!(
                !(dependency_section && line.contains("dependencies.")),
                "ktory-core must have zero dependencies"
            );
        } else if dependency_section {
            assert!(
                line.is_empty(),
                "ktory-core must have zero dependencies: {line}"
            );
        }
    }
}
