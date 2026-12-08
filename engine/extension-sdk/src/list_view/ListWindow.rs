/// Offset/count window for collection-backed list views.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ListWindow {
    pub offset: usize,
    pub count: usize
}
