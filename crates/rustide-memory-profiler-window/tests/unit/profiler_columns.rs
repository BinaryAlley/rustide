use super::*;

/// Covers MEMPROF-007 and LISTCOL-010: the commands know the columns of each table in its own order, and each has a setting of its own.
#[test]
fn arranged_columns_when_asked_for_each_table_should_have_the_columns_of_that_table() {
    for kind in TableKind::ALL {
        // Arrange
        let expected: Vec<&str> = kind.columns().iter().map(|column| column.id()).collect();

        // Act
        let arranged = kind.arranged_columns();

        // Assert
        assert_eq!(arranged.tables, [expected.as_slice()], "{kind:?}");
        let sharing = TableKind::ALL.iter().filter(|other| other.columns_setting().name == arranged.setting.name).count();
        assert_eq!(sharing, 1, "{kind:?}");
    }
}
