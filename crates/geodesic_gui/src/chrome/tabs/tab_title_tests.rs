use super::tab_document_title;

#[test]
fn tab_title_removes_only_the_compound_project_suffix() {
    assert_eq!(tab_document_title("diagram.geodesic.lisp"), "diagram");
    assert_eq!(
        tab_document_title("diagram.geodesic.lisp.txt"),
        "diagram.geodesic.lisp.txt",
    );
    assert_eq!(tab_document_title("diagram.lisp"), "diagram.lisp");
    assert_eq!(tab_document_title("geodesic.lisp"), "geodesic.lisp");
}
