#[derive(Debug, Clone)]
pub struct Candidate {
    pub version: String,
    /// Publish date (ISO 8601)
    pub published: Option<String>,
}