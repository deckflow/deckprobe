use std::collections::BTreeSet;

use deckprobe_core::{
    Confidence, DeckProbeError, Evidence, ExecutionPlan, FormatDriver, FormatProfile, OptionSpec,
    PathDescriptor, ProbeContext, ProbeLevel, ProbeRequest, Result, TargetScope, TargetSpec,
    common_target_specs,
};
use lopdf::xref::XrefRecovery;
use lopdf::{DecompressError, Dictionary, Document, LoadOptions, Object, ObjectId};
use serde_json::json;

pub const PDF_PROFILE: FormatProfile = FormatProfile {
    driver: "pdf",
    format: "pdf",
    profile: "pdf",
    mime_type: "application/pdf",
    extensions: &["pdf"],
};

pub struct PdfDriver;

impl PdfDriver {
    pub fn new() -> Self {
        Self
    }

    fn pdf_targets() -> Vec<TargetSpec> {
        use ProbeLevel::{Header, Metadata};
        use TargetScope::Format;
        vec![
            TargetSpec::new(
                "pdf.version",
                "PDF header version",
                "string",
                Format,
                Header,
            ),
            TargetSpec::new(
                "pdf.linearized",
                "Linearization dictionary detected",
                "bool",
                Format,
                Header,
            ),
            TargetSpec::new(
                "pdf.page_count",
                "Page tree leaf count",
                "u64|null",
                Format,
                Metadata,
            ),
            TargetSpec::new(
                "pdf.page_tree_readable",
                "Page tree verified without user credentials",
                "bool|null",
                Format,
                Metadata,
            ),
            TargetSpec::new(
                "pdf.object_count",
                "Loaded indirect object count",
                "u64|null",
                Format,
                Metadata,
            ),
            TargetSpec::new(
                "pdf.xref_type",
                "table/stream/hybrid/unknown",
                "string",
                Format,
                Metadata,
            ),
            TargetSpec::new(
                "pdf.repaired",
                "Whether bounded safe xref recovery was used",
                "bool",
                Format,
                Metadata,
            ),
            TargetSpec::new(
                "pdf.annotation_count",
                "Annotation dictionary count across all pages",
                "u64|null",
                Format,
                Metadata,
            ),
            TargetSpec::new(
                "pdf.form_field_count",
                "Terminal interactive form field count",
                "u64|null",
                Format,
                Metadata,
            ),
            TargetSpec::new(
                "pdf.attachment_count",
                "Embedded file-specification attachment count",
                "u64|null",
                Format,
                Metadata,
            ),
            TargetSpec::new(
                "pdf.has_xmp",
                "Catalog XMP metadata stream is present",
                "bool",
                Format,
                Metadata,
            ),
        ]
    }

    fn feature_targets() -> &'static [&'static str] {
        &[
            "security.password_protected",
            "security.has_digital_signature",
            "security.has_external_relationships",
            "security.has_embedded_files",
            "pdf.annotation_count",
            "pdf.form_field_count",
            "pdf.attachment_count",
            "pdf.has_xmp",
        ]
    }

    fn deep_feature_targets() -> &'static [&'static str] {
        &[
            "security.password_protected",
            "security.has_digital_signature",
            "security.has_external_relationships",
            "security.has_embedded_files",
            "security.signature_count",
            "security.has_javascript",
            "pdf.annotation_count",
            "pdf.form_field_count",
            "pdf.attachment_count",
            "pdf.has_xmp",
        ]
    }

    fn all_feature_targets() -> &'static [&'static str] {
        &[
            "security.password_protected",
            "security.has_digital_signature",
            "security.has_external_relationships",
            "security.has_embedded_files",
            "security.signature_count",
            "security.has_javascript",
            "security.active_content_risk",
            "pdf.annotation_count",
            "pdf.form_field_count",
            "pdf.attachment_count",
            "pdf.has_xmp",
        ]
    }

    fn identity_targets() -> &'static [&'static str] {
        &[
            "document.format",
            "document.format_profile",
            "document.mime_type",
            "document.file_size",
            "document.extension",
            "document.extension_matches",
            "pdf.version",
            "pdf.linearized",
        ]
    }

    fn metadata_targets() -> &'static [&'static str] {
        &[
            "document.title",
            "document.subject",
            "document.author",
            "document.keywords",
            "document.description",
            "document.created_at",
            "document.modified_at",
            "document.application",
            "document.application_version",
        ]
    }
}

impl Default for PdfDriver {
    fn default() -> Self {
        Self::new()
    }
}

impl FormatDriver for PdfDriver {
    fn id(&self) -> &'static str {
        "pdf"
    }

    fn profile(&self) -> &FormatProfile {
        &PDF_PROFILE
    }

    fn targets(&self) -> Vec<TargetSpec> {
        let mut targets = common_target_specs();
        targets.extend(Self::pdf_targets());
        targets
    }

    fn options(&self) -> Vec<OptionSpec> {
        vec![
            OptionSpec {
                key: "pdf.repair_xref".to_owned(),
                description: "Allow the parser's bounded safe xref recovery".to_owned(),
                value_type: "enum".to_owned(),
                default: "safe".to_owned(),
                allowed: vec!["none".to_owned(), "safe".to_owned()],
            },
            OptionSpec {
                key: "pdf.max_objects".to_owned(),
                description: "Reject a parsed PDF above this object count".to_owned(),
                value_type: "u64".to_owned(),
                default: "100000".to_owned(),
                allowed: vec![],
            },
        ]
    }

    fn default_targets(&self, level: ProbeLevel) -> BTreeSet<String> {
        let mut targets = Self::identity_targets()
            .iter()
            .map(|value| (*value).to_owned())
            .collect::<BTreeSet<_>>();
        if level >= ProbeLevel::Metadata {
            targets.extend(
                [
                    "document.title",
                    "document.author",
                    "document.application",
                    "security.encrypted",
                    "pdf.page_count",
                    "pdf.object_count",
                    "pdf.xref_type",
                    "pdf.repaired",
                ]
                .into_iter()
                .map(str::to_owned),
            );
        }
        targets
    }

    fn paths(&self, request: &ProbeRequest) -> Result<Vec<PathDescriptor>> {
        self.validate_options(request)?;
        let mut paths = vec![
            PathDescriptor::new(
                "pdf.header",
                Self::identity_targets(),
                ProbeLevel::Header,
                Confidence::Exact,
                1,
            ),
            PathDescriptor::new(
                "pdf.document_structure",
                &[
                    "security.encrypted",
                    "security.has_macros",
                    "pdf.page_tree_readable",
                    "pdf.page_count",
                    "pdf.object_count",
                    "pdf.xref_type",
                    "pdf.repaired",
                ],
                ProbeLevel::Metadata,
                Confidence::Exact,
                100,
            ),
            PathDescriptor::new(
                "pdf.info_dictionary",
                Self::metadata_targets(),
                ProbeLevel::Metadata,
                Confidence::High,
                100,
            ),
            PathDescriptor::new(
                "pdf.document_features",
                Self::feature_targets(),
                ProbeLevel::Metadata,
                Confidence::Exact,
                100,
            ),
            PathDescriptor::new(
                "pdf.deep_document_features",
                Self::deep_feature_targets(),
                ProbeLevel::Deep,
                Confidence::Exact,
                105,
            ),
            PathDescriptor::new(
                "pdf.active_content_assessment",
                Self::all_feature_targets(),
                ProbeLevel::Deep,
                Confidence::High,
                110,
            ),
        ];
        // Do this before planning so --plan and execution agree. A shared
        // buffer alone does not pay for an extra tree or object traversal.
        if !request.optional_targets.is_empty() {
            let pages = request.targets.contains("pdf.page_count")
                || request.targets.contains("pdf.page_tree_readable");
            let objects = request.targets.iter().any(|t| uses_object_scan(t));
            for path in &mut paths {
                if path.id == "pdf.document_structure"
                    && request
                        .optional_targets
                        .contains("security.password_protected")
                {
                    path.targets.push("security.password_protected".into());
                }
                path.targets.retain(|t| {
                    !request.optional_targets.contains(t)
                        || match t.as_str() {
                            "pdf.page_count" | "pdf.page_tree_readable" => pages,
                            "pdf.annotation_count" | "pdf.form_field_count" => false,
                            t if uses_object_scan(t) => objects,
                            _ => true,
                        }
                });
            }
        }
        Ok(paths)
    }

    fn requires_full_input(&self, plan: &ExecutionPlan) -> bool {
        plan.paths.iter().any(|path| path != "pdf.header")
    }

    fn validate_options(&self, request: &ProbeRequest) -> Result<()> {
        for (key, value) in &request.format_options {
            match key.as_str() {
                "pdf.repair_xref" if ["none", "safe"].contains(&value.as_str()) => {}
                "pdf.max_objects" if value.parse::<u64>().is_ok() => {}
                "pdf.repair_xref" | "pdf.max_objects" => {
                    return Err(DeckProbeError::InvalidRequest(format!(
                        "invalid {key}: {value}"
                    )));
                }
                _ => {
                    return Err(DeckProbeError::InvalidRequest(format!(
                        "unknown PDF option: {key}"
                    )));
                }
            }
        }
        Ok(())
    }

    fn execute(
        &self,
        context: &mut ProbeContext,
        request: &ProbeRequest,
        plan: &ExecutionPlan,
    ) -> Result<Vec<Evidence>> {
        self.execute_adaptive(context, request, &mut plan.clone())
    }

    fn execute_adaptive(
        &self,
        context: &mut ProbeContext,
        request: &ProbeRequest,
        plan: &mut ExecutionPlan,
    ) -> Result<Vec<Evidence>> {
        let wants = |target: &str| {
            request.targets.contains(target) || plan.piggyback_targets.iter().any(|s| s == target)
        };
        let needs_document = self.requires_full_input(plan);
        let session = needs_document
            .then(|| PdfSession::open(context, request))
            .transpose()?;
        let mut output = Vec::new();
        let mut feature_path = None;
        for path in &plan.paths {
            context.check_time()?;
            match path.as_str() {
                "pdf.header" => {
                    // Served from the cached prefix when the document was read.
                    let length = if wants("pdf.linearized") { 8192 } else { 8 };
                    let bytes = context.read_prefix(length)?;
                    output.extend(deckprobe_core::identity_evidence(
                        context,
                        &PDF_PROFILE,
                        path,
                    ));
                    let version = pdf_version(&bytes).ok_or_else(|| {
                        DeckProbeError::MalformedInput("missing PDF header".to_owned())
                    })?;
                    output.push(Evidence::resolved(
                        "pdf.version",
                        version,
                        Confidence::Exact,
                        path,
                        "%PDF header",
                    ));
                    output.push(Evidence::resolved(
                        "pdf.linearized",
                        contains_ascii(&bytes, b"/Linearized"),
                        Confidence::High,
                        path,
                        "first 8 KiB",
                    ));
                }
                "pdf.document_structure" => {
                    let session = session.as_ref().expect("PDF session");
                    // The reader removes the entry once it has decrypted the file.
                    let encrypted = session.document.trailer.has(b"Encrypt")
                        || session.document.was_encrypted();
                    output.extend([
                        Evidence::resolved(
                            "security.encrypted",
                            encrypted,
                            Confidence::Exact,
                            path,
                            "PDF trailer",
                        ),
                        Evidence::resolved(
                            "security.has_macros",
                            false,
                            Confidence::Exact,
                            path,
                            "PDF does not contain Office VBA projects",
                        ),
                        match session.object_count() {
                            None => Evidence::unresolved(
                                "pdf.object_count",
                                deckprobe_core::TargetStatus::Unknown,
                                path,
                            ),
                            Some(count) => Evidence::resolved(
                                "pdf.object_count",
                                json!(count),
                                Confidence::Exact,
                                path,
                                "PDF xref/object map",
                            ),
                        },
                        Evidence::resolved(
                            "pdf.repaired",
                            session.document.xref_recovery.is_some(),
                            Confidence::Exact,
                            path,
                            match session.document.xref_recovery {
                                None => "none",
                                Some(XrefRecovery::OffsetCorrected) => "corrected xref offset",
                                Some(_) => "reconstructed xref table",
                            },
                        ),
                    ]);
                    if wants("pdf.xref_type") {
                        output.push(match xref_type(&session.document) {
                            Some(kind) => Evidence::resolved(
                                "pdf.xref_type",
                                kind,
                                Confidence::Exact,
                                path,
                                "parsed cross-reference section",
                            ),
                            None => Evidence::unresolved(
                                "pdf.xref_type",
                                deckprobe_core::TargetStatus::Unknown,
                                path,
                            ),
                        });
                    }
                }
                "pdf.info_dictionary" => {
                    let session = session.as_ref().expect("PDF session");
                    let info = document_content_available(&session.document)
                        .then(|| info_dictionary(&session.document))
                        .flatten();
                    for (target, key) in [
                        ("document.title", b"Title".as_slice()),
                        ("document.subject", b"Subject".as_slice()),
                        ("document.author", b"Author".as_slice()),
                        ("document.keywords", b"Keywords".as_slice()),
                        ("document.description", b"Description".as_slice()),
                        ("document.created_at", b"CreationDate".as_slice()),
                        ("document.modified_at", b"ModDate".as_slice()),
                        ("document.application", b"Producer".as_slice()),
                        ("document.application_version", b"Creator".as_slice()),
                    ] {
                        if !wants(target) {
                            continue;
                        }
                        output.push(
                            match info.and_then(|dictionary| {
                                object_text(&session.document, dictionary.get(key).ok()?)
                            }) {
                                Some(value) => Evidence::resolved(
                                    target,
                                    value,
                                    Confidence::High,
                                    path,
                                    "PDF Info dictionary",
                                ),
                                None => Evidence::unresolved(
                                    target,
                                    deckprobe_core::TargetStatus::Unknown,
                                    path,
                                ),
                            },
                        );
                    }
                }
                "pdf.document_features"
                | "pdf.deep_document_features"
                | "pdf.active_content_assessment" => {
                    let session = session.as_ref().expect("PDF session");
                    if feature_path.is_some() {
                        continue;
                    }
                    feature_path = Some(path.as_str());
                    output.extend(feature_evidence(
                        &session.document,
                        request
                            .targets
                            .iter()
                            .chain(&plan.piggyback_targets)
                            .map(String::as_str)
                            .filter(|t| *t != "security.password_protected"),
                        path,
                    ));
                }
                other => {
                    return Err(DeckProbeError::InvalidRequest(format!(
                        "unknown PDF path: {other}"
                    )));
                }
            }
        }
        if let Some(session) = session {
            let pages = plan.paths.iter().any(|s| s == "pdf.document_structure")
                && (wants(COUNT) || wants(TREE));
            let password = wants(PASSWORD);
            if pages || password {
                let access = session.access(pages, request.targets.contains(PASSWORD));
                let path = "pdf.document_structure";
                if password {
                    output.push(access.evidence(PASSWORD, feature_path.unwrap_or(path)));
                }
                if pages {
                    for target in [COUNT, TREE] {
                        if wants(target) {
                            output.push(access.evidence(target, path));
                        }
                    }
                }
            }
        }
        context.check_time()?;
        Ok(output)
    }
}

/// Branches can share children, and one reference can lead to the next. So a
/// walk bounds the steps it takes and not only the objects it visits.
const MAX_STEPS: usize = 500_000;

struct Walk<'a> {
    document: &'a Document,
    steps: usize,
}

impl<'a> Walk<'a> {
    fn new(document: &'a Document) -> Self {
        Self { document, steps: 0 }
    }

    fn step(&mut self, count: usize) -> Option<()> {
        self.steps += count;
        (self.steps <= MAX_STEPS).then_some(())
    }

    /// Follow references to a value. A cycle ends at the limit.
    fn resolve(&mut self, mut object: &'a Object) -> Option<(Option<ObjectId>, &'a Object)> {
        let mut id = None;
        while let Object::Reference(next) = object {
            self.step(1)?;
            id = Some(*next);
            object = self.document.objects.get(next)?;
        }
        Some((id, object))
    }

    fn array(&mut self, object: &'a Object) -> Option<&'a Vec<Object>> {
        let values = self.resolve(object)?.1.as_array().ok()?;
        self.step(values.len())?;
        Some(values)
    }
}

fn checked_page_count(document: &Document) -> Option<usize> {
    verified_pages(document).map(|pages| pages.len())
}

/// The pages, in no particular order. lopdf's own iterator skips unreadable
/// children and reserves memory for the `/Count` a file claims. Only return
/// pages after visiting every reachable node, including empty page trees.
fn verified_pages(document: &Document) -> Option<Vec<ObjectId>> {
    let root = document
        .catalog()
        .ok()?
        .get(b"Pages")
        .ok()?
        .as_reference()
        .ok()?;
    let mut walk = Walk::new(document);
    let mut pending = vec![root];
    let mut branches = BTreeSet::new();
    let mut leaves = BTreeSet::new();
    let mut pages = Vec::new();
    let mut irregular = false;
    while let Some(id) = pending.pop() {
        walk.step(1)?;
        let node = walk.resolve(document.objects.get(&id)?)?.1.as_dict().ok()?;
        let kind = match node.get(b"Type") {
            Ok(kind) => kind.as_name().ok()?,
            Err(_) if id == root && node.has(b"Kids") => {
                irregular = true;
                b"Pages"
            }
            Err(_) => return None,
        };
        match kind {
            b"Page" if id != root => {
                irregular |= !leaves.insert(id);
                pages.push(id);
            }
            b"Pages" if branches.insert(id) => {
                for kid in walk.array(node.get(b"Kids").ok()?)? {
                    match kid {
                        Object::Null => irregular = true,
                        kid => pending.push(kid.as_reference().ok()?),
                    }
                }
            }
            _ => return None,
        }
    }
    // A repeated page, an empty slot or an untyped root is only accepted when
    // the total the file declares agrees with the traversal.
    if irregular {
        let declared = document
            .get_dictionary(root)
            .ok()?
            .get_deref(b"Count", document)
            .ok()?;
        if declared.as_i64().ok()? != i64::try_from(pages.len()).ok()? {
            return None;
        }
    }
    Some(pages)
}

/// Whether the document refers to an object that could not be read. Such an
/// object, or what it leads to, may contain anything. An object that nothing
/// refers to has no effect, and damaged files often have some.
fn refers_to_unread_object(document: &Document) -> bool {
    // An intact table settles that an object does not exist. A repaired one may
    // have missed it, and so may a table whose supplementary stream is lost.
    let doubtful = document.xref_recovery.is_some() || document.supplementary_xref == Some(false);
    if !doubtful && document.unread_objects.is_empty() {
        return false;
    }
    let encryption = encryption_object(document).map(|id| id.0);
    let missing = |number: u32| {
        document.unread_objects.contains(&number)
            || doubtful
                && Some(number) != encryption
                && document
                    .objects
                    .range((number, 0)..=(number, u16::MAX))
                    .next()
                    .is_none()
    };
    let mut pending = document.objects.values().collect::<Vec<_>>();
    pending.extend(document.trailer.iter().map(|(_, value)| value));
    while let Some(object) = pending.pop() {
        match object {
            Object::Reference(id) if missing(id.0) => return true,
            Object::Array(values) => pending.extend(values),
            Object::Dictionary(dictionary) => {
                pending.extend(dictionary.iter().map(|(_, value)| value));
            }
            Object::Stream(stream) => {
                pending.extend(stream.dict.iter().map(|(_, value)| value));
            }
            _ => {}
        }
    }
    false
}

/// The encryption dictionary, which the reader drops once it has used it.
fn encryption_object(document: &Document) -> Option<ObjectId> {
    document.encryption_state.as_ref()?.encrypt_object_id
}

struct PdfSession {
    document: Document,
}

const PASSWORD: &str = "security.password_protected";
const COUNT: &str = "pdf.page_count";
const TREE: &str = "pdf.page_tree_readable";

#[derive(Debug, Clone, Copy)]
enum Access {
    Opened(Option<usize>),
    Locked,
    Unknown,
}

impl Access {
    fn evidence(self, target: &str, path: &str) -> Evidence {
        let (value, source) = match (self, target) {
            (Self::Opened(_), PASSWORD) => {
                (json!(false), "PDF opened without supplied credentials")
            }
            (Self::Locked, PASSWORD) => (json!(true), "PDF requires credentials"),
            (Self::Locked, TREE) => (json!(false), "PDF requires credentials"),
            (Self::Opened(Some(n)), COUNT) => (json!(n), "Verified PDF page tree"),
            (Self::Opened(Some(_)), TREE) => (json!(true), "Verified PDF page tree"),
            _ => return Evidence::unresolved(target, deckprobe_core::TargetStatus::Unknown, path),
        };
        Evidence::resolved(target, value, Confidence::Exact, path, source)
    }
}

impl PdfSession {
    /// Ask the loaded document only. Nothing here parses the file again.
    fn access(&self, pages: bool, require_password: bool) -> Access {
        let doc = &self.document;
        if document_content_available(doc) {
            return Access::Opened(pages.then(|| checked_page_count(doc)).flatten());
        }
        if !pages && !require_password {
            return Access::Unknown;
        }
        let outcome = |result: lopdf::Result<()>| match result {
            Ok(()) => Access::Opened(None),
            Err(lopdf::Error::Decryption(
                lopdf::encryption::DecryptionError::IncorrectPassword,
            )) => Access::Locked,
            Err(_) => Access::Unknown,
        };
        match outcome(doc.authenticate_password("")) {
            // A damaged owner entry does not decide whether opening needs a password.
            Access::Unknown => outcome(doc.authenticate_user_password("")),
            known => known,
        }
    }

    /// Every object in the file, including the encryption dictionary, which the
    /// reader drops after decrypting the rest. Unknown if any could not be read.
    fn object_count(&self) -> Option<usize> {
        let document = &self.document;
        if !document_content_available(document)
            || !document.unread_objects.is_empty()
            || refers_to_unread_object(document)
        {
            return None;
        }
        Some(document.objects.len() + usize::from(encryption_object(document).is_some()))
    }

    fn open(context: &mut ProbeContext, request: &ProbeRequest) -> Result<Self> {
        let max_objects = request
            .format_options
            .get("pdf.max_objects")
            .and_then(|value| value.parse::<usize>().ok())
            .unwrap_or(100_000);
        let bytes = context.read_all()?;
        let repair = request
            .format_options
            .get("pdf.repair_xref")
            .map(String::as_str)
            .unwrap_or("safe");
        let document = load(context, &bytes)?;
        if repair != "safe" && document.xref_recovery.is_some() {
            return Err(DeckProbeError::MalformedInput(
                "cannot parse PDF: the cross-reference data needs repair".to_owned(),
            ));
        }
        if document.objects.len() > max_objects {
            return Err(DeckProbeError::BudgetExceeded(format!(
                "PDF object count {} exceeds pdf.max_objects {max_objects}",
                document.objects.len()
            )));
        }
        Ok(Self { document })
    }
}

/// Object and cross-reference streams are decoded while loading, before any
/// driver check can run.
const MAX_STREAM_BYTES: u64 = 64 * 1024 * 1024;

/// Units of parsing work that any file may use, and how many more each byte of
/// input adds. Real documents stay far below: a unit covers about one value.
const BASE_WORK: u64 = 2_500_000;
const WORK_PER_BYTE: u64 = 4;

/// The same for the memory that parsed objects and copied streams take.
/// Objects in compressed streams can need far more than their size in the file.
const BASE_MEMORY: u64 = 1024 * 1024 * 1024;
const MEMORY_PER_BYTE: u64 = 8;

/// Load the document within the time, work and memory limits. The reader repairs the
/// cross-reference data if it has to and says so in `xref_recovery`.
fn load(context: &ProbeContext, bytes: &[u8]) -> Result<Document> {
    let limit = context.budget().max_expanded_bytes.max(MAX_STREAM_BYTES);
    let options = LoadOptions {
        max_decompressed_size: Some(usize::try_from(limit).unwrap_or(usize::MAX)),
        ..LoadOptions::default()
    };
    let scaled =
        |base: u64, each: u64| base.saturating_add((bytes.len() as u64).saturating_mul(each));
    let limits = lopdf::meter::Limits {
        work: scaled(BASE_WORK, WORK_PER_BYTE),
        memory: scaled(BASE_MEMORY, MEMORY_PER_BYTE),
    };
    let (document, completed) = lopdf::meter::with_limit(limits, context.time_left(), || {
        Document::load_mem_with_options(bytes, options)
    });
    context.check_time()?;
    if !completed {
        return Err(DeckProbeError::BudgetExceeded(
            "PDF needs far more work or memory to parse than its size explains".to_owned(),
        ));
    }
    document.map_err(|error| match error {
        lopdf::Error::Decompress(DecompressError::MemoryLimitExceeded { .. }) => {
            DeckProbeError::BudgetExceeded(format!("PDF stream expands beyond {limit} bytes"))
        }
        error => DeckProbeError::MalformedInput(format!("cannot parse PDF: {error}")),
    })
}

#[derive(Debug, Default, PartialEq, Eq)]
struct PdfFeatureScan {
    signature_count: u64,
    has_javascript: bool,
    has_external_relationships: bool,
    has_embedded_files: bool,
    attachment_count: u64,
    has_launch_action: bool,
    has_data_action: bool,
    has_active_media: bool,
}

fn uses_object_scan(t: &str) -> bool {
    matches!(
        t,
        "security.has_digital_signature"
            | "security.signature_count"
            | "security.has_external_relationships"
            | "security.has_embedded_files"
            | "security.has_javascript"
            | "security.active_content_risk"
            | "pdf.attachment_count"
    )
}

fn feature_evidence<'a>(
    doc: &Document,
    targets: impl Iterator<Item = &'a str>,
    path: &str,
) -> Vec<Evidence> {
    // Multiple security answers share one object walk. Access, forms,
    // annotations and XMP do not need the walk at all.
    let scan = std::cell::LazyCell::new(|| scan_document_features(doc));
    // An object that could not be read may hold what the scan looks for.
    // What was found stays true, but nothing can be ruled out or counted.
    let complete = std::cell::LazyCell::new(|| !refers_to_unread_object(doc));
    let available = document_content_available(doc);
    let mut output = Vec::new();
    for target in targets {
        if !PdfDriver::all_feature_targets().contains(&target) {
            continue;
        }
        let unknown = || Evidence::unresolved(target, deckprobe_core::TargetStatus::Unknown, path);
        if !available {
            output.push(unknown());
            continue;
        }
        const SIGNATURE: &str =
            "PDF signature dictionaries; cryptographic validity was not checked";
        let found = |found: bool| (found || *complete).then(|| json!(found));
        let count = |count: u64| complete.then(|| json!(count));
        let (value, source) = match target {
            "security.has_digital_signature" => (found(scan.signature_count > 0), SIGNATURE),
            "security.signature_count" => (count(scan.signature_count), SIGNATURE),
            "security.has_external_relationships" => (
                found(scan.has_external_relationships),
                "PDF external action/file-spec dictionaries; no external resource was fetched",
            ),
            "security.has_embedded_files" => (
                found(scan.has_embedded_files),
                "PDF EmbeddedFiles name tree, file specifications, and embedded-file streams",
            ),
            "security.has_javascript" => (
                found(scan.has_javascript),
                "PDF JavaScript action or JavaScript name tree",
            ),
            "pdf.attachment_count" => (
                count(scan.attachment_count),
                "file-specification dictionaries with /EF entries",
            ),
            "pdf.annotation_count" => (
                page_annotation_count(doc).map(|v| json!(v)),
                "page-tree /Annots arrays",
            ),
            "pdf.form_field_count" => (
                form_field_count(doc).map(|v| json!(v)),
                "catalog /AcroForm field hierarchy",
            ),
            "pdf.has_xmp" => (
                catalog_has_xmp(doc).map(|v| json!(v)),
                "catalog /Metadata XML stream",
            ),
            "security.active_content_risk" => {
                let risk = active_content_risk(&scan);
                output.push(if risk == "high" || *complete {
                    Evidence::resolved(target, risk, Confidence::High, path, "rule: high=JavaScript/Launch; medium=data action/active media; low=external relationship/embedded file")
                } else {
                    unknown()
                });
                continue;
            }
            _ => continue,
        };
        output.push(match value {
            Some(v) => Evidence::resolved(target, v, Confidence::Exact, path, source),
            None => unknown(),
        });
    }
    output
}

fn document_content_available(document: &Document) -> bool {
    document.trailer.get(b"Encrypt").is_err() || document.encryption_state.is_some()
}

#[cfg(test)]
thread_local!(static OBJECT_SCANS:std::cell::Cell<usize>=const {std::cell::Cell::new(0)});

fn scan_document_features(document: &Document) -> PdfFeatureScan {
    #[cfg(test)]
    OBJECT_SCANS.set(OBJECT_SCANS.get() + 1);
    let mut features = PdfFeatureScan::default();
    let mut pending = document.objects.values().collect::<Vec<_>>();
    while let Some(object) = pending.pop() {
        match object {
            Object::Array(values) => pending.extend(values),
            Object::Dictionary(dictionary) => {
                scan_feature_dictionary(document, dictionary, &mut features);
                pending.extend(dictionary.iter().map(|(_, value)| value));
            }
            Object::Stream(stream) => {
                scan_feature_dictionary(document, &stream.dict, &mut features);
                pending.extend(stream.dict.iter().map(|(_, value)| value));
            }
            Object::Null
            | Object::Boolean(_)
            | Object::Integer(_)
            | Object::Real(_)
            | Object::Name(_)
            | Object::String(_, _)
            | Object::Reference(_) => {}
        }
    }
    features
}

fn scan_feature_dictionary(
    document: &Document,
    dictionary: &Dictionary,
    features: &mut PdfFeatureScan,
) {
    let object_type = dictionary_name(document, dictionary, b"Type");
    let subtype = dictionary_name(document, dictionary, b"Subtype");
    let action = dictionary_name(document, dictionary, b"S");

    if matches!(object_type, Some(b"Sig" | b"DocTimeStamp"))
        || (dictionary.has(b"ByteRange") && dictionary.has(b"Contents"))
    {
        features.signature_count += 1;
    }
    if matches!(action, Some(b"JavaScript")) || dictionary.has(b"JavaScript") {
        features.has_javascript = true;
    }
    match action {
        Some(b"Launch") => {
            features.has_external_relationships = true;
            features.has_launch_action = true;
        }
        Some(b"SubmitForm" | b"ImportData") => {
            features.has_external_relationships = true;
            features.has_data_action = true;
        }
        Some(b"URI" | b"GoToR") => features.has_external_relationships = true,
        Some(b"Rendition" | b"Movie" | b"Sound") => features.has_active_media = true,
        _ => {}
    }

    let is_file_spec = matches!(object_type, Some(b"Filespec"));
    if dictionary.has(b"EF") {
        features.has_embedded_files = true;
        features.attachment_count += 1;
    } else if is_file_spec && (dictionary.has(b"F") || dictionary.has(b"UF")) {
        features.has_external_relationships = true;
    }
    if matches!(object_type, Some(b"EmbeddedFile")) || dictionary.has(b"EmbeddedFiles") {
        features.has_embedded_files = true;
    }

    // Rich-media annotations can execute media without using a named action dictionary.
    if matches!(
        subtype,
        Some(b"RichMedia" | b"Movie" | b"Sound" | b"Screen")
    ) {
        features.has_active_media = true;
    }
}

/// A name, which may be written as a reference to one.
fn dictionary_name<'a>(
    document: &'a Document,
    dictionary: &'a Dictionary,
    key: &[u8],
) -> Option<&'a [u8]> {
    dictionary.get_deref(key, document).ok()?.as_name().ok()
}

fn active_content_risk(features: &PdfFeatureScan) -> &'static str {
    if features.has_javascript || features.has_launch_action {
        "high"
    } else if features.has_data_action || features.has_active_media {
        "medium"
    } else if features.has_external_relationships || features.has_embedded_files {
        "low"
    } else {
        "none"
    }
}

fn page_annotation_count(document: &Document) -> Option<u64> {
    let mut walk = Walk::new(document);
    let mut count = 0_u64;
    for page in verified_pages(document)? {
        let page = walk.resolve(document.objects.get(&page)?)?.1;
        let Ok(annotations) = page.as_dict().ok()?.get(b"Annots") else {
            continue;
        };
        for annotation in walk.array(annotations)? {
            walk.resolve(annotation)?.1.as_dict().ok()?;
            count = count.checked_add(1)?;
        }
    }
    Some(count)
}

fn form_field_count(document: &Document) -> Option<u64> {
    let mut walk = Walk::new(document);
    let catalog = catalog_dictionary(document)?;
    let Ok(acro_form) = catalog.get(b"AcroForm") else {
        return Some(0);
    };
    let acro_form = walk.resolve(acro_form)?.1.as_dict().ok()?;
    let fields = walk.array(acro_form.get(b"Fields").ok()?)?;
    let mut active = BTreeSet::new();
    fields.iter().try_fold(0_u64, |total, field| {
        total.checked_add(count_terminal_form_field(&mut walk, field, &mut active, 0)?)
    })
}

fn count_terminal_form_field<'a>(
    walk: &mut Walk<'a>,
    field: &'a Object,
    active: &mut BTreeSet<ObjectId>,
    depth: usize,
) -> Option<u64> {
    if depth > 256 {
        return None;
    }
    let (object_id, field) = walk.resolve(field)?;
    if let Some(object_id) = object_id
        && !active.insert(object_id)
    {
        return None;
    }
    let result = (|| {
        let field = field.as_dict().ok()?;
        let Ok(kids) = field.get(b"Kids") else {
            return Some(1);
        };
        let mut field_children = Vec::new();
        for kid in walk.array(kids)? {
            let dictionary = walk.resolve(kid)?.1.as_dict().ok()?;
            let widget_only = matches!(
                dictionary_name(walk.document, dictionary, b"Subtype"),
                Some(b"Widget")
            ) && !dictionary.has(b"T")
                && !dictionary.has(b"FT")
                && !dictionary.has(b"Kids");
            if !widget_only {
                field_children.push(kid);
            }
        }
        if field_children.is_empty() {
            return Some(1);
        }
        field_children.iter().try_fold(0_u64, |total, child| {
            total.checked_add(count_terminal_form_field(walk, child, active, depth + 1)?)
        })
    })();
    if let Some(object_id) = object_id {
        active.remove(&object_id);
    }
    result
}

fn catalog_has_xmp(document: &Document) -> Option<bool> {
    let catalog = catalog_dictionary(document)?;
    let Ok(metadata) = catalog.get(b"Metadata") else {
        return Some(false);
    };
    let (_, metadata) = document.dereference(metadata).ok()?;
    let stream = metadata.as_stream().ok()?;
    (matches!(
        dictionary_name(document, &stream.dict, b"Type"),
        Some(b"Metadata")
    ) && matches!(
        dictionary_name(document, &stream.dict, b"Subtype"),
        Some(b"XML")
    ))
    .then_some(true)
}

fn catalog_dictionary(document: &Document) -> Option<&Dictionary> {
    let root = document.trailer.get(b"Root").ok()?;
    let (_, root) = document.dereference(root).ok()?;
    root.as_dict().ok()
}

/// Only a versioned header at offset zero is strong enough to select PDF.
/// A marker inside an unrelated file cannot identify its outer format.
pub fn has_header(bytes: &[u8]) -> Result<bool> {
    if !bytes.starts_with(b"%PDF-") {
        return Ok(false);
    }
    if pdf_version(bytes).is_none() {
        return Err(DeckProbeError::MalformedInput(
            "invalid PDF version header".into(),
        ));
    }
    Ok(true)
}

fn pdf_version(bytes: &[u8]) -> Option<String> {
    let version = bytes.strip_prefix(b"%PDF-")?.get(..3)?;
    if !matches!(version, [b'0'..=b'9', b'.', b'0'..=b'9']) {
        return None;
    }
    Some(String::from_utf8_lossy(version).into_owned())
}

fn contains_ascii(haystack: &[u8], needle: &[u8]) -> bool {
    haystack
        .windows(needle.len())
        .any(|window| window == needle)
}

/// The kind of the newest cross-reference section, from what the reader parsed.
/// Text in page contents, comments or older revisions does not count.
fn xref_type(document: &Document) -> Option<&'static str> {
    use lopdf::xref::XrefType;
    // A rebuilt table says nothing about the one in the file.
    if document.xref_recovery == Some(XrefRecovery::Reconstructed) {
        return None;
    }
    match (
        document.reference_table.cross_reference_type,
        document.supplementary_xref,
    ) {
        (XrefType::CrossReferenceStream, _) => Some("stream"),
        (XrefType::CrossReferenceTable, None) => Some("table"),
        (XrefType::CrossReferenceTable, Some(true)) => Some("hybrid"),
        // The table names a stream that is not there.
        (XrefType::CrossReferenceTable, Some(false)) => None,
    }
}

fn info_dictionary(document: &Document) -> Option<&Dictionary> {
    let object = document.trailer.get(b"Info").ok()?;
    match object {
        Object::Reference(id) => document.get_dictionary(*id).ok(),
        Object::Dictionary(dictionary) => Some(dictionary),
        _ => None,
    }
}

fn object_text(document: &Document, object: &Object) -> Option<String> {
    let object = match object {
        Object::Reference(id) => document.get_object(*id).ok()?,
        value => value,
    };
    match object {
        Object::String(bytes, _) => Some(decode_pdf_string(bytes)),
        Object::Name(bytes) => Some(String::from_utf8_lossy(bytes).into_owned()),
        _ => None,
    }
}

fn decode_pdf_string(bytes: &[u8]) -> String {
    if bytes.starts_with(&[0xfe, 0xff]) {
        let words = bytes[2..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| u16::from_be_bytes(*pair))
            .collect::<Vec<_>>();
        String::from_utf16_lossy(&words)
    } else {
        String::from_utf8_lossy(bytes).into_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CATALOG: &str = "1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n";
    const PAGES: &str = "2 0 obj\n<< /Type /Pages /Count 0 /Kids [] >>\nendobj\n";

    /// A file with an empty page tree. `write` gets the offsets of the catalog,
    /// the page tree and a cross-reference stream, and returns the section.
    fn file(write: impl Fn(usize, usize, usize) -> String) -> Vec<u8> {
        let mut pdf = format!("%PDF-1.5\n{CATALOG}{PAGES}");
        let pages = 9 + CATALOG.len();
        let stream = pdf.len();
        // One free entry for object 0, in uncompressed hexadecimal.
        pdf += "3 0 obj\n<< /Type /XRef /Size 1 /W [1 2 1] /Root 1 0 R /Filter /ASCIIHexDecode /Length 9 >>\nstream\n000000ff>\nendstream\nendobj\n";
        let section = write(9, pages, stream);
        let start = pdf.len();
        pdf += &format!("{section}\nstartxref\n{start}\n%%EOF\n");
        pdf.into_bytes()
    }

    fn table(catalog: usize, pages: usize, tail: &str) -> String {
        format!(
            "xref\n0 3\n0000000000 65535 f \n{catalog:010} 00000 n \n{pages:010} 00000 n \ntrailer{tail}"
        )
    }

    #[test]
    fn xref_kind_follows_the_parsed_section() {
        for (tail, kind) in [
            ("<</Size 3/Root 1 0 R>>", Some("table")),
            ("<</Size 3/Root 1 0 R>>%iText /XRefStm 1", Some("table")),
            ("<</Size 3/Root 1 0 R/A(/XRefStm 1)>>", Some("table")),
            ("<</Size 3/Root 1 0 R/A<</XRefStm 1>>>>", Some("table")),
            ("<</Size 3/Root 1 0 R/XRefStm @>>", Some("hybrid")),
            // The table names a stream that is not there.
            ("<</Size 3/Root 1 0 R/XRefStm 9>>", None),
            ("<</Size 3/Root 1 0 R/XRefStm null>>", None),
        ] {
            let bytes = file(|catalog, pages, stream| {
                table(catalog, pages, &tail.replace('@', &stream.to_string()))
            });
            let document = Document::load_mem(&bytes).unwrap();
            assert!(document.xref_recovery.is_none(), "{tail}");
            assert_eq!(xref_type(&document), kind, "{tail}");
            assert_eq!(checked_page_count(&document), Some(0), "{tail}");
        }
    }

    #[test]
    fn interrupted_loading_is_reported_and_leaves_no_trace() {
        let bytes = file(|catalog, pages, _| table(catalog, pages, "<</Size 3/Root 1 0 R>>"));
        let load = |work, memory| {
            let limits = lopdf::meter::Limits { work, memory };
            lopdf::meter::with_limit(limits, || true, || Document::load_mem(&bytes))
        };
        for (work, memory) in [(5, u64::MAX), (u64::MAX, 500)] {
            let (_, completed) = load(work, memory);
            assert!(!completed);
        }
        let (document, completed) = load(10_000, 100_000);
        assert!(completed && document.is_ok());
        // Without a limit in place the reader works as usual.
        assert!(Document::load_mem(&bytes).is_ok());

        let long = format!("<</Size 3/Root 1 0 R/A[{}]>>", "1 ".repeat(20_000));
        let bytes = file(|catalog, pages, _| table(catalog, pages, &long));
        let unlimited = lopdf::meter::Limits {
            work: u64::MAX,
            memory: u64::MAX,
        };
        let (_, completed) =
            lopdf::meter::with_limit(unlimited, || false, || Document::load_mem(&bytes));
        assert!(!completed, "the clock has to stop a load within one object");
    }

    #[test]
    fn only_object_features_trigger_a_shared_scan() {
        let doc = Document::new();
        OBJECT_SCANS.set(0);
        feature_evidence(
            &doc,
            ["security.password_protected", "pdf.has_xmp"].into_iter(),
            "test",
        );
        assert_eq!(OBJECT_SCANS.get(), 0);
        feature_evidence(
            &doc,
            [
                "security.has_digital_signature",
                "pdf.attachment_count",
                "security.signature_count",
            ]
            .into_iter(),
            "test",
        );
        assert_eq!(OBJECT_SCANS.get(), 1);
    }

    fn name(value: &[u8]) -> Object {
        Object::Name(value.to_vec())
    }

    #[test]
    fn short_xref_lines_are_read_without_repair() {
        let bytes = file(|catalog, pages, _| {
            table(catalog, pages, "<</Size 3/Root 1 0 R>>").replace(" \n", "\n")
        });
        let document = Document::load_mem(&bytes).unwrap();
        assert!(document.xref_recovery.is_none());
        assert_eq!(checked_page_count(&document), Some(0));
    }

    #[test]
    fn inline_subsections_and_padding_are_recovered() {
        let mut bytes = file(|catalog, pages, _| {
            table(catalog, pages, "<</Size 3/Root 1 0 R>>").replace("xref\n0 3", "xref 0 3")
        });
        bytes.resize(bytes.len() + 200_000, 0);
        let mut doc = Document::load_mem(&bytes).unwrap();
        assert!(doc.xref_recovery.is_some());
        assert_eq!(xref_type(&doc), None);
        assert_eq!(checked_page_count(&doc), Some(0));
        doc.get_dictionary_mut((2, 0))
            .unwrap()
            .set("Kids", Object::Array(vec![Object::Reference((3, 0))]));
        doc.objects.remove(&(3, 0));
        assert_eq!(checked_page_count(&doc), None);
        doc.objects.insert(
            (3, 0),
            Object::Dictionary(lopdf::dictionary! {"Type"=>"Page"}),
        );
        assert_eq!(checked_page_count(&doc), Some(1));
        doc.get_dictionary_mut((2, 0))
            .unwrap()
            .set("Kids", Object::Array(vec![Object::Reference((2, 0))]));
        assert_eq!(checked_page_count(&doc), None);
        assert_eq!(checked_page_count(&Document::new()), None);
    }

    #[test]
    fn version_1_1_targets_do_not_change_pdf_defaults() {
        let defaults = PdfDriver.default_targets(ProbeLevel::Deep);
        for target in PdfDriver::all_feature_targets() {
            assert!(
                !defaults.contains(*target),
                "unexpected default target: {target}"
            );
        }
    }

    #[test]
    fn feature_scan_finds_signature_javascript_external_and_embedded_structures() {
        let mut document = Document::new();

        let mut signature = Dictionary::new();
        signature.set(b"Type".as_slice(), name(b"Sig"));
        signature.set(b"ByteRange".as_slice(), Object::Array(vec![]));
        signature.set(
            b"Contents".as_slice(),
            Object::String(vec![], Default::default()),
        );
        document
            .objects
            .insert((1, 0), Object::Dictionary(signature));

        let mut javascript = Dictionary::new();
        javascript.set(b"S".as_slice(), name(b"JavaScript"));
        javascript.set(
            b"JS".as_slice(),
            Object::String(b"app.alert('test')".to_vec(), Default::default()),
        );
        document
            .objects
            .insert((2, 0), Object::Dictionary(javascript));

        let mut external = Dictionary::new();
        external.set(b"S".as_slice(), name(b"URI"));
        external.set(
            b"URI".as_slice(),
            Object::String(b"https://example.invalid".to_vec(), Default::default()),
        );
        document
            .objects
            .insert((3, 0), Object::Dictionary(external));

        let mut embedded_reference = Dictionary::new();
        embedded_reference.set(b"F".as_slice(), Object::Reference((5, 0)));
        let mut file_spec = Dictionary::new();
        file_spec.set(b"Type".as_slice(), name(b"Filespec"));
        file_spec.set(b"EF".as_slice(), Object::Dictionary(embedded_reference));
        document
            .objects
            .insert((4, 0), Object::Dictionary(file_spec));

        let mut embedded_stream = Dictionary::new();
        embedded_stream.set(b"Type".as_slice(), name(b"EmbeddedFile"));
        document.objects.insert(
            (5, 0),
            Object::Stream(lopdf::Stream::new(embedded_stream, vec![1, 2, 3])),
        );

        let features = scan_document_features(&document);
        assert_eq!(features.signature_count, 1);
        assert!(features.has_javascript);
        assert!(features.has_external_relationships);
        assert!(features.has_embedded_files);
        assert_eq!(features.attachment_count, 1);
        assert_eq!(active_content_risk(&features), "high");
    }

    #[test]
    fn counts_annotations_terminal_fields_and_catalog_xmp() {
        let mut document = Document::new();

        let mut annotation = Dictionary::new();
        annotation.set(b"Type".as_slice(), name(b"Annot"));
        annotation.set(b"Subtype".as_slice(), name(b"Text"));
        document
            .objects
            .insert((4, 0), Object::Dictionary(annotation.clone()));
        document
            .objects
            .insert((5, 0), Object::Dictionary(annotation));

        let mut page = Dictionary::new();
        page.set(b"Type".as_slice(), name(b"Page"));
        page.set(b"Parent".as_slice(), Object::Reference((2, 0)));
        page.set(
            b"Annots".as_slice(),
            Object::Array(vec![Object::Reference((4, 0)), Object::Reference((5, 0))]),
        );
        document.objects.insert((3, 0), Object::Dictionary(page));

        let mut pages = Dictionary::new();
        pages.set(b"Type".as_slice(), name(b"Pages"));
        pages.set(b"Count".as_slice(), 1_i64);
        pages.set(
            b"Kids".as_slice(),
            Object::Array(vec![Object::Reference((3, 0))]),
        );
        document.objects.insert((2, 0), Object::Dictionary(pages));

        let mut first_field = Dictionary::new();
        first_field.set(b"FT".as_slice(), name(b"Tx"));
        first_field.set(
            b"T".as_slice(),
            Object::String(b"first".to_vec(), Default::default()),
        );
        let mut child_field = Dictionary::new();
        child_field.set(
            b"T".as_slice(),
            Object::String(b"second".to_vec(), Default::default()),
        );
        let mut widget = Dictionary::new();
        widget.set(b"Subtype".as_slice(), name(b"Widget"));
        let mut parent_field = Dictionary::new();
        parent_field.set(
            b"Kids".as_slice(),
            Object::Array(vec![
                Object::Dictionary(child_field),
                Object::Dictionary(widget),
            ]),
        );
        let mut acro_form = Dictionary::new();
        acro_form.set(
            b"Fields".as_slice(),
            Object::Array(vec![
                Object::Dictionary(first_field),
                Object::Dictionary(parent_field),
            ]),
        );

        let mut metadata = Dictionary::new();
        metadata.set(b"Type".as_slice(), name(b"Metadata"));
        metadata.set(b"Subtype".as_slice(), name(b"XML"));
        document.objects.insert(
            (6, 0),
            Object::Stream(lopdf::Stream::new(metadata, b"<x:xmpmeta/>".to_vec())),
        );

        let mut catalog = Dictionary::new();
        catalog.set(b"Type".as_slice(), name(b"Catalog"));
        catalog.set(b"Pages".as_slice(), Object::Reference((2, 0)));
        catalog.set(b"AcroForm".as_slice(), Object::Dictionary(acro_form));
        catalog.set(b"Metadata".as_slice(), Object::Reference((6, 0)));
        document.objects.insert((1, 0), Object::Dictionary(catalog));
        document
            .trailer
            .set(b"Root".as_slice(), Object::Reference((1, 0)));

        assert_eq!(page_annotation_count(&document), Some(2));
        assert_eq!(form_field_count(&document), Some(2));
        assert_eq!(catalog_has_xmp(&document), Some(true));
    }
}
