use std::{collections::BTreeMap, fs};

fn main() {
    let mut reference = None;
    for locale in ["en", "ru", "zh-CN", "de", "es", "fr"] {
        let path = format!("../../locales/{locale}.xml");
        println!("cargo:rerun-if-changed={path}");
        let xml = fs::read_to_string(path).unwrap();
        let doc = roxmltree::Document::parse(&xml).unwrap();
        let mut keys = BTreeMap::new();
        for node in doc.root_element().children().filter(|n| n.is_element()) {
            let key = node.attribute("id").unwrap();
            let text = node.text().unwrap().trim();
            assert!(!text.is_empty() && !key.is_empty(), "{locale}: {key}");
            let mut params: Vec<_> = text
                .split('{')
                .skip(1)
                .map(|s| s.split_once('}').unwrap().0.to_owned())
                .collect();
            params.sort();
            assert!(
                keys.insert(key.to_owned(), params).is_none(),
                "{locale}: {key}"
            );
        }
        assert!(!keys.is_empty());
        assert_eq!(
            &keys,
            reference.get_or_insert_with(|| keys.clone()),
            "{locale}"
        );
    }
}
