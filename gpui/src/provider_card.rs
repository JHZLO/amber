use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use crate::controls::Tag;
use crate::report_probe::Cli;
use crate::theme::Tokens;

/// 버전 꼬리가 제 이름을 되풀이하면 뗀다("2.1.263 (Claude Code)" → "2.1.263"). 다른 말이 든 괄호는 남긴다
fn trim_version(version: &str, name: &str) -> String {
    let v = version.trim();
    if let Some(open) = v.rfind('(')
        && v.ends_with(')')
    {
        let inner = &v[open + 1..v.len() - 1];
        if !inner.contains(['(', ')']) && inner.trim().to_lowercase() == name.trim().to_lowercase()
        {
            return v[..open].trim().to_string();
        }
    }
    v.to_string()
}

pub(crate) fn provider_card(id: String, d: &Cli, checked: bool, k: &Tokens) -> Stateful<Div> {
    let (hf, he) = (k.glass_fill_hover.0, k.glass_edge_hover);
    div()
        .id(SharedString::from(id.clone()))
        .tag(id)
        .flex()
        .flex_col()
        .gap(px(2.))
        .py(px(11.))
        .px(px(13.))
        .rounded(px(10.))
        .border_1()
        .cursor_pointer()
        .when(checked, |e| {
            e.bg(k.glass_fill_accent.0)
                .border_color(k.glass_edge_accent)
                .shadow(k.glass_shadow(true))
        })
        .when(!checked, |e| {
            e.bg(k.glass_fill.0)
                .border_color(k.glass_edge)
                .shadow(k.glass_shadow(false))
                .hover(move |s| s.bg(hf).border_color(he))
        })
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(9.))
                .child(
                    div()
                        .size(px(14.))
                        .flex_none()
                        .rounded_full()
                        .border(px(1.5))
                        .when(checked, |e| e.border_color(k.text).bg(k.text))
                        .when(!checked, |e| e.border_color(k.border_strong)),
                )
                .child(
                    div()
                        .text_size(px(13.5))
                        .font_weight(FontWeight::BOLD)
                        .text_color(if checked { k.text } else { k.text_2 })
                        .child(d.name.clone()),
                )
                .child(
                    div()
                        .font_family(crate::markdown::MONO)
                        .text_size(px(11.5))
                        .text_color(k.text_3)
                        .child(trim_version(&d.version, &d.name)),
                ),
        )
        .child(
            div()
                .pl(px(23.))
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .font_family(crate::markdown::MONO)
                .text_size(px(11.))
                .text_color(k.text_3)
                .child(d.path.clone()),
        )
}

#[cfg(test)]
mod tests {
    use super::trim_version;
    #[test]
    fn trim_version_drops_only_a_repeated_name() {
        assert_eq!(
            trim_version("2.1.263 (Claude Code)", "Claude Code"),
            "2.1.263"
        );
        assert_eq!(
            trim_version("2.1.263 (claude code)", "Claude Code"),
            "2.1.263"
        );
        assert_eq!(
            trim_version("0.153.4 (rust build)", "OpenAI Codex CLI"),
            "0.153.4 (rust build)"
        );
        assert_eq!(
            trim_version("codex-cli 0.153.4", "OpenAI Codex CLI"),
            "codex-cli 0.153.4"
        );
        assert_eq!(trim_version("  2.1.263  ", "Claude Code"), "2.1.263");
    }
}
