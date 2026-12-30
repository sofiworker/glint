//! Shared plugin metadata and typed capability declarations.
//!
//! This crate is the metadata placeholder for Glint's single plugin foundation.
//! Capability domains define extension contracts under that host. This crate
//! does not manage runtime lifecycles, resource budgets, load native libraries,
//! execute plugin code, parse manifests from disk or promise a stable binary ABI.

#![forbid(unsafe_code)]

use std::{
    collections::{BTreeMap, BTreeSet},
    error::Error,
    fmt,
};

/// The host-side ABI version reserved for the first plugin contract.
pub const HOST_ABI: ApiVersion = ApiVersion { major: 1, minor: 0 };

/// A version used for host and capability contract negotiation.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct ApiVersion {
    major: u32,
    minor: u32,
}

impl ApiVersion {
    /// Creates a version from its major and minor components.
    #[must_use]
    pub const fn new(major: u32, minor: u32) -> Self {
        Self { major, minor }
    }

    /// Returns the incompatible-change component.
    #[must_use]
    pub const fn major(self) -> u32 {
        self.major
    }

    /// Returns the backwards-compatible extension component.
    #[must_use]
    pub const fn minor(self) -> u32 {
        self.minor
    }
}

/// A namespace of capability contracts within the unified plugin system.
///
/// Domains classify APIs. They do not create independent plugin hosts,
/// registries, lifecycle managers or resource governors.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum CapabilityDomain {
    /// Image, video, audio, demuxing, muxing and related media capabilities.
    Media,
    /// Remote browsing, reading, writing and synchronization capabilities.
    Storage,
}

/// A capability provided by a media plugin.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum MediaCapability {
    /// Decode still image sources into host-owned pixel buffers.
    ImageDecoder,
    /// Encode still images from host-owned pixel buffers.
    ImageEncoder,
    /// Decode timed video frames and their stream metadata.
    VideoDecoder,
    /// Encode timed video frames into a container stream.
    VideoEncoder,
    /// Decode audio samples and stream metadata.
    AudioDecoder,
    /// Encode audio samples into a container stream.
    AudioEncoder,
    /// Demux container streams into elementary media packets.
    Demuxer,
    /// Mux elementary media packets into a container stream.
    Muxer,
}

/// A capability provided by a storage plugin.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum StorageCapability {
    /// Browse remote containers and expose stable item identifiers.
    Browser,
    /// Read bounded byte ranges or streams from a remote item.
    Reader,
    /// Create or replace a remote item through an acknowledged operation.
    Writer,
    /// Synchronize selected local and remote items under an explicit policy.
    Sync,
}

/// A domain-tagged capability managed by the common plugin host.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum PluginCapability {
    /// A media capability.
    Media(MediaCapability),
    /// A storage capability.
    Storage(StorageCapability),
}

impl PluginCapability {
    /// Returns the API domain that defines this capability.
    #[must_use]
    pub const fn domain(self) -> CapabilityDomain {
        match self {
            Self::Media(_) => CapabilityDomain::Media,
            Self::Storage(_) => CapabilityDomain::Storage,
        }
    }
}

/// The execution boundary selected by host policy for a plugin instance.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum ExecutionModel {
    /// The plugin shares the Glint process and its failure boundary.
    InProcess,
    /// The plugin communicates through a host-managed worker process.
    OutOfProcess,
}

/// A permission that a host may grant to a plugin after policy checks.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum PluginPermission {
    /// Read user-selected local files through a host-owned source interface.
    ReadLocalFiles,
    /// Write user-confirmed local files through a host-owned destination interface.
    WriteLocalFiles,
    /// Request mediated access to remote endpoints for an admitted capability.
    Network,
    /// Ask the host to use the operating system credential store without exposing raw credentials.
    CredentialStore,
}

/// A stable identifier for a plugin provider.
#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct PluginId(String);

impl PluginId {
    /// Creates an identifier using lowercase ASCII letters, digits, `-`, `_` or `.`.
    ///
    /// # Errors
    /// Returns [`ManifestError::InvalidId`] when the value is empty or contains
    /// a character outside the identifier grammar.
    pub fn new(value: impl Into<String>) -> Result<Self, ManifestError> {
        let value = value.into();
        let valid = !value.is_empty()
            && value.bytes().all(|byte| {
                byte.is_ascii_lowercase()
                    || byte.is_ascii_digit()
                    || matches!(byte, b'-' | b'_' | b'.')
            })
            && value
                .as_bytes()
                .first()
                .is_some_and(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit());
        if valid {
            Ok(Self(value))
        } else {
            Err(ManifestError::InvalidId)
        }
    }

    /// Returns the stable identifier text.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl AsRef<str> for PluginId {
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}

/// Errors raised while validating plugin metadata.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ManifestError {
    /// The provider ID does not use the supported identifier grammar.
    InvalidId,
    /// The display name is empty.
    EmptyName,
    /// The plugin version is empty.
    EmptyVersion,
    /// The manifest has no capabilities.
    NoCapabilities,
    /// The same capability appears more than once.
    DuplicateCapability,
    /// The entrypoint is empty after trimming.
    EmptyEntrypoint,
    /// A catalog already contains the provider ID.
    DuplicatePluginId,
}

impl fmt::Display for ManifestError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidId => formatter.write_str("invalid plugin ID"),
            Self::EmptyName => formatter.write_str("plugin name is empty"),
            Self::EmptyVersion => formatter.write_str("plugin version is empty"),
            Self::NoCapabilities => formatter.write_str("plugin has no capabilities"),
            Self::DuplicateCapability => formatter.write_str("plugin capability is duplicated"),
            Self::EmptyEntrypoint => formatter.write_str("plugin entrypoint is empty"),
            Self::DuplicatePluginId => formatter.write_str("plugin ID is already registered"),
        }
    }
}

impl Error for ManifestError {}

/// A validated plugin declaration under the shared host contract.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PluginManifest {
    id: PluginId,
    name: String,
    version: String,
    host_abi: ApiVersion,
    capabilities: Vec<PluginCapability>,
    execution: ExecutionModel,
    permissions: Vec<PluginPermission>,
    entrypoint: Option<String>,
}

impl PluginManifest {
    /// Creates a manifest with the current host ABI and no permissions.
    ///
    /// # Errors
    /// Rejects empty names or versions, an empty capability list and duplicate
    /// capabilities.
    pub fn new(
        id: PluginId,
        name: impl Into<String>,
        version: impl Into<String>,
        capabilities: impl IntoIterator<Item = PluginCapability>,
    ) -> Result<Self, ManifestError> {
        let name = name.into();
        if name.trim().is_empty() {
            return Err(ManifestError::EmptyName);
        }
        let version = version.into();
        if version.trim().is_empty() {
            return Err(ManifestError::EmptyVersion);
        }
        let capabilities: Vec<_> = capabilities.into_iter().collect();
        if capabilities.is_empty() {
            return Err(ManifestError::NoCapabilities);
        }
        let mut seen = BTreeSet::new();
        for capability in &capabilities {
            if !seen.insert(*capability) {
                return Err(ManifestError::DuplicateCapability);
            }
        }
        Ok(Self {
            id,
            name,
            version,
            host_abi: HOST_ABI,
            capabilities,
            execution: ExecutionModel::InProcess,
            permissions: Vec::new(),
            entrypoint: None,
        })
    }

    /// Declares an execution preference for later host admission.
    #[must_use]
    pub const fn with_execution_model(mut self, execution: ExecutionModel) -> Self {
        self.execution = execution;
        self
    }

    /// Sets the host ABI requested by this plugin manifest.
    #[must_use]
    pub const fn with_host_abi(mut self, host_abi: ApiVersion) -> Self {
        self.host_abi = host_abi;
        self
    }

    /// Adds a permission declaration to the manifest.
    #[must_use]
    pub fn with_permission(mut self, permission: PluginPermission) -> Self {
        if !self.permissions.contains(&permission) {
            self.permissions.push(permission);
        }
        self
    }

    /// Adds the library or worker entrypoint without loading it.
    ///
    /// # Errors
    /// Returns [`ManifestError::EmptyEntrypoint`] for an empty value.
    pub fn with_entrypoint(mut self, entrypoint: impl Into<String>) -> Result<Self, ManifestError> {
        let entrypoint = entrypoint.into();
        if entrypoint.trim().is_empty() {
            return Err(ManifestError::EmptyEntrypoint);
        }
        self.entrypoint = Some(entrypoint);
        Ok(self)
    }

    /// Returns the stable provider ID.
    #[must_use]
    pub fn id(&self) -> &PluginId {
        &self.id
    }

    /// Returns the display name.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Returns the plugin's declared release version.
    #[must_use]
    pub fn version(&self) -> &str {
        &self.version
    }

    /// Returns the host ABI requested by the plugin.
    #[must_use]
    pub const fn host_abi(&self) -> ApiVersion {
        self.host_abi
    }

    /// Returns the validated capabilities.
    #[must_use]
    pub fn capabilities(&self) -> &[PluginCapability] {
        &self.capabilities
    }

    /// Returns the declared execution preference.
    #[must_use]
    pub const fn execution_model(&self) -> ExecutionModel {
        self.execution
    }

    /// Returns the declared permissions.
    #[must_use]
    pub fn permissions(&self) -> &[PluginPermission] {
        &self.permissions
    }

    /// Returns the optional entrypoint path or worker identifier.
    #[must_use]
    pub fn entrypoint(&self) -> Option<&str> {
        self.entrypoint.as_deref()
    }
}

/// A metadata-only catalog shared by built-in and future installed providers.
///
/// The catalog deliberately does not discover files or load code. Those
/// operations will live in the host and platform layers after the manifest and
/// ABI contracts are reviewed.
#[derive(Default)]
pub struct PluginCatalog {
    manifests: BTreeMap<PluginId, PluginManifest>,
}

impl PluginCatalog {
    /// Registers a validated manifest by stable ID.
    ///
    /// # Errors
    /// Returns [`ManifestError::DuplicatePluginId`] when the ID is already
    /// present.
    pub fn register(&mut self, manifest: PluginManifest) -> Result<(), ManifestError> {
        if self.manifests.contains_key(manifest.id()) {
            return Err(ManifestError::DuplicatePluginId);
        }
        self.manifests.insert(manifest.id.clone(), manifest);
        Ok(())
    }

    /// Returns a manifest by stable ID.
    #[must_use]
    pub fn get(&self, id: &PluginId) -> Option<&PluginManifest> {
        self.manifests.get(id)
    }

    /// Iterates over all registered manifests in stable ID order.
    pub fn iter(&self) -> impl Iterator<Item = &PluginManifest> {
        self.manifests.values()
    }

    /// Iterates over plugins that provide at least one capability in a domain.
    pub fn by_domain(&self, domain: CapabilityDomain) -> impl Iterator<Item = &PluginManifest> {
        self.manifests.values().filter(move |manifest| {
            manifest
                .capabilities()
                .iter()
                .any(|capability| capability.domain() == domain)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn media_id() -> PluginId {
        PluginId::new("org.example.media").expect("test ID follows the grammar")
    }

    #[test]
    fn one_catalog_manages_distinct_media_and_storage_plugin_types() {
        let media = PluginManifest::new(
            media_id(),
            "Example media",
            "0.1.0",
            [
                PluginCapability::Media(MediaCapability::ImageDecoder),
                PluginCapability::Media(MediaCapability::VideoDecoder),
            ],
        )
        .unwrap()
        .with_entrypoint("plugins/example.dll")
        .unwrap();
        let storage = PluginManifest::new(
            PluginId::new("org.example.cloud").unwrap(),
            "Example cloud",
            "0.1.0",
            [PluginCapability::Storage(StorageCapability::Reader)],
        )
        .unwrap()
        .with_execution_model(ExecutionModel::OutOfProcess);
        let mut catalog = PluginCatalog::default();
        catalog.register(media.clone()).unwrap();
        catalog.register(storage).unwrap();
        assert_eq!(catalog.get(media.id()), Some(&media));
        assert_eq!(catalog.by_domain(CapabilityDomain::Media).count(), 1);
        assert_eq!(catalog.by_domain(CapabilityDomain::Storage).count(), 1);
        assert_eq!(
            catalog.register(media).unwrap_err(),
            ManifestError::DuplicatePluginId
        );
    }

    #[test]
    fn rejects_duplicate_capabilities() {
        let id = media_id();
        assert_eq!(
            PluginManifest::new(
                id,
                "Example",
                "0.1.0",
                [
                    PluginCapability::Media(MediaCapability::ImageDecoder),
                    PluginCapability::Media(MediaCapability::ImageDecoder),
                ],
            )
            .unwrap_err(),
            ManifestError::DuplicateCapability
        );
    }

    #[test]
    fn accepts_storage_permissions_without_leaking_media_capabilities() {
        let manifest = PluginManifest::new(
            PluginId::new("org.example.cloud").unwrap(),
            "Example cloud",
            "0.1.0",
            [PluginCapability::Storage(StorageCapability::Reader)],
        )
        .unwrap()
        .with_execution_model(ExecutionModel::OutOfProcess)
        .with_permission(PluginPermission::Network)
        .with_permission(PluginPermission::CredentialStore);
        assert_eq!(manifest.execution_model(), ExecutionModel::OutOfProcess);
        assert_eq!(manifest.permissions().len(), 2);
    }

    #[test]
    fn manifest_can_declare_a_host_abi_for_future_admission_checks() {
        let manifest = PluginManifest::new(
            PluginId::new("org.example.media").unwrap(),
            "Example media",
            "0.1.0",
            [PluginCapability::Media(MediaCapability::ImageDecoder)],
        )
        .unwrap()
        .with_host_abi(ApiVersion::new(2, 3));

        assert_eq!(manifest.host_abi(), ApiVersion::new(2, 3));
        assert_eq!(HOST_ABI, ApiVersion::new(1, 0));
    }
}
