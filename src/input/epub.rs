//! .epub parsing (with zip-bomb and XML-nesting guards).
use std::collections::{HashMap, HashSet};
use std::io::{Cursor, Read};
use std::path::{Component, Path, PathBuf};

use anyhow::{Context, anyhow, bail};
use scraper::{ElementRef, Html, Node, Selector};
use unicode_normalization::UnicodeNormalization;

use super::{Book, Chapter, collapse};
use crate::preprocess::is_supported_lang;

/// Paragraphs and first h1-h3 text of an (X)HTML document.
pub(super) fn html_paragraphs(html: &str) -> (Vec<String>, Option<String>) {
    fn walk(
        el: ElementRef,
        depth: usize,
        paras: &mut Vec<String>,
        cur: &mut String,
        h: &mut Option<String>,
    ) {
        let name = el.value().name();
        // Depth cap: hostile nesting would overflow the (small) blocking-thread stack.
        // `rt`/`rp`: ruby readings (furigana) would be spoken twice.
        if depth > 256
            || matches!(
                name,
                "script" | "style" | "head" | "nav" | "sup" | "rt" | "rp"
            )
        {
            return;
        }
        // Soft breaks: a line break or a table cell is a space, not a paragraph.
        if matches!(name, "br" | "td" | "th") {
            cur.push(' ');
        }
        if h.is_none() && matches!(name, "h1" | "h2" | "h3") {
            *h = Some(collapse(&el.text().collect::<String>())).filter(|t| !t.is_empty());
        }
        let block = matches!(
            name,
            "p" | "div"
                | "h1"
                | "h2"
                | "h3"
                | "h4"
                | "h5"
                | "h6"
                | "li"
                | "ul"
                | "ol"
                | "dt"
                | "dd"
                | "blockquote"
                | "pre"
                | "figcaption"
                | "table"
                | "tr"
                | "section"
                | "article"
                | "aside"
                | "header"
                | "footer"
        );
        if block {
            flush(paras, cur);
        }
        for child in el.children() {
            match child.value() {
                Node::Text(t) => cur.push_str(t),
                Node::Element(_) => {
                    if let Some(c) = ElementRef::wrap(child) {
                        walk(c, depth + 1, paras, cur, h);
                    }
                }
                _ => {}
            }
        }
        if block {
            flush(paras, cur);
        }
    }
    fn flush(paras: &mut Vec<String>, cur: &mut String) {
        let p = collapse(cur);
        if !p.is_empty() {
            paras.push(p);
        }
        cur.clear();
    }
    let doc = Html::parse_document(html);
    let (mut paras, mut cur, mut h) = (Vec::new(), String::new(), None);
    walk(doc.root_element(), 0, &mut paras, &mut cur, &mut h);
    flush(&mut paras, &mut cur);
    (paras, h)
}

const DC_NS: &str = "http://purl.org/dc/elements/1.1/";

/// A parsed XML element: just what the OPF, container and NCX readers need.
struct Xml {
    name: String,
    ns: Option<String>,
    attrs: Vec<(String, String)>,
    /// The element's last text run (like a text-only element's content).
    text: Option<String>,
    children: Vec<Xml>,
}

impl Xml {
    fn attr(&self, name: &str) -> Option<&str> {
        let (_, v) = self.attrs.iter().find(|(n, _)| n == name)?;
        Some(v)
    }

    /// First descendant with this local name, depth first.
    fn find(&self, name: &str) -> Option<&Xml> {
        self.children.iter().find_map(|c| {
            if c.name == name {
                Some(c)
            } else {
                c.find(name)
            }
        })
    }
}

/// Iterative (no recursion on hostile nesting); `xml_depth` already capped the depth.
fn parse_xml(content: &[u8]) -> anyhow::Result<Xml> {
    use xml::reader::{ParserConfig, XmlEvent};
    if content.len() < 4 {
        bail!("XML content is empty");
    }
    let utf16;
    let content = match content {
        [0xef, 0xbb, 0xbf, rest @ ..] => rest,
        [bom @ (0xfe | 0xff), _, rest @ ..] => {
            let unit = |c: &[u8; 2]| {
                if *bom == 0xfe {
                    u16::from_be_bytes(*c)
                } else {
                    u16::from_le_bytes(*c)
                }
            };
            utf16 = String::from_utf16_lossy(
                &rest.as_chunks::<2>().0.iter().map(unit).collect::<Vec<_>>(),
            );
            utf16.as_bytes()
        }
        _ => content,
    };
    let reader = ParserConfig::new()
        .add_entity("nbsp", " ")
        .add_entity("copy", "©")
        .add_entity("reg", "®")
        .create_reader(content);
    let (mut stack, mut root): (Vec<Xml>, Option<Xml>) = (Vec::new(), None);
    for event in reader {
        match event? {
            XmlEvent::StartElement {
                name, attributes, ..
            } => stack.push(Xml {
                name: name.local_name,
                ns: name.namespace,
                attrs: attributes
                    .into_iter()
                    .map(|a| (a.name.local_name, a.value))
                    .collect(),
                text: None,
                children: Vec::new(),
            }),
            XmlEvent::EndElement { .. } => {
                let done = stack.pop().context("unbalanced XML")?;
                match stack.last_mut() {
                    Some(parent) => parent.children.push(done),
                    None => root = Some(done),
                }
            }
            XmlEvent::Characters(t) => {
                if let Some(top) = stack.last_mut() {
                    top.text = Some(t);
                }
            }
            _ => {}
        }
    }
    root.context("no XML elements")
}

/// `%C5%AB` → `ū`; None when the result is not UTF-8.
fn percent_decode(s: &str) -> Option<String> {
    let b = s.as_bytes();
    let (mut out, mut i) = (Vec::with_capacity(b.len()), 0);
    while i < b.len() {
        let hex = b
            .get(i + 1..i + 3)
            .and_then(|h| u8::from_str_radix(std::str::from_utf8(h).ok()?, 16).ok());
        match (b[i], hex) {
            (b'%', Some(v)) => {
                out.push(v);
                i += 3;
            }
            (c, _) => {
                out.push(c);
                i += 1;
            }
        }
    }
    String::from_utf8(out).ok()
}

/// `href` relative to `base`, with `.` and `..` resolved inside the archive (never above its root).
fn join(base: &Path, href: &str) -> PathBuf {
    let mut out = PathBuf::new();
    for part in base.join(href).components() {
        match part {
            Component::ParentDir => {
                out.pop();
            }
            Component::CurDir => {}
            part => out.push(part),
        }
    }
    out
}

/// An archive entry by name, also tried percent-decoded (hrefs are URLs, zip names are not).
fn entry(zip: &mut zip::ZipArchive<Cursor<&[u8]>>, path: &Path) -> Option<Vec<u8>> {
    let name = path.to_str()?;
    let mut buf = Vec::new();
    for name in [Some(name.to_string()), percent_decode(name)]
        .into_iter()
        .flatten()
    {
        if let Ok(mut f) = zip.by_name(&name) {
            // Sizes were checked by `check_unpacked_size`; the cap is a second line of defence.
            f.by_ref()
                .take(MAX_MARKUP_MB << 20)
                .read_to_end(&mut buf)
                .ok()?;
            return Some(buf);
        }
    }
    None
}

/// Document path → chapter title, from the NCX table of contents the spine names (EPUB 2, also in most
/// EPUB 3 books) or else the EPUB 3 nav document. The first (outermost) label of a document wins.
fn toc_labels(
    zip: &mut zip::ZipArchive<Cursor<&[u8]>>,
    spine: &Xml,
    manifest: &HashMap<&str, (PathBuf, &str, Option<&str>)>,
    nav_item: Option<&(PathBuf, &str, Option<&str>)>,
) -> HashMap<PathBuf, String> {
    // (target, label) in reading order; NCX points sort by playOrder within each level.
    fn ncx_points(parent: &Xml, base: &Path, out: &mut Vec<(PathBuf, String)>) {
        let mut points: Vec<(Option<usize>, &Xml)> = parent
            .children
            .iter()
            .filter(|c| c.name == "navPoint")
            .map(|c| (c.attr("playOrder").and_then(|n| n.parse().ok()), c))
            .collect();
        points.sort_by_key(|(order, _)| *order);
        for (_, point) in points {
            let src = point.find("content").and_then(|c| c.attr("src"));
            let label = point
                .find("navLabel")
                .and_then(|l| l.children.first()?.text.as_deref());
            if let (Some(src), Some(label)) = (src, label) {
                let file = src.split('#').next().unwrap_or_default();
                out.push((join(base, file), label.to_string()));
                ncx_points(point, base, out);
            }
        }
    }
    let mut points = Vec::new();
    let ncx = spine
        .attr("toc")
        .and_then(|id| manifest.get(id))
        .and_then(|(path, ..)| Some((path, parse_xml(&entry(zip, path)?).ok()?)));
    if let Some((path, root)) = &ncx
        && let Some(map) = root.find("navMap")
    {
        ncx_points(map, path.parent().unwrap_or(Path::new("")), &mut points);
    }
    if points.is_empty()
        && let Some((path, ..)) = nav_item
        && let Some(html) = entry(zip, path).and_then(|b| String::from_utf8(b).ok())
    {
        let doc = Html::parse_document(&html);
        let navs: Vec<ElementRef> = doc
            .select(&Selector::parse("nav").expect("valid selector"))
            .collect();
        let is_toc = |n: &&ElementRef| {
            n.attr("epub:type")
                .is_some_and(|t| t.split_whitespace().any(|w| w == "toc"))
        };
        let link = Selector::parse("a[href]").expect("valid selector");
        if let Some(nav) = navs.iter().find(is_toc).or(navs.first()) {
            let base = path.parent().unwrap_or(Path::new(""));
            for a in nav.select(&link) {
                let file = a
                    .attr("href")
                    .unwrap_or_default()
                    .split('#')
                    .next()
                    .unwrap_or_default();
                points.push((join(base, file), a.text().collect::<String>()));
            }
        }
    }
    let mut labels = HashMap::new();
    for (path, label) in points {
        labels.entry(path).or_insert_with(|| collapse(&label));
    }
    labels
}

/// Unpacked size caps: markup becomes a string plus a DOM (many times its size), so it gets the
/// lower per-file cap; images and fonts are only counted in the total.
pub(super) const MAX_MARKUP_MB: u64 = 16;
const MAX_ENTRY_MB: u64 = 64;
const MAX_UNPACKED_MB: u64 = 256;
/// container.xml / .opf / .ncx are parsed into a tree and searched recursively, so a deeply nested
/// file would overflow the stack and kill the whole process.
const MAX_XML_DEPTH: usize = 256;

/// Deepest tag nesting in XML (a rough scan; quoted attribute values may hold `>` or `/>`).
pub(super) fn xml_depth(b: &[u8]) -> usize {
    let (mut depth, mut max, mut i) = (0usize, 0usize, 0);
    while let Some(off) = b[i..].iter().position(|&c| c == b'<') {
        let start = i + off + 1;
        let kind = b.get(start).copied();
        let (mut end, mut quote) = (start, None);
        while let Some(&c) = b.get(end) {
            match quote {
                Some(q) if c == q => quote = None,
                Some(_) => {}
                // comments and `<?..?>` may hold lone quotes; only element tags have attributes
                None if (c == b'"' || c == b'\'') && !matches!(kind, Some(b'!' | b'?')) => {
                    quote = Some(c)
                }
                None if c == b'>' => break,
                None => {}
            }
            end += 1;
        }
        match kind {
            Some(b'/') => depth = depth.saturating_sub(1),
            Some(b'?' | b'!') => {}
            _ if b[start..end].ends_with(b"/") => {}
            _ => {
                depth += 1;
                max = max.max(depth);
            }
        }
        i = end.min(b.len());
    }
    max
}

/// Zip-bomb guard: entries are inflated fully into memory, so measure the real (not the declared)
/// unpacked sizes first.
fn check_unpacked_size(bytes: &[u8]) -> anyhow::Result<()> {
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).context("invalid EPUB file")?;
    let mut total = 0;
    for i in 0..zip.len() {
        let entry = zip.by_index(i).context("invalid EPUB file")?;
        let name = entry.name().unwrap_or_default().to_ascii_lowercase();
        let xml = [".xml", ".opf", ".ncx"]
            .iter()
            .any(|ext| name.ends_with(ext));
        let markup = xml
            || [".xhtml", ".html", ".htm"]
                .iter()
                .any(|ext| name.ends_with(ext));
        let limit = if markup { MAX_MARKUP_MB } else { MAX_ENTRY_MB } << 20;
        let mut entry = entry.take(limit + 1);
        let mut buf = Vec::new();
        let n = if xml {
            entry.read_to_end(&mut buf).context("invalid EPUB file")? as u64
        } else {
            std::io::copy(&mut entry, &mut std::io::sink()).context("invalid EPUB file")?
        };
        total += n;
        if n > limit || total > MAX_UNPACKED_MB << 20 {
            bail!(
                "EPUB is too large when unpacked (limit {MAX_MARKUP_MB} MB per text file, \
                 {MAX_ENTRY_MB} MB per image, {MAX_UNPACKED_MB} MB in total)"
            );
        }
        if xml && xml_depth(&buf) > MAX_XML_DEPTH {
            bail!("invalid EPUB file: {name} is nested too deeply");
        }
    }
    Ok(())
}

/// .epub: metadata title/author + ordered spine docs as chapters, HTML stripped into paragraphs,
/// plus `dc:language` as a supported code (`en-US` → `en`, `pt_BR` → `pt`) when there is one.
pub fn parse_epub(bytes: &[u8]) -> anyhow::Result<Book> {
    check_unpacked_size(bytes)?;
    let invalid = || anyhow!("invalid EPUB file");
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).context("invalid EPUB file")?;
    let container =
        parse_xml(&entry(&mut zip, Path::new("META-INF/container.xml")).ok_or_else(invalid)?)?;
    let root_file = PathBuf::from(
        container
            .find("rootfile")
            .and_then(|r| r.attr("full-path"))
            .ok_or_else(invalid)?,
    );
    let opf = parse_xml(&entry(&mut zip, &root_file).ok_or_else(invalid)?)
        .context("invalid EPUB file")?;
    let base = root_file.parent().unwrap_or(Path::new(""));
    let (manifest_el, spine_el, metadata) = (
        opf.find("manifest").ok_or_else(invalid)?,
        opf.find("spine").ok_or_else(invalid)?,
        opf.find("metadata").ok_or_else(invalid)?,
    );
    // id → (path in the archive, media type, properties)
    let manifest: HashMap<&str, (PathBuf, &str, Option<&str>)> = manifest_el
        .children
        .iter()
        .filter_map(|i| {
            let (id, href, mime) = (i.attr("id")?, i.attr("href")?, i.attr("media-type")?);
            Some((id, (join(base, href), mime, i.attr("properties"))))
        })
        .collect();

    let meta = |key: &str| {
        let item = metadata
            .children
            .iter()
            .find(|c| c.ns.as_deref() == Some(DC_NS) && c.name == key)?;
        Some(
            collapse(item.text.as_deref().unwrap_or_default())
                .nfc()
                .collect::<String>(),
        )
        .filter(|v| !v.is_empty())
    };
    let title = meta("title").unwrap_or_else(|| "Untitled".to_string());
    let author = meta("creator");
    let lang = meta("language")
        .map(|l| {
            l.split(['-', '_'])
                .next()
                .unwrap_or_default()
                .to_lowercase()
        })
        .filter(|l| is_supported_lang(l));
    let nav_item = manifest
        .values()
        .find(|(.., props)| props.is_some_and(|p| p.split_whitespace().any(|w| w == "nav")));
    let labels = toc_labels(&mut zip, spine_el, &manifest, nav_item);

    // A spine listing one document many times would multiply it in memory.
    let mut seen = HashSet::new();
    let idrefs: Vec<&str> = spine_el
        .children
        .iter()
        .filter_map(|s| {
            // Non-linear items (cover, footnote pages) are not part of the reading order.
            let linear = s.attr("linear").unwrap_or("yes") == "yes";
            s.attr("idref").filter(|id| linear && seen.insert(*id))
        })
        .collect();
    let mut chapters = Vec::new();
    for id in idrefs {
        let Some((path, mime, _)) = manifest.get(id) else {
            continue;
        };
        if !matches!(*mime, "application/xhtml+xml" | "text/html") {
            continue;
        }
        let Some(html) = entry(&mut zip, path).and_then(|b| String::from_utf8(b).ok()) else {
            continue;
        };
        let (paras, first_heading) = html_paragraphs(&html);
        // NFC like the other formats (and the chapter-heading regex).
        let text: String = paras.join("\n\n").nfc().collect();
        // Skip near-empty pages (a cover or half-title with one word); Chinese, Japanese and
        // Korean text has no spaces, so count its characters instead.
        let cjk = text
            .chars()
            .filter(|c| matches!(c, '\u{3040}'..='\u{30FF}' | '\u{3400}'..='\u{9FFF}' | '\u{AC00}'..='\u{D7AF}'))
            .count();
        if text.split_whitespace().count() < 2 && cjk < 10 {
            continue;
        }
        let title: String = labels
            .get(path)
            .filter(|l| !l.is_empty())
            .cloned()
            .or(first_heading)
            .unwrap_or_else(|| format!("Chapter {}", chapters.len() + 1))
            .nfc()
            .collect();
        chapters.push(Chapter { title, text });
    }
    Ok(Book {
        title,
        author,
        chapters,
        lang,
    })
}
