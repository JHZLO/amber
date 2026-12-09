//! resin(ERD 언어, github.com/JHZLO/resin) 의 fromSchema 이식 — DB 스냅샷 → resin 원문(erd_gen.rs). 그리기, 찾기, 패널은
//! 진짜 resin 뷰어가 웹뷰에서 한다(erd_web.rs). 기준은 gpui/tools/resin-fixture.mjs 가 만든 tests/resin_from_schema.json.

pub mod sql;

use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RefKind {
    /// `->` FOREIGN KEY
    Physical,
    /// `~>` 앱이 지키는 참조
    Logical,
}

pub(crate) fn is_letter(c: char) -> bool {
    static RE: std::sync::LazyLock<regex::Regex> =
        std::sync::LazyLock::new(|| regex::Regex::new(r"^\p{L}$").unwrap());
    RE.is_match(c.encode_utf8(&mut [0; 4]))
}

pub(crate) fn is_number(c: char) -> bool {
    static RE: std::sync::LazyLock<regex::Regex> =
        std::sync::LazyLock::new(|| regex::Regex::new(r"^\p{N}$").unwrap());
    RE.is_match(c.encode_utf8(&mut [0; 4]))
}

/// JS 의 String(number) — 타입 인자는 정수가 대부분이지만 아주 긴 숫자는 지수로 바뀐다
pub fn js_number(v: f64) -> String {
    if v.fract() == 0. && v.abs() < 1e21 {
        format!("{v:.0}")
    } else {
        let s = format!("{v:e}");
        match s.split_once('e') {
            Some((m, e)) if !e.starts_with('-') => format!("{m}e+{e}"),
            _ => s,
        }
    }
}
