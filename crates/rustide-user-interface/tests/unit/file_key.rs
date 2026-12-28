//! Unit tests for [`FileKey`].

use std::{collections::HashMap, path::Path};

use crate::FileKey;

#[test]
fn key_of_when_a_path_leads_up_and_down_again_should_be_the_key_of_the_plain_path() {
    // Arrange
    let plain = Path::new("shop").join("app").join("Cart.cs");
    let winding = Path::new("shop").join("core").join("..").join("app").join("Cart.cs");
    let other = Path::new("shop").join("core").join("Cart.cs");

    // Act
    let keys = [&plain, &winding, &other].map(|path| FileKey::of(path));

    // Assert
    let [of_plain, of_winding, of_other] = keys;
    assert_eq!(of_plain, of_winding);
    assert_ne!(of_plain, of_other);
}

#[test]
fn as_path_when_what_is_kept_by_key_is_looked_for_should_lead_to_it_again() {
    // Arrange
    let key = FileKey::of(&Path::new("shop").join("Cart.cs"));
    let kept = HashMap::from([(key.clone(), 7)]);

    // Act
    let path = key.as_path();

    // Assert
    assert_eq!(path.to_str().and_then(|text| kept.get(text)), Some(&7));
}
