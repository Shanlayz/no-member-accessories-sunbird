//! Check the optional standalone rules with the pinned desktop theme importer.
use phoenix_themes::import;

#[test]
fn standalone_theme_works_in_both_modes() {
   let path = std::env::var("ACCESSORIES_THEME").unwrap();
   let bytes = std::fs::read(&path).unwrap();
   let theme = import::prepare(&path, &bytes).expect("import the companion CSS");
   let elements = theme.spec.elements();
   assert!(elements.problems.is_empty(), "{:?}", elements.problems);
   assert_eq!(elements.light.rules.len(), 2);
   assert_eq!(elements.dark.rules.len(), 2);
   assert!(theme.spec.root.is_empty());
}
