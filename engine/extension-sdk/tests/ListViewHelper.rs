use std::num::NonZeroU32;

use nanika_extension_sdk::{ListViewHelper, ListWindow};
use nanika_protocol::{ListSection, ListView, View};

fn sample_view(total: usize) -> View {
    View::List {
        list: Box::new(ListView {
            title: "List".into(),
            search_placeholder: "Search".into(),
            empty_title: "Empty".into(),
            empty_description: "None".into(),
            has_more: false,
            empty_loading: None,
            empty_configuration: None,
            search_text: String::new(),
            layout: nanika_protocol::ListLayout::Plain,
            sections: vec![ListSection {
                id: "all".into(),
                title: None,
                offset: 0,
                total,
                items: Vec::new()
            }],
            collection_id: "col-1".into(),
            selection: None,
            detail: None,
            filter: None
        })
    }
}

#[test]
fn validates_revision_range_and_selection() {
    assert!(ListViewHelper::validate_revision(3, 3).is_ok());
    assert!(ListViewHelper::validate_revision(3, 2).is_err());
    assert_eq!(ListViewHelper::next_revision(1), Ok(2));
    assert!(ListViewHelper::next_revision(9_007_199_254_740_991).is_err());

    let view = sample_view(10);
    let window =
        ListViewHelper::validate_range(&view, "col-1", 4, NonZeroU32::new(6).unwrap()).unwrap();
    assert_eq!(
        window,
        ListWindow {
            offset: 4,
            count: 6
        }
    );
    assert!(
        ListViewHelper::validate_range(&view, "other", 0, NonZeroU32::new(1).unwrap()).is_err()
    );
    assert!(
        ListViewHelper::validate_range(&view, "col-1", 10, NonZeroU32::new(1).unwrap()).is_err()
    );
    assert!(
        ListViewHelper::validate_range(&sample_view(0), "col-1", 0, NonZeroU32::new(1).unwrap())
            .is_ok()
    );

    let ids = vec!["a".to_owned(), "b".to_owned()];
    assert_eq!(
        ListViewHelper::resolve_selection(&view, "col-1", &ids, 1),
        Ok("b")
    );
    assert!(ListViewHelper::resolve_selection(&view, "col-1", &ids, 2).is_err());
    assert!(ListViewHelper::resolve_selection(&view, "wrong", &ids, 0).is_err());
}
