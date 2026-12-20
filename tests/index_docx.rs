//! A document of Word read for its headings, its paragraphs and its
//! tables, and cut into chunks. The file of the tests is written part
//! by part by `common::docx_file`.

mod common;

use aildb::index::chunk::Limits;
use aildb::index::docx::{self, Block};
use aildb::index::extract::{self, Place};
use common::{docx_file, docx_h as h, docx_p as p, docx_table as table};

fn heading(text: &str) -> Block {
    Block::Heading(text.to_string())
}

fn paragraph(text: &str) -> Block {
    Block::Paragraph(text.to_string())
}

fn rows(rows: &[&[&str]]) -> Block {
    Block::Table(
        rows.iter()
            .map(|r| r.iter().map(|c| c.to_string()).collect())
            .collect(),
    )
}

/// A letter with two sections, the second with a table.
fn letter() -> String {
    [
        p("Before any heading."),
        h("The zebra"),
        p("It has stripes."),
        p("It lives in Africa & eats grass."),
        h("The tools"),
        p("A list of them:"),
        table(&[
            &["Tool", "Use"],
            &["Hammer", "Drives a nail"],
            &["Saw", "Cuts wood"],
        ]),
        p("After the table."),
    ]
    .concat()
}

#[test]
fn the_blocks_of_a_document_in_their_order() {
    let read = docx::blocks(&docx_file(&letter())).unwrap();
    assert_eq!(
        read,
        [
            paragraph("Before any heading."),
            heading("The zebra"),
            paragraph("It has stripes."),
            paragraph("It lives in Africa & eats grass."),
            heading("The tools"),
            paragraph("A list of them:"),
            rows(&[
                &["Tool", "Use"],
                &["Hammer", "Drives a nail"],
                &["Saw", "Cuts wood"]
            ]),
            paragraph("After the table."),
        ]
    );
}

#[test]
fn what_a_paragraph_and_a_cell_are_made_of() {
    let body = [
        // runs, a tab, a line break, a reference by its number, a
        // text that was deleted and the code of a field
        r#"<w:p><w:r><w:t xml:space="preserve">one </w:t></w:r><w:r><w:t>two</w:t><w:tab/><w:t>three</w:t><w:br/><w:t>four &#233;&#x41;&lt;</w:t></w:r><w:del><w:r><w:delText>gone</w:delText></w:r></w:del><w:r><w:instrText>PAGE</w:instrText></w:r></w:p>"#.to_string(),
        // a paragraph without text is no block
        "<w:p/>".to_string(),
        "<w:p><w:pPr><w:pStyle w:val=\"Normal\"/></w:pPr></w:p>".to_string(),
        // a heading by a level of the outline, and the level of the
        // text of the body, which is none
        r#"<w:p><w:pPr><w:outlineLvl w:val="1"/></w:pPr><w:r><w:t>By its level</w:t></w:r></w:p>"#.to_string(),
        r#"<w:p><w:pPr><w:outlineLvl w:val="9"/></w:pPr><w:r><w:t>Of the body</w:t></w:r></w:p>"#.to_string(),
        // a text box: its paragraphs are of the paragraph they are
        // in, once, and not what is kept for an older program
        r#"<w:p><w:r><w:t>outside</w:t></w:r><w:r><mc:AlternateContent><mc:Choice><w:txbxContent><w:p><w:r><w:t>in the box</w:t></w:r></w:p></w:txbxContent></mc:Choice><mc:Fallback><w:txbxContent><w:p><w:r><w:t>in the box</w:t></w:r></w:p></w:txbxContent></mc:Fallback></mc:AlternateContent></w:r></w:p>"#.to_string(),
        // a cell of two paragraphs, one of nothing, a table within a
        // cell, and a row of nothing
        format!(
            "<w:tbl><w:tr><w:tc>{}{}</w:tc><w:tc/><w:tc>{}</w:tc></w:tr><w:tr><w:tc><w:p/></w:tc></w:tr></w:tbl>",
            p("first"),
            p("second"),
            table(&[&["inner", "table"]])
        ),
        // a table without text is no block
        "<w:tbl><w:tr><w:tc><w:p/></w:tc></w:tr></w:tbl>".to_string(),
    ]
    .concat();
    let read = docx::blocks(&docx_file(&body)).unwrap();
    assert_eq!(
        read,
        [
            paragraph("one two three four éA<"),
            heading("By its level"),
            paragraph("Of the body"),
            paragraph("outside in the box"),
            rows(&[&["first second", "", "inner table"], &[""]]),
        ]
    );
}

#[test]
fn the_words_of_a_paragraph_are_those_of_the_document() {
    let body = [
        // a hyphen that no line is broken at is a hyphen, within a
        // run and between two
        r#"<w:p><w:r><w:t>AC</w:t><w:noBreakHyphen/><w:t>245</w:t></w:r><w:r><w:t xml:space="preserve"> and BD</w:t></w:r><w:r><w:noBreakHyphen/></w:r><w:r><w:t>7</w:t></w:r></w:p>"#,
        // runs that follow one another are one word, as a word of
        // which a part is in another type is
        r#"<w:p><w:r><w:t>AC</w:t></w:r><w:r><w:rPr><w:b/></w:rPr><w:t>245</w:t></w:r><w:r><w:t>x</w:t></w:r></w:p>"#,
        // a hyphen where a line may be broken is none of the word
        r#"<w:p><w:r><w:t>recon</w:t><w:softHyphen/><w:t>ciliation</w:t></w:r></w:p>"#,
        // a text box between two runs: its words are apart from
        // those before it and from those after it
        r#"<w:p><w:r><w:t>Before</w:t></w:r><w:r><mc:AlternateContent><mc:Choice><w:txbxContent><w:p><w:r><w:t>Inside</w:t></w:r></w:p></w:txbxContent></mc:Choice></mc:AlternateContent></w:r><w:r><w:t>After</w:t></w:r></w:p>"#,
        // a box of two paragraphs, and one of a paragraph of nothing
        r#"<w:p><w:r><w:t>Before</w:t></w:r><w:r><w:txbxContent><w:p><w:r><w:t>one</w:t></w:r></w:p><w:p><w:r><w:t>two</w:t></w:r></w:p></w:txbxContent></w:r><w:r><w:t>After</w:t></w:r><w:r><w:txbxContent><w:p/></w:txbxContent></w:r><w:r><w:t>wards</w:t></w:r></w:p>"#,
        // a hyphen of a run that was deleted is deleted with it
        r#"<w:p><w:r><w:t>kept</w:t></w:r><w:del w:id="1" w:author="a"><w:r><w:delText>gone</w:delText><w:noBreakHyphen/><w:delText>too</w:delText></w:r></w:del><w:r><w:t>on</w:t></w:r></w:p>"#,
    ]
    .concat();
    let read = docx::blocks(&docx_file(&body)).unwrap();
    assert_eq!(
        read,
        [
            paragraph("AC-245 and BD-7"),
            paragraph("AC245x"),
            paragraph("reconciliation"),
            paragraph("Before Inside After"),
            paragraph("Before one two Afterwards"),
            paragraph("kepton"),
        ]
    );
    // and so is the text of a chunk
    let (chunks, _) = docx::cut(&read[..1], Limits::default());
    assert_eq!(chunks[0].text, "AC-245 and BD-7\n");
}

/// A row of a table that has these cells, and that was deleted while
/// the changes are kept if `deleted` says so.
fn table_row(cells: &[&str], deleted: bool) -> String {
    let mark = match deleted {
        true => r#"<w:trPr><w:del w:id="1" w:author="a" w:date="2026-12-15T08:00:00Z"/></w:trPr>"#,
        false => "",
    };
    let cells: String = cells
        .iter()
        .map(|c| format!("<w:tc>{}</w:tc>", p(c)))
        .collect();
    format!("<w:tr>{mark}{cells}</w:tr>")
}

#[test]
fn a_row_that_was_deleted_is_no_row_of_its_table() {
    // a row of the data
    let body = format!(
        "<w:tbl>{}{}{}</w:tbl>",
        table_row(&["Status"], false),
        table_row(&["Withdrawn"], true),
        table_row(&["Approved"], false)
    );
    let read = docx::blocks(&docx_file(&body)).unwrap();
    assert_eq!(read, [rows(&[&["Status"], &["Approved"]])]);
    let (chunks, places) = docx::cut(&read, Limits::default());
    assert_eq!(
        said(&chunks, &places),
        [("Status\nApproved\n", 1, 1, "", Some((1, 1, 2)))]
    );

    // the first row: the headings of the columns are the first row
    // that the table still has
    let many: Vec<String> = (1..=9).map(|n| format!("row {n}")).collect();
    let mut body = String::from("<w:tbl>");
    body.push_str(&table_row(&["Former name", "Former count"], true));
    body.push_str(&table_row(&["Name", "Count"], false));
    for (n, name) in many.iter().enumerate() {
        body.push_str(&table_row(&[name, &n.to_string()], false));
    }
    body.push_str("</w:tbl>");
    let read = docx::blocks(&docx_file(&body)).unwrap();
    let limits = Limits {
        lines: 4,
        bytes: 1500,
    };
    let (chunks, _) = docx::cut(&read, limits);
    assert_eq!(chunks.len(), 3);
    assert!(chunks.iter().all(|c| c.text.starts_with("Name | Count\n")));
    assert!(chunks.iter().all(|c| !c.text.contains("Former")));

    // a table of which every row was deleted is no block, and a row
    // whose former properties alone say so is one still
    let body = format!(
        "<w:tbl>{}</w:tbl><w:tbl><w:tr><w:trPr><w:trPrChange><w:trPr><w:del/></w:trPr></w:trPrChange></w:trPr><w:tc>{}</w:tc></w:tr></w:tbl>",
        table_row(&["gone"], true),
        p("kept")
    );
    let read = docx::blocks(&docx_file(&body)).unwrap();
    assert_eq!(read, [rows(&[&["kept"]])]);
}

/// A cell of a table with this text, deleted while the changes are
/// kept if `deleted` says so: its properties have the mark.
fn table_cell(text: &str, deleted: bool) -> String {
    let mark = match deleted {
        true => {
            r#"<w:tcPr><w:tcW w:w="2000" w:type="dxa"/><w:cellDel w:id="1" w:author="a" w:date="2026-12-15T08:00:00Z"/></w:tcPr>"#
        }
        false => r#"<w:tcPr><w:tcW w:w="2000" w:type="dxa"/></w:tcPr>"#,
    };
    format!("<w:tc>{mark}{}</w:tc>", p(text))
}

#[test]
fn a_cell_that_was_deleted_is_no_cell_of_its_row() {
    // a column that was deleted beside one that is kept, and one
    // after it: the cells of the row that are left are its cells
    let mut body = String::from("<w:tbl>");
    for (name, was, now) in [
        ("Name", "Previous salary", "Salary"),
        ("Ana", "12345", "23456"),
        ("Rui", "34567", "45678"),
    ] {
        body.push_str("<w:tr>");
        body.push_str(&table_cell(name, false));
        body.push_str(&table_cell(was, true));
        body.push_str(&table_cell(now, false));
        body.push_str("</w:tr>");
    }
    body.push_str("</w:tbl>");
    let read = docx::blocks(&docx_file(&body)).unwrap();
    assert_eq!(
        read,
        [rows(&[
            &["Name", "Salary"],
            &["Ana", "23456"],
            &["Rui", "45678"]
        ])]
    );
    // the text of the chunks, which is what a model is given and what
    // a search gives back, has nothing of the column
    let (chunks, places) = docx::cut(&read, Limits::default());
    assert_eq!(
        said(&chunks, &places),
        [(
            "Name | Salary\nAna | 23456\nRui | 45678\n",
            1,
            1,
            "",
            Some((1, 1, 3))
        )]
    );
    let limits = Limits {
        lines: 1,
        bytes: 1500,
    };
    let (chunks, _) = docx::cut(&read, limits);
    assert_eq!(chunks.len(), 2);
    assert!(chunks.iter().all(|c| c.text.starts_with("Name | Salary\n")));
    assert!(
        chunks
            .iter()
            .all(|c| !c.text.contains("Previous") && !c.text.contains("12345"))
    );

    // a cell whose former properties alone have the mark is a cell
    // still, and so is the cell after one that was deleted
    let changed = format!(
        r#"<w:tc><w:tcPr><w:tcPrChange w:id="2" w:author="a"><w:tcPr><w:cellDel w:id="3" w:author="a"/></w:tcPr></w:tcPrChange></w:tcPr>{}</w:tc>"#,
        p("kept")
    );
    let body = format!(
        "<w:tbl><w:tr>{}{changed}{}</w:tr></w:tbl>",
        table_cell("gone", true),
        table_cell("after", false)
    );
    let read = docx::blocks(&docx_file(&body)).unwrap();
    assert_eq!(read, [rows(&[&["kept", "after"]])]);

    // a table within a cell that was deleted is of no cell, and the
    // mark of a cell of a table within a cell is not that of the
    // cell the table is in
    let inner = format!(
        "<w:tbl><w:tr>{}{}</w:tr></w:tbl>",
        table_cell("inner gone", true),
        table_cell("inner kept", false)
    );
    let body = format!(
        r#"<w:tbl><w:tr><w:tc><w:tcPr><w:cellDel w:id="4" w:author="a"/></w:tcPr>{}{inner}</w:tc><w:tc>{}{inner}</w:tc></w:tr></w:tbl>"#,
        p("outer gone"),
        p("outer kept")
    );
    let read = docx::blocks(&docx_file(&body)).unwrap();
    assert_eq!(read, [rows(&[&["outer kept inner kept"]])]);

    // a row of which every cell was deleted is no row of its table,
    // and a table that has no other row is no block
    let body = format!(
        "<w:tbl><w:tr>{}{}</w:tr><w:tr>{}</w:tr></w:tbl><w:tbl><w:tr>{}</w:tr></w:tbl>",
        table_cell("gone", true),
        table_cell("gone too", true),
        table_cell("the first row", false),
        table_cell("gone", true)
    );
    let read = docx::blocks(&docx_file(&body)).unwrap();
    assert_eq!(read, [rows(&[&["the first row"]])]);
}

/// A paragraph that has this text, then a text box with this within
/// it, then a last text.
fn boxed(before: &str, within: &str, after: &str) -> String {
    format!(
        "<w:p><w:r><w:t>{before}</w:t></w:r><w:r><mc:AlternateContent><mc:Choice><w:txbxContent>{within}</w:txbxContent></mc:Choice></mc:AlternateContent></w:r><w:r><w:t>{after}</w:t></w:r></w:p>"
    )
}

#[test]
fn a_table_in_a_text_box_is_what_is_left_of_it() {
    // a cell and a row that were deleted are no text of the paragraph
    // the box is in
    let body = format!(
        "<w:p><w:r><w:txbxContent><w:tbl><w:tr>{}{}</w:tr>{}</w:tbl></w:txbxContent></w:r></w:p>",
        table_cell("Kept", false),
        table_cell("Removed", true),
        table_row(&["Withdrawn"], true)
    );
    let read = docx::blocks(&docx_file(&body)).unwrap();
    assert_eq!(read, [paragraph("Kept")]);
    // and no chunk has their words
    let (chunks, places) = docx::cut(&read, Limits::default());
    assert_eq!(said(&chunks, &places), [("Kept\n", 1, 1, "", None)]);

    // the same table in the body and in a box: the same cells are left
    let deleted = format!(
        "<w:tbl><w:tr>{}{}{}</w:tr><w:tr>{}{}{}</w:tr>{}</w:tbl>",
        table_cell("Name", false),
        table_cell("RemovedHeading", true),
        table_cell("Salary", false),
        table_cell("Ana", false),
        table_cell("RemovedValue", true),
        table_cell("23456", false),
        table_row(&["RemovedRow", "34567"], true)
    );
    let body = [deleted.clone(), boxed("Before", &deleted, "After")].concat();
    let read = docx::blocks(&docx_file(&body)).unwrap();
    assert_eq!(
        read,
        [
            rows(&[&["Name", "Salary"], &["Ana", "23456"]]),
            // the cells of the table are words of the paragraph, apart
            // from one another and from the words around the box
            paragraph("Before Name Salary Ana 23456 After"),
        ]
    );

    // a row of which every cell was deleted, and a table of which
    // nothing is left: the words around the box are apart all the same
    let gone = format!(
        "<w:tbl><w:tr>{}</w:tr>{}</w:tbl>",
        table_cell("gone", true),
        table_row(&["gone too"], true)
    );
    let read = docx::blocks(&docx_file(&boxed("Before", &gone, "After"))).unwrap();
    assert_eq!(read, [paragraph("Before After")]);
    // and a paragraph that has nothing else is no block
    let alone = format!("<w:p><w:r><w:txbxContent>{gone}</w:txbxContent></w:r></w:p>");
    let read = docx::blocks(&docx_file(&alone)).unwrap();
    assert_eq!(read, []);

    // paragraphs and a table in one box, in their order
    let within = [p("above"), table(&[&["a", "b"], &["c", "d"]]), p("below")].concat();
    let read = docx::blocks(&docx_file(&boxed("Before", &within, "After"))).unwrap();
    assert_eq!(read, [paragraph("Before above a b c d below After")]);

    // a table within a cell of the table of a box: the cells that were
    // deleted of either are left out, and all that is in them
    let inner = format!(
        "<w:tbl><w:tr>{}{}</w:tr></w:tbl>",
        table_cell("inner gone", true),
        table_cell("inner kept", false)
    );
    let outer = format!(
        r#"<w:tbl><w:tr><w:tc><w:tcPr><w:cellDel w:id="4" w:author="a"/></w:tcPr>{}{inner}</w:tc><w:tc>{}{inner}</w:tc></w:tr></w:tbl>"#,
        p("outer gone"),
        p("outer kept")
    );
    let read = docx::blocks(&docx_file(&boxed("Before", &outer, "After"))).unwrap();
    assert_eq!(read, [paragraph("Before outer kept inner kept After")]);

    // a box with a table in a cell of a table of the body: what is left
    // of the table of the box is of the text of that cell, and the
    // mark of a cell of the box is not that of the cell the box is in
    let cell = boxed(
        "in the cell",
        &format!(
            "<w:tbl><w:tr>{}{}</w:tr></w:tbl>",
            table_cell("boxed gone", true),
            table_cell("boxed kept", false)
        ),
        "after the box",
    );
    let body = format!(
        "<w:tbl><w:tr><w:tc>{cell}</w:tc>{}</w:tr><w:tr>{}<w:tc>{cell}</w:tc></w:tr></w:tbl>",
        table_cell("beside", false),
        table_cell("below", false),
    );
    let read = docx::blocks(&docx_file(&body)).unwrap();
    let text = "in the cell boxed kept after the box";
    assert_eq!(read, [rows(&[&[text, "beside"], &["below", text]])]);
    // and a box in a cell that was deleted is deleted with it
    let body = format!(
        r#"<w:tbl><w:tr><w:tc><w:tcPr><w:cellDel w:id="5" w:author="a"/></w:tcPr>{cell}</w:tc>{}</w:tr></w:tbl>"#,
        table_cell("beside", false)
    );
    let read = docx::blocks(&docx_file(&body)).unwrap();
    assert_eq!(read, [rows(&[&["beside"]])]);

    // a heading with a box: the style of a paragraph of a cell of the
    // box is not that of the paragraph the box is in, nor the other
    // way
    let styled_cell = format!(
        "<w:tbl><w:tr><w:tc>{}</w:tc></w:tr></w:tbl>",
        h("in a cell")
    );
    let body = [
        boxed("A text", &styled_cell, "of the body"),
        format!(
            r#"<w:p><w:pPr><w:pStyle w:val="Ttulo1"/></w:pPr><w:r><w:t>A heading</w:t></w:r><w:r><w:txbxContent>{}</w:txbxContent></w:r></w:p>"#,
            table(&[&["with a table"]])
        ),
    ]
    .concat();
    let read = docx::blocks(&docx_file(&body)).unwrap();
    assert_eq!(
        read,
        [
            paragraph("A text in a cell of the body"),
            heading("A heading with a table"),
        ]
    );

    // a table that does not end in its box is no document
    let cut = common::zip_file(&[(
        "word/document.xml",
        b"<w:document><w:body><w:p><w:r><w:txbxContent><w:tbl><w:tr><w:tc><w:p><w:r><w:t>a</w:t></w:r></w:p></w:tc></w:tr></w:txbxContent></w:r></w:p></w:body></w:document>",
    )]);
    assert_eq!(docx::blocks(&cut), None);
}

#[test]
fn the_former_properties_of_a_paragraph_are_not_its_properties() {
    let body = [
        // a heading that was made text of the body: by its style,
        // and by a level of the outline
        r#"<w:p><w:pPr><w:pStyle w:val="Normal"/><w:pPrChange w:id="1" w:author="a"><w:pPr><w:pStyle w:val="Ttulo1"/></w:pPr></w:pPrChange></w:pPr><w:r><w:t>Once a heading</w:t></w:r></w:p>"#,
        r#"<w:p><w:pPr><w:pPrChange w:id="2" w:author="a"><w:pPr><w:outlineLvl w:val="0"/></w:pPr></w:pPrChange></w:pPr><w:r><w:t>Once of the outline</w:t></w:r></w:p>"#,
        // and a text of the body that was made a heading
        r#"<w:p><w:pPr><w:pStyle w:val="Ttulo1"/><w:pPrChange w:id="3" w:author="a"><w:pPr><w:pStyle w:val="Normal"/></w:pPr></w:pPrChange></w:pPr><w:r><w:t>A heading now</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:t>Under it.</w:t></w:r></w:p>"#,
    ]
    .concat();
    let read = docx::blocks(&docx_file(&body)).unwrap();
    assert_eq!(
        read,
        [
            paragraph("Once a heading"),
            paragraph("Once of the outline"),
            heading("A heading now"),
            paragraph("Under it."),
        ]
    );
    // no chunk begins with what is no heading any more
    let (chunks, places) = docx::cut(&read, Limits::default());
    assert_eq!(
        said(&chunks, &places),
        [
            ("Once a heading\nOnce of the outline\n", 1, 2, "", None),
            ("A heading now\nUnder it.\n", 3, 4, "A heading now", None),
        ]
    );
}

#[test]
fn what_is_no_document() {
    assert_eq!(docx::blocks(b""), None);
    assert_eq!(docx::blocks(b"PK\x03\x04 nothing"), None);
    let other = common::zip_file(&[("a.txt", b"a text")]);
    assert_eq!(docx::blocks(&other), None);
    // one whose XML does not end, within a paragraph and after one
    let cut = common::zip_file(&[("word/document.xml", b"<w:document><w:body><w:p><w:r><w:t>a")]);
    assert_eq!(docx::blocks(&cut), None);
    let bad = common::zip_file(&[("word/document.xml", b"<w:document><w:body></w:p>")]);
    assert_eq!(docx::blocks(&bad), None);
    // one that ends where an element ends, with the body and the
    // document still open: after a paragraph, after a table, and
    // after the body
    for ended in [
        format!("<w:document><w:body>{}", p("a whole paragraph")),
        format!(
            "<w:document><w:body>{}{}",
            p("above"),
            table(&[&["a", "b"]])
        ),
        format!("<w:document><w:body>{}</w:body>", p("a whole paragraph")),
    ] {
        let cut = common::zip_file(&[("word/document.xml", ended.as_bytes())]);
        assert_eq!(docx::blocks(&cut), None, "{ended}");
        assert_eq!(
            extract::extract("a.docx", &cut, Limits::default()),
            Err("it cannot be read as a document of Word".to_string()),
            "{ended}"
        );
    }
    // XML that ends and is no document: another root, and no body
    for other in [
        format!("<w:other><w:body>{}</w:body></w:other>", p("a")),
        format!("<w:document>{}</w:document>", p("a")),
        format!(
            "<w:document><w:x><w:body>{}</w:body></w:x></w:document>",
            p("a")
        ),
    ] {
        let none = common::zip_file(&[("word/document.xml", other.as_bytes())]);
        assert_eq!(docx::blocks(&none), None, "{other}");
    }
    let empty = common::zip_file(&[("word/document.xml", b"<w:document><w:body/></w:document>")]);
    assert_eq!(docx::blocks(&empty).unwrap(), []);
    // one without styles: a heading is one by the name of its style
    let plain = common::zip_file(&[(
        "word/document.xml",
        br#"<w:document><w:body><w:p><w:pPr><w:pStyle w:val="Heading2"/></w:pPr><w:r><w:t>A</w:t></w:r></w:p><w:p><w:r><w:t>b</w:t></w:r></w:p></w:body></w:document>"#,
    )]);
    assert_eq!(
        docx::blocks(&plain).unwrap(),
        [heading("A"), paragraph("b")]
    );
    // and an empty document has no block
    assert_eq!(docx::blocks(&docx_file("")).unwrap(), []);
}

/// A document with this body and these styles, each the identifier
/// of a style and its name; with no styles, one without that part.
fn styled(styles: Option<&[(&str, &str)]>, body: &str) -> Vec<u8> {
    let document = format!("<w:document><w:body>{body}</w:body></w:document>");
    let mut parts: Vec<(&str, &[u8])> = vec![("word/document.xml", document.as_bytes())];
    let mut part = String::from("<w:styles>");
    for (id, name) in styles.unwrap_or_default() {
        part.push_str(&format!(
            r#"<w:style w:type="paragraph" w:styleId="{id}"><w:name w:val="{name}"/><w:basedOn w:val="Normal"/></w:style>"#
        ));
    }
    part.push_str("</w:styles>");
    if styles.is_some() {
        parts.push(("word/styles.xml", part.as_bytes()));
    }
    common::zip_file(&parts)
}

/// A paragraph in the style of this identifier.
fn in_style(id: &str, text: &str) -> String {
    format!(r#"<w:p><w:pPr><w:pStyle w:val="{id}"/></w:pPr><w:r><w:t>{text}</w:t></w:r></w:p>"#)
}

#[test]
fn a_heading_is_a_style_of_one_of_the_names_of_a_heading() {
    let styles: &[(&str, &str)] = &[
        ("Normal", "Normal"),
        ("Ttulo1", "heading 1"),
        ("H9", "HEADING 9"),
        ("Ttulo", "Title"),
        ("T", "title"),
        // names that begin as that of a heading and are none
        ("HeadingNotes", "Heading Notes"),
        ("H10", "heading 10"),
        ("H0", "heading 0"),
        ("H", "heading "),
        ("H1Char", "heading 1 Char"),
        ("Subtitle", "Subtitle"),
        // and identifiers that say a heading, of styles named otherwise
        ("HeadingNote", "Caption"),
        ("Heading1", "List"),
        ("Title", "Quote"),
    ];
    let body = [
        in_style("Ttulo1", "Revenue"),
        in_style("HeadingNotes", "Source: ledger"),
        p("The forecast"),
        in_style("H9", "The ninth"),
        in_style("Ttulo", "A title"),
        in_style("T", "Another title"),
        in_style("H10", "ten"),
        in_style("H0", "zero"),
        in_style("H", "no number"),
        in_style("H1Char", "of characters"),
        in_style("Subtitle", "below a title"),
        in_style("HeadingNote", "a caption"),
        in_style("Heading1", "of a list"),
        in_style("Title", "a quotation"),
        // a style that the part does not have
        in_style("Heading2", "unknown"),
    ]
    .concat();
    let read = docx::blocks(&styled(Some(styles), &body)).unwrap();
    assert_eq!(
        read,
        [
            heading("Revenue"),
            paragraph("Source: ledger"),
            paragraph("The forecast"),
            heading("The ninth"),
            heading("A title"),
            heading("Another title"),
            paragraph("ten"),
            paragraph("zero"),
            paragraph("no number"),
            paragraph("of characters"),
            paragraph("below a title"),
            paragraph("a caption"),
            paragraph("of a list"),
            paragraph("a quotation"),
            paragraph("unknown"),
        ]
    );
    // the forecast is under the heading still
    let (chunks, places) = docx::cut(&read[..3], Limits::default());
    assert_eq!(
        said(&chunks, &places),
        [(
            "Revenue\nSource: ledger\nThe forecast\n",
            1,
            3,
            "Revenue",
            None
        )]
    );

    // a part of styles that names no heading: the identifier of a
    // style says nothing, and a level of the outline does
    let body = [
        in_style("HeadingNote", "a caption"),
        in_style("Heading1", "no heading"),
        in_style("Title", "no title"),
        r#"<w:p><w:pPr><w:pStyle w:val="Heading1"/><w:outlineLvl w:val="0"/></w:pPr><w:r><w:t>By its level</w:t></w:r></w:p>"#.to_string(),
    ]
    .concat();
    let named: &[(&str, &str)] = &[("HeadingNote", "Caption")];
    for styles in [named, &[]] {
        let read = docx::blocks(&styled(Some(styles), &body)).unwrap();
        assert_eq!(
            read,
            [
                paragraph("a caption"),
                paragraph("no heading"),
                paragraph("no title"),
                heading("By its level"),
            ],
            "{styles:?}"
        );
    }

    // a package without the part: by the identifier
    let read = docx::blocks(&styled(None, &body)).unwrap();
    assert_eq!(
        read,
        [
            heading("a caption"),
            heading("no heading"),
            heading("no title"),
            heading("By its level"),
        ]
    );
    let read = docx::blocks(&styled(None, &in_style("Normal", "a text"))).unwrap();
    assert_eq!(read, [paragraph("a text")]);
}

/// The table of a chunk that is rows of one: its number, and the
/// first and the last row.
type Rows = Option<(u64, u32, u32)>;

/// What a chunk is: its text, its first and last block, the heading
/// it is under and the rows of its table.
type Said<'a> = (&'a str, usize, usize, &'a str, Rows);

fn said<'a>(chunks: &'a [aildb::index::chunk::Chunk], places: &'a [Place]) -> Vec<Said<'a>> {
    assert_eq!(chunks.len(), places.len());
    chunks
        .iter()
        .zip(places)
        .map(|(c, p)| match p {
            Place::Blocks { heading, table } => {
                (c.text.as_str(), c.start, c.end, heading.as_str(), *table)
            }
            other => panic!("{other:?} is no place of a document"),
        })
        .collect()
}

#[test]
fn a_chunk_is_the_paragraphs_under_a_heading_or_the_rows_of_a_table() {
    let read = docx::blocks(&docx_file(&letter())).unwrap();
    let (chunks, places) = docx::cut(&read, Limits::default());
    assert_eq!(
        said(&chunks, &places),
        [
            ("Before any heading.\n", 1, 1, "", None),
            (
                "The zebra\nIt has stripes.\nIt lives in Africa & eats grass.\n",
                2,
                4,
                "The zebra",
                None
            ),
            ("The tools\nA list of them:\n", 5, 6, "The tools", None),
            (
                "The tools\nTool | Use\nHammer | Drives a nail\nSaw | Cuts wood\n",
                7,
                7,
                "The tools",
                Some((1, 1, 3))
            ),
            ("The tools\nAfter the table.\n", 8, 8, "The tools", None),
        ]
    );
}

#[test]
fn headings_with_nothing_under_them_and_a_table_under_one() {
    let body = [
        h("Alone"),
        h("Above a table"),
        table(&[&["a", "b"], &["", ""], &["c", ""]]),
        table(&[&["x"]]),
        h("The last"),
    ]
    .concat();
    let read = docx::blocks(&docx_file(&body)).unwrap();
    let (chunks, places) = docx::cut(&read, Limits::default());
    assert_eq!(
        said(&chunks, &places),
        [
            ("Alone\n", 1, 1, "Alone", None),
            // the heading is of the range of the table under it; a
            // row of nothing is no line and the rows keep their
            // numbers; a cell of nothing at the end is not written
            (
                "Above a table\na | b\nc\n",
                2,
                3,
                "Above a table",
                Some((1, 1, 3))
            ),
            ("Above a table\nx\n", 4, 4, "Above a table", Some((2, 1, 1))),
            ("The last\n", 5, 5, "The last", None),
        ]
    );
}

#[test]
fn many_paragraphs_and_many_rows_are_several_chunks() {
    let mut body = h("Notes");
    for n in 1..=9 {
        body.push_str(&p(&format!("paragraph number {n}")));
    }
    let many: Vec<[String; 2]> = (1..=9)
        .map(|n| [format!("row {n}"), n.to_string()])
        .collect();
    let mut all: Vec<Vec<&str>> = vec![vec!["Name", "Count"]];
    all.extend(many.iter().map(|r| vec![r[0].as_str(), r[1].as_str()]));
    let refs: Vec<&[&str]> = all.iter().map(Vec::as_slice).collect();
    body.push_str(&table(&refs));
    let read = docx::blocks(&docx_file(&body)).unwrap();
    let limits = Limits {
        lines: 4,
        bytes: 1500,
    };
    let (chunks, places) = docx::cut(&read, limits);
    let all = said(&chunks, &places);
    let ranges: Vec<(usize, usize, Rows)> = all.iter().map(|s| (s.1, s.2, s.4)).collect();
    assert_eq!(
        ranges,
        [
            // the heading is the block 1, and of the first chunk
            (1, 5, None),
            (6, 9, None),
            (10, 10, None),
            // the table is the block 11; its first row is in every
            // chunk and in the range of the first
            (11, 11, Some((1, 1, 5))),
            (11, 11, Some((1, 6, 9))),
            (11, 11, Some((1, 10, 10))),
        ]
    );
    assert!(
        all.iter()
            .all(|s| s.0.starts_with("Notes\n") && s.3 == "Notes")
    );
    assert_eq!(
        all[1].0,
        "Notes\nparagraph number 5\nparagraph number 6\nparagraph number 7\nparagraph number 8\n"
    );
    assert_eq!(all[5].0, "Notes\nName | Count\nrow 9 | 9\n");

    // by the bytes: no chunk is longer, and a paragraph of more than
    // a chunk is cut
    let long = "word ".repeat(60);
    let body = [h("Notes"), p(&long), p("the end")].concat();
    let read = docx::blocks(&docx_file(&body)).unwrap();
    let limits = Limits {
        lines: 40,
        bytes: 100,
    };
    let (chunks, places) = docx::cut(&read, limits);
    assert!(chunks.len() > 3);
    assert!(chunks.iter().all(|c| c.text.len() <= 100), "{chunks:?}");
    let all = said(&chunks, &places);
    assert_eq!((all[0].1, all[0].2), (1, 2));
    assert!(all[1..all.len() - 1].iter().all(|s| (s.1, s.2) == (2, 2)));
    assert_eq!(
        *all.last().unwrap(),
        ("Notes\nthe end\n", 3, 3, "Notes", None)
    );
    let again: String = all[..all.len() - 1]
        .iter()
        .map(|s| s.0.strip_prefix("Notes\n").unwrap().trim_end_matches('\n'))
        .collect();
    assert_eq!(again, long.trim_end());
}

#[test]
fn a_heading_too_long_to_repeat_is_in_one_chunk_under_it() {
    // 42 bytes with its line feed: more than half of a chunk of 64
    // bytes, and less than half of one of 128
    let long = "Fiscal reconciliation of hotels in Lisbon";
    let small = Limits {
        lines: 40,
        bytes: 64,
    };

    // above paragraphs: the heading is the first line of the first
    // chunk, and of no other
    let body = [
        h(long),
        p("First paragraph"),
        p("A second paragraph of the section"),
        p("And a third paragraph of it"),
    ]
    .concat();
    let read = docx::blocks(&docx_file(&body)).unwrap();
    let (chunks, places) = docx::cut(&read, small);
    assert_eq!(
        said(&chunks, &places),
        [
            (
                "Fiscal reconciliation of hotels in Lisbon\nFirst paragraph\n",
                1,
                2,
                long,
                None
            ),
            (
                "A second paragraph of the section\nAnd a third paragraph of it\n",
                3,
                4,
                long,
                None
            ),
        ]
    );
    // in a chunk that it is less than half of, it is repeated
    let wide = Limits {
        lines: 2,
        bytes: 128,
    };
    let (chunks, _) = docx::cut(&read, wide);
    assert_eq!(chunks.len(), 2);
    assert!(chunks.iter().all(|c| c.text.starts_with(long)));

    // above a table: the heading is a chunk alone before the chunks
    // of the table, whose rows keep their numbers
    let body = [
        h(long),
        table(&[&["Hotel", "Nights"], &["Avenida", "12"], &["Baixa", "7"]]),
        p("After the table"),
    ]
    .concat();
    let read = docx::blocks(&docx_file(&body)).unwrap();
    let (chunks, places) = docx::cut(&read, small);
    assert_eq!(
        said(&chunks, &places),
        [
            (
                "Fiscal reconciliation of hotels in Lisbon\n",
                1,
                1,
                long,
                None
            ),
            (
                "Hotel | Nights\nAvenida | 12\nBaixa | 7\n",
                2,
                2,
                long,
                Some((1, 1, 3))
            ),
            // and it is said once: not again above what follows
            ("After the table\n", 3, 3, long, None),
        ]
    );

    // paragraphs, then a table: once, above the paragraphs
    let body = [
        h(long),
        p("First paragraph"),
        table(&[&["Hotel", "Nights"], &["Avenida", "12"]]),
    ]
    .concat();
    let read = docx::blocks(&docx_file(&body)).unwrap();
    let (chunks, _) = docx::cut(&read, small);
    let all: Vec<&str> = chunks.iter().map(|c| c.text.as_str()).collect();
    assert_eq!(
        all,
        [
            "Fiscal reconciliation of hotels in Lisbon\nFirst paragraph\n",
            "Hotel | Nights\nAvenida | 12\n"
        ]
    );

    // one of more bytes than a chunk is cut as a paragraph is, and
    // its pieces give it back
    let longer = "heading ".repeat(20);
    let body = [h(&longer), p("under it")].concat();
    let read = docx::blocks(&docx_file(&body)).unwrap();
    let (chunks, places) = docx::cut(&read, small);
    assert!(chunks.iter().all(|c| c.text.len() <= 64), "{chunks:?}");
    let all = said(&chunks, &places);
    assert_eq!(
        *all.last().unwrap(),
        ("under it\n", 2, 2, longer.trim_end(), None)
    );
    assert!(all[..all.len() - 1].iter().all(|s| (s.1, s.2) == (1, 1)));
    let again: String = all[..all.len() - 1]
        .iter()
        .map(|s| s.0.trim_end_matches('\n'))
        .collect();
    assert_eq!(again, longer.trim_end());
}

#[test]
fn a_table_under_a_heading_too_long_to_repeat_has_the_headings_of_its_columns() {
    // 42 bytes with its line feed: more than half of a chunk of 64
    // bytes, so no chunk begins with it
    let long = "Fiscal reconciliation of hotels in Lisbon";
    let small = Limits {
        lines: 1,
        bytes: 64,
    };
    let hotels = rows(&[&["Hotel", "Nights"], &["Avenida", "12"], &["Baixa", "7"]]);

    // a table of several chunks: the heading is a chunk alone, and
    // every chunk of the table begins with its first row, as those of
    // a table under no heading do
    let blocks = [heading(long), hotels.clone()];
    let (chunks, places) = docx::cut(&blocks, small);
    assert_eq!(
        said(&chunks, &places),
        [
            (
                "Fiscal reconciliation of hotels in Lisbon\n",
                1,
                1,
                long,
                None
            ),
            // the record of a chunk says the whole heading still
            (
                "Hotel | Nights\nAvenida | 12\n",
                2,
                2,
                long,
                Some((1, 1, 2))
            ),
            ("Hotel | Nights\nBaixa | 7\n", 2, 2, long, Some((1, 3, 3))),
        ]
    );
    let (bare, _) = docx::cut(&blocks[1..], small);
    let under_none: Vec<&str> = bare.iter().map(|c| c.text.as_str()).collect();
    let under_long: Vec<&str> = chunks[1..].iter().map(|c| c.text.as_str()).collect();
    assert_eq!(under_long, under_none);

    // tables after a paragraph of the same section, where the heading
    // was said above the paragraph
    let blocks = [
        heading(long),
        paragraph("First paragraph"),
        hotels.clone(),
        paragraph("Between the two"),
        rows(&[&["City", "Rooms"], &["Porto", "40"], &["Faro", "9"]]),
    ];
    let (chunks, places) = docx::cut(&blocks, small);
    assert_eq!(
        said(&chunks, &places),
        [
            (
                "Fiscal reconciliation of hotels in Lisbon\n",
                1,
                1,
                long,
                None
            ),
            ("First paragraph\n", 2, 2, long, None),
            (
                "Hotel | Nights\nAvenida | 12\n",
                3,
                3,
                long,
                Some((1, 1, 2))
            ),
            ("Hotel | Nights\nBaixa | 7\n", 3, 3, long, Some((1, 3, 3))),
            ("Between the two\n", 4, 4, long, None),
            ("City | Rooms\nPorto | 40\n", 5, 5, long, Some((2, 1, 2))),
            ("City | Rooms\nFaro | 9\n", 5, 5, long, Some((2, 3, 3))),
        ]
    );

    // a heading that is repeated is above the headings of the columns
    // in every chunk, as before
    let wide = Limits {
        lines: 1,
        bytes: 128,
    };
    let (chunks, _) = docx::cut(&blocks[..3], wide);
    let all: Vec<&str> = chunks.iter().map(|c| c.text.as_str()).collect();
    assert_eq!(
        all,
        [
            "Fiscal reconciliation of hotels in Lisbon\nFirst paragraph\n",
            "Fiscal reconciliation of hotels in Lisbon\nHotel | Nights\nAvenida | 12\n",
            "Fiscal reconciliation of hotels in Lisbon\nHotel | Nights\nBaixa | 7\n",
        ]
    );

    // and headings of columns that are themselves half of a chunk are
    // a row as any other, under such a heading as under none
    let broad = rows(&[
        &["The name of the hotel", "The nights"],
        &["Avenida", "12"],
        &["Baixa", "7"],
    ]);
    let (chunks, _) = docx::cut(&[heading(long), broad], small);
    let all: Vec<&str> = chunks.iter().map(|c| c.text.as_str()).collect();
    assert_eq!(
        all,
        [
            "Fiscal reconciliation of hotels in Lisbon\n",
            "The name of the hotel | The nights\n",
            "Avenida | 12\n",
            "Baixa | 7\n",
        ]
    );
}

#[test]
fn what_is_half_of_a_chunk_with_its_line_feed_is_repeated_and_a_byte_more_is_not() {
    let small = Limits {
        lines: 1,
        bytes: 64,
    };
    // the headings of the columns of a table: 31 bytes are 32 with
    // their line feed, half of a chunk of 64, and every chunk begins
    // with them; 32 are a byte more than half, and they are a row as
    // any other
    let half = "The name of hotel | Nights kept";
    let more = "The name of hotel | Nights spent";
    assert_eq!((half.len() + 1, more.len() + 1), (32, 33));
    let table = |headings: &str| {
        let cells: Vec<&str> = headings.split(" | ").collect();
        rows(&[&cells, &["Avenida", "12"], &["Baixa", "7"]])
    };
    let texts = |blocks: &[Block]| -> Vec<String> {
        let (chunks, _) = docx::cut(blocks, small);
        chunks.into_iter().map(|c| c.text).collect()
    };
    assert_eq!(
        texts(&[table(half)]),
        [
            format!("{half}\nAvenida | 12\n"),
            format!("{half}\nBaixa | 7\n")
        ]
    );
    assert_eq!(
        texts(&[table(more)]),
        [
            format!("{more}\n"),
            "Avenida | 12\n".into(),
            "Baixa | 7\n".into()
        ]
    );
    // the same under a heading that is too long to be repeated,
    // whose bytes are not counted against them
    let long = "Fiscal reconciliation of hotels in Lisbon";
    assert_eq!(
        texts(&[heading(long), table(half)]),
        [
            format!("{long}\n"),
            format!("{half}\nAvenida | 12\n"),
            format!("{half}\nBaixa | 7\n")
        ]
    );
    assert_eq!(
        texts(&[heading(long), table(more)]),
        [
            format!("{long}\n"),
            format!("{more}\n"),
            "Avenida | 12\n".into(),
            "Baixa | 7\n".into()
        ]
    );

    // and a heading: one of 32 bytes with its line feed begins every
    // chunk under it, and one of 33 is said once
    let half = "Hotels of Lisbon and their rate";
    let more = "Hotels of Lisbon and their rates";
    assert_eq!((half.len() + 1, more.len() + 1), (32, 33));
    let under = |name: &str| texts(&[heading(name), paragraph("First"), paragraph("Second")]);
    assert_eq!(
        under(half),
        [format!("{half}\nFirst\n"), format!("{half}\nSecond\n")]
    );
    assert_eq!(
        under(more),
        [format!("{more}\n"), "First\n".into(), "Second\n".into()]
    );
}

#[test]
fn the_reader_of_a_document() {
    let bytes = docx_file(&letter());
    let read = extract::extract("a/letter.docx", &bytes, Limits::default())
        .unwrap()
        .unwrap();
    assert_eq!(read.format, "docx");
    assert_eq!((read.chunks.len(), read.places.len()), (5, 5));
    // under the name of a workbook it is a document still
    let read = extract::extract("a/letter.xlsx", &bytes, Limits::default())
        .unwrap()
        .unwrap();
    assert_eq!(read.format, "docx");
    // a package that has the part of a document and cannot be read
    // as one gives nothing
    let none = common::zip_file(&[("word/document.xml", b"<w:document><w:body><w:p>")]);
    assert_eq!(
        extract::extract("a.docx", &none, Limits::default()),
        Err("it cannot be read as a document of Word".to_string())
    );
}
