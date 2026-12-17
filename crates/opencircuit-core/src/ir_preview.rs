//! Read-only connectivity projection used to test the proposed Design IR boundary.
//! This is not a project file format, an executable model, or a fabrication receipt.

use crate::model::Circuit;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;
use thiserror::Error;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(transparent)]
pub struct PartId(String);

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(transparent)]
pub struct TerminalId(String);

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(transparent)]
pub struct NetId(String);

#[derive(Debug, Serialize)]
pub struct ConnectivityReview {
    pub schema: &'static str,
    pub source: LegacySource,
    pub parts: Vec<Part>,
    pub nets: Vec<ElectricalNet>,
    pub excluded: [ProjectionExclusion; 4],
}

#[derive(Debug, Serialize)]
pub struct LegacySource {
    pub format: &'static str,
    pub circuit_id: String,
    /// Decimal text so JavaScript readers preserve every bit of a legacy u64.
    pub revision: String,
}

#[derive(Debug, Serialize)]
pub struct Part {
    pub id: PartId,
    pub designator: String,
    pub terminals: Vec<Terminal>,
}

#[derive(Debug, Serialize)]
pub struct Terminal {
    pub id: TerminalId,
    pub name: String,
}

#[derive(Debug, Serialize)]
pub struct ElectricalNet {
    pub id: NetId,
    pub name: String,
    pub domain: SignalDomain,
    pub terminals: Vec<TerminalId>,
    /// Original annotations, not resolved electrical reference or supply semantics.
    pub legacy_ground_hint: bool,
    pub legacy_power_hint: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SignalDomain {
    UnclassifiedElectrical,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ProjectionExclusion {
    GeometryAndLibraryBindings,
    ElectricalBehaviorAndDomainInference,
    HierarchyAndConstraints,
    PresentationMetadata,
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum ProjectionError {
    #[error("empty {0} identity in legacy circuit")]
    EmptyIdentity(&'static str),
    #[error("duplicate component designator {0:?}")]
    DuplicatePart(String),
    #[error("duplicate or ambiguous pin {pin:?} on component {part:?}")]
    AmbiguousPin { part: String, pin: String },
    #[error("ambiguous legacy endpoint {0:?}")]
    AmbiguousEndpoint(String),
    #[error("duplicate legacy net {0:?}")]
    DuplicateNet(String),
    #[error("unknown endpoint {endpoint:?} in net {net:?}")]
    UnknownEndpoint { net: String, endpoint: String },
    #[error("endpoint {0:?} appears more than once in the legacy net table")]
    DuplicateConnection(String),
    #[error("pin {endpoint:?} says net {pin_net:?} but the net table says {table_net:?}")]
    ConnectivityConflict {
        endpoint: String,
        pin_net: String,
        table_net: String,
    },
    #[error("pin {endpoint:?} claims net {net:?} but is absent from the net table")]
    MissingConnection { net: String, endpoint: String },
}

/// Build a canonical preview of one legacy snapshot. Input objects and execution APIs
/// remain unchanged. Imported identities are deterministic for the same source circuit ID,
/// designator/pin/net names, but not across a legacy rename. Never rederive stored IR IDs.
pub fn project_legacy_connectivity(
    source: &Circuit,
) -> Result<ConnectivityReview, ProjectionError> {
    if source.id.trim().is_empty() {
        return Err(ProjectionError::EmptyIdentity("circuit"));
    }
    let mut parts = BTreeMap::new();
    let mut pins_by_legacy_endpoint = BTreeMap::new();

    for component in &source.components {
        if component.id.trim().is_empty() {
            return Err(ProjectionError::EmptyIdentity("component"));
        }
        if parts.contains_key(&component.id) {
            return Err(ProjectionError::DuplicatePart(component.id.clone()));
        }
        let mut terminals = Vec::new();
        let mut names = BTreeSet::new();

        for pin in &component.pins {
            if pin.name.trim().is_empty() {
                return Err(ProjectionError::EmptyIdentity("pin"));
            }
            // Legacy pin lookups are ASCII case-insensitive. Do not choose between aliases.
            if !names.insert(pin.name.to_ascii_lowercase()) {
                return Err(ProjectionError::AmbiguousPin {
                    part: component.id.clone(),
                    pin: pin.name.clone(),
                });
            }
            let endpoint = format!("{}.{}", component.id, pin.name);
            let id = TerminalId(legacy_id(
                "terminal",
                &[&source.id, &component.id, &pin.name],
            ));
            if pins_by_legacy_endpoint
                .insert(endpoint.clone(), (id.clone(), pin.net_name.as_str()))
                .is_some()
            {
                return Err(ProjectionError::AmbiguousEndpoint(endpoint));
            }
            terminals.push(Terminal {
                id,
                name: pin.name.clone(),
            });
        }
        terminals.sort_unstable_by(|a, b| a.id.cmp(&b.id));
        parts.insert(
            component.id.clone(),
            Part {
                id: PartId(legacy_id("part", &[&source.id, &component.id])),
                designator: component.id.clone(),
                terminals,
            },
        );
    }

    let mut nets = BTreeMap::new();
    let mut connected = BTreeSet::new();
    for net in &source.nets {
        if net.name.trim().is_empty() {
            return Err(ProjectionError::EmptyIdentity("net"));
        }
        if nets.contains_key(&net.name) {
            return Err(ProjectionError::DuplicateNet(net.name.clone()));
        }
        let mut terminals = Vec::new();
        for endpoint in &net.connections {
            let (id, pin_net) = pins_by_legacy_endpoint.get(endpoint).ok_or_else(|| {
                ProjectionError::UnknownEndpoint {
                    net: net.name.clone(),
                    endpoint: endpoint.clone(),
                }
            })?;
            if !connected.insert(endpoint.as_str()) {
                return Err(ProjectionError::DuplicateConnection(endpoint.clone()));
            }
            if *pin_net != net.name {
                return Err(ProjectionError::ConnectivityConflict {
                    endpoint: endpoint.clone(),
                    pin_net: (*pin_net).into(),
                    table_net: net.name.clone(),
                });
            }
            terminals.push(id.clone());
        }
        terminals.sort_unstable();
        nets.insert(
            net.name.clone(),
            ElectricalNet {
                id: NetId(legacy_id("net", &[&source.id, &net.name])),
                name: net.name.clone(),
                domain: SignalDomain::UnclassifiedElectrical,
                terminals,
                legacy_ground_hint: net.is_ground,
                legacy_power_hint: net.is_power_rail,
            },
        );
    }
    for (endpoint, (_, net)) in pins_by_legacy_endpoint {
        if !net.is_empty() && !connected.contains(endpoint.as_str()) {
            return Err(ProjectionError::MissingConnection {
                net: net.into(),
                endpoint,
            });
        }
    }

    Ok(ConnectivityReview {
        schema: "opencircuit.connectivity-review/0.1",
        source: LegacySource {
            format: "legacy-core-circuit",
            circuit_id: source.id.clone(),
            revision: source.revision.to_string(),
        },
        parts: parts.into_values().collect(),
        nets: nets.into_values().collect(),
        excluded: [
            ProjectionExclusion::GeometryAndLibraryBindings,
            ProjectionExclusion::ElectricalBehaviorAndDomainInference,
            ProjectionExclusion::HierarchyAndConstraints,
            ProjectionExclusion::PresentationMetadata,
        ],
    })
}

// Use a delimiter outside the encoding alphabet rather than joining legacy names.
// This separates Unicode byte sequences, reserved glyphs, and different scoped tuples.
fn legacy_id(kind: &str, keys: &[&str]) -> String {
    let mut id = format!("legacy:{kind}");
    for key in keys {
        id.push(':');
        for byte in key.as_bytes() {
            write!(&mut id, "{byte:02x}").expect("writing a String cannot fail");
        }
    }
    id
}
