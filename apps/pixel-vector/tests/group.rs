use pixel_vector::doc::{Contour, Shape};
use pixel_vector::App;

#[test]
fn grouped_shapes_are_chosen_and_copied_together() {
    let mut app = App::default();
    app.doc.shapes = (0..3)
        .map(|i| Shape::new(format!("{i}"), vec![Contour::default()]))
        .collect();
    app.choose(Some(0));
    app.toggle(1);
    app.group();
    app.choose(Some(2));
    assert_eq!(app.selection(), [2]);
    app.choose(Some(0));
    assert_eq!(app.selection(), [0, 1]);
    app.toggle(1);
    assert!(app.selection().is_empty());
    app.choose(Some(1));
    app.duplicate();
    assert_eq!(app.selection(), [3, 4]);
    assert_ne!(app.doc.shapes[3].group, app.doc.shapes[0].group);
    app.ungroup();
    app.choose(Some(3));
    assert_eq!(app.selection(), [3]);
}
