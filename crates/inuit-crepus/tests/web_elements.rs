use inuit_crepus::lower_for_inuit;
use serde_json::{Value, json};

fn root(source: &str) -> Value {
    let mut ir: Value = serde_json::from_str(&lower_for_inuit(source).unwrap()).unwrap();
    assert_eq!(ir["version"], 7);
    assert_eq!(ir["root"].as_array().unwrap().len(), 1);
    ir["root"][0].take()
}

#[test]
fn landmarks_keep_their_tag_and_use_div_layout() {
    for tag in [
        "main", "header", "footer", "article", "aside", "nav", "form",
    ] {
        let mut expected = root("div #row flex flex-row gap-3\n  hr\n  br");
        expected["style"]["htmlTag"] = json!(tag);
        let actual = root(&format!(
            r#"<{tag} id="row" class="flex flex-row gap-3"><hr/><br/></{tag}>"#
        ));
        assert_eq!(actual, expected);
        assert_eq!(
            actual["children"][0],
            json!({"kind":"divider","axis":"row"})
        );
        assert_eq!(actual["children"][1]["content"], "\n");
    }
    assert_eq!(root("section")["spacing"], 8.0);
}

#[test]
fn standalone_and_inline_links_share_one_action_and_name_per_anchor() {
    let anchor =
        r#"<a href="/news?x=1" aria-label="Latest">New<span class="font-bold">s</span></a>"#;
    let alone = root(anchor);
    assert_eq!(alone["kind"], "text");
    let paragraph = root(&format!(
        r#"<p>Read<br/>the {anchor}<a href={{row.url}} aria-label={{row.title}}>archive</a>.</p>"#
    ));
    let parts = paragraph["parts"].as_array().unwrap();
    assert_eq!(parts[1]["value"], "\n");
    assert_eq!(parts[3..5], alone["parts"].as_array().unwrap()[..]);
    assert_eq!(parts[4]["style"]["fontWeight"], 700);
    for part in &parts[3..5] {
        assert_eq!(part["link"], "0");
        assert_eq!(part["onClick"], "/news?x=1");
        assert_eq!(part["ariaLabel"], "Latest");
    }
    assert_eq!(parts[5]["link"], "1");
    assert_eq!(parts[5]["onClick"], "{row.url}");
    assert_eq!(parts[5]["ariaLabel"], "{row.title}");
    assert!(parts[6].get("link").is_none());
    assert_eq!(
        root("a href=\"/ignored\" @click=\"read\"\n  \"News\"")["parts"][0]["onClick"],
        "read"
    );
}

#[test]
fn fields_keep_defaults_separate_from_writable_paths() {
    let form = root(
        r#"<form><label for="count">Count</label><input id="count" name="count" type="number" min="1" max="9" step="2" value="3" required aria-label="Count" aria-invalid="false" placeholder="How many?"/><hr/><button disabled>Send</button></form>"#,
    );
    let children = &form["children"];
    assert_eq!(children[0]["style"]["htmlFor"], "count");
    assert_eq!(
        children[1]["style"],
        json!({"id":"count", "formName":"count", "inputType":"number", "formMin":"1", "formMax":"9", "formStep":"2", "formValue":"3", "required":true, "ariaLabel":"Count"})
    );
    assert_eq!(children[1]["invalid"], false);
    assert_eq!(children[1]["placeholder"], "How many?");
    assert_eq!(children[1]["bind"], "");
    assert_eq!(children[3]["disabled"], true);
    let field = root(
        "input bind={draft.name} disabled={locked} required={must} aria-invalid={bad} placeholder={hint} value={initial}",
    );
    assert_eq!(field["bind"], "draft.name");
    assert_eq!(field["disabled"], "locked");
    assert_eq!(field["style"]["required"], "{must}");
    assert_eq!(field["invalid"], "{bad}");
    assert_eq!(field["placeholder"], "{hint}");
    assert_eq!(field["style"]["formValue"], "{initial}");
    assert_eq!(root("input type=PASSWORD")["secure"], true);
    let area = root("<textarea>Notes</textarea>");
    assert_eq!(area["multiline"], true);
    assert_eq!(area["style"]["formValue"], "Notes");
}

#[test]
fn colon_attributes_have_the_same_diagnostics_in_both_grammars() {
    for (tag, attrs, message) in [
        (
            "input",
            r#":placeholder="One" :placeholder="Two""#,
            "duplicate input attribute placeholder",
        ),
        (
            "textarea",
            ":required={first} required={second}",
            "duplicate textarea attribute required",
        ),
        (
            "input",
            "disabled={first} :disabled={second}",
            "duplicate input attribute disabled",
        ),
        ("form", r#":action="/save""#, "form attribute action"),
    ] {
        let error = |source: String| lower_for_inuit(&source).unwrap_err().to_string();
        let jsx = error(format!("<{tag} {attrs} />"));
        assert!(jsx.contains(message), "{jsx}");
        assert_eq!(error(format!("{tag} {attrs}")), jsx);
    }
    let field = root(r#"input :placeholder="{hint}" placeholder:text-[#ffaabb]"#);
    assert_eq!(field["label"], "{hint}");
    assert_eq!(field["placeholderColor"], "#ffaabb");
}

#[test]
fn unsupported_web_behavior_is_named_instead_of_discarded() {
    for (source, name) in [
        (r#"<form action="/save"/>"#, "action"),
        (r#"<input type="file"/>"#, "file"),
        (r#"<input checked/>"#, "checked"),
        (r#"<input name="a" name="b"/>"#, "name"),
        (r#"<textarea value="one">two</textarea>"#, "value"),
        (r#"<p><a href="/x" target="_blank">X</a></p>"#, "target"),
        (r#"<a href="/x"><a href="/y">Y</a></a>"#, "anchor"),
        (r#"<a>Missing</a>"#, "href"),
        ("<hr>children</hr>", "hr"),
        ("<p><br>children</br></p>", "br"),
    ] {
        let error = lower_for_inuit(source).unwrap_err().to_string();
        assert!(error.contains(name), "{source}: {error}");
    }
}
