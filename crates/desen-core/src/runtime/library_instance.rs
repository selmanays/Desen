//! Native isolated source preparation and live engine construction.
//! Source bytes are read once into the existing native model; each spawn
//! owns a new Runtime/Running/Engine and shares only immutable native code.

use crate::base::archive::{Archive, Entry};
use crate::base::sha256::{Digest, sha256};
use crate::diag::Diagnostic;
use crate::engine::{Engine, Reply};
use crate::syntax::document::{Content, Package};
use crate::types::{Type, TypeEnv};
use crate::value::Record;
use desen_frame::{Launch, Message};
use std::collections::BTreeSet;
use std::rc::Rc;

pub(crate) struct Configuration {
    pub samples: super::SampleOptions,
    pub system: bool,
}

pub(crate) struct Start {
    pub configuration: Configuration,
    pub modes: Record,
    pub reload: Option<super::ReloadState>,
}

pub struct Prepared {
    package: Package,
    dependencies: Vec<(String, Package)>,
    context: crate::check::Context,
    files: Vec<(String, Content)>,
    hash: Digest,
    assets: super::library_assets::Sources,
    images: super::images::Catalog,
    fonts: crate::text::package::PackageFonts,
    _font_allocation: crate::base::memory::Allocation,
    embedded: super::library_sources::EmbeddedSources,
    document: bool,
    diagnostics: Vec<Diagnostic>,
}
fn source_archive_entries(files: &[(String, Content)]) -> Result<Vec<Entry>, Vec<Diagnostic>> {
    files
        .iter()
        .map(|(path, content)| {
            let bytes = content.bytes().ok_or_else(|| {
                vec![
                    Diagnostic::new("R7402", "The embedded source file's bytes are not available.")
                        .in_file(path),
                ]
            })?;
            Ok(Entry { path: path.clone(), bytes: bytes.to_vec() })
        })
        .collect()
}

impl Prepared {
    /// Immutable published source bytes, never Vendored.document.
    pub fn read(files: Vec<(String, Content)>) -> Result<Rc<Self>, Vec<Diagnostic>> {
        let folder = crate::syntax::read_folder(files.clone(), &[]);
        if folder.diagnostics.iter().any(Diagnostic::is_error) {
            return Err(folder.diagnostics);
        }
        let (dependencies, mut diagnostics) = super::library_sources::resolve_sources(&folder)?;
        diagnostics.extend(folder.diagnostics.iter().cloned());
        crate::diag::sort_and_dedup(&mut diagnostics);
        let context = crate::check::Context::from_folder(&folder);
        let assets = super::library_assets::Sources::from_folder(&folder)?;
        let mut images = super::images::Catalog::from_folder(&folder);
        let image_diagnostics = images.validate(&folder);
        if image_diagnostics.iter().any(Diagnostic::is_error) {
            return Err(image_diagnostics);
        }
        let fonts = crate::text::package::PackageFonts::from_folder(&folder)?;
        let font_allocation = fonts.allocation(&images.allocation_memory());
        let embedded = super::library_sources::embedded_sources(&folder);
        let entries = source_archive_entries(&files)?;
        let archive = Archive::from_entries(entries).map_err(|error| {
            vec![Diagnostic::new("R7402", format!("The embedded source archive is invalid: {error}."))]
        })?;
        let hash = sha256(&archive.to_bytes());
        Ok(Rc::new(Self {
            package: folder.package,
            dependencies,
            context,
            files,
            hash,
            assets,
            images,
            fonts,
            _font_allocation: font_allocation,
            embedded,
            document: false,
            diagnostics,
        }))
    }

    /// The actual native Package value is written by its canonical producer.
    /// Immutable vendor bytes still come from files, never derived documents.
    pub fn read_document(document: &crate::value::Value) -> Result<Rc<Self>, Vec<Diagnostic>> {
        use crate::eval::package_map::{Unfit, written_value};
        let written = written_value(document).map_err(|error| {
            vec![match error {
                Unfit::Unprintable => {
                    Diagnostic::new("R7005", "The embedded document has a node with no normal form (D6204).")
                }
                Unfit::Type(place) => Diagnostic::new(
                    "R7006",
                    format!("The embedded source does not fit desen::Package: {place}."),
                ),
            }]
        })?;
        let printed = crate::syntax::lines::print_package(&written.package).ok_or_else(|| {
            vec![Diagnostic::new("R7005", "The embedded document has no canonical source form (D6204).")]
        })?;
        let mut files: Vec<_> =
            printed.files.into_iter().map(|(path, text)| (path, Content::Text(Rc::from(text)))).collect();
        files.extend(written.files);
        let folder = crate::syntax::read_folder(files.clone(), &[]);
        if folder.diagnostics.iter().any(Diagnostic::is_error) {
            return Err(folder.diagnostics);
        }
        let (dependencies, graph_diagnostics) = super::library_sources::resolve_document_sources(&folder)?;
        let context = crate::check::Context::from_folder(&folder);
        let (checked, _) = crate::check::checked_with(&written.package, &context);
        let mut diagnostics: Vec<_> = checked
            .iter()
            .cloned()
            .chain(folder.diagnostics.iter().cloned())
            .chain(graph_diagnostics)
            .collect();
        diagnostics.extend(super::library::source_diagnostics(&folder, ""));
        crate::diag::sort_and_dedup(&mut diagnostics);
        let assets = super::library_assets::Sources::from_document_folder(&folder)?;
        let mut images = super::images::Catalog::from_folder(&folder);
        let image_diagnostics = images.validate(&folder);
        if image_diagnostics.iter().any(Diagnostic::is_error) {
            return Err(image_diagnostics);
        }
        let fonts = crate::text::package::PackageFonts::from_folder(&folder)?;
        let font_allocation = fonts.allocation(&images.allocation_memory());
        let embedded = super::library_sources::embedded_sources(&folder);
        let entries = source_archive_entries(&files)?;
        let archive = Archive::from_entries(entries).map_err(|error| {
            vec![Diagnostic::new(
                "R7402",
                format!("The embedded document's generated archive is invalid: {error}."),
            )]
        })?;
        let hash = sha256(&archive.to_bytes());
        Ok(Rc::new(Self {
            package: written.package,
            dependencies,
            context,
            files,
            hash,
            assets,
            images,
            fonts,
            _font_allocation: font_allocation,
            embedded,
            document: true,
            diagnostics,
        }))
    }

    pub fn diagnostics(&self) -> &[Diagnostic] {
        &self.diagnostics
    }

    pub fn hash(&self) -> Digest {
        self.hash
    }
    pub fn assets(&self) -> &super::library_assets::Sources {
        &self.assets
    }

    /// The caller supplies its actual content-box environment, derived seed,
    /// clock and mount-local memory snapshot. No host binding adapter enters.
    pub fn spawn(
        self: &Rc<Self>,
        entry: Option<&str>,
        parameters: Record,
        launch: Launch,
        time: f64,
        depth: usize,
    ) -> Result<SourceEngine, Vec<Diagnostic>> {
        self.spawn_with_samples(entry, parameters, super::SampleOptions::default(), launch, time, depth)
    }

    pub(crate) fn spawn_with_samples(
        self: &Rc<Self>,
        entry: Option<&str>,
        parameters: Record,
        samples: super::SampleOptions,
        launch: Launch,
        time: f64,
        depth: usize,
    ) -> Result<SourceEngine, Vec<Diagnostic>> {
        self.spawn_with_policy(
            entry,
            parameters,
            Configuration { samples, system: false },
            launch,
            time,
            depth,
        )
    }

    pub(crate) fn spawn_with_policy(
        self: &Rc<Self>,
        entry: Option<&str>,
        parameters: Record,
        configuration: Configuration,
        launch: Launch,
        time: f64,
        depth: usize,
    ) -> Result<SourceEngine, Vec<Diagnostic>> {
        self.spawn_configured(
            entry,
            parameters,
            Start { configuration, modes: Record::new(), reload: None },
            launch,
            time,
            depth,
        )
    }

    pub(crate) fn spawn_configured(
        self: &Rc<Self>,
        entry: Option<&str>,
        parameters: Record,
        start: Start,
        launch: Launch,
        time: f64,
        depth: usize,
    ) -> Result<SourceEngine, Vec<Diagnostic>> {
        let Start { configuration: Configuration { samples, system }, modes, reload } = start;
        // Direct native callers cross the same world boundary as mounted
        // sources. Immutable File references keep their ordinary custody.
        for (field, values) in [
            ("parameters", &parameters),
            ("data", &samples.data),
            ("statuses", &samples.statuses),
            ("modes", &modes),
        ] {
            if values.iter().any(|(_, value)| super::library_live::crosses_world(value)) {
                return Err(vec![Diagnostic::new(
                    "R7006",
                    format!("Embedded {field} cannot contain host runtime references."),
                )]);
            }
        }
        if depth > super::EMBED_DEPTH {
            return Err(vec![Diagnostic::new(
                "R7213",
                format!("An embedded package would exceed EMBED_DEPTH ({}).", super::EMBED_DEPTH),
            )]);
        }
        if super::library::selected_entry(&self.package, entry).is_none() {
            return Err(vec![Diagnostic::new(
                "D3405",
                "The embedded source has no selected screen or template entry.",
            )]);
        }
        let runtime = if self.document {
            super::Runtime::with_document_entry(
                &self.package,
                &self.dependencies,
                &self.context,
                self.hash,
                entry,
                parameters,
                &self.diagnostics,
            )
        } else {
            super::Runtime::with_source_entry(
                &self.package,
                &self.dependencies,
                &self.context,
                self.hash,
                entry,
                parameters,
            )
        };
        let mut runtime = runtime.map_err(|error| match error {
            crate::compile::CompileError::NoEntry => {
                vec![Diagnostic::new("R7402", "The embedded entry could not be compiled.")]
            }
            crate::compile::CompileError::Unimplemented(diagnostics) => diagnostics,
        })?;
        // Enable the real native sample backend on this source-aware
        // compiled runtime before Launch can create requests. It retains
        // dependencies, explicit entry, cached code and a fresh ledger.
        runtime.configure_source_samples(samples);
        if let Some(reload) = reload {
            runtime.install_reload(reload)?;
        }
        runtime.configure_source_system(system);
        runtime.set_images(self.images.fork_source());
        runtime.set_package_contents(&self.files);
        let font_memory = runtime.allocation_memory();
        let running = crate::engine::running::Running::from_runtime(runtime);
        let mut engine = Engine::with_program(Box::new(running));
        engine.set_package_fonts(&self.fonts, font_memory).map_err(|error| {
            vec![Diagnostic::new(
                "D6305",
                format!("The source font registry could not be prepared: {error}."),
            )]
        })?;
        engine.set_embedded_depth(depth);
        engine.set_embedded_sources(self.embedded.clone());
        let mut source = SourceEngine { source: self.clone(), engine };
        source.set_modes(modes);
        source.send(Message { t: time, body: desen_frame::MessageBody::Launch(launch) });
        Ok(source)
    }
}

pub struct SourceEngine {
    source: Rc<Prepared>,
    engine: Engine,
}
impl SourceEngine {
    pub(crate) fn begin_frame(&mut self, time: f64) {
        self.engine.begin_source_frame(time);
    }

    pub(crate) fn end_frame(&mut self) {
        self.engine.end_source_frame();
    }

    pub(crate) fn pointer_active(&self, pointer: u64) -> bool {
        self.engine.source_pointer_active(pointer)
    }
    pub(crate) fn input(
        &mut self,
        input: desen_frame::Input,
        time: f64,
        boundary: &mut dyn crate::engine::input_boundary::InputBoundary,
    ) -> desen_frame::TickOutput {
        self.engine.input_source(input, time, boundary)
    }

    pub(crate) fn set_system(&mut self, allow: bool) {
        self.engine.set_source_system(allow);
    }
    pub(crate) fn take_notifications(&mut self) -> Vec<super::SourceNotification> {
        self.engine.take_source_notifications()
    }
    pub(crate) fn set_samples(&mut self, data: Record, statuses: Record) {
        self.engine.set_source_samples(super::SampleOptions { data, statuses });
    }
    pub(crate) fn set_options(&mut self, parameters: Record, modes: Record) {
        self.engine.set_source_options(parameters, modes);
    }
    pub(crate) fn set_modes(&mut self, modes: Record) {
        self.engine.set_source_modes(modes);
    }
    pub(crate) fn tick(&mut self, time: f64) -> (desen_frame::TickOutput, Vec<Diagnostic>) {
        self.engine.tick_source(time)
    }
    pub fn source(&self) -> &Rc<Prepared> {
        &self.source
    }
    pub fn engine(&self) -> &Engine {
        &self.engine
    }
    pub fn engine_mut(&mut self) -> &mut Engine {
        &mut self.engine
    }
    pub fn send(&mut self, message: Message) -> Reply {
        self.engine.send(message)
    }
}

/// A state-preservation prerequisite compares real native declaration
/// graphs, including nested named definitions/keys, across two programs.
/// Equal spelling of a type name alone must not retain incompatible state.
pub fn declared_type_unchanged(
    old: &Type,
    old_types: &dyn TypeEnv,
    new: &Type,
    new_types: &dyn TypeEnv,
) -> bool {
    let mut pending = vec![(old, new)];
    let mut named = BTreeSet::new();
    while let Some((old, new)) = pending.pop() {
        if old != new {
            return false;
        }
        match (old, new) {
            (Type::Named(name), Type::Named(_)) if named.insert(name.clone()) => {
                let (Some(old), Some(new)) = (old_types.named(name), new_types.named(name)) else {
                    return false;
                };
                if old.key != new.key {
                    return false;
                }
                pending.push((&old.definition, &new.definition));
            }
            (Type::List(old), Type::List(new))
            | (Type::Map(old), Type::Map(new))
            | (Type::Source(old), Type::Source(new))
            | (Type::Handle(old), Type::Handle(new))
            | (Type::Stream(old), Type::Stream(new))
            | (Type::Optional(old), Type::Optional(new)) => pending.push((old, new)),
            (Type::Record(old), Type::Record(new)) => {
                pending.extend(old.iter().zip(new.iter()).map(|(old, new)| (&old.ty, &new.ty)))
            }
            (Type::Union(old), Type::Union(new)) => pending.extend(old.iter().zip(new.iter())),
            _ => {}
        }
    }
    true
}
