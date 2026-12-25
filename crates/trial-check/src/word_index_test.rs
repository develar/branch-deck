use super::{Places, WordIndex};
use pretty_assertions::assert_eq;
use test_log::test;

fn found(words: &[&str], text: &str) -> Vec<String> {
  let index = WordIndex::new(words.iter().copied());
  let ids = index.in_text(text);
  words
    .iter()
    .filter(|word| index.id(word).is_some_and(|id| ids.contains(&id)))
    .map(ToString::to_string)
    .collect()
}

#[test]
fn a_text_has_the_whole_words_of_the_index() {
  let words = ["load", "User", "missing"];
  assert_eq!(found(&words, "reload(); User.load()\n"), ["load", "User"]);
  assert_eq!(found(&words, "reload preload_User loader"), Vec::<String>::new());
  // a letter outside ASCII is a border, as it is for the pattern of a search
  assert_eq!(found(&words, "éload"), ["load"]);
}

/// `$` is a part of a JVM name and what starts a name in a Kotlin string, so each reading is found
#[test]
fn a_dollar_is_a_part_of_a_name_or_its_border() {
  assert_eq!(found(&["name"], "println(\"$name\")"), ["name"]);
  assert_eq!(found(&["Outer$Inner", "Outer", "Inner"], "Outer$Inner"), ["Outer$Inner", "Outer", "Inner"]);
  assert_eq!(found(&["$scope", "scope", "a"], "a$$scope"), ["$scope", "scope", "a"]);
}

#[test]
fn a_name_that_is_no_ascii_word_is_found_whole() {
  assert_eq!(found(&["größe", "loads a user"], "val größe = `loads a user`()"), ["größe", "loads a user"]);
  assert_eq!(found(&["größe"], "val gr = 1"), Vec::<String>::new());
  assert_eq!(found(&["loads a user"], "a user loads"), Vec::<String>::new());
  assert_eq!(found(&["日本"], "val 日本 = 1"), ["日本"]);
}

#[test]
fn places_come_once_and_in_their_order() {
  let mut places = Places::default();
  places.add(1, &[0]);
  places.add(2, &[0, 1]);
  places.add(5, &[1]);
  assert_eq!(places.of([Some(1), None, Some(0), Some(7)]), [1, 2, 5]);
  assert_eq!(places.of([None]), Vec::<usize>::new());
}
