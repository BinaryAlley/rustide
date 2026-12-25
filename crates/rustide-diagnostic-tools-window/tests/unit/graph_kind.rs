use super::*;

/// Covers DIAGTOOLS-120: a command names a graph as the states do, and with another name it hears which there are.
#[test]
fn named_when_given_a_name_should_return_its_graph() {
    // Act
    let named = GraphKind::ALL.map(|graph| GraphKind::named(graph.name()));
    let unknown = GraphKind::named("disk");

    // Assert
    assert_eq!(named, GraphKind::ALL.map(Ok));
    assert!(unknown.is_err_and(|message| message.contains("processor")));
}
