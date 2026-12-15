pub fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}
#[cfg(test)]
mod tests {
    #[test]
    fn v() {
        assert!(!super::version().is_empty());
    }
}
