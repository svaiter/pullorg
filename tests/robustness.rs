//! Random-input robustness: the parser must never panic, must emit balanced
//! `Start`/`End` pairs, and the HTML renderer must accept any stream.

use std::ops::Range;

use pullorg::{html, normalize_line_endings, Event, Options, Parser, SubSuperscripts, TagEnd};

/// Small xorshift PRNG so the test is deterministic without dependencies.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
    fn pick<'a>(&mut self, items: &[&'a str]) -> &'a str {
        items[self.below(items.len())]
    }
}

const TOKENS: &[&str] = &[
    "* ",
    "** ",
    "*** ",
    "TODO ",
    "DONE ",
    "[#A] ",
    "[#10] ",
    ":tag:",
    ":a:b:",
    "COMMENT ",
    "\n",
    "\n\n",
    "\n\n\n",
    " ",
    "  ",
    "\t",
    "- ",
    "+ ",
    "1. ",
    "2) ",
    "[ ] ",
    "[X] ",
    "[@3] ",
    " :: ",
    "| a | b |",
    "|---+---|",
    "|",
    "#+TBLFM: $1=2",
    "#+BEGIN_SRC rust",
    "#+END_SRC",
    "#+begin_quote",
    "#+end_quote",
    "#+BEGIN_EXAMPLE",
    "#+END_EXAMPLE",
    "#+BEGIN_EXPORT html",
    "#+END_EXPORT",
    "#+BEGIN: clocktable",
    "#+END:",
    "#+BEGIN_foo",
    "#+END_foo",
    "#+NAME: x",
    "#+CAPTION: cap",
    "#+ATTR_HTML: :class c",
    "#+TODO: TODO NEXT | DONE",
    "#+OPTIONS: ^:nil",
    "#+LINK: gh https://github.com/%s",
    ":PROPERTIES:",
    ":END:",
    ":ID: 1",
    ":DRAWER:",
    "SCHEDULED: <2024-01-01 Mon>",
    "DEADLINE: <2024-01-02 Tue +1w>",
    "CLOSED: [2024-01-03 Wed 10:00]",
    "CLOCK: [2024-01-01 Mon 10:00]--[2024-01-01 Mon 11:00] =>  1:00",
    "[fn:1] def",
    "[fn:1]",
    "[fn::inline]",
    "[fn:2:lab]",
    "-----",
    "# comment",
    ": fixed",
    "%%(diary-float t 4 2)",
    "#+CALL: f(1)",
    "\\begin{equation}",
    "\\end{equation}",
    "*bold*",
    "/it/",
    "_ul_",
    "+st+",
    "~code~",
    "=verb=",
    "*",
    "/",
    "_",
    "+",
    "~",
    "=",
    "\\alpha",
    "\\alpha{}",
    "\\_ ",
    "$x$",
    "$$x$$",
    "\\(x\\)",
    "\\[x\\]",
    "\\command{a}",
    "@@html:<b>@@",
    "[[https://a.b][d]]",
    "[[file:a.png]]",
    "[[*Head]]",
    "[[#id]]",
    "[[(ref)]]",
    "[[gh:a/b]]",
    "<https://x.y>",
    "https://x.y/z",
    "<<target>>",
    "<<<radio>>>",
    "radio",
    "<<<a =b>>>",
    "a =b ",
    "=x <<<c>>>= ",
    "<<<z *a>>>",
    "z *a ~b* ",
    "c ",
    "{{{m(a,b)}}}",
    "[33%]",
    "[1/3]",
    "a_b",
    "a^{b}",
    "a_{b",
    "x^*",
    "<2024-01-01 Mon>",
    "[2024-01-01 Mon 10:00-11:00]",
    "<2024-01-01 Mon>--<2024-01-02 Tue>",
    "<%%(diary-float t 4 2)>",
    "src_rust{let x = 1;}",
    "call_f[:x](1)[:y]",
    "[cite/t:@k1; see @k2 p. 3]",
    "\\\\",
    "\\\\\n",
    "[",
    "]",
    "[[",
    "]]",
    "<",
    ">",
    "{",
    "}",
    "(",
    ")",
    "\\",
    "$",
    "@",
    "#",
    "é",
    "中文",
    "日本語",
    "😀",
    "\u{200b}",
    "\u{a0}",
    "text",
    "word",
    "A",
    ",*",
    ",#+",
    "\r",
];

fn random_document(rng: &mut Rng) -> String {
    let len = 1 + rng.below(80);
    let mut s = String::new();
    for _ in 0..len {
        s.push_str(rng.pick(TOKENS));
    }
    s
}

fn check(text: &str, options: Options) {
    let document: Vec<(Event, Range<usize>)> = Parser::new_ext(text, options.clone())
        .into_offset_iter()
        .collect();
    check_events(text, &document);
    // Export discovers radio targets differently, which can change how
    // inline markup nests.
    let export: Vec<(Event, Range<usize>)> = Parser::for_export_ext(text, options)
        .into_offset_iter()
        .collect();
    check_events(text, &export);
    let mut out = String::new();
    html::push_html(&mut out, export.into_iter().map(|(event, _)| event));
}

/// Ranges stay on char boundaries, containers are balanced and `Text` has
/// no newline outside raw containers.
fn check_events(text: &str, events: &[(Event, Range<usize>)]) {
    let mut stack: Vec<TagEnd> = Vec::new();
    // Raw containers hold their whole body in a single `Text`.
    let raw = |end: &TagEnd| {
        matches!(
            end,
            TagEnd::SrcBlock
                | TagEnd::ExampleBlock
                | TagEnd::ExportBlock
                | TagEnd::CommentBlock
                | TagEnd::Table
        )
    };
    for (event, range) in events {
        assert!(
            range.start <= range.end && range.end <= text.len(),
            "bad range {range:?} for {event:?} in {text:?}"
        );
        assert!(
            text.is_char_boundary(range.start) && text.is_char_boundary(range.end),
            "range {range:?} splits a char in {text:?}"
        );
        match event {
            Event::Start(tag) => stack.push(tag.to_end()),
            Event::End(end) => {
                let open = stack
                    .pop()
                    .unwrap_or_else(|| panic!("End({end:?}) without Start in {text:?}"));
                assert_eq!(open, *end, "mismatched End in {text:?}");
            }
            Event::Text(t) if !stack.iter().any(raw) => {
                assert!(!t.contains('\n'), "Text with newline in {text:?}")
            }
            _ => {}
        }
    }
    assert!(stack.is_empty(), "unclosed {stack:?} in {text:?}");
}

#[test]
fn random_documents_never_panic() {
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    let iterations = std::env::var("PULLORG_FUZZ_ITERATIONS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(4000);
    for i in 0..iterations {
        let text = random_document(&mut rng);
        let mut options = Options::default();
        match i % 4 {
            1 => options.sub_superscripts = SubSuperscripts::Braces,
            2 => options.sub_superscripts = SubSuperscripts::Never,
            3 => options.inlinetask_min_level = Some(3),
            _ => {}
        }
        check(&text, options);
    }
}

#[test]
fn normalization_only_replaces_crlf() {
    use std::borrow::Cow;
    assert!(matches!(
        normalize_line_endings("a\nb\rc"),
        Cow::Borrowed(_)
    ));
    assert_eq!(normalize_line_endings("a\r\nb\nc\rd\r\n"), "a\nb\nc\rd\n");
}

#[test]
fn crlf_fixtures_parse_after_normalization() {
    for entry in std::fs::read_dir("tests/fixtures").unwrap() {
        let path = entry.unwrap().path();
        if path.extension().and_then(|e| e.to_str()) != Some("org") {
            continue;
        }
        let text = std::fs::read_to_string(&path).unwrap();
        let crlf = text.replace('\n', "\r\n");
        let normalized = normalize_line_endings(&crlf);
        assert_eq!(normalized, text, "{}", path.display());
        check(&normalized, Options::default());
        for event in Parser::new(&normalized) {
            if let Event::Text(t) = event {
                assert!(!t.contains('\r'), "{}", path.display());
            }
        }
    }
}

#[test]
fn every_prefix_and_suffix_of_fixtures_parses() {
    // Truncated documents exercise every "unexpected end of input" path.
    for entry in std::fs::read_dir("tests/fixtures").unwrap() {
        let path = entry.unwrap().path();
        if path.extension().and_then(|e| e.to_str()) != Some("org") {
            continue;
        }
        let text = std::fs::read_to_string(&path).unwrap();
        let step = (text.len() / 40).max(1);
        let mut cut = 0;
        while cut <= text.len() {
            if text.is_char_boundary(cut) {
                check(&text[..cut], Options::default());
                check(&text[cut..], Options::default());
            }
            cut += step;
        }
    }
}

#[test]
fn inline_parser_never_panics() {
    let mut rng = Rng(0x2545_F491_4F6C_DD1D);
    for _ in 0..2000 {
        let text = random_document(&mut rng);
        let _: Vec<_> = Parser::new_inline(&text).collect();
        for (_, range) in Parser::new_inline_ext(&text, Options::default()).into_offset_iter() {
            assert!(range.start <= range.end && range.end <= text.len());
        }
    }
}
