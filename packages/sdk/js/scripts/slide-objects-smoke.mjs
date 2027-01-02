// Parity guard for powerpoint.slide_objects (deckflow/deckprobe#16, #17) and
// powerpoint.slide_motion (#18), word.drawing_objects and
// excel.drawing_objects (#19).
//
// The native CLI and the WebAssembly SDK run the same engine, so a synthetic
// deck must produce byte-identical inventories through both. The deck covers
// reordered slides, a placeholder that inherits its transform, nested groups,
// a chart, one image placed twice, a duplicate shape ID, a dangling
// relationship, an external link, and a hidden slide with a 6 MiB video that
// must stay compressed when only its slide is selected.

import assert from "node:assert/strict";
import Ajv2020 from "ajv/dist/2020.js";
import { execFileSync } from "node:child_process";
import { existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const packageDirectory = resolve(fileURLToPath(new URL("..", import.meta.url)));
const repositoryRoot = resolve(packageDirectory, "../../..");
const nativeBinary = join(repositoryRoot, "target/release/deckprobe");
assert.ok(existsSync(nativeBinary), `missing ${nativeBinary}. Run: cargo build --locked --release -p deckprobe`);

const FIXTURE = String.raw`
import sys, zipfile
out = sys.argv[1]
P='xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"'
REL='http://schemas.openxmlformats.org/officeDocument/2006/relationships'
def rels(items):
    body=''.join(f'<Relationship Id="{i}" Type="{REL}/{t}" Target="{tg}"{" TargetMode=\"External\"" if ext else ""}/>' for i,t,tg,ext in items)
    return f'<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{body}</Relationships>'
def xfrm(x,y,w,h,extra='',tag='a:xfrm',inner=''):
    return f'<{tag}{extra}><a:off x="{x}" y="{y}"/><a:ext cx="{w}" cy="{h}"/>{inner}</{tag}>'
ct = '''<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Default Extension="png" ContentType="image/png"/><Default Extension="mp4" ContentType="video/mp4"/><Override PartName="/ppt/presentation.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.presentation.main+xml"/><Override PartName="/ppt/slides/slide1.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slide+xml"/><Override PartName="/ppt/slides/slide2.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slide+xml"/><Override PartName="/ppt/slideLayouts/slideLayout1.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slideLayout+xml"/><Override PartName="/ppt/slideMasters/slideMaster1.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slideMaster+xml"/><Override PartName="/ppt/charts/chart1.xml" ContentType="application/vnd.openxmlformats-officedocument.drawingml.chart+xml"/></Types>'''
# presentation order: slide2.xml first (id 257), then slide1.xml (id 256)
pres = f'<p:presentation {P}><p:sldMasterIdLst><p:sldMasterId id="2147483648" r:id="rId9"/></p:sldMasterIdLst><p:sldIdLst><p:sldId id="257" r:id="rId2"/><p:sldId id="256" r:id="rId1"/></p:sldIdLst><p:sldSz cx="12192000" cy="6858000"/></p:presentation>'
pres_rels = rels([('rId1','slide','slides/slide1.xml',False),('rId2','slide','slides/slide2.xml',False),('rId9','slideMaster','slideMasters/slideMaster1.xml',False)])
tree_head = '<p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/>'
# slide2.xml = presentation index 1: title placeholder (inherits), text box, rotated+flipped picture, nested groups, chart, picture reuse, duplicate id, hyperlink
title = '<p:sp><p:nvSpPr><p:cNvPr id="2" name="Title 1"/><p:cNvSpPr><a:spLocks noGrp="1"/></p:cNvSpPr><p:nvPr><p:ph type="title"/></p:nvPr></p:nvSpPr><p:spPr/><p:txBody><a:bodyPr/><a:p><a:r><a:t>Quarterly &amp; yearly</a:t></a:r></a:p><a:p><a:r><a:t>results</a:t></a:r></a:p></p:txBody></p:sp>'
textbox = f'<p:sp><p:nvSpPr><p:cNvPr id="3" name="TextBox 2"><a:hlinkClick r:id="rId7"/></p:cNvPr><p:cNvSpPr txBox="1"/><p:nvPr/></p:nvSpPr><p:spPr>{xfrm(914400,457200,3657600,914400)}</p:spPr><p:txBody><a:bodyPr/><a:p><a:r><a:t>Hello</a:t></a:r></a:p></p:txBody></p:sp>'
pic_rot = f'<p:pic><p:nvPicPr><p:cNvPr id="4" name="Picture 3"/><p:cNvPicPr/><p:nvPr/></p:nvPicPr><p:blipFill><a:blip r:embed="rId3"/></p:blipFill><p:spPr>{xfrm(100,200,300,400,extra=" rot=\"900000\" flipH=\"1\"")}</p:spPr></p:pic>'
child_pic = f'<p:pic><p:nvPicPr><p:cNvPr id="7" name="Picture 6"/><p:cNvPicPr/><p:nvPr/></p:nvPicPr><p:blipFill><a:blip r:embed="rId3"/></p:blipFill><p:spPr>{xfrm(10,20,30,40)}</p:spPr></p:pic>'
inner_grp = f'<p:grpSp><p:nvGrpSpPr><p:cNvPr id="6" name="Group 5"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr>{xfrm(0,0,500,500,inner="<a:chOff x=\"0\" y=\"0\"/><a:chExt cx=\"100\" cy=\"100\"/>")}</p:grpSpPr>{child_pic}</p:grpSp>'
outer_grp = f'<p:grpSp><p:nvGrpSpPr><p:cNvPr id="5" name="Group 4"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr>{xfrm(1000,1000,2000,2000,inner="<a:chOff x=\"5000\" y=\"6000\"/><a:chExt cx=\"4000\" cy=\"4000\"/>")}</p:grpSpPr>{inner_grp}<p:cxnSp><p:nvCxnSpPr><p:cNvPr id="8" name="Connector 7"/><p:cNvCxnSpPr/><p:nvPr/></p:nvCxnSpPr><p:spPr>{xfrm(1,2,3,0)}</p:spPr></p:cxnSp></p:grpSp>'
chart = f'<p:graphicFrame><p:nvGraphicFramePr><p:cNvPr id="9" name="Chart 8"/><p:cNvGraphicFramePr/><p:nvPr/></p:nvGraphicFramePr>{xfrm(5,6,7,8,tag="p:xfrm")}<a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/chart"><c:chart xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" r:id="rId4"/></a:graphicData></a:graphic></p:graphicFrame>'
dup = f'<p:sp><p:nvSpPr><p:cNvPr id="3" name="Duplicate"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr>{xfrm(0,0,1,1)}</p:spPr></p:sp>'
broken = f'<p:pic><p:nvPicPr><p:cNvPr id="10" name="Broken"/><p:cNvPicPr/><p:nvPr/></p:nvPicPr><p:blipFill><a:blip r:embed="rId99"/></p:blipFill><p:spPr>{xfrm(0,0,1,1)}</p:spPr></p:pic>'
slide2 = f'<p:sld {P}><p:cSld><p:spTree>{tree_head}{title}{textbox}{pic_rot}{outer_grp}{chart}{dup}{broken}</p:spTree></p:cSld></p:sld>'
slide2_rels = rels([('rId1','slideLayout','../slideLayouts/slideLayout1.xml',False),('rId3','image','../media/image1.png',False),('rId4','chart','../charts/chart1.xml',False),('rId7','hyperlink','https://example.test/x',True)])
# slide1.xml = presentation index 2 (hidden), media pic of big video
media = f'<p:pic><p:nvPicPr><p:cNvPr id="2" name="Video 1"/><p:cNvPicPr/><p:nvPr><a:videoFile r:link="rId2"/><p:extLst><p:ext uri="{{DAA4B4D4-6D71-4841-9C94-3DE7FCFB9230}}"><p14:media xmlns:p14="http://schemas.microsoft.com/office/powerpoint/2010/main" r:embed="rId2"/></p:ext></p:extLst></p:nvPr></p:nvPicPr><p:blipFill><a:blip r:embed="rId3"/></p:blipFill><p:spPr>{xfrm(0,0,100,100)}</p:spPr></p:pic>'
slide1 = f'<p:sld {P} show="0"><p:cSld><p:spTree>{tree_head}{media}</p:spTree></p:cSld></p:sld>'
slide1_rels = rels([('rId1','slideLayout','../slideLayouts/slideLayout1.xml',False),('rId2','video','../media/media1.mp4',False),('rId3','image','../media/image1.png',False)])
layout = f'<p:sldLayout {P}><p:cSld><p:spTree>{tree_head}<p:sp><p:nvSpPr><p:cNvPr id="2" name="Title 1"/><p:cNvSpPr/><p:nvPr><p:ph type="title"/></p:nvPr></p:nvSpPr><p:spPr>{xfrm(838200,365125,10515600,1325563)}</p:spPr></p:sp></p:spTree></p:cSld></p:sldLayout>'
layout_rels = rels([('rId1','slideMaster','../slideMasters/slideMaster1.xml',False)])
master = f'<p:sldMaster {P}><p:cSld><p:spTree>{tree_head}</p:spTree></p:cSld></p:sldMaster>'
with zipfile.ZipFile(out,'w',zipfile.ZIP_DEFLATED) as z:
    z.writestr('[Content_Types].xml',ct)
    z.writestr('_rels/.rels',rels([('rId1','officeDocument','ppt/presentation.xml',False)]))
    z.writestr('ppt/presentation.xml',pres); z.writestr('ppt/_rels/presentation.xml.rels',pres_rels)
    z.writestr('ppt/slides/slide1.xml',slide1); z.writestr('ppt/slides/_rels/slide1.xml.rels',slide1_rels)
    z.writestr('ppt/slides/slide2.xml',slide2); z.writestr('ppt/slides/_rels/slide2.xml.rels',slide2_rels)
    z.writestr('ppt/slideLayouts/slideLayout1.xml',layout); z.writestr('ppt/slideLayouts/_rels/slideLayout1.xml.rels',layout_rels)
    z.writestr('ppt/slideMasters/slideMaster1.xml',master)
    z.writestr('ppt/charts/chart1.xml','<c:chartSpace xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart"/>')
    z.writestr('ppt/media/image1.png',b'\x89PNG\r\n\x1a\n'+b'\0'*64)
    z.writestr(zipfile.ZipInfo('ppt/media/media1.mp4'), b'\0'*(6*1024*1024), compress_type=zipfile.ZIP_DEFLATED)
`;

// Six slides: no motion, a transition only, an entrance and an exit on one
// shape, a click on A that animates B, a paragraph build, a missing target.
const MOTION_FIXTURE = String.raw`
import sys, zipfile
out = sys.argv[1]
P = 'xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" xmlns:p14="http://schemas.microsoft.com/office/powerpoint/2010/main"'
REL = 'http://schemas.openxmlformats.org/officeDocument/2006/relationships'
def rels(items):
    return '<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">' + ''.join('<Relationship Id="%s" Type="%s/%s" Target="%s"/>' % (i, REL, t, tg) for i, t, tg in items) + '</Relationships>'
HEAD = '<p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/>'
def shape(sid, name, text=''):
    body = '<p:txBody><a:bodyPr/><a:p><a:r><a:t>%s</a:t></a:r></a:p><a:p><a:r><a:t>two</a:t></a:r></a:p></p:txBody>' % text if text else ''
    return '<p:sp><p:nvSpPr><p:cNvPr id="%s" name="%s"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="10" cy="10"/></a:xfrm></p:spPr>%s</p:sp>' % (sid, name, body)
TREE = HEAD + shape(3, 'Button A') + shape(4, 'Target B', 'one')
def behavior(ctn_id, spid, extra=''):
    return '<p:set><p:cBhvr><p:cTn id="%d" dur="1" fill="hold"><p:stCondLst><p:cond delay="0"/></p:stCondLst></p:cTn><p:tgtEl><p:spTgt spid="%s"%s</p:tgtEl><p:attrNameLst><p:attrName>style.visibility</p:attrName></p:attrNameLst></p:cBhvr><p:to><p:strVal val="visible"/></p:to></p:set>' % (ctn_id, spid, extra)
def effect(eff_id, beh_id, spid, cls, preset, node_type, delay='0', grp='0', extra='/>'):
    return '<p:par><p:cTn id="%d" presetID="%d" presetClass="%s" presetSubtype="0" fill="hold" grpId="%s" nodeType="%s"><p:stCondLst><p:cond delay="%s"/></p:stCondLst><p:childTnLst>%s</p:childTnLst></p:cTn></p:par>' % (eff_id, preset, cls, grp, node_type, delay, behavior(beh_id, spid, extra if extra != '/>' else '/>'))
def main_seq(effects):
    return '<p:timing><p:tnLst><p:par><p:cTn id="1" dur="indefinite" restart="never" nodeType="tmRoot"><p:childTnLst><p:seq concurrent="1" nextAc="seek"><p:cTn id="2" dur="indefinite" nodeType="mainSeq"><p:childTnLst><p:par><p:cTn id="3" fill="hold"><p:stCondLst><p:cond delay="indefinite"/></p:stCondLst><p:childTnLst><p:par><p:cTn id="4" fill="hold"><p:stCondLst><p:cond delay="0"/></p:stCondLst><p:childTnLst>%s</p:childTnLst></p:cTn></p:par></p:childTnLst></p:cTn></p:par></p:childTnLst></p:cTn><p:prevCondLst><p:cond evt="onPrev" delay="0"><p:tgtEl><p:sldTgt/></p:tgtEl></p:cond></p:prevCondLst><p:nextCondLst><p:cond evt="onNext" delay="0"><p:tgtEl><p:sldTgt/></p:tgtEl></p:cond></p:nextCondLst></p:seq></p:childTnLst></p:cTn></p:par></p:tnLst>%%s</p:timing>' % effects
def slide(body_after_tree=''):
    return '<p:sld %s><p:cSld><p:spTree>%s</p:spTree></p:cSld>%s</p:sld>' % (P, TREE, body_after_tree)
slides = []
# 1 static
slides.append(slide(''))
# 2 transition only, p14 duration inside AlternateContent
slides.append(slide('<mc:AlternateContent><mc:Choice Requires="p14"><p:transition spd="slow" p14:dur="1500" advClick="0" advTm="3000"><p:fade thruBlk="1"/></p:transition></mc:Choice><mc:Fallback><p:transition spd="slow" advClick="0" advTm="3000"><p:fade/></p:transition></mc:Fallback></mc:AlternateContent>'))
# 3 entrance on click then exit after previous, both on shape 4
slides.append(slide(main_seq(effect(5, 6, 4, 'entr', 10, 'clickEffect') + effect(7, 8, 4, 'exit', 10, 'afterEffect', delay='500', grp='1')) % ''))
# 4 click on A (3) animates B (4): interactive sequence
inter = '<p:timing><p:tnLst><p:par><p:cTn id="1" dur="indefinite" restart="never" nodeType="tmRoot"><p:childTnLst><p:seq concurrent="1" nextAc="seek"><p:cTn id="2" restart="whenNotActive" fill="hold" evtFilter="cancelBubble" nodeType="interactiveSeq"><p:stCondLst><p:cond evt="onClick" delay="0"><p:tgtEl><p:spTgt spid="3"/></p:tgtEl></p:cond></p:stCondLst><p:endSync evt="end" delay="0"><p:rtn val="all"/></p:endSync><p:childTnLst><p:par><p:cTn id="3" fill="hold"><p:stCondLst><p:cond delay="0"/></p:stCondLst><p:childTnLst>%s</p:childTnLst></p:cTn></p:par></p:childTnLst></p:cTn><p:nextCondLst><p:cond evt="onClick" delay="0"><p:tgtEl><p:spTgt spid="3"/></p:tgtEl></p:cond></p:nextCondLst></p:seq></p:childTnLst></p:cTn></p:par></p:tnLst></p:timing>' % effect(4, 5, 4, 'emph', 6, 'clickEffect')
slides.append(slide(inter))
# 5 paragraph build: effect targets paragraph 0 of shape 4, bldP build="p"
para = effect(5, 6, 4, 'entr', 10, 'clickEffect', extra='><p:txEl><p:pRg st="0" end="0"/></p:txEl></p:spTgt>')
slides.append(slide(main_seq(para) % '<p:bldLst><p:bldP spid="4" grpId="0" build="p"/></p:bldLst>'))
# 6 missing target 99
slides.append(slide(main_seq(effect(5, 6, 99, 'entr', 1, 'clickEffect')) % ''))
n = len(slides)
ct = '<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/ppt/presentation.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.presentation.main+xml"/></Types>'
pres = '<p:presentation %s><p:sldIdLst>%s</p:sldIdLst><p:sldSz cx="9144000" cy="6858000"/></p:presentation>' % (P, ''.join('<p:sldId id="%d" r:id="rId%d"/>' % (256 + i, i + 1) for i in range(n)))
with zipfile.ZipFile(out, 'w', zipfile.ZIP_DEFLATED) as z:
    z.writestr('[Content_Types].xml', ct)
    z.writestr('_rels/.rels', rels([('rId1', 'officeDocument', 'ppt/presentation.xml')]))
    z.writestr('ppt/presentation.xml', pres)
    z.writestr('ppt/_rels/presentation.xml.rels', rels([('rId%d' % (i + 1), 'slide', 'slides/slide%d.xml' % (i + 1)) for i in range(n)]))
    for i, body in enumerate(slides):
        z.writestr('ppt/slides/slide%d.xml' % (i + 1), body)
`;

// A DOCX whose body image and floating header image share one part, and an
// XLSX whose two sheets reuse a local ID and an image; sheet 2 carries a large
// cell table that must stay compressed when only sheet 1 is chosen.
const OFFICE_FIXTURE = String.raw`
import sys, zipfile
docx_out, xlsx_out = sys.argv[1], sys.argv[2]
REL = 'http://schemas.openxmlformats.org/officeDocument/2006/relationships'
def rels(items):
    return '<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">' + ''.join('<Relationship Id="%s" Type="%s/%s" Target="%s"%s/>' % (i, REL, t, tg, ' TargetMode="External"' if ext else '') for i, t, tg, ext in items) + '</Relationships>'
W = 'xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:v="urn:schemas-microsoft-com:vml"'
def graphic(attr, rid):
    return '<a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture"><pic:pic><pic:nvPicPr><pic:cNvPr id="0" name="p"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:%s="%s"/></pic:blipFill><pic:spPr/></pic:pic></a:graphicData></a:graphic>' % (attr, rid)
def inline(pid, name, attr, rid):
    return '<w:p><w:r><w:drawing><wp:inline><wp:extent cx="914400" cy="457200"/><wp:docPr id="%d" name="%s" descr="logo"/>%s</wp:inline></w:drawing></w:r></w:p>' % (pid, name, graphic(attr, rid))
body = '<w:document %s><w:body>%s%s%s<w:p><w:r><w:t>%s</w:t></w:r></w:p><w:sectPr><w:headerReference w:type="default" r:id="rId5"/></w:sectPr></w:body></w:document>' % (W, inline(1, 'Body logo', 'embed', 'rId4'), inline(2, 'Linked', 'link', 'rId6'), inline(3, 'Broken', 'embed', 'rId99'), 'text ' * 20000)
header = '<w:hdr %s><w:p><w:r><w:drawing><wp:anchor behindDoc="1" relativeHeight="251658240" simplePos="0" locked="0" layoutInCell="1" allowOverlap="1"><wp:simplePos x="0" y="0"/><wp:positionH relativeFrom="page"><wp:posOffset>457200</wp:posOffset></wp:positionH><wp:positionV relativeFrom="paragraph"><wp:align>top</wp:align></wp:positionV><wp:extent cx="914400" cy="457200"/><wp:wrapNone/><wp:docPr id="1" name="Header logo"/>%s</wp:anchor></w:drawing></w:r></w:p><w:p><w:r><w:pict><v:shape id="Watermark"/></w:pict></w:r></w:p></w:hdr>' % (W, graphic('embed', 'rId1'))
with zipfile.ZipFile(docx_out, 'w', zipfile.ZIP_DEFLATED) as z:
    z.writestr('[Content_Types].xml', '<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Default Extension="png" ContentType="image/png"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/><Override PartName="/word/header1.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.header+xml"/></Types>')
    z.writestr('_rels/.rels', rels([('rId1', 'officeDocument', 'word/document.xml', False)]))
    z.writestr('word/document.xml', body)
    z.writestr('word/_rels/document.xml.rels', rels([('rId4', 'image', 'media/image1.png', False), ('rId5', 'header', 'header1.xml', False), ('rId6', 'image', 'https://example.test/logo.png', True)]))
    z.writestr('word/header1.xml', header)
    z.writestr('word/_rels/header1.xml.rels', rels([('rId1', 'image', 'media/image1.png', False)]))
    z.writestr('word/media/image1.png', b'\x89PNG' + b'\0' * 64)

X = 'xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"'
XDR = 'xmlns:xdr="http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart"'
def marker(tag, col, colOff, row, rowOff):
    return '<xdr:%s><xdr:col>%d</xdr:col><xdr:colOff>%d</xdr:colOff><xdr:row>%d</xdr:row><xdr:rowOff>%d</xdr:rowOff></xdr:%s>' % (tag, col, colOff, row, rowOff, tag)
def xpic(pid, name, rid):
    return '<xdr:pic><xdr:nvPicPr><xdr:cNvPr id="%d" name="%s"/><xdr:cNvPicPr/></xdr:nvPicPr><xdr:blipFill><a:blip r:embed="%s"/></xdr:blipFill><xdr:spPr/></xdr:pic>' % (pid, name, rid)
drawing1 = '<xdr:wsDr %s><xdr:twoCellAnchor editAs="oneCell">%s%s%s<xdr:clientData/></xdr:twoCellAnchor><xdr:oneCellAnchor>%s<xdr:ext cx="4572000" cy="2743200"/><xdr:graphicFrame><xdr:nvGraphicFramePr><xdr:cNvPr id="3" name="Chart 2"/><xdr:cNvGraphicFramePr/></xdr:nvGraphicFramePr><xdr:xfrm/><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/chart"><c:chart r:id="rId2"/></a:graphicData></a:graphic></xdr:graphicFrame><xdr:clientData/></xdr:oneCellAnchor></xdr:wsDr>' % (XDR, marker('from', 1, 19050, 2, 0), marker('to', 4, 0, 9, 95250), xpic(2, 'Picture 1', 'rId1'), marker('from', 6, 0, 1, 0))
drawing2 = '<xdr:wsDr %s><xdr:absoluteAnchor><xdr:pos x="100" y="200"/><xdr:ext cx="300" cy="400"/>%s<xdr:clientData/></xdr:absoluteAnchor></xdr:wsDr>' % (XDR, xpic(2, 'Picture 1', 'rId1'))
big_rows = ''.join('<row r="%d"><c r="A%d"><v>%d</v></c></row>' % (i, i, i) for i in range(1, 40000))
with zipfile.ZipFile(xlsx_out, 'w', zipfile.ZIP_DEFLATED) as z:
    z.writestr('[Content_Types].xml', '<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Default Extension="png" ContentType="image/png"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/></Types>')
    z.writestr('_rels/.rels', rels([('rId1', 'officeDocument', 'xl/workbook.xml', False)]))
    z.writestr('xl/workbook.xml', '<workbook %s><sheets><sheet name="Sales" sheetId="1" r:id="rId1"/><sheet name="Notes" sheetId="2" state="hidden" r:id="rId2"/></sheets></workbook>' % X)
    z.writestr('xl/_rels/workbook.xml.rels', rels([('rId1', 'worksheet', 'worksheets/sheet1.xml', False), ('rId2', 'worksheet', 'worksheets/sheet2.xml', False)]))
    z.writestr('xl/worksheets/sheet1.xml', '<worksheet %s><sheetData/><drawing r:id="rId1"/></worksheet>' % X)
    z.writestr('xl/worksheets/_rels/sheet1.xml.rels', rels([('rId1', 'drawing', '../drawings/drawing1.xml', False)]))
    z.writestr('xl/worksheets/sheet2.xml', '<worksheet %s><sheetData>%s</sheetData><drawing r:id="rId1"/><legacyDrawing r:id="rId2"/></worksheet>' % (X, big_rows))
    z.writestr('xl/worksheets/_rels/sheet2.xml.rels', rels([('rId1', 'drawing', '../drawings/drawing2.xml', False), ('rId2', 'vmlDrawing', '../drawings/vmlDrawing1.vml', False)]))
    z.writestr('xl/drawings/drawing1.xml', drawing1)
    z.writestr('xl/drawings/_rels/drawing1.xml.rels', rels([('rId1', 'image', '../media/image1.png', False), ('rId2', 'chart', '../charts/chart1.xml', False)]))
    z.writestr('xl/drawings/drawing2.xml', drawing2)
    z.writestr('xl/drawings/_rels/drawing2.xml.rels', rels([('rId1', 'image', '../media/image1.png', False)]))
    z.writestr('xl/drawings/vmlDrawing1.vml', '<xml/>')
    z.writestr('xl/charts/chart1.xml', '<c:chartSpace xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart"/>')
    z.writestr('xl/media/image1.png', b'\x89PNG' + b'\0' * 64)
`;

const workspace = mkdtempSync(join(tmpdir(), "deckprobe-slide-objects-"));
try {
  const generator = join(workspace, "make_fixture.py");
  const deck = join(workspace, "deck.pptx");
  writeFileSync(generator, FIXTURE);
  execFileSync("python3", ["-I", generator, deck]);

  const { probeFile } = await import(pathToFileURL(join(packageDirectory, "dist/index.node.js")).href);
  // The value schema is published under $defs of the report schema.
  const schema = JSON.parse(readFileSync(join(repositoryRoot, "docs/deckprobe-report.schema.json"), "utf8"));
  const ajv = new Ajv2020({ allErrors: true, strict: false });
  const compile = (definition) => ajv.compile({ ...schema, $id: undefined, oneOf: undefined, $ref: `#/$defs/${definition}` });
  const validateSummary = compile("powerpointSlideSummary");
  const summary = JSON.parse(execFileSync(nativeBinary, ["--slides", "all", deck], { encoding: "utf8" }));
  const wasmSummary = await probeFile(deck, {
    targets: ["powerpoint.slide_summary"],
    formatOptions: { "powerpoint.slides": "all" },
  });
  const counts = summary.results["powerpoint.slide_summary"].value;
  assert.ok(validateSummary(counts), JSON.stringify(validateSummary.errors));
  assert.deepEqual(wasmSummary.results["powerpoint.slide_summary"].value, counts);
  assert.deepEqual(counts.slides.map((slide) => slide.image_count), [3, 0]);
  assert.deepEqual(counts.slides.map((slide) => slide.hidden), [false, true]);
  const validate = compile("powerpointSlideObjects");
  const validateMotion = compile("powerpointSlideMotion");
  const validateWord = compile("wordDrawingObjects");
  const validateExcel = compile("excelDrawingObjects");
  const officeGenerator = join(workspace, "make_office.py");
  const docx = join(workspace, "doc.docx");
  const xlsx = join(workspace, "book.xlsx");
  writeFileSync(officeGenerator, OFFICE_FIXTURE);
  execFileSync("python3", ["-I", officeGenerator, docx, xlsx]);
  const motionGenerator = join(workspace, "make_motion.py");
  const motionDeck = join(workspace, "motion.pptx");
  writeFileSync(motionGenerator, MOTION_FIXTURE);
  execFileSync("python3", ["-I", motionGenerator, motionDeck]);
  const cases = [
    { slides: "all", preview: "40" },
    { slides: "1", preview: "0" },
    { slides: "2-5", preview: "0" },
  ];
  for (const { slides, preview } of cases) {
    const native = JSON.parse(
      execFileSync(nativeBinary, ["-t", "slide_objects", "-O", `slides=${slides}`, "-O", `text_preview_chars=${preview}`, deck], {
        encoding: "utf8",
      }),
    );
    const wasm = await probeFile(deck, {
      targets: ["powerpoint.slide_objects"],
      formatOptions: { "powerpoint.slides": slides, "powerpoint.text_preview_chars": preview },
    });
    assert.equal(wasm.status, "ok", JSON.stringify(wasm));
    assert.deepEqual(
      wasm.results["powerpoint.slide_objects"],
      native.results["powerpoint.slide_objects"],
      `WASM and native inventories differ for slides=${slides}`,
    );
    const value = native.results["powerpoint.slide_objects"].value;
    assert.ok(validate(value), `slides=${slides} breaks the published schema: ${JSON.stringify(validate.errors)}`);
  }

  const video = await probeFile(deck, {
    targets: ["powerpoint.slide_objects"],
    formatOptions: { "powerpoint.slides": "2" },
  });
  const slide = video.results["powerpoint.slide_objects"].value.slides[0];
  assert.equal(slide.hidden, true);
  assert.equal(slide.objects[0].kind, "media");
  assert.ok(
    video.execution.actual_cost.expanded_bytes < 64 * 1024,
    `the video must stay compressed; expanded ${video.execution.actual_cost.expanded_bytes} bytes`,
  );

  for (const file of [deck, motionDeck]) {
    const native = JSON.parse(
      execFileSync(nativeBinary, ["-t", "slide_motion", "-O", "slides=all", file], { encoding: "utf8" }),
    );
    const wasm = await probeFile(file, {
      targets: ["powerpoint.slide_motion"],
      formatOptions: { "powerpoint.slides": "all" },
    });
    assert.deepEqual(wasm.results, native.results, `WASM and native motion differ for ${file}`);
    const value = native.results["powerpoint.slide_motion"].value;
    assert.ok(validateMotion(value), `motion breaks the published schema: ${JSON.stringify(validateMotion.errors)}`);
  }
  const motion = (
    await probeFile(motionDeck, { targets: ["powerpoint.slide_motion"], formatOptions: { "powerpoint.slides": "all" } })
  ).results["powerpoint.slide_motion"].value;
  assert.deepEqual(motion.slides.map((slide) => slide.static), [true, false, false, false, false, false]);
  const roles = motion.slides[3].timing.references.map((reference) => `${reference.role}:${reference.key}`);
  assert.ok(roles.includes("trigger:ppt/slides/slide4.xml#3") && roles.includes("target:ppt/slides/slide4.xml#4"), roles.join());
  const missing = motion.slides[5].timing.references.find((reference) => reference.role === "target");
  assert.equal(missing.key, "ppt/slides/slide6.xml#99");
  assert.equal(missing.dangling, true);

  const office = [
    [docx, "word.drawing_objects", "word.stories", "all", validateWord],
    [docx, "word.drawing_objects", "word.stories", "body", validateWord],
    [xlsx, "excel.drawing_objects", "excel.sheet", "all", validateExcel],
    [xlsx, "excel.drawing_objects", "excel.sheet", "1", validateExcel],
  ];
  for (const [file, target, option, setting, check] of office) {
    const short = option.split(".")[1];
    const native = JSON.parse(
      execFileSync(nativeBinary, ["-t", target, "-O", `${short}=${setting}`, file], { encoding: "utf8" }),
    );
    const wasm = await probeFile(file, { targets: [target], formatOptions: { [option]: setting } });
    assert.deepEqual(wasm.results, native.results, `WASM and native differ for ${target} ${setting}`);
    assert.ok(check(native.results[target].value), `${target} breaks the published schema: ${JSON.stringify(check.errors)}`);
  }
  const word = (
    await probeFile(docx, { targets: ["word.drawing_objects"], formatOptions: { "word.stories": "all" } })
  ).results["word.drawing_objects"].value;
  const assets = word.placements.filter((placement) => placement.refs[0]?.part === "word/media/image1.png");
  assert.equal(assets.length, 2, "the body and header placements share one image");
  assert.notEqual(assets[0].key, assets[1].key);
  const oneSheet = await probeFile(xlsx, { targets: ["excel.drawing_objects"], formatOptions: { "excel.sheet": "1" } });
  assert.equal(oneSheet.results["excel.drawing_objects"].value.placements.length, 2);
  assert.ok(oneSheet.execution.actual_cost.expanded_bytes < 64 * 1024, "sheet 2's cells must stay compressed");

  const all = await probeFile(deck, { targets: ["@all"], level: "deep" });
  for (const target of ["powerpoint.slide_summary", "powerpoint.slide_objects", "powerpoint.slide_motion"]) {
    assert.ok(!(target in all.results), `@all must not run the explicit-only ${target}`);
  }

  console.log(
    `slide and drawing inventory parity passed: ${cases.length + 3 + office.length} probes identical in WASM and native and valid against the published schemas; media and unrelated sheets left compressed; @all unchanged`,
  );
} finally {
  rmSync(workspace, { force: true, recursive: true });
}
