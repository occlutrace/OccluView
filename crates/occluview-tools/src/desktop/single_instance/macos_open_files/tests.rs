use objc2::runtime::ClassBuilder;

use super::*;

#[test]
fn finder_open_methods_keep_the_appkit_callback_encoding() {
    let builder = ClassBuilder::new(c"OccluViewFinderOpenTestDelegate", NSObject::class())
        .expect("the Finder callback test class name is unique");
    let class = builder.register();
    install_open_selectors(class).expect("both Finder callbacks install");

    for selector in [sel!(application:openURLs:), sel!(application:openFiles:)] {
        let method = class
            .instance_method(selector)
            .expect("the test delegate owns the Finder callback");
        assert_eq!(method.return_type().to_str().unwrap(), "v");
        for (index, expected) in ["@", ":", "@", "@"].into_iter().enumerate() {
            assert_eq!(
                method.argument_type(index).unwrap().to_str().unwrap(),
                expected
            );
        }
    }
}

#[test]
fn existing_finder_open_selector_is_not_replaced() {
    let builder = ClassBuilder::new(c"OccluViewFinderOpenTakenTestDelegate", NSObject::class())
        .expect("the Finder callback taken test class name is unique");
    let class = builder.register();
    install_open_selectors(class).expect("the first Finder callback install succeeds");
    assert_eq!(
        install_open_selectors(class),
        Err("the application delegate already owns a document-open selector")
    );
}
