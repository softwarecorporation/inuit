use inuit_crepus::{
    ReactScreen, lower_for_inuit, lower_html, lower_react, lower_svelte, lower_tsx,
};
use serde_json::json;

#[test]
fn image_sources_keep_live_paths_and_resolved_snapshots_distinct() {
    for tag in ["image", "img"] {
        for attr in ["href", "src"] {
            let jsx = format!("export default function Icon({{icon}}) {{ return <{tag} {attr}={{icon}} alt=\"Map\" />; }}");
            let tsx = jsx.replacen("{icon}", "{icon}: {icon: string}", 1);
            let components = [ReactScreen::parse(&jsx).unwrap(), ReactScreen::parse_tsx(&tsx).unwrap()];
            for name in ["path:v1:M 0 0 L 12 0 L 0 12 Z", "icons/map.png", "{literal}"] {
                let html = lower_html(&format!("<{tag} {attr}=\"{name}\" alt=\"Map\" />")).unwrap();
                let tree: serde_json::Value = serde_json::from_str(&html).unwrap();
                assert_eq!(tree["version"], 7);
                assert_eq!(tree["root"][0]["src"], name);
                assert_eq!(tree["root"][0]["alt"], "Map");
                for component in &components {
                    assert_eq!(component.render(&json!({"icon":name})).unwrap(), html);
                }
            }
            let svelte = lower_svelte(&format!("<{tag} {attr}={{row.icon}} />")).unwrap();
            assert_eq!(svelte, lower_for_inuit("img src={row.icon}").unwrap());
        }
    }
    assert_eq!(lower_html("<img href='map.png'>").unwrap(), lower_for_inuit("img src=\"map.png\"").unwrap());
    assert!(lower_svelte("<img href={get()} />").is_err());
    assert!(lower_html("<img href='map.png' src='other.png'>").is_err());
    assert!(lower_svelte("<image href={photo} src='other.png' />").is_err());
    let conflict = r#"export default function Icon({photo}) { return <img href={photo} src="other.png" />; }"#;
    assert!(lower_react(conflict, &json!({"photo":"map.png"})).is_err());
}

#[test]
fn html_document_fragment_and_typed_component_match_the_jsx_snapshot() {
    let data = serde_json::from_str(include_str!("../../../examples/react/card.json")).unwrap();
    let expected = lower_react(include_str!("../../../examples/react/card.jsx"), &data).unwrap();
    let document = include_str!("../../../examples/frontends/card.html");
    let fragment = document
        .split_once("<body>")
        .unwrap()
        .1
        .split_once("</body>")
        .unwrap()
        .0;
    assert_eq!(lower_html(document).unwrap(), expected);
    assert_eq!(lower_html(fragment).unwrap(), expected);
    assert_eq!(
        lower_tsx(include_str!("../../../examples/frontends/card.tsx"), &data).unwrap(),
        expected
    );
}

#[test]
fn typed_style_selects_native_font_coordinates() {
    let source = "export default function Sample() { return <span style={{fontWeight: 537, fontWidth: 85, fontSlant: -9, fontOpticalSizing: 32, letterSpacing: -0.5}}>Test</span>; }";
    let ir = lower_tsx(source, &json!({})).unwrap();
    let tree: serde_json::Value = serde_json::from_str(&ir).unwrap();
    let style = &tree["root"][0]["style"];
    assert_eq!(style["fontWeight"], 537);
    assert_eq!(style["fontWidth"], 85.0);
    assert_eq!(style["fontSlant"], -9.0);
    assert_eq!(style["fontOpticalSizing"], 32.0);
    assert_eq!(style["letterSpacing"], -0.5);
}

#[test]
fn typed_props_reuse_the_jsx_renderer_across_snapshots() {
    let jsx = include_str!("../../../examples/react/rows.jsx");
    let tsx = format!(
        "type RowData = {{id: string, name: string}}; {}",
        jsx.replace(
            "List({ rows, shown, onPick })",
            "List({ rows, shown, onPick }: {rows: RowData[]; shown: boolean; onPick: string})"
        )
    );
    let component = ReactScreen::parse_tsx(&tsx).unwrap();
    assert!(ReactScreen::parse(&tsx).is_err());
    for shown in [false, true] {
        let data = json!({"shown":shown, "rows":[{"id":"a", "name":"North"}], "onPick":"pick"});
        assert_eq!(
            component.render(&data).unwrap(),
            lower_react(jsx, &data).unwrap()
        );
    }
}

#[test]
fn svelte_preserves_native_fields_branches_and_actions() {
    let crepus = r#"div gap-2
  input #search bind=query placeholder="Search" w-64
  if {query}
    button #go @click="submit"
      span
        "{query}"
  else
    span
      "Enter a destination"
"#;
    let source = include_str!("../../../examples/frontends/search.svelte");
    assert_eq!(
        lower_svelte(source).unwrap(),
        lower_for_inuit(crepus).unwrap()
    );
}

#[test]
fn html_braces_and_decoded_text_are_not_code() {
    let ir = lower_html("<!-- comment --><p>{title} &amp; &lt;script&gt;</p>").unwrap();
    assert!(ir.contains(r#""content":"{title} & <script>""#));
}

#[test]
fn executable_code_and_malformed_markup_are_rejected() {
    for html in [
        "<script>alert(1)</script>",
        "<html><head><script/></head><body/></html>",
        "<button onclick='run()'>Run</button>",
        "<p>broken</div>",
        "<div></div></div>",
    ] {
        assert!(lower_html(html).is_err(), "{html}");
    }
    for svelte in [
        "<script>export let x = run();</script><p>{x}</p>",
        "{#if visible}<p>{run()}</p>{/if}",
        "{@html unsafe}",
        "<button on:click={run()}/>",
        "<input bind:value={get()}/>",
        "{#if yes}<p/>",
    ] {
        assert!(lower_svelte(svelte).is_err(), "{svelte}");
    }
    for tsx in [
        "type Props = run();",
        "typeProps = state;",
        "interface Props { a: string = run() }",
        "import x from 'x';",
    ] {
        let source = format!("{tsx} export default function A(props: Props) {{ return <div/>; }}");
        assert!(lower_tsx(&source, &json!({})).is_err(), "{tsx}");
    }
}
