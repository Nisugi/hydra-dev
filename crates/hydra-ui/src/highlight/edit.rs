//! Changing the highlights file: the one writer the editor and
//! `.highlight` share. Each change reads the file afresh, changes it and
//! writes it whole, with the file's lock held, so two changes at once both
//! land; a file that does not read is never written over.

use std::path::Path;

use super::file::{FILE, HighlightFile, Rule};

/// Change the highlights file in the data folder `dir` by `change`, and
/// write it. What `change` said.
///
/// # Errors
///
/// The file does not read, `change` refused, or it was not written; the
/// file is as it was.
pub fn change<T>(
    dir: &Path,
    change: impl FnOnce(&mut HighlightFile) -> Result<T, String>,
) -> Result<T, String> {
    hydra_session::store::changing(&dir.join(FILE), || {
        let mut file = HighlightFile::load(dir)?;
        let said = change(&mut file)?;
        file.save(dir)?;
        Ok(said)
    })
}

impl HighlightFile {
    /// The name of the highlight called `name`: the one called exactly
    /// that first, then any that is ignoring case, spaces round either
    /// aside -- an imported name may carry them, and two imported names may
    /// differ only in case, each its own highlight.
    #[must_use]
    pub fn named(&self, name: &str) -> Option<&str> {
        let name = name.trim();
        self.rules
            .keys()
            .find(|have| have.trim() == name)
            .or_else(|| {
                self.rules
                    .keys()
                    .find(|have| have.trim().eq_ignore_ascii_case(name))
            })
            .map(String::as_str)
    }

    /// Every category a highlight is in, or that is switched.
    #[must_use]
    pub fn category_names(&self) -> Vec<String> {
        let mut names: Vec<String> = (self.rules.values().map(|rule| rule.category.clone()))
            .chain(self.categories.keys().cloned())
            .collect();
        names.sort();
        names.dedup();
        names
    }

    /// Keep `rule` as `name`, in place of the one called `was`, when it
    /// was one.
    ///
    /// # Errors
    ///
    /// No name, a name another highlight has, or a highlight that cannot be
    /// built: why.
    pub fn put(&mut self, was: Option<&str>, name: &str, rule: Rule) -> Result<(), String> {
        let name = name.trim();
        if name.is_empty() {
            return Err("Give the highlight a name.".to_owned());
        }
        // The highlight being changed, as the file names it.
        let was = was.and_then(|was| self.named(was)).map(str::to_owned);
        if let Some(have) = self.named(name)
            && was.as_deref() != Some(have)
        {
            return Err(format!("There is already a highlight called {have}."));
        }
        super::Matcher::check_rule(name, &rule)?;
        if let Some(was) = was {
            self.rules.remove(&was);
        }
        self.rules.insert(name.to_owned(), rule);
        Ok(())
    }

    /// Switch the highlight called `named` on or off, or, when none is, the
    /// category. What was done.
    ///
    /// # Errors
    ///
    /// No highlight or category is called that.
    pub fn switch(&mut self, named: &str, on: bool) -> Result<String, String> {
        let word = if on { "on" } else { "off" };
        if let Some(name) = self.named(named).map(str::to_owned) {
            if let Some(rule) = self.rules.get_mut(&name) {
                rule.off = !on;
            }
            return Ok(format!("The highlight {name} is {word}."));
        }
        let category = self
            .category_names()
            .into_iter()
            .find(|category| category.eq_ignore_ascii_case(named.trim()))
            .ok_or_else(|| format!("No highlight or category is called {}.", named.trim()))?;
        if on {
            self.categories.remove(&category);
        } else {
            self.categories.insert(category.clone(), false);
        }
        Ok(format!("The category {category} is {word}."))
    }

    /// Take away the highlight called `named`. Its name.
    ///
    /// # Errors
    ///
    /// None is called that.
    pub fn remove(&mut self, named: &str) -> Result<String, String> {
        let name = self
            .named(named)
            .map(str::to_owned)
            .ok_or_else(|| format!("No highlight is called {}.", named.trim()))?;
        self.rules.remove(&name);
        Ok(name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(text: &str) -> Rule {
        Rule {
            text: Some(text.to_owned()),
            color: Some("#ff0000".to_owned()),
            ..Rule::default()
        }
    }

    #[test]
    fn put_switch_and_remove_keep_names_and_categories_straight() {
        let mut file = HighlightFile::default();
        file.put(None, "Bob", rule("Bob")).unwrap();
        assert!(file.put(None, "bob", rule("x")).is_err(), "taken, any case");
        assert!(file.put(None, " ", rule("x")).is_err());
        assert!(
            file.put(
                None,
                "bad",
                Rule {
                    regex: Some("(".to_owned()),
                    ..Rule::default()
                }
            )
            .is_err()
        );
        file.put(Some("BOB"), "Robert", rule("Robert")).unwrap();
        assert_eq!(file.rules.keys().collect::<Vec<_>>(), ["Robert"], "renamed");
        file.put(Some("Robert"), "Robert", rule("Rob")).unwrap();
        assert_eq!(
            file.rules["Robert"].text.as_deref(),
            Some("Rob"),
            "kept as itself"
        );

        assert_eq!(
            file.switch("robert", false).unwrap(),
            "The highlight Robert is off."
        );
        assert!(file.rules["Robert"].off);
        assert_eq!(
            file.switch("general", false).unwrap(),
            "The category General is off."
        );
        assert!(!file.category_on("General"));
        file.switch("General", true).unwrap();
        assert!(file.categories.is_empty());
        assert!(file.switch("nothing", true).is_err());
        assert_eq!(file.remove("ROBERT").unwrap(), "Robert");
        assert!(file.remove("Robert").is_err());
    }

    /// A highlight kept under a name with spaces round it -- an import's --
    /// is found by the name without them, so it can be switched and taken
    /// away.
    #[test]
    fn a_name_kept_with_spaces_round_it_is_still_found() {
        let mut file = HighlightFile::default();
        file.rules.insert(" Bob ".to_owned(), rule("Bob"));
        assert_eq!(file.named("bob"), Some(" Bob "));
        assert!(file.switch("Bob", false).is_ok());
        assert!(file.rules[" Bob "].off);
        assert_eq!(file.remove("Bob").unwrap(), " Bob ");
    }

    /// Two highlights whose names differ only in case -- an import's -- are
    /// two: editing one keeps the other.
    #[test]
    fn names_that_differ_only_in_case_are_kept_apart() {
        let mut file = HighlightFile::default();
        file.rules.insert("Bob".to_owned(), rule("Bob"));
        file.rules.insert("bob".to_owned(), rule("bob"));
        file.put(Some("bob"), "bob", rule("bobby")).unwrap();
        assert_eq!(file.rules["Bob"].text.as_deref(), Some("Bob"), "untouched");
        assert_eq!(file.rules["bob"].text.as_deref(), Some("bobby"));
        assert_eq!(file.remove("bob").unwrap(), "bob");
        assert!(file.rules.contains_key("Bob"));
    }

    /// Renaming Bob to bob, while another highlight is called bob, is
    /// refused: the other is not written over.
    #[test]
    fn a_rename_onto_a_name_that_differs_only_in_case_is_refused() {
        let mut file = HighlightFile::default();
        file.rules.insert("Bob".to_owned(), rule("Bob"));
        file.rules.insert("bob".to_owned(), rule("bob"));
        assert!(file.put(Some("Bob"), "bob", rule("Bob")).is_err());
        assert_eq!(file.rules["bob"].text.as_deref(), Some("bob"), "untouched");
        assert!(file.rules.contains_key("Bob"));
        // A rename of its own case, with nothing else so called, is fine.
        let mut alone = HighlightFile::default();
        alone.rules.insert("Bob".to_owned(), rule("Bob"));
        alone.put(Some("Bob"), "BOB", rule("Bob")).unwrap();
        assert!(alone.rules.contains_key("BOB") && !alone.rules.contains_key("Bob"));
    }

    #[test]
    fn a_change_is_written_and_a_broken_file_never_written_over() {
        let dir = std::env::temp_dir().join(format!("hydra-highlight-edit-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        change(&dir, |file| file.put(None, "Bob", rule("Bob"))).unwrap();
        assert!(HighlightFile::load(&dir).unwrap().rules.contains_key("Bob"));
        assert!(change(&dir, |file| file.remove("nobody")).is_err());
        std::fs::write(dir.join(FILE), "nonsense = [").unwrap();
        assert!(change(&dir, |file| file.remove("Bob")).is_err());
        assert_eq!(
            std::fs::read_to_string(dir.join(FILE)).unwrap(),
            "nonsense = ["
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
