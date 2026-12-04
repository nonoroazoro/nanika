use nanika_protocol::{ListLayout, ListSection, ListView, View, ViewConfigurationControl};

#[test]
fn empty_configuration_rejects_untrusted_totals_without_overflow() {
    for totals in [[usize::MAX, 1], [u32::MAX as usize, 1], [1, 0]] {
        let view = _list(totals);
        assert!(view.validate().is_err());
    }
    assert!(_list([0, 0]).validate().is_ok());
}

fn _list(totals: [usize; 2]) -> View {
    View::List {
        list: Box::new(ListView {
            title: "Collection".into(),
            search_placeholder: "Search".into(),
            search_text: String::new(),
            empty_title: "Empty".into(),
            empty_description: String::new().into(),
            has_more: false,
            empty_loading: None,
            empty_configuration: Some(ViewConfigurationControl {
                title: "Settings".into(),
                directory_key: None
            }),
            layout: ListLayout::Plain,
            collection_id: "collection".into(),
            selection: None,
            detail: None,
            filter: None,
            sections: totals
                .into_iter()
                .enumerate()
                .map(|(index, total)| ListSection {
                    id: format!("section-{index}"),
                    title: None,
                    offset: 0,
                    total,
                    items: vec![]
                })
                .collect()
        })
    }
}
