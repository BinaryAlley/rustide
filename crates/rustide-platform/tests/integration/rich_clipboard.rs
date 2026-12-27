//! Integration tests for the form that HTML has on the clipboard of Windows. Nothing here touches the clipboard of the desktop.

use rustide_platform::clipboard_html;

/// Returns the bytes of `html` from the place that its head gives for `start` to the one for `end`.
fn part<'html>(html: &'html str, start: &str, end: &str) -> Option<&'html str> {
    let place = |name: &str| html.lines().find_map(|line| line.strip_prefix(name)?.strip_prefix(':')?.parse::<usize>().ok());
    html.get(place(start)?..place(end)?)
}

/// Covers EDITOR-145: the head says in bytes where the document and the copied part begin and end, also with characters of several bytes.
#[test]
fn clipboard_html_when_made_should_say_where_the_fragment_is() {
    for fragment in ["<b>a</b>", "", "<span>äß\u{1F600}</span><br>x"] {
        // Act
        let html = clipboard_html(fragment);

        // Assert
        assert!(html.starts_with("Version:0.9\r\n"), "{html}");
        assert_eq!(part(&html, "StartFragment", "EndFragment"), Some(fragment), "{html}");
        let document = part(&html, "StartHTML", "EndHTML").unwrap_or_default();
        assert!(document.starts_with("<html>") && document.ends_with("</html>") && html.ends_with(document), "{html}");
        assert!(document.contains(&format!("<!--StartFragment-->{fragment}<!--EndFragment-->")), "{html}");
    }
}
