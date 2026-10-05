//! `attribute` answers an empty name, including beside an attribute that has
//! none.

#[cfg(test)]
mod tests {
    /// An empty attribute name answers `None`: there is no attribute with no
    /// name, even where a tag carries ` ='1'`.
    ///
    /// This states the contract, not a defence: `attribute` walks the tag's
    /// pairs rather than searching for the name, so no input can make it
    /// loop, and with its `name.is_empty()` guard taken out this still
    /// passes. The guard and this test say the same thing twice, on purpose.
    #[test]
    fn an_empty_attribute_name_answers_none() {
        assert_eq!(crate::text::attribute("<nav rm='1'/>", ""), None);
        assert_eq!(crate::text::attribute("<nav ='1'/>", ""), None);
    }
}
