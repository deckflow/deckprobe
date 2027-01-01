//! Content identification precedes driver selection, aliases and planning.
//! Signatures identify a container. A shared container needs a unique
//! internal document identity before it can select a format driver.
use deckprobe_core::{
    DeckProbeError, Diagnostic, FormatDriver, FormatProfile, ProbeContext, Result,
};
use deckprobe_format_excel::ExcelDriver;
use deckprobe_format_iwork::{DOCUMENT_IWA, IworkDriver};
use deckprobe_format_office_legacy::OfficeLegacyDriver;
use deckprobe_format_ooxml::{MAIN_PARTS, OoxmlFamily, OoxmlSession, open_archive};
use deckprobe_format_pdf::PdfDriver;
use deckprobe_format_powerpoint::PowerPointDriver;
use deckprobe_format_word::WordDriver;

pub fn detect_driver(context: &mut ProbeContext) -> Result<Box<dyn FormatDriver>> {
    let head = context.read_prefix(8)?;
    match head.as_slice() {
        [b'P', b'K', 3, 4, ..] | [b'P', b'K', 5, 6, ..] | [b'P', b'K', 7, 8, ..] => {
            detect_zip(context)
        }
        [0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1] => {
            Ok(Box::new(OfficeLegacyDriver::detect(context)?))
        }
        _ if deckprobe_format_pdf::has_header(&head)? => Ok(Box::new(PdfDriver::new())),
        _ if is_office_owner_record(context, &head)? => Err(DeckProbeError::OfficeLockFile),
        _ => Err(DeckProbeError::UnsupportedFormat(
            "no supported document signature".into(),
        )),
    }
}

// Two observed Office owner record layouts contain a length-prefixed
// legacy name and a UTF-16LE copy. Padding can contain arbitrary bytes.
// Never expose either name, derive a sibling path, or infer a live lock.
fn is_office_owner_record(context: &mut ProbeContext, head: &[u8]) -> Result<bool> {
    let field = match context.file_size() {
        162 => 54,
        165 => 55,
        _ => return Ok(false),
    };
    let len = head[0] as usize;
    if len == 0 || len >= field {
        return Ok(false);
    }
    let bytes = context.read_prefix(field * 3)?;
    let narrow = &bytes[1..=len];
    let wide_len = u16::from_le_bytes([bytes[field], bytes[field + 1]]) as usize;
    if wide_len == 0 || wide_len >= field || narrow.iter().any(u8::is_ascii_control) {
        return Ok(false);
    }
    let end = field + 2 + wide_len * 2;
    let units = bytes[field + 2..end]
        .chunks_exact(2)
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]));
    if narrow.is_ascii() {
        return Ok(units.eq(narrow.iter().copied().map(u16::from)));
    }
    // Local code pages may encode a character in several bytes. Require
    // corroborating empty padding when the copies cannot be compared directly.
    Ok(len >= wide_len
        && bytes[len + 1..field].iter().all(|b| *b == 0)
        && bytes[end..].iter().all(|b| *b == 0)
        && units.clone().any(|unit| unit > 127)
        && char::decode_utf16(units).all(|c| c.is_ok_and(|v| !v.is_control())))
}

fn detect_zip(context: &ProbeContext) -> Result<Box<dyn FormatDriver>> {
    let archive = open_archive(context)?;
    let has = |name: &str| archive.index_for_name(name).is_some();
    if has(DOCUMENT_IWA) {
        if has("[Content_Types].xml") && MAIN_PARTS.iter().any(|part| has(part)) {
            return Err(DeckProbeError::MalformedInput(
                "ambiguous package with both iWork and Office roots".into(),
            ));
        }
        return Ok(Box::new(IworkDriver::from_archive(context, archive)?));
    }
    if !has("[Content_Types].xml") && (has("index.apxl") || has("index.xml")) {
        return Err(DeckProbeError::UnsupportedFormat(
            "legacy XML iWork packages require conversion to modern IWA".into(),
        ));
    }
    let mut session = OoxmlSession::from_archive(context, archive)?;
    let detected = session.detect_profile(context)?;
    let profile = detected.profile;
    Ok(match detected.family {
        OoxmlFamily::Word => Box::new(WordDriver::from_session(context, profile, session)),
        OoxmlFamily::Excel => Box::new(ExcelDriver::from_session(context, profile, session)),
        OoxmlFamily::PowerPoint => {
            Box::new(PowerPointDriver::from_session(context, profile, session))
        }
    })
}

pub(super) fn extension_diagnostic(
    context: &ProbeContext,
    profile: &FormatProfile,
) -> Option<Diagnostic> {
    let extension = context.extension().filter(|value| !value.is_empty());
    match extension {
        Some(ext) if profile.extensions.contains(&ext.as_str()) => None,
        Some(_) => Some(Diagnostic {
            level: "warning".into(),
            code: "EXTENSION_MISMATCH".into(),
            message: format!(
                "filename extension disagrees with detected {} content",
                profile.profile
            ),
        }),
        None => Some(Diagnostic {
            level: "info".into(),
            code: "EXTENSION_MISSING".into(),
            message: format!(
                "no filename extension supplied, detected {} from content",
                profile.profile
            ),
        }),
    }
}
