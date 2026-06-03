//! Designation — names, IDs, etc.

/// A trait for anything with a name.
pub trait Named {
    /// Get assigned name.
    fn name<'a>(&'a self) -> &'a str;
    /// Set assigned name.
    fn set_name(&mut self, name: &str);
}

/// A trait for anything with an ID, registration number, etc.
pub trait Registered {
    /// Get assigned registry/ID.
    fn registry<'a>(&'a self) -> &'a str;
    /// Set assigned registry/ID.
    fn set_registry(&mut self, registry: &str);
}
