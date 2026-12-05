//! Message bodies the bridge sends. Markdown renders in two forms: a rich
//! text `post` whose paragraph is one `md` node (short notes), and a card in
//! JSON 2.0 with `markdown` elements (the agent's turns, with lines that
//! open on their tool calls, and buttons). Both are capped at 30 KB a message.

use serde_json::{Value, json};

/// A `post` that renders `markdown`: headings, lists, code blocks with a
/// language, quotes, tables, links. The `md` node must sit alone in its
/// paragraph, and a sent post is wrapped in its language.
pub fn markdown_post(markdown: &str) -> Value {
    json!({ "zh_cn": { "title": "", "content": [[{ "tag": "md", "text": markdown }]] } })
}

/// A card in JSON 2.0 (Feishu 7.20 and later). `update_multi` makes an
/// update show for everyone in the chat, not only for whoever clicked.
pub fn card(elements: Vec<Value>) -> Value {
    json!({
        "schema": "2.0",
        "config": { "update_multi": true },
        "body": { "elements": elements },
    })
}

pub fn markdown(content: &str) -> Value {
    json!({ "tag": "markdown", "content": content })
}

/// A button whose click comes back as `card.action.trigger`, carrying
/// `value` in `event.action.value`. Small, so a row of them takes little
/// of a phone's screen; Feishu's own default (`medium`) is a size up.
pub fn callback_button(label: &str, value: Value) -> Value {
    json!({
        "tag": "button",
        "text": { "tag": "plain_text", "content": label },
        "type": "primary",
        "size": "small",
        "behaviors": [{ "type": "callback", "value": value }],
    })
}

/// Buttons side by side, each as wide as its label.
pub fn button_row(buttons: Vec<Value>) -> Value {
    let columns: Vec<Value> = buttons
        .into_iter()
        .map(|button| json!({ "tag": "column", "width": "auto", "elements": [button] }))
        .collect();
    json!({ "tag": "column_set", "flex_mode": "none", "horizontal_spacing": "8px", "columns": columns })
}

/// `mark` (Markdown) in a slot of its own, as wide whatever it shows, and
/// `text` beside it: the text starts in the same place whichever mark is
/// there, as it would in a terminal's cells.
pub fn slotted(mark: &str, text: &str) -> Value {
    json!({
        "tag": "column_set",
        "flex_mode": "none",
        "horizontal_spacing": "4px",
        "columns": [
            { "tag": "column", "width": "16px", "elements": [markdown(mark)] },
            { "tag": "column", "width": "weighted", "weight": 1, "elements": [markdown(text)] },
        ],
    })
}

/// A line that opens when tapped: the tap comes back as a button's click
/// does, carrying `value` in `event.action.value`. What it opens is not in
/// the card until then, so what is folded behind the line costs the card
/// nothing but the line.
pub fn tappable(content: &str, value: Value) -> Value {
    json!({
        "tag": "interactive_container",
        "width": "fill",
        "padding": "0px 0px 0px 0px",
        "behaviors": [{ "type": "callback", "value": value }],
        "elements": [markdown(content)],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_post_holds_one_md_paragraph() {
        let post = markdown_post("**hi**\n\n```rust\nfn main() {}\n```");
        let node = &post["zh_cn"]["content"][0][0];
        assert_eq!(node["tag"], "md");
        assert!(node["text"].as_str().unwrap().contains("```rust"));
        assert_eq!(post["zh_cn"]["content"][0].as_array().unwrap().len(), 1);
    }

    #[test]
    fn a_card_is_json_2_with_callback_buttons() {
        let card = card(vec![
            markdown("text"),
            callback_button("Go", json!({ "do": "go" })),
            tappable("Ran 2 shell commands", json!({ "do": "open" })),
        ]);
        assert_eq!(card["schema"], "2.0");
        assert_eq!(card["config"]["update_multi"], true);
        let button = &card["body"]["elements"][1];
        assert_eq!(button["behaviors"][0]["type"], "callback");
        assert_eq!(button["size"], "small");
        assert_eq!(button["behaviors"][0]["value"]["do"], "go");
        let line = &card["body"]["elements"][2];
        assert_eq!(line["tag"], "interactive_container");
        assert_eq!(line["behaviors"][0]["value"]["do"], "open");
        assert_eq!(line["elements"][0]["content"], "Ran 2 shell commands");
    }
}
