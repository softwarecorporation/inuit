use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

// The stem is the public binding and archive name, independent of its subsystem.
pub fn discover(root: &Path) -> BTreeMap<String, PathBuf> {
    let mut files = BTreeMap::new();
    for group in fs::read_dir(root.join("inaug")).unwrap() {
        let group = group.unwrap();
        if !group.file_type().unwrap().is_dir() {
            assert_ne!(
                group.path().extension(),
                Some("in".as_ref()),
                "put {:?} in a subsystem",
                group.path()
            );
            continue;
        }
        for entry in fs::read_dir(group.path()).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_some_and(|ext| ext == "in") {
                let name = path.file_stem().unwrap().to_str().unwrap().to_owned();
                if let Some(previous) = files.insert(name, path.clone()) {
                    panic!("duplicate Inuit binding: {previous:?} and {path:?}");
                }
            }
        }
    }
    files
}
