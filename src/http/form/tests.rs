use crate::testing::{boolean, error, string};

fn request(kind: &str, body: &str) -> String {
    let body = body.replace('\r', "~");
    format!(
        "let request = Request {{ method: \"POST\", path: \"/\", query: \"\", query_params: {{}}, headers: {{ \"content-type\": {kind:?} }}, body: {body:?}.replace(\"~\", bytes([13]).to_string() ?? \"\"), bytes: bytes([]) }}\n"
    )
}

const KIND: &str = "multipart/form-data; boundary=\"cut here\"";

fn multipart(parts: &[(&str, &str)]) -> String {
    let mut body = String::new();
    for (head, value) in parts {
        body += &format!("--cut here\r\n{head}\r\n\r\n{value}\r\n");
    }
    body + "--cut here--\r\n"
}

#[test]
fn an_urlencoded_form_keeps_every_value_in_order() {
    let request = request(
        "application/x-www-form-urlencoded; charset=utf-8",
        "tag=a&name=Ada+L%C3%B6we&tag=b&empty&&=x",
    );
    assert_eq!(
        string(&format!("{request}\"${{request.form().fields}}\"")),
        r#"[["tag", "a"], ["name", "Ada Löwe"], ["tag", "b"], ["empty", ""], ["", "x"]]"#
    );
    assert_eq!(
        string(&format!(
            "{request}let form = request.form()\n\"${{form.get(\"tag\")}} ${{form.all(\"tag\")}} ${{form.get(\"none\")}} ${{form.files}}\""
        )),
        r#"b ["a", "b"] none []"#
    );
}

#[test]
fn a_multipart_form_gives_fields_and_files() {
    let body = multipart(&[
        (
            "Content-Disposition: form-data; name=\"title\"",
            "a\r\n--cut\r\nb",
        ),
        (
            "content-disposition: form-data; filename=\"C:\\photos\\my %22best%22; one.png\"; name=\"photo\"\r\nContent-Type: image/png",
            "\r\n\r\npixels",
        ),
        (
            "Content-Disposition: form-data; name=photo; filename=\"\"",
            "",
        ),
    ]);
    let request = request(KIND, &body);
    assert_eq!(
        string(&format!(
            "{request}let form = request.form()\nlet file = form.files[0]\n\"${{form.fields}} ${{file.name}} ${{file.file_name}} ${{file.type}} ${{file.size}} ${{form.files[1].type}} ${{form.files[1].size}}\""
        )),
        "[[\"title\", \"a\r\n--cut\r\nb\"]] photo my \"best\"; one.png image/png 10 application/octet-stream 0"
            .replace("\r", "\\r")
            .replace("\n", "\\n")
    );
    assert!(boolean(&format!(
        "{request}request.form().files[0].bytes().to_string() == \"~\\n~\\npixels\".replace(\"~\", bytes([13]).to_string() ?? \"\")"
    )));
}

#[test]
fn text_before_the_first_part_and_a_part_without_headers_end_are_told_apart() {
    let body = "ignored\r\n--cut here  \r\nContent-Disposition: form-data; name=\"a\"\r\n\r\n1\r\n--cut here--\r\nignored";
    let request = request(KIND, body);
    assert_eq!(
        string(&format!("{request}\"${{request.form().fields}}\"")),
        r#"[["a", "1"]]"#
    );
}

#[test]
fn an_upload_is_saved_where_the_program_says() {
    let body = multipart(&[(
        "Content-Disposition: form-data; name=\"photo\"; filename=\"../../a.txt\"",
        "hello",
    )]);
    let dir = std::env::temp_dir().join(format!("khipu-upload-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let source = format!(
        "{}for file in request.form().files {{\n    file.save(\"{}/${{file.file_name}}\")\n}}",
        request(KIND, &body),
        dir.display()
    );
    crate::testing::run(&source).unwrap();
    assert_eq!(std::fs::read_to_string(dir.join("a.txt")).unwrap(), "hello");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_form_that_cannot_be_read_says_why() {
    let field = "Content-Disposition: form-data; name=\"a\"";
    let whole = multipart(&[(field, "1"), (field, "23")]);
    let file = multipart(&[(
        "Content-Disposition: form-data; name=\"f\"; filename=\"f\"",
        "123",
    )]);
    for (kind, body, options, message) in [
        (
            "application/json",
            "{}",
            "{}",
            "the request does not hold a form, its content type is 'application/json'",
        ),
        (
            "",
            "",
            "{}",
            "the request does not hold a form, its content type is ''",
        ),
        (
            "multipart/form-data",
            "",
            "{}",
            "the form does not say what separates its parts",
        ),
        (KIND, "", "{}", "the form is broken: it has no parts"),
        (
            KIND,
            &whole[..whole.len() - 14],
            "{}",
            "the form is broken: the last part does not end",
        ),
        (
            KIND,
            "--cut here\r\nContent-Disposition: form-data; name=\"a\"",
            "{}",
            "the form is broken: the headers of a part do not end",
        ),
        (
            KIND,
            "--cut here\r\n\r\n1\r\n--cut here--",
            "{}",
            "the form is broken: a part has no name",
        ),
        (
            KIND,
            "--cut here!\r\n\r\n1\r\n--cut here--",
            "{}",
            "the form is broken: a part does not begin on a line of its own",
        ),
        (
            KIND,
            &whole,
            "{ max_parts: 1 }",
            "the form has more than 1 parts",
        ),
        (
            KIND,
            &whole,
            "{ max_field: 1 }",
            "the field 'a' of the form is larger than 1 bytes",
        ),
        (
            KIND,
            &file,
            "{ max_file: 2 }",
            "the file 'f' of the form is larger than 2 bytes",
        ),
        (
            "application/x-www-form-urlencoded",
            "a=1&b=2",
            "{ max_parts: 1 }",
            "the form has more than 1 parts",
        ),
        (
            KIND,
            &whole,
            "{ max_part: 1 }",
            "a form has no option 'max_part', the options are max_parts, max_field, max_file",
        ),
        (
            KIND,
            &whole,
            "{ max_parts: -1 }",
            "'max_parts' should be a whole number from 0 up, got -1",
        ),
    ] {
        let error = error(&format!(
            "{}request.form_with({options})",
            request(kind, body)
        ));
        assert_eq!((error.message.as_str(), error.line), (message, 2));
    }
}
