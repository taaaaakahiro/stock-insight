//! 有価証券報告書から、会社概要（株主優待・報告セグメントの売上構成）を抜く。
//! 判定ルールの正本は docs/21_company_profile.md。

use crate::edinet::XbrlRow;
use domain::disclosure::normalize_text;
use quick_xml::events::Event;
use quick_xml::Reader;
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::Read;

pub const COMPANY_PROFILE_VERSION: i64 = 2;
const BENEFIT_TEXT_CHARS: usize = 2000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShareholderBenefit {
    /// present / none / unknown
    pub status: String,
    pub text: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SegmentExtraction {
    /// edinet_docs.segments_json に保存するJSON
    pub json: String,
    /// not_tagged / single_segment / missing_labels / unsupported_standard / unreadable
    pub unavailable_reason: Option<String>,
}

/// type=1 の通信・取得失敗。抽出ルールの版は進めず、後続の再取得対象に残す
pub fn segments_fetch_failed() -> SegmentExtraction {
    SegmentExtraction::unavailable(None, "fetch_failed")
}

impl SegmentExtraction {
    fn unavailable(scope: Option<&str>, reason: &str) -> Self {
        let v = json!({
            "scope": scope,
            "revenue_basis": "external_customers",
            "rows": [],
            "unavailable_reason": reason,
        });
        Self {
            json: v.to_string(),
            unavailable_reason: Some(reason.into()),
        }
    }
}

/// type=5 CSV の行から株主優待を抜く。欄がなければ unknown
pub fn extract_shareholder_benefit(rows: &[XbrlRow]) -> ShareholderBenefit {
    let raw = rows
        .iter()
        .filter(|r| {
            r.element
                .rsplit(':')
                .next()
                .is_some_and(|e| e == "OverviewOfOperationalProceduresForSharesTextBlock")
        })
        .map(|r| r.value.as_str())
        .find(|v| !v.trim().is_empty());
    let Some(raw) = raw else {
        return ShareholderBenefit {
            status: "unknown".into(),
            text: None,
        };
    };
    benefit_from_html(raw)
}

fn benefit_from_html(raw: &str) -> ShareholderBenefit {
    let nodes = parse_html_fragment(raw);
    let text = benefit_text_from_table(&nodes).or_else(|| benefit_text_fallback(raw));
    let Some(text) = text.filter(|t| !t.trim().is_empty()) else {
        return ShareholderBenefit {
            status: "unknown".into(),
            text: None,
        };
    };
    let text = truncate_chars(&text, BENEFIT_TEXT_CHARS);
    let status = classify_benefit(&text).to_string();
    ShareholderBenefit {
        status,
        text: Some(text),
    }
}

/// type=1 の本文iXBRLから株主優待を抜く。特典欄が読めなければ type=5 fallback に任せる
pub fn extract_shareholder_benefit_from_xbrl_zip(zip_bytes: &[u8]) -> Option<ShareholderBenefit> {
    let docs = crate::ixbrl::public_docs(zip_bytes).ok()?;
    for (_, html) in docs {
        let Some(markup) = crate::ixbrl::non_numeric_markup(
            &html,
            "OverviewOfOperationalProceduresForSharesTextBlock",
        ) else {
            continue;
        };
        let benefit = benefit_from_html(&markup);
        if benefit
            .text
            .as_deref()
            .is_some_and(|text| !text.trim().is_empty())
        {
            return Some(benefit);
        }
    }
    None
}

fn truncate_chars(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

fn classify_benefit(text: &str) -> &'static str {
    let flat = normalize_text(text);
    let negative = flat.contains("該当事項はありません")
        || flat.contains("該当するものはありません")
        || flat.contains("特典はありません")
        || flat.contains("株主優待はありません")
        || flat.contains("株主優待制度はありません")
        || flat.contains("実施しておりません")
        || flat.contains("行っておりません")
        || flat == "なし"
        || flat == "なし。"
        || flat.starts_with("なし ");
    let positive_words = ["贈呈", "進呈", "交付", "付与", "利用できる", "対象とする"];
    let positive_in = |sentence: &str| {
        positive_words.iter().any(|w| sentence.contains(w))
            || (sentence.contains("基準日")
                && (sentence.contains("株主優待") || sentence.contains("優待"))
                && sentence.chars().any(|c| c.is_ascii_digit()))
    };
    let past_positive_in = |sentence: &str| {
        [
            "しておりました",
            "していました",
            "してきました",
            "従来は",
            "従来",
            "これまで",
        ]
        .iter()
        .any(|w| sentence.contains(w))
    };
    let mut positive_current = false;
    let mut positive_past = false;
    // normalize_text は改行を空白へ畳む。多くの有報は文末の「。」で現行・過去を分けられる
    for sentence in flat.split('。') {
        if !positive_in(sentence) {
            continue;
        }
        if past_positive_in(sentence) {
            positive_past = true;
        } else {
            positive_current = true;
        }
    }
    let successor_mentioned = [
        "新制度",
        "新たな制度",
        "後継",
        "今後は",
        "今後も",
        "引き続き",
        "継続して",
    ]
    .iter()
    .any(|w| flat.contains(w));
    let positive = positive_current || positive_past;
    let completed_abolition = [
        "廃止いたしました",
        "廃止しました",
        "廃止となりました",
        "廃止とさせていただきました",
        "終了いたしました",
        "終了しました",
        "終了となりました",
    ]
    .iter()
    .any(|w| flat.contains(w));
    if completed_abolition {
        // 過去の実績は現行制度に数えない。後継と分かる授予だけを現行制度とみなし、
        // 現在形でも旧制度の説明と区別できないものは判定不能に残す
        return if positive_current && successor_mentioned {
            "present"
        } else if positive_current {
            "unknown"
        } else {
            "none"
        };
    }
    if negative && !positive_current {
        return "none";
    }
    match (negative, positive) {
        (true, false) => "none",
        (false, true) => "present",
        _ => "unknown",
    }
}

#[derive(Debug, Clone, PartialEq)]
enum HtmlNode {
    Element {
        tag: String,
        children: Vec<HtmlNode>,
    },
    Text(String),
}

struct OpenElement {
    tag: String,
    children: Vec<HtmlNode>,
}

/// 有報TextBlockに入るXHTMLを、表の行構造が分かる程度に単純な木へ直す。
/// 完全なHTMLパーサではなく、タグ・引用符つき属性・テキストだけを扱う
fn parse_html_fragment(s: &str) -> Vec<HtmlNode> {
    let mut stack = vec![OpenElement {
        tag: String::new(),
        children: vec![],
    }];
    let mut rest = s;
    while !rest.is_empty() {
        if let Some(lt) = rest.find('<') {
            if lt > 0 {
                push_text(&mut stack, &rest[..lt]);
            }
            rest = &rest[lt..];
            if rest.starts_with("<!--") {
                if let Some(end) = rest.find("-->") {
                    rest = &rest[end + 3..];
                    continue;
                }
                break;
            }
            let Some(gt) = tag_end(rest) else {
                break;
            };
            let inside = &rest[1..gt];
            rest = &rest[gt + 1..];
            let inside = inside.trim();
            if inside.is_empty() || inside.starts_with('!') || inside.starts_with('?') {
                continue;
            }
            if let Some(name) = inside.strip_prefix('/') {
                let name = tag_name(name);
                close_element(&mut stack, &name);
                continue;
            }
            let self_closing = inside.ends_with('/');
            let name = tag_name(inside.trim_end_matches('/'));
            if name.is_empty() {
                continue;
            }
            if self_closing
                || matches!(
                    name.as_str(),
                    "br" | "img" | "hr" | "input" | "meta" | "link"
                )
            {
                stack.last_mut().unwrap().children.push(HtmlNode::Element {
                    tag: name,
                    children: vec![],
                });
            } else {
                stack.push(OpenElement {
                    tag: name,
                    children: vec![],
                });
            }
        } else {
            push_text(&mut stack, rest);
            break;
        }
    }
    while stack.len() > 1 {
        let done = stack.pop().unwrap();
        stack.last_mut().unwrap().children.push(HtmlNode::Element {
            tag: done.tag,
            children: done.children,
        });
    }
    stack.pop().map(|r| r.children).unwrap_or_default()
}

fn tag_end(s: &str) -> Option<usize> {
    let mut quote = None;
    for (i, c) in s.char_indices() {
        match c {
            '"' | '\'' => {
                if quote == Some(c) {
                    quote = None;
                } else if quote.is_none() {
                    quote = Some(c);
                }
            }
            '>' if quote.is_none() => return Some(i),
            _ => {}
        }
    }
    None
}

fn tag_name(s: &str) -> String {
    s.split_whitespace()
        .next()
        .unwrap_or("")
        .trim_start_matches('/')
        .to_ascii_lowercase()
}

fn push_text(stack: &mut [OpenElement], text: &str) {
    let text = decode_entities(text);
    if !text.trim().is_empty() {
        stack
            .last_mut()
            .unwrap()
            .children
            .push(HtmlNode::Text(text));
    }
}

fn close_element(stack: &mut Vec<OpenElement>, name: &str) {
    if stack.len() <= 1 {
        return;
    }
    // 入れ子の閉じ忘れがあっても、一致する要素まで閉じる
    if let Some(pos) = stack.iter().rposition(|e| e.tag == name) {
        while stack.len() > pos {
            let done = stack.pop().unwrap();
            if stack.is_empty() {
                return;
            }
            stack.last_mut().unwrap().children.push(HtmlNode::Element {
                tag: done.tag,
                children: done.children,
            });
        }
    } else {
        let done = stack.pop().unwrap();
        stack.last_mut().unwrap().children.push(HtmlNode::Element {
            tag: done.tag,
            children: done.children,
        });
    }
}

fn decode_entities(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(pos) = rest.find('&') {
        out.push_str(&rest[..pos]);
        rest = &rest[pos..];
        let Some(end) = rest.find(';') else {
            out.push_str(rest);
            return out;
        };
        let ent = &rest[1..end];
        let decoded = match ent {
            "nbsp" => Some(' '),
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            _ if ent.starts_with("#x") || ent.starts_with("#X") => {
                u32::from_str_radix(&ent[2..], 16)
                    .ok()
                    .and_then(char::from_u32)
            }
            _ if ent.starts_with('#') => ent[1..].parse::<u32>().ok().and_then(char::from_u32),
            _ => None,
        };
        if let Some(c) = decoded {
            out.push(c);
        } else {
            out.push_str(&rest[..=end]);
        }
        rest = &rest[end + 1..];
    }
    out.push_str(rest);
    out
}

fn benefit_text_from_table(nodes: &[HtmlNode]) -> Option<String> {
    for row in iter_rows(nodes) {
        let cells = direct_cells(row);
        if cells.len() < 2 {
            continue;
        }
        let heading = normalize_text(&text_content(cells[0]));
        if !heading.starts_with("株主に対する特典") {
            continue;
        }
        let mut out = String::new();
        for cell in &cells[1..] {
            write_plain(cell, &mut out);
            push_space(&mut out);
        }
        return Some(normalize_multiline(&out));
    }
    None
}

fn iter_rows(nodes: &[HtmlNode]) -> Vec<&HtmlNode> {
    fn walk<'a>(node: &'a HtmlNode, out: &mut Vec<&'a HtmlNode>) {
        if let HtmlNode::Element { tag, children } = node {
            if tag == "tr" {
                out.push(node);
                // ネストした表の行は、外側の行の本文として扱う。独立した候補行にはしない
                return;
            }
            for c in children {
                walk(c, out);
            }
        }
    }
    let mut out = vec![];
    for n in nodes {
        walk(n, &mut out);
    }
    out
}

fn direct_cells(row: &HtmlNode) -> Vec<&HtmlNode> {
    let HtmlNode::Element { children, .. } = row else {
        return vec![];
    };
    children
        .iter()
        .filter(|n| matches!(n, HtmlNode::Element { tag, .. } if tag == "td" || tag == "th"))
        .collect()
}

fn text_content(node: &HtmlNode) -> String {
    match node {
        HtmlNode::Text(t) => t.clone(),
        HtmlNode::Element { children, .. } => children.iter().map(text_content).collect(),
    }
}

fn write_plain(node: &HtmlNode, out: &mut String) {
    match node {
        HtmlNode::Text(t) => out.push_str(t),
        HtmlNode::Element { tag, children } => {
            if matches!(tag.as_str(), "br" | "tr") {
                push_newline(out);
            }
            for c in children {
                write_plain(c, out);
            }
            match tag.as_str() {
                "td" | "th" => push_space(out),
                "br" | "tr" | "p" | "div" | "table" | "ul" | "ol" | "li" => push_newline(out),
                _ => {}
            }
        }
    }
}

fn push_space(out: &mut String) {
    if !out.ends_with(char::is_whitespace) {
        out.push(' ');
    }
}

fn push_newline(out: &mut String) {
    if !out.ends_with('\n') {
        out.push('\n');
    }
}

fn normalize_multiline(s: &str) -> String {
    s.lines()
        .map(normalize_text)
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

fn benefit_text_fallback(raw: &str) -> Option<String> {
    // 先にタグを落としてから実体参照を戻す（&lt; を本文の「<」として残す）
    let flat = decode_entities(&normalize_text(raw));
    let key = "株主に対する特典";
    let start = flat.find(key)? + key.len();
    let tail = &flat[start..];
    let next = [
        "名義書換代理人",
        "株式事務取扱場所",
        "株主名簿管理人",
        "手数料",
        "特別口座",
        "（注）",
        "(注)",
    ]
    .iter()
    .filter_map(|k| tail.find(k))
    .min()
    .unwrap_or(tail.len());
    let text = &tail[..next.min(tail.len())];
    (!text.trim().is_empty()).then(|| text.trim().to_string())
}

/// type=1 のXBRL一式から売上構成を抜く。読めない書類でもエラーで全体を止めず unreadable にする
pub fn extract_segments_from_xbrl_zip(zip_bytes: &[u8]) -> SegmentExtraction {
    match extract_segments_inner(zip_bytes) {
        Ok(x) => x,
        Err(_) => SegmentExtraction::unavailable(None, "unreadable"),
    }
}

fn extract_segments_inner(zip_bytes: &[u8]) -> Result<SegmentExtraction, String> {
    let mut zip =
        zip::ZipArchive::new(std::io::Cursor::new(zip_bytes)).map_err(|e| e.to_string())?;
    let mut instance_name = None;
    let mut label_name = None;
    for i in 0..zip.len() {
        let name = zip
            .by_index(i)
            .map_err(|e| e.to_string())?
            .name()
            .to_string();
        let file = name.rsplit('/').next().unwrap_or(&name);
        if name.contains("XBRL/PublicDoc/")
            && file.starts_with("jpcrp030000-asr-")
            && file.ends_with(".xbrl")
        {
            instance_name = Some(name.clone());
        }
        if name.contains("XBRL/PublicDoc/")
            && file.ends_with("_lab.xml")
            && !file.ends_with("_lab-en.xml")
        {
            label_name = Some(name);
        }
    }
    let instance_name = instance_name.ok_or("no public xbrl")?;
    let mut instance = String::new();
    zip.by_name(&instance_name)
        .map_err(|e| e.to_string())?
        .read_to_string(&mut instance)
        .map_err(|e| e.to_string())?;
    let labels = if let Some(name) = label_name {
        let mut s = String::new();
        zip.by_name(&name)
            .map_err(|e| e.to_string())?
            .read_to_string(&mut s)
            .map_err(|e| e.to_string())?;
        parse_label_linkbase(&s)
    } else {
        HashMap::new()
    };
    let xbrl = parse_instance(&instance)?;
    build_segments(&xbrl, &labels)
}

#[derive(Debug, Default)]
struct Instance {
    contexts: HashMap<String, Context>,
    units: HashMap<String, String>,
    facts: Vec<Fact>,
    namespaces: HashMap<String, String>,
}

#[derive(Debug, Default)]
struct Context {
    start: Option<String>,
    end: Option<String>,
    members: Vec<DimensionMember>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
struct DimensionMember {
    dim_system: String,
    dim_local: String,
    member_system: String,
    member_prefix: String,
    member_local: String,
    member_raw: String,
}

#[derive(Debug)]
struct Fact {
    system: String,
    local: String,
    context: String,
    unit: Option<String>,
    value: String,
}

fn parse_instance(xml: &str) -> Result<Instance, String> {
    let namespaces = scan_namespaces(xml);
    let mut out = Instance {
        namespaces,
        ..Instance::default()
    };
    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(true);
    let mut buf = vec![];
    let mut context: Option<(String, Context)> = None;
    let mut unit: Option<(String, String)> = None;
    let mut text_target: Option<String> = None;
    let mut open_member: Option<String> = None;
    let mut open_fact: Option<(String, String, Option<String>, String)> = None;
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => {
                let qname = String::from_utf8_lossy(e.name().as_ref()).to_string();
                let local = local_name(&qname).to_string();
                if local == "context" {
                    let id = attr_value(&e, "id").unwrap_or_default();
                    context = Some((id, Context::default()));
                } else if local == "unit" {
                    let id = attr_value(&e, "id").unwrap_or_default();
                    unit = Some((id, String::new()));
                } else if local == "startDate" || local == "endDate" || local == "measure" {
                    text_target = Some(local);
                } else if local == "explicitMember" {
                    open_member = attr_value(&e, "dimension");
                } else if let Some(ctx) = attr_value(&e, "contextRef") {
                    let unit_ref = attr_value(&e, "unitRef");
                    open_fact = Some((qname, ctx, unit_ref, String::new()));
                }
            }
            Ok(Event::Empty(e)) => {
                let qname = String::from_utf8_lossy(e.name().as_ref()).to_string();
                let local = local_name(&qname).to_string();
                if local == "explicitMember" {
                    // 値のないmemberは使わない
                    let _ = attr_value(&e, "dimension");
                } else if let Some(ctx) = attr_value(&e, "contextRef") {
                    let unit_ref = attr_value(&e, "unitRef");
                    push_fact(&mut out, qname, ctx, unit_ref, String::new());
                }
            }
            Ok(Event::Text(e)) => {
                let text = e.unescape().map_err(|e| e.to_string())?.into_owned();
                if let Some(fact) = open_fact.as_mut() {
                    fact.3.push_str(&text);
                } else if let Some(dim) = open_member.as_ref() {
                    if let Some((_, c)) = context.as_mut() {
                        if let Some(m) = dimension_member(&out.namespaces, dim, text.trim()) {
                            c.members.push(m);
                        }
                    }
                } else if let Some(target) = text_target.as_deref() {
                    match target {
                        "startDate" => {
                            if let Some((_, c)) = context.as_mut() {
                                c.start = Some(text.trim().to_string());
                            }
                        }
                        "endDate" => {
                            if let Some((_, c)) = context.as_mut() {
                                c.end = Some(text.trim().to_string());
                            }
                        }
                        "measure" => {
                            if let Some((_, m)) = unit.as_mut() {
                                m.push_str(text.trim());
                            }
                        }
                        _ => {}
                    }
                }
            }
            Ok(Event::End(e)) => {
                let qname = String::from_utf8_lossy(e.name().as_ref()).to_string();
                let local = local_name(&qname).to_string();
                if local == "context" {
                    if let Some((id, c)) = context.take() {
                        out.contexts.insert(id, c);
                    }
                } else if local == "unit" {
                    if let Some((id, m)) = unit.take() {
                        out.units.insert(id, m);
                    }
                } else if local == "startDate" || local == "endDate" || local == "measure" {
                    text_target = None;
                } else if local == "explicitMember" {
                    open_member = None;
                } else if let Some((open, ctx, unit_ref, value)) = open_fact.take() {
                    if open == qname {
                        push_fact(&mut out, open, ctx, unit_ref, value.trim().to_string());
                    }
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => return Err(e.to_string()),
            _ => {}
        }
        buf.clear();
    }
    Ok(out)
}

fn scan_namespaces(xml: &str) -> HashMap<String, String> {
    let mut out = HashMap::new();
    let mut rest = xml;
    while let Some(pos) = rest.find("xmlns:") {
        rest = &rest[pos + 6..];
        let Some(eq) = rest.find('=') else { break };
        let prefix = rest[..eq].trim();
        let after = rest[eq + 1..].trim_start();
        let Some(quote) = after.chars().next().filter(|c| *c == '"' || *c == '\'') else {
            break;
        };
        let body = &after[quote.len_utf8()..];
        let Some(end) = body.find(quote) else { break };
        out.insert(prefix.to_string(), body[..end].to_string());
        rest = &body[end..];
    }
    out
}

fn attr_value(e: &quick_xml::events::BytesStart<'_>, local: &str) -> Option<String> {
    for a in e.attributes().with_checks(false).flatten() {
        let key = String::from_utf8_lossy(a.key.as_ref()).to_string();
        if local_name(&key) == local {
            return Some(String::from_utf8_lossy(a.value.as_ref()).to_string());
        }
    }
    None
}

fn local_name(qname: &str) -> &str {
    qname.rsplit(':').next().unwrap_or(qname)
}

fn push_fact(
    out: &mut Instance,
    qname: String,
    context: String,
    unit: Option<String>,
    value: String,
) {
    let (system, local) = resolve_element(&out.namespaces, &qname);
    out.facts.push(Fact {
        system,
        local,
        context,
        unit,
        value,
    });
}

fn taxonomy_system(uri: &str) -> String {
    for s in ["jpcrp", "jpigp", "jppfs", "jpdei"] {
        if uri.contains(&format!("/taxonomy/{s}/")) {
            return s.into();
        }
    }
    if uri.contains("disclosure.edinet-fsa.go.jp/jpcrp030000/") {
        "extension".into()
    } else {
        "other".into()
    }
}

fn resolve_element(ns: &HashMap<String, String>, qname: &str) -> (String, String) {
    let (prefix, local) = qname.split_once(':').unwrap_or(("", qname));
    let system = ns
        .get(prefix)
        .map(|u| taxonomy_system(u))
        .unwrap_or_else(|| {
            if prefix.starts_with("jpcrp_cor") {
                "jpcrp".into()
            } else if prefix.starts_with("jpigp_cor") {
                "jpigp".into()
            } else if prefix.starts_with("jppfs_cor") {
                "jppfs".into()
            } else if prefix.starts_with("jpdei_cor") {
                "jpdei".into()
            } else {
                "other".into()
            }
        });
    (system, local.to_string())
}

fn dimension_member(
    ns: &HashMap<String, String>,
    dim: &str,
    member: &str,
) -> Option<DimensionMember> {
    if member.is_empty() {
        return None;
    }
    let (dim_system, dim_local) = resolve_element(ns, dim);
    let (member_system, member_local) = resolve_element(ns, member);
    let member_prefix = member
        .split_once(':')
        .map(|(p, _)| p)
        .unwrap_or("")
        .to_string();
    Some(DimensionMember {
        dim_system,
        dim_local,
        member_system,
        member_prefix,
        member_local,
        member_raw: member.to_string(),
    })
}

fn parse_label_linkbase(xml: &str) -> HashMap<String, String> {
    let mut locs: HashMap<String, String> = HashMap::new();
    let mut labels: HashMap<String, String> = HashMap::new();
    let mut arcs: Vec<(String, String)> = vec![];
    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(true);
    let mut buf = vec![];
    let mut open_label: Option<(String, bool, String)> = None;
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) | Ok(Event::Empty(e)) => {
                let qname = String::from_utf8_lossy(e.name().as_ref()).to_string();
                let local = local_name(&qname);
                match local {
                    "loc" => {
                        if let (Some(id), Some(href)) =
                            (attr_value(&e, "label"), attr_value(&e, "href"))
                        {
                            let fragment = href.rsplit('#').next().unwrap_or(&href).to_string();
                            locs.insert(id, fragment);
                        }
                    }
                    "label" => {
                        let id = attr_value(&e, "label").unwrap_or_default();
                        let role_ok = attr_value(&e, "role")
                            .is_some_and(|r| r == "http://www.xbrl.org/2003/role/label");
                        let lang_ok = attr_value(&e, "lang").is_some_and(|l| l == "ja");
                        open_label = Some((id, role_ok && lang_ok, String::new()));
                    }
                    "labelArc" => {
                        if let (Some(from), Some(to)) =
                            (attr_value(&e, "from"), attr_value(&e, "to"))
                        {
                            arcs.push((from, to));
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::Text(e)) => {
                if let Some((_, ok, text)) = open_label.as_mut() {
                    if *ok {
                        text.push_str(&e.unescape().unwrap_or_default());
                    }
                }
            }
            Ok(Event::End(e)) => {
                let qname = String::from_utf8_lossy(e.name().as_ref()).to_string();
                if local_name(&qname) == "label" {
                    if let Some((id, ok, text)) = open_label.take() {
                        if ok && !text.trim().is_empty() {
                            labels.insert(id, text.trim().to_string());
                        }
                    }
                }
            }
            Ok(Event::Eof) => break,
            Err(_) => break,
            _ => {}
        }
        buf.clear();
    }
    let mut out = HashMap::new();
    for (from, to) in arcs {
        if let (Some(fragment), Some(label)) = (locs.get(&from), labels.get(&to)) {
            out.insert(fragment.clone(), label.clone());
        }
    }
    out
}

fn fact_text(xbrl: &Instance, system: &str, local: &str) -> Option<String> {
    xbrl.facts
        .iter()
        .find(|f| f.system == system && f.local == local && !f.value.trim().is_empty())
        .map(|f| f.value.trim().to_string())
}

fn unit_is_jpy(xbrl: &Instance, unit: Option<&str>) -> bool {
    let Some(unit) = unit else { return false };
    xbrl.units
        .get(unit)
        .is_some_and(|m| m == "iso4217:JPY" || m.ends_with(":JPY"))
}

fn number(s: &str) -> Option<f64> {
    let v = s.trim().parse::<f64>().ok()?;
    v.is_finite().then_some(v)
}

fn numeric_fact(xbrl: &Instance, context: &str, system: &str, local: &str) -> Option<f64> {
    xbrl.facts.iter().find_map(|f| {
        if f.context != context || f.local != local {
            return None;
        }
        if system == "extension" {
            if f.system != "extension" {
                return None;
            }
        } else if f.system != system {
            return None;
        }
        if !unit_is_jpy(xbrl, f.unit.as_deref()) {
            return None;
        }
        number(&f.value)
    })
}

const REVENUE_ITEMS: [(&str, &str); 5] = [
    ("jpcrp", "RevenuesFromExternalCustomers"),
    ("jpigp", "RevenueFromExternalCustomersIFRS"),
    ("jpigp", "SalesToExternalCustomersIFRS"),
    ("extension", "OperatingRevenueFromExternalCustomersIFRS"),
    (
        "extension",
        "SalesAndFinancialServicesRevenueToCustomersIFRS",
    ),
];

const PROFIT_ITEMS: [(&str, &str, &str); 6] = [
    ("jppfs", "OperatingIncome", "operating_income"),
    ("jpigp", "OperatingProfitLossIFRS", "operating_income"),
    ("jpigp", "SegmentProfitLossIFRS", "segment_profit"),
    ("jppfs", "OrdinaryIncome", "ordinary_income"),
    ("jppfs", "IncomeBeforeIncomeTaxes", "profit_before_tax"),
    ("jpigp", "ProfitLossBeforeTaxIFRS", "profit_before_tax"),
];

fn revenue(xbrl: &Instance, context: &str) -> Option<f64> {
    REVENUE_ITEMS
        .iter()
        .find_map(|(s, l)| numeric_fact(xbrl, context, s, l))
}

fn profit(xbrl: &Instance, context: &str) -> (Option<f64>, Option<&'static str>) {
    for (s, l, basis) in PROFIT_ITEMS {
        if let Some(v) = numeric_fact(xbrl, context, s, l) {
            return (Some(v), Some(basis));
        }
    }
    (None, None)
}

fn build_segments(
    xbrl: &Instance,
    labels: &HashMap<String, String>,
) -> Result<SegmentExtraction, String> {
    let standard = fact_text(xbrl, "jpdei", "AccountingStandardsDEI")
        .ok_or_else(|| "accounting standard missing".to_string())?;
    if standard == "US GAAP" {
        return Ok(SegmentExtraction::unavailable(None, "unsupported_standard"));
    }
    if standard != "Japan GAAP" && standard != "IFRS" {
        return Ok(SegmentExtraction::unavailable(None, "unreadable"));
    }
    let start = fact_text(xbrl, "jpdei", "CurrentFiscalYearStartDateDEI")
        .ok_or_else(|| "period start missing".to_string())?;
    let end = fact_text(xbrl, "jpdei", "CurrentFiscalYearEndDateDEI")
        .or_else(|| fact_text(xbrl, "jpdei", "CurrentPeriodEndDateDEI"))
        .ok_or_else(|| "period end missing".to_string())?;
    let nonconsolidated_only = fact_text(
        xbrl,
        "jpdei",
        "WhetherConsolidatedFinancialStatementsArePreparedDEI",
    )
    .is_some_and(|v| v.eq_ignore_ascii_case("false"));

    let mut candidates = vec![];
    for (id, c) in &xbrl.contexts {
        if c.start.as_deref() != Some(start.as_str()) || c.end.as_deref() != Some(end.as_str()) {
            continue;
        }
        let mut segments = c
            .members
            .iter()
            .filter(|m| m.dim_system == "jpcrp" && m.dim_local == "OperatingSegmentsAxis");
        let Some(member) = segments.next() else {
            continue;
        };
        if segments.next().is_some() {
            continue;
        }
        // セグメント軸と連結/個別軸以外がある値は、セグメント合計ではなく内訳の可能性がある
        if c.members.iter().any(|m| {
            !(m.dim_system == "jpcrp" && m.dim_local == "OperatingSegmentsAxis")
                && !(m.dim_system == "jppfs" && m.dim_local == "ConsolidatedOrNonConsolidatedAxis")
        }) {
            continue;
        }
        let has_consolidated_axis = c
            .members
            .iter()
            .any(|m| m.dim_system == "jppfs" && m.dim_local == "ConsolidatedOrNonConsolidatedAxis");
        let explicit_nonconsolidated = c.members.iter().any(|m| {
            m.dim_system == "jppfs"
                && m.dim_local == "ConsolidatedOrNonConsolidatedAxis"
                && m.member_local == "NonConsolidatedMember"
        });
        let scope = if explicit_nonconsolidated || (nonconsolidated_only && !has_consolidated_axis)
        {
            "non_consolidated"
        } else {
            "consolidated"
        };
        candidates.push((id.clone(), member.clone(), scope));
    }

    if candidates.is_empty() {
        let single = fact_text(
            xbrl,
            "jpcrp",
            "DescriptionOfFactThatCompanysBusinessComprisesSingleSegment",
        )
        .or_else(|| {
            fact_text(
                xbrl,
                "jpigp",
                "DescriptionOfFactThatCompanysBusinessComprisesSingleSegmentIFRS",
            )
        })
        .is_some();
        let reason = if single {
            "single_segment"
        } else {
            "not_tagged"
        };
        return Ok(SegmentExtraction::unavailable(None, reason));
    }

    let consolidated_has_revenue = candidates
        .iter()
        .filter(|(_, _, scope)| *scope == "consolidated")
        .any(|(id, _, _)| revenue(xbrl, id).is_some());
    let selected_scope = if consolidated_has_revenue {
        "consolidated"
    } else {
        "non_consolidated"
    };
    let selected: Vec<_> = candidates
        .into_iter()
        .filter(|(_, _, scope)| *scope == selected_scope)
        .collect();

    #[derive(Default)]
    struct Acc {
        class: &'static str,
        member: Option<DimensionMember>,
        revenues: Vec<f64>,
        profits: Vec<(f64, &'static str)>,
    }
    let mut grouped: BTreeMap<String, Acc> = BTreeMap::new();
    let mut saw_any_dimension_value = false;
    for (context, member, _) in &selected {
        let class = classify_member(member);
        if class == "exclude" {
            continue;
        }
        saw_any_dimension_value = true;
        let rev = revenue(xbrl, context);
        let (p, basis) = profit(xbrl, context);
        let a = grouped.entry(member.member_raw.clone()).or_default();
        a.class = class;
        a.member = Some(member.clone());
        if let Some(rev) = rev {
            a.revenues.push(rev);
        }
        if let (Some(p), Some(basis)) = (p, basis) {
            a.profits.push((p, basis));
        }
    }
    if !saw_any_dimension_value || grouped.is_empty() {
        return Ok(SegmentExtraction::unavailable(
            Some(selected_scope),
            "not_tagged",
        ));
    }

    // 同じメンバーの重複コンテキストは二重計上しない。一致しない値は合計に使えないので欠損にする
    fn consistent_number(values: &[f64]) -> Option<f64> {
        let first = *values.first()?;
        values.iter().all(|v| *v == first).then_some(first)
    }

    let mut rows = vec![];
    let mut missing_segment_label = false;
    for (_, acc) in grouped {
        let member = acc.member.clone().ok_or("member missing")?;
        let name = if acc.class == "other" {
            "その他".to_string()
        } else if member.member_system == "extension" {
            let xsd_id = format!("{}_{}", member.member_prefix, member.member_local);
            match labels
                .get(&xsd_id)
                .or_else(|| labels.get(&member.member_local))
            {
                Some(l) => l.clone(),
                None => {
                    missing_segment_label = true;
                    String::new()
                }
            }
        } else {
            // 標準メンバーで表示するのは other だけ。通常ここには来ない
            member.member_local.clone()
        };
        let revenue = consistent_number(&acc.revenues);
        let mut profit = consistent_number(
            &acc.profits
                .iter()
                .map(|(value, _)| *value)
                .collect::<Vec<_>>(),
        );
        let bases: HashSet<_> = acc.profits.iter().map(|(_, basis)| *basis).collect();
        let mut basis = (bases.len() == 1)
            .then(|| bases.iter().next().copied())
            .flatten();
        if profit.is_none() || bases.len() > 1 {
            profit = None;
            basis = None;
        }
        rows.push(json!({
            "name": name,
            "type": acc.class,
            "revenue": revenue,
            "revenue_ratio": null,
            "profit": profit,
            "profit_basis": basis,
            "_sort_revenue": revenue,
        }));
    }
    if missing_segment_label {
        return Ok(SegmentExtraction::unavailable(
            Some(selected_scope),
            "missing_labels",
        ));
    }
    // other メンバーが複数あるときは、構成比の分母を決める前に1行へ合算する
    let mut merged: Vec<Value> = vec![];
    for row in rows {
        if row["type"] == "other" {
            if let Some(existing) = merged.iter_mut().find(|r| r["type"] == "other") {
                merge_other_row(existing, &row);
            } else {
                merged.push(row);
            }
        } else {
            merged.push(row);
        }
    }
    for r in &mut merged {
        if let Value::Object(map) = r {
            map.remove("_sort_revenue");
        }
    }
    if merged.iter().all(|r| r["revenue"].is_null()) {
        return Ok(SegmentExtraction::unavailable(
            Some(selected_scope),
            "not_tagged",
        ));
    }
    // 表に残る行だけを分母にする。欠損を含む other の合算行は null 表示なので分母へ入れない
    let total: f64 = merged.iter().filter_map(|r| r["revenue"].as_f64()).sum();
    for r in &mut merged {
        let ratio = if total != 0.0 {
            r["revenue"].as_f64().map(|v| v / total)
        } else {
            None
        };
        r["revenue_ratio"] = ratio.map_or(Value::Null, |v| json!(v));
    }
    // 合算後の other は末尾へ
    merged.sort_by(|a, b| {
        (a["type"] == "other")
            .cmp(&(b["type"] == "other"))
            .then_with(|| {
                b["revenue"]
                    .as_f64()
                    .unwrap_or(f64::NEG_INFINITY)
                    .partial_cmp(&a["revenue"].as_f64().unwrap_or(f64::NEG_INFINITY))
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
    });
    let v = json!({
        "scope": selected_scope,
        "revenue_basis": "external_customers",
        "rows": merged,
        "unavailable_reason": null,
    });
    Ok(SegmentExtraction {
        json: v.to_string(),
        unavailable_reason: None,
    })
}

fn merge_other_row(a: &mut Value, b: &Value) {
    for key in ["revenue", "profit"] {
        let av = a[key].as_f64();
        let bv = b[key].as_f64();
        a[key] = match (av, bv) {
            (Some(x), Some(y)) => json!(x + y),
            _ => Value::Null,
        };
    }
    if a["profit_basis"] != b["profit_basis"] {
        a["profit_basis"] = Value::Null;
        a["profit"] = Value::Null;
    }
    a["_sort_revenue"] = a["revenue"].clone();
}

fn classify_member(m: &DimensionMember) -> &'static str {
    let local = m.member_local.as_str();
    // 総計・調整額・財務諸表計上額は表示行にしない。提出者拡張が標準メンバーと同じ名前を使う場合も除く
    if matches!(
        local,
        "EntityTotalMember"
            | "TotalMember"
            | "TotalOfReportableSegmentsAndOthersMember"
            | "ReportableSegmentsMember"
            | "ReconcilingItemsMember"
            | "UnallocatedAmountsAndEliminationMember"
            | "CorporateSharedMember"
    ) || local.contains("TotalOfReportableSegments")
        || local.contains("ConsolidatedFinancialStatements")
    {
        return "exclude";
    }
    if matches!(
        local,
        "OtherReportableSegmentsMember"
            | "OperatingSegmentsNotIncludedInReportableSegmentsAndOtherRevenueGeneratingBusinessActivitiesMember"
            | "OtherOperatingSegmentsAxisMember"
    ) || local.starts_with("Other")
        || local.starts_with("AllOther")
        || local.starts_with("Otehr")
    {
        return "other";
    }
    let adjustment = [
        "Eliminat",
        "Reconcil",
        "Adjustment",
        "Corporate",
        "Unallocated",
    ]
    .iter()
    .any(|w| local.contains(w));
    if adjustment && !local.contains("ReportableSegment") {
        return "exclude";
    }
    if m.member_system == "jpcrp" {
        // 標準メンバーは上で示した表示対象・除外対象だけを使う
        return "exclude";
    }
    "segment"
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn row(element: &str, value: &str) -> XbrlRow {
        XbrlRow {
            context: String::new(),
            scope: String::new(),
            unit: String::new(),
            label: String::new(),
            element: element.into(),
            value: value.into(),
        }
    }

    #[test]
    fn benefit_table_present() {
        let html = r#"<table><tr><th>株主名簿管理人</th><td>A信託</td></tr><tr><th>株主に対する特典</th><td><table><tr><td>100株以上</td><td>1,000円分を贈呈</td></tr></table></td></tr></table>"#;
        let b = extract_shareholder_benefit(&[row(
            "jpcrp_cor:OverviewOfOperationalProceduresForSharesTextBlock",
            html,
        )]);
        assert_eq!(b.status, "present");
        assert!(b.text.unwrap().contains("1,000円分を贈呈"));
    }

    #[test]
    fn benefit_xbrl_table_keeps_nested_rows() {
        let html = r#"<html><body><ix:nonNumeric name="jpcrp_cor:OverviewOfOperationalProceduresForSharesTextBlock" contextRef="FilingDateInstant"><table><tr><th>株主名簿管理人</th><td>A信託</td></tr><tr><th>株主に対する特典</th><td><table><tr><td>100株以上</td><td>1,000円分を贈呈</td></tr><tr><td>200株以上</td><td>2,000円分を贈呈</td></tr></table></td></tr></table></ix:nonNumeric></body></html>"#;
        let zip = zip_of(&[("XBRL/PublicDoc/0101010.htm", html.as_bytes())]);
        let b = extract_shareholder_benefit_from_xbrl_zip(&zip).unwrap();
        assert_eq!(b.status, "present");
        let text = b.text.unwrap();
        assert!(text.contains("100株以上 1,000円分を贈呈"), "{text}");
        assert!(text.contains("\n200株以上 2,000円分を贈呈"), "{text}");
    }

    #[test]
    fn benefit_none_and_image_unknown() {
        let none = extract_shareholder_benefit(&[row(
            "jpcrp_cor:OverviewOfOperationalProceduresForSharesTextBlock",
            r#"<table><tr><th>株主に対する特典</th><td>該当事項はありません。</td></tr></table>"#,
        )]);
        assert_eq!(none.status, "none");
        let image = extract_shareholder_benefit(&[row(
            "jpcrp_cor:OverviewOfOperationalProceduresForSharesTextBlock",
            r#"<div><img alt="（略）" src="images/001.jpg"/></div>"#,
        )]);
        assert_eq!(image.status, "unknown");
    }

    fn zip_of(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut w = zip::ZipWriter::new(std::io::Cursor::new(vec![]));
        for (name, body) in files {
            w.start_file(*name, zip::write::SimpleFileOptions::default())
                .unwrap();
            w.write_all(body).unwrap();
        }
        w.finish().unwrap().into_inner()
    }

    fn sample_xbrl() -> String {
        r#"<?xml version="1.0"?>
<xbrli:xbrl xmlns:xbrli="http://www.xbrl.org/2003/instance" xmlns:xbrldi="http://xbrl.org/2006/xbrldi" xmlns:iso4217="http://www.xbrl.org/2003/iso4217" xmlns:jpdei_cor="http://disclosure.edinet-fsa.go.jp/taxonomy/jpdei/2013-08-31/jpdei_cor" xmlns:jpcrp_cor="http://disclosure.edinet-fsa.go.jp/taxonomy/jpcrp/2024-11-01/jpcrp_cor" xmlns:jppfs_cor="http://disclosure.edinet-fsa.go.jp/taxonomy/jppfs/2024-11-01/jppfs_cor" xmlns:sub="http://disclosure.edinet-fsa.go.jp/jpcrp030000/asr/001/X00000-000/2025-03-31/01/2025-06-20">
<xbrli:unit id="JPY"><xbrli:measure>iso4217:JPY</xbrli:measure></xbrli:unit>
<xbrli:context id="FilingDateInstant"><xbrli:entity><xbrli:identifier/></xbrli:entity><xbrli:period><xbrli:instant>2025-06-20</xbrli:instant></xbrli:period></xbrli:context>
<xbrli:context id="segA"><xbrli:entity><xbrli:identifier/></xbrli:entity><xbrli:period><xbrli:startDate>2024-04-01</xbrli:startDate><xbrli:endDate>2025-03-31</xbrli:endDate></xbrli:period><xbrli:scenario><xbrldi:explicitMember dimension="jpcrp_cor:OperatingSegmentsAxis">sub:AlphaReportableSegmentMember</xbrldi:explicitMember></xbrli:scenario></xbrli:context>
<xbrli:context id="other"><xbrli:entity><xbrli:identifier/></xbrli:entity><xbrli:period><xbrli:startDate>2024-04-01</xbrli:startDate><xbrli:endDate>2025-03-31</xbrli:endDate></xbrli:period><xbrli:scenario><xbrldi:explicitMember dimension="jpcrp_cor:OperatingSegmentsAxis">jpcrp_cor:OperatingSegmentsNotIncludedInReportableSegmentsAndOtherRevenueGeneratingBusinessActivitiesMember</xbrldi:explicitMember></xbrli:scenario></xbrli:context>
<jpdei_cor:AccountingStandardsDEI contextRef="FilingDateInstant">Japan GAAP</jpdei_cor:AccountingStandardsDEI>
<jpdei_cor:CurrentFiscalYearStartDateDEI contextRef="FilingDateInstant">2024-04-01</jpdei_cor:CurrentFiscalYearStartDateDEI>
<jpdei_cor:CurrentFiscalYearEndDateDEI contextRef="FilingDateInstant">2025-03-31</jpdei_cor:CurrentFiscalYearEndDateDEI>
<jpdei_cor:WhetherConsolidatedFinancialStatementsArePreparedDEI contextRef="FilingDateInstant">true</jpdei_cor:WhetherConsolidatedFinancialStatementsArePreparedDEI>
<jpcrp_cor:RevenuesFromExternalCustomers contextRef="segA" unitRef="JPY" decimals="-6">60000000000</jpcrp_cor:RevenuesFromExternalCustomers>
<jpcrp_cor:RevenuesFromExternalCustomers contextRef="other" unitRef="JPY" decimals="-6">20000000000</jpcrp_cor:RevenuesFromExternalCustomers>
<jppfs_cor:OperatingIncome contextRef="segA" unitRef="JPY" decimals="-6">6000000000</jppfs_cor:OperatingIncome>
</xbrli:xbrl>"#.to_string()
    }

    #[test]
    fn segments_from_synthetic_xbrl() {
        let lab = r#"<?xml version="1.0"?><link:linkbase xmlns:link="http://www.xbrl.org/2003/linkbase" xmlns:xlink="http://www.w3.org/1999/xlink" xmlns:xml="http://www.w3.org/XML/1998/namespace"><link:loc xlink:href="sub.xsd#sub_AlphaReportableSegmentMember" xlink:label="loc1"/><link:label xlink:label="lab1" xlink:role="http://www.xbrl.org/2003/role/label" xml:lang="ja">アルファ事業</link:label><link:labelArc xlink:from="loc1" xlink:to="lab1"/></link:linkbase>"#;
        let zip = zip_of(&[
            (
                "XBRL/PublicDoc/jpcrp030000-asr-001_X00000-000_test.xbrl",
                sample_xbrl().as_bytes(),
            ),
            (
                "XBRL/PublicDoc/jpcrp030000-asr-001_X00000-000_test_lab.xml",
                lab.as_bytes(),
            ),
        ]);
        let x = extract_segments_from_xbrl_zip(&zip);
        assert_eq!(x.unavailable_reason, None);
        let v: Value = serde_json::from_str(&x.json).unwrap();
        assert_eq!(v["rows"][0]["name"], "アルファ事業");
        assert_eq!(v["rows"][0]["revenue"], 60000000000.0);
        assert_eq!(v["rows"][1]["name"], "その他");
        assert_eq!(v["rows"][1]["type"], "other");
        assert_eq!(v["rows"][0]["profit_basis"], "operating_income");

        let total = DimensionMember {
            dim_system: "jpcrp".into(),
            dim_local: "OperatingSegmentsAxis".into(),
            member_system: "extension".into(),
            member_prefix: "sub".into(),
            member_local: "ReportableSegmentsMember".into(),
            member_raw: "sub:ReportableSegmentsMember".into(),
        };
        assert_eq!(classify_member(&total), "exclude");
    }
    fn sample_zip(xbrl: &str, lab: Option<&str>) -> Vec<u8> {
        let mut files: Vec<(&str, &[u8])> = vec![(
            "XBRL/PublicDoc/jpcrp030000-asr-001_X00000-000_test.xbrl",
            xbrl.as_bytes(),
        )];
        if let Some(lab) = lab {
            files.push((
                "XBRL/PublicDoc/jpcrp030000-asr-001_X00000-000_test_lab.xml",
                lab.as_bytes(),
            ));
        }
        zip_of(&files)
    }

    fn sample_lab() -> &'static str {
        r#"<?xml version="1.0"?><link:linkbase xmlns:link="http://www.xbrl.org/2003/linkbase" xmlns:xlink="http://www.w3.org/1999/xlink" xmlns:xml="http://www.w3.org/XML/1998/namespace"><link:loc xlink:href="sub.xsd#sub_AlphaReportableSegmentMember" xlink:label="loc1"/><link:label xlink:label="lab1" xlink:role="http://www.xbrl.org/2003/role/label" xml:lang="ja">アルファ事業</link:label><link:labelArc xlink:from="loc1" xlink:to="lab1"/></link:linkbase>"#
    }

    #[test]
    fn duplicate_segment_context_is_not_double_counted_and_breakdown_is_ignored() {
        let xbrl = sample_xbrl().replace(
            "</xbrli:xbrl>",
            r#"<xbrli:context id="segADuplicate"><xbrli:entity><xbrli:identifier/></xbrli:entity><xbrli:period><xbrli:startDate>2024-04-01</xbrli:startDate><xbrli:endDate>2025-03-31</xbrli:endDate></xbrli:period><xbrli:scenario><xbrldi:explicitMember dimension="jpcrp_cor:OperatingSegmentsAxis">sub:AlphaReportableSegmentMember</xbrldi:explicitMember></xbrli:scenario></xbrli:context>
<xbrli:context id="segABreakdown"><xbrli:entity><xbrli:identifier/></xbrli:entity><xbrli:period><xbrli:startDate>2024-04-01</xbrli:startDate><xbrli:endDate>2025-03-31</xbrli:endDate></xbrli:period><xbrli:scenario><xbrldi:explicitMember dimension="jpcrp_cor:OperatingSegmentsAxis">sub:AlphaReportableSegmentMember</xbrldi:explicitMember><xbrldi:explicitMember dimension="sub:ProductsAndServicesAxis">sub:ProductXMember</xbrldi:explicitMember></xbrli:scenario></xbrli:context>
<jpcrp_cor:RevenuesFromExternalCustomers contextRef="segADuplicate" unitRef="JPY">60000000000</jpcrp_cor:RevenuesFromExternalCustomers>
<jpcrp_cor:RevenuesFromExternalCustomers contextRef="segABreakdown" unitRef="JPY">1000000000</jpcrp_cor:RevenuesFromExternalCustomers>
</xbrli:xbrl>"#,
        );
        let lab = r#"<?xml version="1.0"?><link:linkbase xmlns:link="http://www.xbrl.org/2003/linkbase" xmlns:xlink="http://www.w3.org/1999/xlink" xmlns:xml="http://www.w3.org/XML/1998/namespace"><link:loc xlink:href="sub.xsd#sub_AlphaReportableSegmentMember" xlink:label="loc1"/><link:label xlink:label="lab1" xlink:role="http://www.xbrl.org/2003/role/label" xml:lang="ja">アルファ事業</link:label><link:labelArc xlink:from="loc1" xlink:to="lab1"/></link:linkbase>"#;
        let zip = zip_of(&[
            (
                "XBRL/PublicDoc/jpcrp030000-asr-001_X00000-000_test.xbrl",
                xbrl.as_bytes(),
            ),
            (
                "XBRL/PublicDoc/jpcrp030000-asr-001_X00000-000_test_lab.xml",
                lab.as_bytes(),
            ),
        ]);
        let x = extract_segments_from_xbrl_zip(&zip);
        assert_eq!(x.unavailable_reason, None);
        let v: Value = serde_json::from_str(&x.json).unwrap();
        assert_eq!(v["rows"][0]["revenue"], 60000000000.0);
        assert_eq!(v["rows"][0]["revenue_ratio"], 0.75);
    }

    #[test]
    fn incomplete_other_is_excluded_from_ratio_denominator() {
        let xbrl = sample_xbrl().replace(
            "</xbrli:xbrl>",
            r#"<xbrli:context id="otherWithoutRevenue"><xbrli:entity><xbrli:identifier/></xbrli:entity><xbrli:period><xbrli:startDate>2024-04-01</xbrli:startDate><xbrli:endDate>2025-03-31</xbrli:endDate></xbrli:period><xbrli:scenario><xbrldi:explicitMember dimension="jpcrp_cor:OperatingSegmentsAxis">jpcrp_cor:OtherReportableSegmentsMember</xbrldi:explicitMember></xbrli:scenario></xbrli:context>
</xbrli:xbrl>"#,
        );
        let x = extract_segments_from_xbrl_zip(&sample_zip(&xbrl, Some(sample_lab())));
        assert_eq!(x.unavailable_reason, None);
        let v: Value = serde_json::from_str(&x.json).unwrap();
        assert_eq!(v["rows"][0]["name"], "アルファ事業");
        assert_eq!(v["rows"][0]["revenue_ratio"], 1.0);
        assert_eq!(v["rows"][1]["name"], "その他");
        assert!(v["rows"][1]["revenue"].is_null());
        assert!(v["rows"][1]["revenue_ratio"].is_null());
    }

    #[test]
    fn segments_ifrs_and_missing_labels() {
        let ifrs = sample_xbrl()
            .replace("Japan GAAP", "IFRS")
            .replace(
                "xmlns:jppfs_cor=",
                "xmlns:jpigp_cor=\"http://disclosure.edinet-fsa.go.jp/taxonomy/jpigp/2024-11-01/jpigp_cor\" xmlns:jppfs_cor=",
            )
            .replace(
                "jpcrp_cor:RevenuesFromExternalCustomers",
                "jpigp_cor:RevenueFromExternalCustomersIFRS",
            )
            .replace(
                "<jppfs_cor:OperatingIncome contextRef=\"segA\"",
                "<jpigp_cor:SegmentProfitLossIFRS contextRef=\"segA\"",
            )
            .replace("</jppfs_cor:OperatingIncome>", "</jpigp_cor:SegmentProfitLossIFRS>");
        let x = extract_segments_from_xbrl_zip(&sample_zip(&ifrs, Some(sample_lab())));
        assert_eq!(x.unavailable_reason, None);
        let v: Value = serde_json::from_str(&x.json).unwrap();
        assert_eq!(v["rows"][0]["profit_basis"], "segment_profit");

        let missing = extract_segments_from_xbrl_zip(&sample_zip(&sample_xbrl(), None));
        assert_eq!(
            missing.unavailable_reason.as_deref(),
            Some("missing_labels")
        );
        let v: Value = serde_json::from_str(&missing.json).unwrap();
        assert_eq!(v["rows"].as_array().unwrap().len(), 0);
    }

    #[test]
    fn segments_nonconsolidated_and_unsupported_standard() {
        let nonconsolidated = sample_xbrl().replace(
            "<jpdei_cor:WhetherConsolidatedFinancialStatementsArePreparedDEI contextRef=\"FilingDateInstant\">true</jpdei_cor:WhetherConsolidatedFinancialStatementsArePreparedDEI>",
            "<jpdei_cor:WhetherConsolidatedFinancialStatementsArePreparedDEI contextRef=\"FilingDateInstant\">false</jpdei_cor:WhetherConsolidatedFinancialStatementsArePreparedDEI>",
        );
        let x = extract_segments_from_xbrl_zip(&sample_zip(&nonconsolidated, Some(sample_lab())));
        assert_eq!(x.unavailable_reason, None);
        let v: Value = serde_json::from_str(&x.json).unwrap();
        assert_eq!(v["scope"], "non_consolidated");

        let us = sample_xbrl().replace("Japan GAAP", "US GAAP");
        let x = extract_segments_from_xbrl_zip(&sample_zip(&us, Some(sample_lab())));
        assert_eq!(
            x.unavailable_reason.as_deref(),
            Some("unsupported_standard")
        );
    }

    #[test]
    fn benefit_abolition_does_not_count_past_grants_as_current() {
        let abolished = extract_shareholder_benefit(&[row(
            "jpcrp_cor:OverviewOfOperationalProceduresForSharesTextBlock",
            r#"<table><tr><th>株主に対する特典</th><td>株主優待制度は2025年3月末をもって廃止いたしました。従来は100株以上の株主にQUOカードを贈呈しておりました。</td></tr></table>"#,
        )]);
        assert_eq!(abolished.status, "none");

        let successor = extract_shareholder_benefit(&[row(
            "jpcrp_cor:OverviewOfOperationalProceduresForSharesTextBlock",
            r#"<table><tr><th>株主に対する特典</th><td>旧制度は廃止いたしました。新制度では100株以上の株主に優待品を贈呈します。</td></tr></table>"#,
        )]);
        assert_eq!(successor.status, "present");

        let future = extract_shareholder_benefit(&[row(
            "jpcrp_cor:OverviewOfOperationalProceduresForSharesTextBlock",
            r#"<table><tr><th>株主に対する特典</th><td>2027年3月末をもって廃止することといたしました。現在は100株以上の株主に優待品を贈呈しています。</td></tr></table>"#,
        )]);
        assert_eq!(future.status, "present");

        let ambiguous = extract_shareholder_benefit(&[row(
            "jpcrp_cor:OverviewOfOperationalProceduresForSharesTextBlock",
            r#"<table><tr><th>株主に対する特典</th><td>株主優待制度は廃止いたしました。100株以上の株主に優待品を贈呈します。</td></tr></table>"#,
        )]);
        assert_eq!(ambiguous.status, "unknown");
    }

    #[test]
    fn benefit_fallback_is_plain_text_and_decodes_entities() {
        let html = r"<div>株主に対する特典</div><div>100株以上&nbsp;1,000円分を贈呈</div><div>名義書換代理人</div>";
        let b = extract_shareholder_benefit(&[row(
            "jpcrp_cor:OverviewOfOperationalProceduresForSharesTextBlock",
            html,
        )]);
        assert_eq!(b.status, "present");
        let text = b.text.unwrap();
        assert!(text.contains("100株以上 1,000円分を贈呈"), "{text}");
        assert!(
            !text.contains("<div>") && !text.contains("&nbsp;"),
            "{text}"
        );
    }

    #[test]
    fn benefit_fallback_and_mixed_statement_are_conservative() {
        let fallback = extract_shareholder_benefit(&[row(
            "jpcrp_cor:OverviewOfOperationalProceduresForSharesTextBlock",
            "<div>株主に対する特典 100株以上の株主に優待品を贈呈します。名義書換代理人 A信託</div>",
        )]);
        assert_eq!(fallback.status, "present");
        assert!(!fallback.text.unwrap().contains("名義書換代理人"));

        let mixed = extract_shareholder_benefit(&[row(
            "jpcrp_cor:OverviewOfOperationalProceduresForSharesTextBlock",
            r#"<table><tr><th>株主に対する特典</th><td>現在は実施しておりませんが、過去には優待品を贈呈していました。</td></tr></table>"#,
        )]);
        assert_eq!(mixed.status, "none");
    }
}
