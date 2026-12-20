//! Integration tests for searching in the current block of a C# file (QUICKFIND-038), and for Find All in a part of the document (QUICKFIND-034,
//! QUICKFIND-038). No language host is there. What the tests had to settle: the entry of the block in `places` has the whole label as `label`.

use std::{error::Error, iter, ops::Range};

use rustide_commands::CommandOutcome;
use serde_json::{Value, json};

use crate::edit_shell::{EditShell, Place};

/// A method with inner braces, a local function and a lambda.
const ADD: &str = "[Obsolete]
    public void Add(string name)
    {
        if (name != null)
        {
            cart.Add(name);
        }
        void Local() { cart.Local(); }
        Action run = () => cart.Run();
    }";

/// A property with accessors.
const PRICE: &str = "public int Price
    {
        get { return cart.Price; }
        set { cart.Price = value; }
    }";

/// The other members, each in one line, with what their labels say.
const OTHER_MEMBERS: [(&str, &str); 10] = [
    ("public int Total => cart.Total;", "int Cart.Total"),
    ("public Cart(int start) { cart.Start = start; }", "Cart.Cart(int start)"),
    ("~Cart() { cart.End(); }", "Cart.~Cart()"),
    ("public static Cart operator +(Cart left, int right) { return cart.Sum(left, right); }", "Cart Cart.+(Cart left, int right)"),
    ("public int this[int index] => cart.At(index);", "int Cart.this[int index]"),
    ("public event EventHandler Changed { add { cart.Add(value); } remove { cart.Remove(value); } }", "EventHandler Cart.Changed"),
    ("public event EventHandler Moved;", "EventHandler Cart.Moved"),
    ("public int Twice(int cart, string name) => cart.Twice();", "int Cart.Twice(int cart, string name)"),
    ("public string cartName { get; set; }", "string Cart.cartName"),
    ("private int count;", "int Cart.count"),
];

/// A method of a type inside the class.
const WEIGH: &str = "public int Weigh() { return cart.Weight; }";

/// A type inside the class.
const INNER: &str = "private struct Inner { public int Weigh() { return cart.Weight; } }";

/// Types beside the class.
const OTHER_TYPES: [&str; 4] = [
    "public interface ICart { int cartCount(); }",
    "public enum Color { cartRed, cartBlue }",
    "public record Line(int Count, string cart) { public int Length; }",
    "public delegate void Handler(int cart);",
];

/// The label of the block for [`ADD`].
const ADD_LABEL: &str = "Current block (void Cart.Add(string name))";

/// The control that says where to search.
const PLACE: &str = "quick-find-place";

/// Its open list.
const PLACE_LIST: &str = "quick-find-place-list";

/// The first row of that list, which is the block's.
const BLOCK_ROW: &str = "quick-find-place-list-row-0";

/// Returns the class with all members, from its first word to its last brace.
fn class() -> String {
    let members: Vec<&str> = iter::once(PRICE).chain(OTHER_MEMBERS.map(|(member, _)| member)).chain([INNER]).collect();
    format!("public class Cart\n{{\n    // Adds to the cart.\n    {ADD}\n\n    {}\n}}", members.join("\n\n    "))
}

/// Returns the namespace with the class and the other types.
fn namespace() -> String {
    format!("namespace Shop\n{{\n    // A cart.\n    {}\n\n    // Another cart.\n    {}\n}}", class(), OTHER_TYPES.join("\n\n    "))
}

/// Returns the file with the namespace. `cart` stands in a comment outside of it too.
fn source() -> String {
    format!("using System; // cart\n\n{}\n", namespace())
}

/// Returns where `part` is in `text`.
///
/// # Panics
///
/// Panics when it is not there, which makes the test fail.
#[expect(clippy::expect_used, reason = "a test that looks for a part that is not there must fail")]
fn range_of(part: &str, text: &str) -> Range<usize> {
    let start = text.find(part).expect("the part is in the text");
    start..start + part.len()
}

/// Returns how often `cart` is in `text`.
fn cart_count(text: &str) -> usize {
    text.matches("cart").count()
}

/// Returns the numbers of the lines of `part` with `cart`, counted in `text`.
fn lines_with_cart(part: &str, text: &str) -> Vec<u64> {
    let above = text.split_once(part).map_or(0, |(before, _)| before.matches('\n').count());
    let numbered = (1_u64..).zip(part.lines()).filter(|(_, line)| line.contains("cart"));
    numbered.filter_map(|(number, _)| number.checked_add(u64::try_from(above).ok()?)).collect()
}

/// Returns the lines of the results of Find in Files, and whether the line that repeats the search names the place `label`.
fn results(shell: &EditShell, label: &str) -> (Vec<u64>, bool) {
    let (listed, window) = (shell.state("find-in-files.results"), shell.state("find-in-files.results-window"));
    let found = listed.get("results").and_then(Value::as_array).into_iter().flatten().filter_map(|item| item.get("line")?.as_u64()).collect();
    let description = window.get("description").and_then(Value::as_str).unwrap_or_default();
    (found, description.starts_with("Find all \"cart\"") && description.ends_with(&format!(", {label}")))
}

/// Selects the text from `anchor` to `head` of the active document, as the user does.
fn select(shell: &EditShell, anchor: usize, head: usize) {
    shell.run("editor.set-selection", &[("anchor", &anchor.to_string()), ("head", &head.to_string())]);
    shell.settle();
}

/// Puts the caret of the active document at `offset`, as the user does.
fn place_caret(shell: &EditShell, offset: usize) {
    select(shell, offset, offset);
}

/// Gives the choice `choice` of the box the value `value`.
fn choose(shell: &EditShell, choice: &str, value: &str) -> CommandOutcome {
    let outcome = shell.run("quick-find.set-choice", &[("choice", choice), ("value", value)]);
    shell.settle();
    outcome
}

/// Opens the box over the active document.
fn open_box(shell: &EditShell) {
    shell.run("edit.quick-find", &[]);
    shell.settle();
}

/// Returns the workbench with [`source`] open, the caret at `caret`, and a box that looks for `cart` in small letters in the document.
///
/// # Errors
///
/// Returns why the workbench could not be made.
fn opened_at(caret: usize) -> Result<EditShell, Box<dyn Error>> {
    let shell = EditShell::new()?;
    shell.open("Cart.cs", &source())?;
    shell.settle();
    place_caret(&shell, caret);
    open_box(&shell);
    choose(&shell, "text", "cart");
    choose(&shell, "matchCase", "true");
    Ok(shell)
}

/// Returns the fields `fields` of the box of the active document.
fn shown<const COUNT: usize>(shell: &EditShell, fields: [&str; COUNT]) -> [Value; COUNT] {
    let (boxes, documents) = (shell.state("quick-find.boxes"), shell.state("shell.documents"));
    let of_the_document = boxes.as_array().into_iter().flatten().find(|shown| shown.get("path") == documents.get("active"));
    fields.map(|field| of_the_document.and_then(|shown| shown.get(field)).cloned().unwrap_or_default())
}

/// Returns the place of the box, where the searched area is, and the number of matches.
fn searched(shell: &EditShell) -> [Value; 3] {
    shown(shell, ["place", "searchedRange", "matchCount"])
}

/// Returns what [`searched`] returns while the block `block` of `text` is searched.
fn in_block(block: &str, text: &str) -> [Value; 3] {
    let Range { start, end } = range_of(block, text);
    [json!("current-block"), json!({ "start": start, "end": end }), json!(cart_count(block))]
}

/// Returns the label of the block in the list of places, or null when it is not offered.
fn block_label(shell: &EditShell) -> Value {
    let [places] = shown(shell, ["places"]);
    let block = places.as_array().into_iter().flatten().find(|place| place.get("name").and_then(Value::as_str) == Some("current-block"));
    block.map_or(Value::Null, |place| place.get("label").cloned().unwrap_or_else(|| json!("it has no label")))
}

/// Covers QUICKFIND-038: the block is the innermost declaration around the caret, from its attributes to its last character, also without a body. Accessors,
/// local functions, lambdas and inner braces belong to their member. The label has the declaration.
#[test]
fn current_block_when_the_caret_is_in_a_declaration_should_be_that() {
    let in_add = ["cart.Add(name)", "cart.Local()", "cart.Run()", "string name", "Obsolete"].map(|caret| (ADD, caret, "void Cart.Add(string name)"));
    let in_price = ["cart.Price;", "cart.Price =", "Price\n"].map(|caret| (PRICE, caret, "int Cart.Price"));
    let in_others = OTHER_MEMBERS.map(|(member, label)| (member, member, label));
    let in_types = [
        (INNER, "struct", "Cart.Inner"),
        (WEIGH, "cart.Weight", "int Cart.Inner.Weigh()"),
        (OTHER_TYPES[0], "interface", "ICart"),
        ("int cartCount();", "cartCount", "int ICart.cartCount()"),
        (OTHER_TYPES[1], "enum", "Color"),
        ("cartRed", "cartRed", "Color.cartRed"),
        (OTHER_TYPES[2], "record", "Line(int Count, string cart)"),
        ("public int Length;", "Length", "int Line.Length"),
        (OTHER_TYPES[3], "Handler", "void Handler(int cart)"),
    ];
    for (block, caret, label) in in_add.into_iter().chain(in_price).chain(in_others).chain(in_types) {
        // Arrange
        let text = source();
        let offset = range_of(block, &text).start + range_of(caret, block).start + caret.len() / 2;
        let shell = opened_at(offset).expect("the workbench opens");
        let before = searched(&shell);

        // Act
        let outcome = choose(&shell, "place", "current-block");

        // Assert
        assert_eq!(before, [json!("current-document"), Value::Null, json!(cart_count(&text))], "{label} from {caret}");
        assert_eq!((outcome, searched(&shell)), (CommandOutcome::Completed, in_block(block, &text)), "{label} from {caret}");
        assert_eq!(block_label(&shell), format!("Current block ({label})"), "{caret}");
    }
}

/// Covers QUICKFIND-038: directly before its first letter the caret is in the declaration. In the indent in front of it, in a comment above it and directly
/// behind its last character it is in the one around that, but directly before a `;` at its end still in the declaration.
#[test]
fn current_block_when_the_caret_is_at_the_edge_of_a_declaration_should_be_what_the_spec_says() {
    let text = source();
    let (class, namespace) = (class(), namespace());
    let (add_at, class_at) = (range_of(ADD, &text), range_of(&class, &text));
    for (offset, block, label) in [
        (add_at.start, ADD, ADD_LABEL),
        (add_at.start - 2, class.as_str(), "Current block (Cart)"),
        (range_of("// Adds to the cart.", &text).start + 5, &class, "Current block (Cart)"),
        (add_at.end, &class, "Current block (Cart)"),
        (range_of("private int count;", &text).end, &class, "Current block (Cart)"),
        (range_of("private int count;", &text).end - 1, "private int count;", "Current block (int Cart.count)"),
        (range_of(OTHER_MEMBERS[0].0, &text).end - 1, OTHER_MEMBERS[0].0, "Current block (int Cart.Total)"),
        (class_at.start, &class, "Current block (Cart)"),
        (class_at.start - 2, &namespace, "Current block (Shop)"),
        (range_of("// A cart.", &text).start + 5, &namespace, "Current block (Shop)"),
        (class_at.end, &namespace, "Current block (Shop)"),
        (range_of("namespace Shop", &text).start, &namespace, "Current block (Shop)"),
    ] {
        // Arrange
        let shell = opened_at(offset).expect("the workbench opens");

        // Act
        choose(&shell, "place", "current-block");

        // Assert
        assert_eq!(searched(&shell), in_block(block, &text), "{label} from {offset}");
        assert_eq!(block_label(&shell), label, "from {offset}");
    }
}

/// Covers QUICKFIND-030, QUICKFIND-034 and QUICKFIND-038: the block stands before Selection and the document. It is offered only where there is one, and
/// Selection while something is selected. The box begins with neither of them by itself, but for several lines, which it searches.
#[test]
fn places_when_the_caret_is_in_no_block_should_not_offer_it() {
    let text = source();
    let field = range_of("private int count;", &text).start;
    let cases = [
        ("Cart.cs", field + 2..field + 2, &["current-block", "current-document"][..], "current-document"),
        ("Cart.cs", field..field + 7, &["current-block", "selection", "current-document"], "current-document"),
        ("Cart.cs", field..field + 30, &["current-block", "selection", "current-document"], "selection"),
        ("Cart.cs", 3..3, &["current-document"], "current-document"),
        ("Cart.cs", 0..5, &["selection", "current-document"], "current-document"),
        ("Cart.cs", text.len()..text.len(), &["current-document"], "current-document"),
        ("Cart.txt", field + 2..field + 2, &["current-block", "current-document"], "current-document"),
    ];
    for (name, selected, expected, place) in cases {
        // Arrange
        let shell = EditShell::new().expect("the workbench opens");
        shell.open(name, &text).expect("the file opens");
        shell.settle();
        select(&shell, selected.start, selected.end);

        // Act
        open_box(&shell);

        // Assert
        let [begins_with, places] = shown(&shell, ["place", "places"]);
        let names: Vec<&str> = places.as_array().into_iter().flatten().filter_map(|known| known["name"].as_str()).take(expected.len()).collect();
        assert_eq!((names.as_slice(), &begins_with), (expected, &json!(place)), "{name} at {selected:?}");
        let outcome = choose(&shell, "place", "current-block");
        assert_eq!(outcome == CommandOutcome::Completed, expected.contains(&"current-block"), "{name} at {selected:?}: {outcome:?}");
    }
}

/// Covers QUICKFIND-038: when the user puts the caret into another block, that is searched from then on, with its label and its number, and the box stays open.
/// Where there is no block the last one stays.
#[test]
fn current_block_when_the_user_moves_the_caret_should_follow_it() {
    // Arrange
    let (text, class, namespace) = (source(), class(), namespace());
    let shell = opened_at(range_of("cart.Add(name)", &text).start).expect("the workbench opens");
    choose(&shell, "place", "current-block");

    for (caret, block, label) in [
        ("cart.Local()", ADD, Some("void Cart.Add(string name)")),
        ("cart.Price;", PRICE, Some("int Cart.Price")),
        ("Adds to the cart.", class.as_str(), Some("Cart")),
        ("using System", &class, None),
        ("cart.Total", OTHER_MEMBERS[0].0, Some("int Cart.Total")),
        ("Another cart.", &namespace, Some("Shop")),
        ("cart.Weight", WEIGH, Some("int Cart.Inner.Weigh()")),
        ("cartBlue", "cartBlue", Some("Color.cartBlue")),
        ("cart.Add(name)", ADD, Some("void Cart.Add(string name)")),
    ] {
        // Act
        place_caret(&shell, range_of(caret, &text).start + 2);

        // Assert
        assert_eq!(searched(&shell), in_block(block, &text), "the caret at {caret}");
        assert_eq!(shown(&shell, ["isOpen", "text"]), [json!(true), json!("cart")], "the caret at {caret}");
        let is_labelled = |expected| block_label(&shell) == format!("Current block ({expected})");
        assert!(label.is_none_or(is_labelled), "the caret at {caret}: {}", block_label(&shell));
    }
}

/// Covers QUICKFIND-030 and QUICKFIND-038: a box that opens after the block was chosen begins with the block at the caret, in another document too. Where there
/// is none it begins with the document.
#[test]
fn place_when_a_box_opens_after_the_block_was_chosen_should_be_the_block_at_the_caret() {
    // Arrange
    let (text, other) = (source(), "class Other\n{\n    int cart;\n}\n");
    let shell = opened_at(range_of("cart.Add(name)", &text).start).expect("the workbench opens");
    choose(&shell, "place", "current-block");
    let open_again_at = |caret: usize| {
        shell.run("quick-find.close", &[]);
        place_caret(&shell, caret);
        open_box(&shell);
        searched(&shell)
    };

    // Act
    let in_another_member = open_again_at(range_of("cart.Price;", &text).start + 2);
    shell.open("Other.cs", other).expect("the file opens");
    shell.settle();
    place_caret(&shell, range_of("cart", other).start + 2);
    open_box(&shell);
    let in_another_document = searched(&shell);
    shell.run("window.activate-document", &[("path", &shell.folder().join("Cart.cs").to_string_lossy())]);
    let outside = open_again_at(range_of("// cart", &text).start + 5);

    // Assert
    assert_eq!(in_another_member, in_block(PRICE, &text));
    assert_eq!(in_another_document, in_block("int cart;", other));
    assert_eq!(outside, [json!("current-document"), Value::Null, json!(cart_count(&text))]);
}

/// Covers QUICKFIND-038: a namespace without braces goes from its first word to the end of the last declaration in the file. Behind that there is no block.
#[test]
fn current_block_when_the_namespace_has_no_braces_should_reach_to_the_last_declaration() {
    // Arrange
    let namespace = "namespace Shop;\n\n// A cart.\npublic class Cart { int cart; }\n\npublic enum Color { cartRed }";
    let text = format!("using System; // cart\n\n{namespace}\n\n// cart\n");
    let shell = EditShell::new().expect("the workbench opens");
    shell.open("Cart.cs", &text).expect("the file opens");
    shell.settle();
    place_caret(&shell, range_of("// A cart.", &text).start + 7);
    open_box(&shell);
    choose(&shell, "matchCase", "true");

    // Act
    choose(&shell, "place", "current-block");

    // Assert
    assert_eq!(searched(&shell), in_block(namespace, &text));
    assert_eq!(block_label(&shell), "Current block (Shop)");
    shell.run("quick-find.close", &[]);
    place_caret(&shell, text.len() - 3);
    open_box(&shell);
    assert_eq!((block_label(&shell), searched(&shell)[0].clone()), (Value::Null, json!("current-document")));
}

/// Covers QUICKFIND-003 and QUICKFIND-038: Ctrl+F while the block is searched keeps it, with the selected match or the selected part of a line as the text.
#[test]
fn quick_find_when_something_in_the_block_is_selected_should_look_for_it_there() {
    let text = source();
    for selected in ["cart", "cart.Run"] {
        // Arrange
        let shell = opened_at(range_of("string name", &text).start).expect("the workbench opens");
        choose(&shell, "place", "current-block");
        if selected == "cart" {
            shell.run("quick-find.find-next", &[]);
            shell.settle();
            choose(&shell, "text", "name");
        } else {
            let range = range_of(selected, &text);
            select(&shell, range.start, range.end);
        }

        // Act
        open_box(&shell);

        // Assert
        let Range { start, end } = range_of(ADD, &text);
        let expected = [json!("current-block"), json!({ "start": start, "end": end }), json!(ADD.matches(selected).count())];
        assert_eq!((searched(&shell), shown(&shell, ["text"])), (expected, [json!(selected)]), "{selected}");
    }
}

/// Covers QUICKFIND-038: the steps from match to match stay inside the block and do not change it, also when they go from the class into one of its methods.
#[test]
fn find_next_when_the_block_is_a_class_should_go_through_its_members_and_keep_it() {
    for (command, is_forward) in [("quick-find.find-next", true), ("quick-find.find-previous", false)] {
        // Arrange
        let (text, class) = (source(), class());
        let whole = range_of(&class, &text);
        let shell = opened_at(whole.start).expect("the workbench opens");
        choose(&shell, "place", "current-block");
        let mut expected: Vec<usize> = class.match_indices("cart").map(|(offset, _)| whole.start + offset).collect();
        if !is_forward {
            expected.reverse();
        }

        for (number, start) in expected.iter().chain(&expected[..2]).enumerate() {
            // Act
            shell.run(command, &[]);
            shell.settle();

            // Assert
            let selection = shell.editor()["selection"].clone();
            let ends = ["anchor", "head"].map(|end| selection[end].as_u64().unwrap_or_default());
            assert_eq!(ends.into_iter().min(), u64::try_from(*start).ok(), "{command}, step {number}");
            assert_eq!(searched(&shell), in_block(&class, &text), "{command}, step {number}");
        }
    }
}

/// Covers QUICKFIND-034 and QUICKFIND-038: Replace Next and Replace All replace in the block alone, which keeps to its text.
#[test]
fn replace_when_the_block_is_searched_should_replace_only_there() {
    for (command, press_count) in [("quick-find.replace-all", 1), ("quick-find.replace-next", 8)] {
        // Arrange
        let text = source();
        let shell = opened_at(range_of("string name", &text).start).expect("the workbench opens");
        choose(&shell, "place", "current-block");
        choose(&shell, "isReplaceShown", "true");
        choose(&shell, "newText", "wagon");

        // Act
        for _ in 0..press_count {
            shell.run(command, &[]);
            shell.settle();
        }

        // Assert
        let replaced = ADD.replace("cart", "wagon");
        assert_eq!(shell.text(), text.replace(ADD, &replaced), "{command}");
        assert_eq!(searched(&shell), in_block(&replaced, &shell.text()), "{command}");
        assert_eq!(block_label(&shell), ADD_LABEL, "{command}");
    }
}

/// Covers QUICKFIND-018 and QUICKFIND-038: what is typed inside the block belongs to it, what is typed directly before it or elsewhere does not.
#[test]
fn current_block_when_its_text_is_edited_should_keep_to_it() {
    let text = source();
    let longer = ADD.replace("cart.Add(name)", "/* cart */cart.Add(name)");
    for (offset, expected) in [(range_of("cart.Add(name)", &text).start, longer.as_str()), (range_of(ADD, &text).start, ADD), (0, ADD)] {
        // Arrange
        let shell = opened_at(range_of("string name", &text).start).expect("the workbench opens");
        choose(&shell, "place", "current-block");
        place_caret(&shell, offset);

        // Act
        shell.run("editor.insert-text", &[("text", "/* cart */")]);
        shell.settle();

        // Assert
        assert_eq!(cart_count(&shell.text()), cart_count(&text) + 1, "typed at {offset}");
        assert_eq!(searched(&shell), in_block(expected, &shell.text()), "typed at {offset}");
    }
}

/// Covers QUICKFIND-038: when all of the block is deleted, nothing is found and it stays, until the next step or Ctrl+F takes the block at the caret.
#[test]
fn current_block_when_it_is_deleted_should_stay_until_the_next_step() {
    for command in ["quick-find.find-next", "edit.quick-find"] {
        // Arrange
        let text = source();
        let add = range_of(ADD, &text);
        let mut shell = opened_at(add.start + 20).expect("the workbench opens");
        choose(&shell, "place", "current-block");
        select(&shell, add.end, add.start);
        shell.focus(Place::Document);

        // Act
        shell.run("edit.delete", &[]);
        shell.settle();
        let [place, _, count] = searched(&shell);
        shell.run(command, &[]);
        shell.settle();

        // Assert
        assert_eq!(shell.text(), text.replace(ADD, ""), "{command}");
        assert_eq!((place, count), (json!("current-block"), json!(0)), "{command}");
        assert_eq!(searched(&shell), in_block(&class().replace(ADD, ""), &shell.text()), "{command}");
        assert_eq!(block_label(&shell), "Current block (Cart)", "{command}");
    }
}

/// Covers QUICKFIND-030 and QUICKFIND-038: a long label is cut off in the control, which keeps its place and its size. The open list is as wide as the whole
/// label needs.
#[test]
fn place_when_the_label_is_long_should_be_cut_off_in_the_box_and_not_in_the_list() {
    // Arrange
    let mut shell = opened_at(range_of("int cart, string name", &source()).start).expect("the workbench opens");
    let before = shell.window.debug_bounds(PLACE).expect("the control is drawn");

    // Act
    let outcome = choose(&shell, "place", "current-block");
    let after = shell.window.debug_bounds(PLACE);
    shell.click(PLACE);
    shell.settle();

    // Assert
    assert_eq!((outcome, after), (CommandOutcome::Completed, Some(before)));
    let list = shell.window.debug_bounds(PLACE_LIST).expect("the list is open");
    let row = shell.window.debug_bounds(BLOCK_ROW).expect("the list has a row for the block");
    assert!(list.size.width > before.size.width, "{list:?} below {before:?}");
    assert!(row.left() >= list.left() && row.right() <= list.right(), "{row:?} in {list:?}");
}

/// Covers QUICKFIND-017, QUICKFIND-034 and QUICKFIND-038: Find All lists the matches of the area only and names it as the place. Refresh searches where the
/// area has moved to.
#[test]
fn find_all_when_a_part_of_the_document_is_searched_should_list_and_refresh_that_part() {
    for (place, label) in [("selection", "Selection"), ("current-block", ADD_LABEL)] {
        // Arrange
        let before = source();
        let area = range_of(ADD, &before);
        let shell = opened_at(area.start + 20).expect("the workbench opens");
        if place == "selection" {
            select(&shell, area.start, area.end);
        }
        let chosen = choose(&shell, "place", place);

        // Act
        shell.run("quick-find.find-all", &[]);
        shell.settle();
        let found = results(&shell, label);
        place_caret(&shell, 0);
        shell.run("editor.insert-text", &[("text", "// cart\n")]);
        shell.settle();
        shell.run("find-in-files.refresh", &[]);
        shell.settle();

        // Assert
        assert_eq!((chosen, found), (CommandOutcome::Completed, (lines_with_cart(ADD, &before), true)), "{place}");
        assert_eq!(results(&shell, label), (lines_with_cart(ADD, &shell.text()), true), "{place}");
    }
}
