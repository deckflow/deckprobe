// Generates the synthetic sample documents shipped in public/samples/.
//
// Everything here is invented for the demo: no private fixture corpus, no real
// customer content. Outputs are deterministic (fixed timestamps, stored ZIP
// entries) so regenerating never produces a spurious diff.
//
//   node scripts/make-samples.mjs
//
// Dev and build scripts generate these files locally. Do not commit them.

import { mkdirSync, writeFileSync } from "node:fs";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const OUT_DIR = resolve(dirname(fileURLToPath(import.meta.url)), "../public/samples");
const encoder = new TextEncoder();
const STAMP = "2026-01-15T09:30:00Z";

/* ---------------------------------------------------------------- zip ---- */

function concat(...parts) {
  const output = new Uint8Array(parts.reduce((n, p) => n + p.length, 0));
  let offset = 0;
  for (const part of parts) {
    output.set(part, offset);
    offset += part.length;
  }
  return output;
}

const le16 = (v) => Uint8Array.of(v & 0xff, (v >>> 8) & 0xff);
const le32 = (v) =>
  Uint8Array.of(v & 0xff, (v >>> 8) & 0xff, (v >>> 16) & 0xff, (v >>> 24) & 0xff);

const crcTable = Array.from({ length: 256 }, (_, index) => {
  let value = index;
  for (let bit = 0; bit < 8; bit += 1) {
    value = value & 1 ? 0xedb88320 ^ (value >>> 1) : value >>> 1;
  }
  return value >>> 0;
});

function crc32(bytes) {
  let value = 0xffffffff;
  for (const byte of bytes) value = crcTable[(value ^ byte) & 0xff] ^ (value >>> 8);
  return (value ^ 0xffffffff) >>> 0;
}

/** Store-only ZIP writer — same shape the SDK's own smoke tests build. */
function storedZip(entries) {
  const localParts = [];
  const centralParts = [];
  let localOffset = 0;
  for (const [name, text] of entries) {
    const data = typeof text === "string" ? encoder.encode(text) : text;
    const nameBytes = encoder.encode(name);
    const checksum = crc32(data);
    const local = concat(
      le32(0x04034b50), le16(20), le16(0), le16(0), le16(0), le16(0),
      le32(checksum), le32(data.length), le32(data.length),
      le16(nameBytes.length), le16(0), nameBytes, data,
    );
    localParts.push(local);
    centralParts.push(concat(
      le32(0x02014b50), le16(20), le16(20), le16(0), le16(0), le16(0), le16(0),
      le32(checksum), le32(data.length), le32(data.length),
      le16(nameBytes.length), le16(0), le16(0), le16(0), le16(0),
      le32(0), le32(localOffset), nameBytes,
    ));
    localOffset += local.length;
  }
  const central = concat(...centralParts);
  return concat(
    ...localParts, central,
    le32(0x06054b50), le16(0), le16(0),
    le16(entries.length), le16(entries.length),
    le32(central.length), le32(localOffset), le16(0),
  );
}

/* ------------------------------------------------------- shared parts ---- */

const XML = '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>\n';
const PKG_REL = "http://schemas.openxmlformats.org/package/2006/relationships";
const OFFICE_REL = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

function contentTypes(overrides, defaults = []) {
  const defs = [
    ['rels', 'application/vnd.openxmlformats-package.relationships+xml'],
    ['xml', 'application/xml'],
    ...defaults,
  ];
  return XML +
    `<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">` +
    defs.map(([ext, type]) => `<Default Extension="${ext}" ContentType="${type}"/>`).join("") +
    overrides.map(([part, type]) => `<Override PartName="${part}" ContentType="${type}"/>`).join("") +
    `</Types>`;
}

function rels(entries) {
  return XML + `<Relationships xmlns="${PKG_REL}">` +
    entries.map(([id, type, target]) =>
      `<Relationship Id="${id}" Type="${OFFICE_REL}/${type}" Target="${target}"/>`).join("") +
    `</Relationships>`;
}

/** docProps/core.xml — drives document.title / document.author evidence. */
function coreProps({ title, creator, subject, keywords, description }) {
  return XML +
    `<cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties"` +
    ` xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:dcterms="http://purl.org/dc/terms/"` +
    ` xmlns:dcmitype="http://purl.org/dc/dcmitype/" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance">` +
    `<dc:title>${title}</dc:title>` +
    `<dc:subject>${subject}</dc:subject>` +
    `<dc:creator>${creator}</dc:creator>` +
    `<cp:keywords>${keywords}</cp:keywords>` +
    `<dc:description>${description}</dc:description>` +
    `<cp:lastModifiedBy>${creator}</cp:lastModifiedBy>` +
    `<cp:revision>3</cp:revision>` +
    `<dcterms:created xsi:type="dcterms:W3CDTF">${STAMP}</dcterms:created>` +
    `<dcterms:modified xsi:type="dcterms:W3CDTF">${STAMP}</dcterms:modified>` +
    `<cp:category>DeckProbe demo</cp:category>` +
    `</cp:coreProperties>`;
}

/** docProps/app.xml — drives document.application / saved-statistic evidence. */
function appProps(extra) {
  return XML +
    `<Properties xmlns="http://schemas.openxmlformats.org/officeDocument/2006/extended-properties"` +
    ` xmlns:vt="http://schemas.openxmlformats.org/officeDocument/2006/docPropsVTypes">` +
    `<Application>DeckProbe Sample Builder</Application>` +
    `<AppVersion>16.0000</AppVersion>` +
    `<Company>Deckflow</Company>` +
    extra +
    `</Properties>`;
}

const CORE_CT = ["/docProps/core.xml", "application/vnd.openxmlformats-package.core-properties+xml"];
const APP_CT = ["/docProps/app.xml", "application/vnd.openxmlformats-officedocument.extended-properties+xml"];
const PROP_RELS = [
  ["rId100", "metadata/core-properties", "docProps/core.xml"],
  ["rId101", "extended-properties", "docProps/app.xml"],
];

/* --------------------------------------------------------------- docx ---- */

function buildDocx() {
  const W = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
  const para = (text, style) =>
    `<w:p>${style ? `<w:pPr><w:pStyle w:val="${style}"/></w:pPr>` : ""}` +
    `<w:r><w:t xml:space="preserve">${text}</w:t></w:r></w:p>`;
  const cell = (text) =>
    `<w:tc><w:tcPr><w:tcW w:w="3000" w:type="dxa"/></w:tcPr>${para(text)}</w:tc>`;

  const body =
    para("Field Notes: Probing Without Opening", "Title") +
    para("This document is synthetic. It exists so the DeckProbe browser demo has something to probe when you do not have a file at hand.") +
    para("Structure") +
    `<w:tbl><w:tblPr><w:tblW w:w="9000" w:type="dxa"/></w:tblPr>` +
    `<w:tblGrid><w:gridCol w:w="3000"/><w:gridCol w:w="3000"/><w:gridCol w:w="3000"/></w:tblGrid>` +
    `<w:tr>${cell("Signal")}${cell("Level")}${cell("Cost")}</w:tr>` +
    `<w:tr>${cell("Identity")}${cell("header")}${cell("low")}</w:tr>` +
    `<w:tr>${cell("Metadata")}${cell("metadata")}${cell("low")}</w:tr>` +
    `<w:tr>${cell("Structure")}${cell("deep")}${cell("moderate")}</w:tr>` +
    `</w:tbl>` +
    para("The probe reads only the parts its plan selects. Bytes never leave the tab.") +
    `<w:sectPr><w:pgSz w:w="11906" w:h="16838"/>` +
    `<w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr>`;

  return storedZip([
    ["[Content_Types].xml", contentTypes([
      ["/word/document.xml", "application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"],
      CORE_CT, APP_CT,
    ])],
    ["_rels/.rels", rels([["rId1", "officeDocument", "word/document.xml"], ...PROP_RELS])],
    ["word/document.xml", XML + `<w:document xmlns:w="${W}"><w:body>${body}</w:body></w:document>`],
    ["docProps/core.xml", coreProps({
      title: "Field Notes: Probing Without Opening",
      creator: "DeckProbe Demo",
      subject: "Synthetic sample document",
      keywords: "deckprobe; sample; wasm",
      description: "Generated by scripts/make-samples.mjs for the browser demo.",
    })],
    ["docProps/app.xml", appProps(
      `<Pages>2</Pages><Words>96</Words><Characters>604</Characters>` +
      `<Paragraphs>6</Paragraphs><Lines>12</Lines><CharactersWithSpaces>700</CharactersWithSpaces>` +
      `<Template>Normal.dotm</Template><DocSecurity>0</DocSecurity>`)],
  ]);
}

/* --------------------------------------------------------------- xlsx ---- */

function buildXlsx() {
  const S = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
  const strings = [
    "Region", "Probes", "Median ms",
    "EMEA", "APAC", "AMER",
    "Level", "Share",
    "header", "metadata", "deep",
  ];
  const si = strings.map((s) => `<si><t>${s}</t></si>`).join("");

  // c/@t="s" indexes sharedStrings; bare values are numeric.
  const row = (r, cells) =>
    `<row r="${r}">${cells.map(([ref, value, type]) =>
      `<c r="${ref}${r}"${type ? ` t="${type}"` : ""}><v>${value}</v></c>`).join("")}</row>`;

  const sheet1 = XML + `<worksheet xmlns="${S}"><dimension ref="A1:C4"/><sheetData>` +
    row(1, [["A", 0, "s"], ["B", 1, "s"], ["C", 2, "s"]]) +
    row(2, [["A", 3, "s"], ["B", 1284], ["C", 6]]) +
    row(3, [["A", 4, "s"], ["B", 977], ["C", 8]]) +
    row(4, [["A", 5, "s"], ["B", 2310], ["C", 5]]) +
    `</sheetData></worksheet>`;

  const sheet2 = XML + `<worksheet xmlns="${S}"><dimension ref="A1:B4"/><sheetData>` +
    row(1, [["A", 6, "s"], ["B", 7, "s"]]) +
    row(2, [["A", 8, "s"], ["B", 0.41]]) +
    row(3, [["A", 9, "s"], ["B", 0.47]]) +
    row(4, [["A", 10, "s"], ["B", 0.12]]) +
    `</sheetData></worksheet>`;

  return storedZip([
    ["[Content_Types].xml", contentTypes([
      ["/xl/workbook.xml", "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"],
      ["/xl/worksheets/sheet1.xml", "application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"],
      ["/xl/worksheets/sheet2.xml", "application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"],
      ["/xl/sharedStrings.xml", "application/vnd.openxmlformats-officedocument.spreadsheetml.sharedStrings+xml"],
      CORE_CT, APP_CT,
    ])],
    ["_rels/.rels", rels([["rId1", "officeDocument", "xl/workbook.xml"], ...PROP_RELS])],
    ["xl/workbook.xml", XML + `<workbook xmlns="${S}" xmlns:r="${OFFICE_REL}">` +
      `<sheets><sheet name="Probe volume" sheetId="1" r:id="rId1"/>` +
      `<sheet name="Level mix" sheetId="2" r:id="rId2"/></sheets></workbook>`],
    ["xl/_rels/workbook.xml.rels", rels([
      ["rId1", "worksheet", "worksheets/sheet1.xml"],
      ["rId2", "worksheet", "worksheets/sheet2.xml"],
      ["rId3", "sharedStrings", "sharedStrings.xml"],
    ])],
    ["xl/worksheets/sheet1.xml", sheet1],
    ["xl/worksheets/sheet2.xml", sheet2],
    ["xl/sharedStrings.xml", XML +
      `<sst xmlns="${S}" count="${strings.length}" uniqueCount="${strings.length}">${si}</sst>`],
    ["docProps/core.xml", coreProps({
      title: "Probe Volume by Region",
      creator: "DeckProbe Demo",
      subject: "Synthetic sample workbook",
      keywords: "deckprobe; sample; wasm",
      description: "Generated by scripts/make-samples.mjs for the browser demo.",
    })],
    ["docProps/app.xml", appProps(
      `<DocSecurity>0</DocSecurity><ScaleCrop>false</ScaleCrop>` +
      `<HeadingPairs><vt:vector size="2" baseType="variant">` +
      `<vt:variant><vt:lpstr>Worksheets</vt:lpstr></vt:variant>` +
      `<vt:variant><vt:i4>2</vt:i4></vt:variant></vt:vector></HeadingPairs>` +
      `<TitlesOfParts><vt:vector size="2" baseType="lpstr">` +
      `<vt:lpstr>Probe volume</vt:lpstr><vt:lpstr>Level mix</vt:lpstr>` +
      `</vt:vector></TitlesOfParts>`)],
  ]);
}

/* --------------------------------------------------------------- pptx ---- */

function buildPptx() {
  const P = "http://schemas.openxmlformats.org/presentationml/2006/main";
  const A = "http://schemas.openxmlformats.org/drawingml/2006/main";
  const ns = `xmlns:a="${A}" xmlns:r="${OFFICE_REL}" xmlns:p="${P}"`;

  const accents = ["00A3A3", "1F8A5B", "C45C26", "5B6B82", "152033", "C9D2DF"];
  const theme = XML + `<a:theme xmlns:a="${A}" name="DeckProbe"><a:themeElements>` +
    `<a:clrScheme name="DeckProbe">` +
    `<a:dk1><a:sysClr val="windowText" lastClr="000000"/></a:dk1>` +
    `<a:lt1><a:sysClr val="window" lastClr="FFFFFF"/></a:lt1>` +
    `<a:dk2><a:srgbClr val="152033"/></a:dk2><a:lt2><a:srgbClr val="E8ECF1"/></a:lt2>` +
    accents.map((hex, i) => `<a:accent${i + 1}><a:srgbClr val="${hex}"/></a:accent${i + 1}>`).join("") +
    `<a:hlink><a:srgbClr val="00A3A3"/></a:hlink>` +
    `<a:folHlink><a:srgbClr val="5B6B82"/></a:folHlink></a:clrScheme>` +
    `<a:fontScheme name="DeckProbe">` +
    `<a:majorFont><a:latin typeface="Arial"/><a:ea typeface=""/><a:cs typeface=""/></a:majorFont>` +
    `<a:minorFont><a:latin typeface="Arial"/><a:ea typeface=""/><a:cs typeface=""/></a:minorFont>` +
    `</a:fontScheme><a:fmtScheme name="DeckProbe">` +
    // fill/line/effect/background style lists each require three entries.
    `<a:fillStyleLst>${'<a:solidFill><a:schemeClr val="phClr"/></a:solidFill>'.repeat(3)}</a:fillStyleLst>` +
    `<a:lnStyleLst>${'<a:ln w="9525"><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:ln>'.repeat(3)}</a:lnStyleLst>` +
    `<a:effectStyleLst>${"<a:effectStyle><a:effectLst/></a:effectStyle>".repeat(3)}</a:effectStyleLst>` +
    `<a:bgFillStyleLst>${'<a:solidFill><a:schemeClr val="phClr"/></a:solidFill>'.repeat(3)}</a:bgFillStyleLst>` +
    `</a:fmtScheme></a:themeElements></a:theme>`;

  const spTree = (shapes) =>
    `<p:cSld><p:spTree>` +
    `<p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr>` +
    `<p:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/>` +
    `<a:chOff x="0" y="0"/><a:chExt cx="0" cy="0"/></a:xfrm></p:grpSpPr>` +
    shapes + `</p:spTree></p:cSld>`;

  const textBox = (id, name, x, y, cx, cy, lines) =>
    `<p:sp><p:nvSpPr><p:cNvPr id="${id}" name="${name}"/>` +
    `<p:cNvSpPr><a:spLocks noGrp="1"/></p:cNvSpPr><p:nvPr/></p:nvSpPr>` +
    `<p:spPr><a:xfrm><a:off x="${x}" y="${y}"/><a:ext cx="${cx}" cy="${cy}"/></a:xfrm>` +
    `<a:prstGeom prst="rect"><a:avLst/></a:prstGeom></p:spPr>` +
    `<p:txBody><a:bodyPr/><a:lstStyle/>` +
    lines.map(({ text, size }) =>
      `<a:p><a:r><a:rPr lang="en-US" sz="${size}" dirty="0"/>` +
      `<a:t>${text}</a:t></a:r></a:p>`).join("") +
    `</p:txBody></p:sp>`;

  const slide = (title, subtitle) => XML +
    `<p:sld ${ns}>` +
    spTree(textBox(2, "Title", 838200, 1600200, 10515600, 1325563, [{ text: title, size: 4000 }]) +
      textBox(3, "Body", 838200, 3200400, 10515600, 1325563, [{ text: subtitle, size: 2000 }])) +
    `<p:clrMapOvr><a:overrideClrMapping bg1="lt1" tx1="dk1" bg2="lt2" tx2="dk2"` +
    ` accent1="accent1" accent2="accent2" accent3="accent3" accent4="accent4"` +
    ` accent5="accent5" accent6="accent6" hlink="hlink" folHlink="folHlink"/></p:clrMapOvr>` +
    `</p:sld>`;

  const CLR_MAP = `<p:clrMap bg1="lt1" tx1="dk1" bg2="lt2" tx2="dk2"` +
    ` accent1="accent1" accent2="accent2" accent3="accent3" accent4="accent4"` +
    ` accent5="accent5" accent6="accent6" hlink="hlink" folHlink="folHlink"/>`;

  const slideMaster = XML + `<p:sldMaster ${ns}>` + spTree("") + CLR_MAP +
    `<p:sldLayoutIdLst><p:sldLayoutId id="2147483649" r:id="rId1"/></p:sldLayoutIdLst>` +
    `</p:sldMaster>`;

  const slideLayout = XML +
    `<p:sldLayout ${ns} type="titleOnly" preserve="1">` + spTree("") + `</p:sldLayout>`;

  const slides = [
    ["Probe a document without opening it", "Same Rust engine as the CLI, compiled to WebAssembly."],
    ["Evidence, not a preview", "Every fact carries a source path and a confidence grade."],
    ["Bounded by design", "The planner reads only what the requested targets need."],
    ["Measured, not guessed", "Every probe reports the bytes it actually read."],
  ];

  const sldIds = slides.map((_, i) =>
    `<p:sldId id="${256 + i}" r:id="rId${i + 2}"/>`).join("");

  const presentation = XML + `<p:presentation ${ns} saveSubsetFonts="1">` +
    `<p:sldMasterIdLst><p:sldMasterId id="2147483648" r:id="rId1"/></p:sldMasterIdLst>` +
    `<p:sldIdLst>${sldIds}</p:sldIdLst>` +
    `<p:sldSz cx="12192000" cy="6858000"/>` +
    `<p:notesSz cx="6858000" cy="9144000"/>` +
    `</p:presentation>`;

  const entries = [
    ["[Content_Types].xml", contentTypes([
      ["/ppt/presentation.xml", "application/vnd.openxmlformats-officedocument.presentationml.presentation.main+xml"],
      ["/ppt/slideMasters/slideMaster1.xml", "application/vnd.openxmlformats-officedocument.presentationml.slideMaster+xml"],
      ["/ppt/slideLayouts/slideLayout1.xml", "application/vnd.openxmlformats-officedocument.presentationml.slideLayout+xml"],
      ...slides.map((_, i) => [`/ppt/slides/slide${i + 1}.xml`,
        "application/vnd.openxmlformats-officedocument.presentationml.slide+xml"]),
      ["/ppt/theme/theme1.xml", "application/vnd.openxmlformats-officedocument.theme+xml"],
      CORE_CT, APP_CT,
    ])],
    ["_rels/.rels", rels([["rId1", "officeDocument", "ppt/presentation.xml"], ...PROP_RELS])],
    ["ppt/presentation.xml", presentation],
    ["ppt/_rels/presentation.xml.rels", rels([
      ["rId1", "slideMaster", "slideMasters/slideMaster1.xml"],
      ...slides.map((_, i) => [`rId${i + 2}`, "slide", `slides/slide${i + 1}.xml`]),
      [`rId${slides.length + 2}`, "theme", "theme/theme1.xml"],
    ])],
    ["ppt/slideMasters/slideMaster1.xml", slideMaster],
    ["ppt/slideMasters/_rels/slideMaster1.xml.rels", rels([
      ["rId1", "slideLayout", "../slideLayouts/slideLayout1.xml"],
      ["rId2", "theme", "../theme/theme1.xml"],
    ])],
    ["ppt/slideLayouts/slideLayout1.xml", slideLayout],
    ["ppt/slideLayouts/_rels/slideLayout1.xml.rels", rels([
      ["rId1", "slideMaster", "../slideMasters/slideMaster1.xml"],
    ])],
  ];

  slides.forEach(([title, subtitle], i) => {
    entries.push([`ppt/slides/slide${i + 1}.xml`, slide(title, subtitle)]);
    entries.push([`ppt/slides/_rels/slide${i + 1}.xml.rels`, rels([
      ["rId1", "slideLayout", "../slideLayouts/slideLayout1.xml"],
    ])]);
  });

  entries.push(["ppt/theme/theme1.xml", theme]);
  entries.push(["docProps/core.xml", coreProps({
    title: "DeckProbe in the Browser",
    creator: "DeckProbe Demo",
    subject: "Synthetic sample deck",
    keywords: "deckprobe; sample; wasm",
    description: "Generated by scripts/make-samples.mjs for the browser demo.",
  })]);
  entries.push(["docProps/app.xml", appProps(
    `<Slides>${slides.length}</Slides><HiddenSlides>0</HiddenSlides>` +
    `<Notes>0</Notes><Words>84</Words><ParagraphCount>8</ParagraphCount>` +
    `<PresentationFormat>Widescreen</PresentationFormat><DocSecurity>0</DocSecurity>`)]);

  return storedZip(entries);
}

/* ---------------------------------------------------------------- pdf ---- */

function buildPdf() {
  const pageText = (heading, body) =>
    `BT /F1 22 Tf 72 720 Td (${heading}) Tj ET\n` +
    `BT /F1 11 Tf 72 680 Td (${body}) Tj ET\n`;

  const streams = [
    pageText("Probe a document without opening it.",
      "This synthetic PDF ships with the DeckProbe browser demo."),
    pageText("Evidence, not a preview.",
      "Each fact carries a source path and a confidence grade."),
  ];

  const objects = [];
  objects[1] = "<< /Type /Catalog /Pages 2 0 R >>";
  objects[2] = `<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 >>`;
  objects[3] = "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] " +
    "/Resources << /Font << /F1 7 0 R >> >> /Contents 5 0 R >>";
  objects[4] = "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] " +
    "/Resources << /Font << /F1 7 0 R >> >> /Contents 6 0 R >>";
  objects[5] = `<< /Length ${streams[0].length} >>\nstream\n${streams[0]}endstream`;
  objects[6] = `<< /Length ${streams[1].length} >>\nstream\n${streams[1]}endstream`;
  objects[7] = "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>";
  objects[8] = "<< /Title (Field Notes: Probing Without Opening) " +
    "/Author (DeckProbe Demo) /Subject (Synthetic sample document) " +
    "/Keywords (deckprobe, sample, wasm) " +
    "/Creator (DeckProbe Sample Builder) /Producer (DeckProbe Sample Builder 2.2) " +
    "/CreationDate (D:20260115093000Z) /ModDate (D:20260115093000Z) >>";

  let pdf = "%PDF-1.7\n%\xE2\xE3\xCF\xD3\n";
  const offsets = [];
  for (let i = 1; i < objects.length; i += 1) {
    offsets[i] = pdf.length;
    pdf += `${i} 0 obj\n${objects[i]}\nendobj\n`;
  }
  const xrefOffset = pdf.length;
  pdf += `xref\n0 ${objects.length}\n0000000000 65535 f \n`;
  for (let i = 1; i < objects.length; i += 1) {
    pdf += `${String(offsets[i]).padStart(10, "0")} 00000 n \n`;
  }
  pdf += `trailer\n<< /Size ${objects.length} /Root 1 0 R /Info 8 0 R >>\n` +
    `startxref\n${xrefOffset}\n%%EOF\n`;

  // latin1 keeps the binary comment bytes and byte offsets in sync.
  return Uint8Array.from(Buffer.from(pdf, "latin1"));
}

/* --------------------------------------------------------------- main ---- */

const SAMPLES = [
  ["deckprobe-sample.pptx", buildPptx()],
  ["deckprobe-sample.docx", buildDocx()],
  ["deckprobe-sample.xlsx", buildXlsx()],
  ["deckprobe-sample.pdf", buildPdf()],
];

mkdirSync(OUT_DIR, { recursive: true });
for (const [name, bytes] of SAMPLES) {
  writeFileSync(resolve(OUT_DIR, name), bytes);
  console.log(`${name.padEnd(26)} ${String(bytes.length).padStart(7)} bytes`);
}
