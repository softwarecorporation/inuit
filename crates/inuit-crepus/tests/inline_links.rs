use inuit_crepus::lower_for_inuit;
use serde_json::{Value, json};

#[test]
fn a_wrapping_link_and_its_neighbour_stay_in_one_paragraph() {
    let indent = r##"p text-[26px]
  "Take the "
  a text-[#167755] href="/read"
    "night train "
    span font-bold
      "{route}"
    " from platform six. Change at the next "
  a text-[#ae422b] href="/ignored" @click="read:{stop}"
    "stop"
  "."
"##;
    let markup = r##"<p class="text-[26px]">Take the <a class="text-[#167755]" href="/read">night train <span class="font-bold">{route}</span> from platform six. Change at the next </a><a class="text-[#ae422b]" href="/ignored" onClick="read:{stop}">stop</a>.</p>"##;
    for source in [indent, markup] {
        let ir: Value = serde_json::from_str(&lower_for_inuit(source).unwrap()).unwrap();
        assert_eq!(ir["root"].as_array().unwrap().len(), 1);
        let p = &ir["root"][0];
        assert_eq!(p["kind"], "text");
        assert_eq!(
            p["parts"],
            json!([
                {"kind":"literal","value":"Take the ","style":{}},
                {"kind":"literal","value":"night train ","style":{"foregroundColor":"#167755"},"onClick":"/read","link":"0"},
                {"kind":"expr","value":"route","style":{"foregroundColor":"#167755","fontWeight":700},"onClick":"/read","link":"0"},
                {"kind":"literal","value":" from platform six. Change at the next ","style":{"foregroundColor":"#167755"},"onClick":"/read","link":"0"},
                {"kind":"literal","value":"stop","style":{"foregroundColor":"#ae422b"},"onClick":"read:{stop}","link":"1"},
                {"kind":"literal","value":".","style":{}}
            ]),
            "{source}"
        );
    }
}
