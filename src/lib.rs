#![forbid(unsafe_code)]
// A Party's Stream is read here, so no count or index taken from it wraps or
// panics; the tests' own made-up input is left to them.
#![cfg_attr(
    not(test),
    warn(clippy::arithmetic_side_effects, clippy::indexing_slicing)
)]

//! The GraphQL schema content contract — a technology of `xmip-core-contract`.
//!
//! Two claims, decided 2026-09-07 (ADR-0042): **well-formedness is a given**
//! and **conformance is a given once a contract is named**.
//!
//! Well-formed here is a *sound document*, the GraphQL specification's
//! grammar: it lexes, every definition is one the language has, every
//! selection set and body closes and is not empty. That holds for an
//! executable document — a request's operations and fragments — and for a
//! schema written in the definition language alike.
//!
//! Conformance is the *schema*: a Location that names this contract with a
//! schema file bound has every operation held to it at the root — the
//! operation's root type exists, and every field it selects there is a field
//! of that type — and every fragment's type condition is a type the schema
//! defines. Holding the selection below the root, field by field through the
//! types, is the next layer here; the root is where a request that was sent
//! to the wrong service, or against the wrong version, shows first.
//!
//! **Built with its `declaration` feature alone** the crate is
//! [`declaration`].

#[cfg(feature = "declaration")]
pub mod declaration;

#[cfg(feature = "default")]
pub mod document;
#[cfg(feature = "default")]
pub mod lexer;
#[cfg(feature = "default")]
mod type_system;

#[cfg(feature = "default")]
use std::collections::BTreeMap;

#[cfg(feature = "default")]
use contract::{
    Contract, ContractDescriptor, ContractError, ContractFactory, ContractId, ValidationIssue,
    ValidationResult,
};
#[cfg(feature = "default")]
use document::{Definition, parse};
#[cfg(feature = "default")]
use stream::BaseStream;
#[cfg(feature = "default")]
use xcore::settings::Settings;

/// What a bound schema knows: its root operation types and the fields of
/// every type, `extend`s merged in.
#[cfg(feature = "default")]
#[derive(Clone, Debug, Default)]
pub struct Schema {
    roots: BTreeMap<String, String>,
    types: BTreeMap<String, Vec<String>>,
}

#[cfg(feature = "default")]
impl Schema {
    /// Read `text` as a schema in the definition language.
    ///
    /// # Errors
    /// Not a sound document, or one with no type in it.
    pub fn parse(text: &str) -> Result<Self, ContractError> {
        let definitions = parse(text)?;
        let mut schema = Self::default();
        for (operation, root) in [
            ("query", "Query"),
            ("mutation", "Mutation"),
            ("subscription", "Subscription"),
        ] {
            schema.roots.insert(operation.to_string(), root.to_string());
        }
        for definition in definitions {
            match definition {
                Definition::Schema { roots } => schema.roots.extend(
                    roots
                        .into_iter()
                        .map(|(operation, root)| (operation.to_string(), root.to_string())),
                ),
                Definition::Type { name, fields, .. } => {
                    schema
                        .types
                        .entry(name.to_string())
                        .or_default()
                        .extend(fields.into_iter().map(str::to_string));
                }
                _ => {}
            }
        }
        if schema.types.is_empty() {
            return Err(ContractError::new("a schema that defines no type"));
        }
        Ok(schema)
    }

    /// Why `document`'s definitions do not fit this schema at the root. An
    /// operation's label is spelled only when it has an issue.
    fn issues(&self, definitions: &[Definition<'_>]) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        for (ordinal, definition) in (1usize..).zip(definitions) {
            match definition {
                Definition::Operation { kind, name, fields } => {
                    let root = self.roots.get(*kind).map_or("", String::as_str);
                    let label = || name.map_or_else(|| format!("{kind} {ordinal}"), str::to_string);
                    let Some(known) = self.types.get(root) else {
                        issues.push(issue(
                            format!("the schema has no {kind} root type"),
                            label(),
                        ));
                        continue;
                    };
                    for field in fields {
                        if !known.iter().any(|known| known == field) && !field.starts_with("__") {
                            issues.push(issue(format!("{root} has no field {field}"), label()));
                        }
                    }
                }
                Definition::Fragment { name, on } if !self.types.contains_key(*on) => {
                    issues.push(issue(
                        format!("the schema has no type {on}"),
                        format!("fragment {name}"),
                    ));
                }
                _ => {}
            }
        }
        issues
    }
}

#[cfg(feature = "default")]
fn issue(message: String, path: String) -> ValidationIssue {
    ValidationIssue::at("schema", message, path)
}

/// The GraphQL contract, bare or bound to a schema.
#[cfg(feature = "default")]
#[derive(Debug)]
pub struct GraphqlSchema {
    descriptor: ContractDescriptor,
    schema: Option<Schema>,
}

#[cfg(feature = "default")]
impl GraphqlSchema {
    /// A sound document, of any shape.
    #[must_use]
    pub fn new() -> Self {
        Self {
            descriptor: descriptor("graphql-schema".to_string()),
            schema: None,
        }
    }

    /// A sound document held to `schema` at the root.
    #[must_use]
    pub fn against(schema: Schema, name: &str) -> Self {
        Self {
            descriptor: descriptor(format!("graphql-schema:{name}")),
            schema: Some(schema),
        }
    }

    /// Whether a schema is bound.
    #[must_use]
    pub fn is_bound(&self) -> bool {
        self.schema.is_some()
    }
}

#[cfg(feature = "default")]
impl Default for GraphqlSchema {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(feature = "default")]
fn descriptor(id: String) -> ContractDescriptor {
    ContractDescriptor {
        id: ContractId(id),
        version: "1".to_string(),
        representation: codec::mime::GRAPHQL.to_string(),
    }
}

#[cfg(feature = "default")]
const OPENERS: [&str; 12] = [
    "query",
    "mutation",
    "subscription",
    "fragment",
    "schema",
    "type",
    "interface",
    "input",
    "enum",
    "union",
    "scalar",
    "directive",
];

#[cfg(feature = "default")]
impl Contract for GraphqlSchema {
    fn descriptor(&self) -> &ContractDescriptor {
        &self.descriptor
    }

    fn identify(&self, stream: &BaseStream) -> Result<bool, ContractError> {
        if stream
            .media_type()
            .map(contract::media::essence)
            .is_some_and(|essence| essence.eq_ignore_ascii_case(codec::mime::GRAPHQL))
        {
            return Ok(true);
        }
        let Ok(text) = contract::text(stream)? else {
            return Ok(false);
        };
        let head = text.trim_start();
        Ok(head.starts_with('{')
            || head.starts_with("\"\"\"")
            || OPENERS.iter().any(|opener| {
                head.strip_prefix(opener)
                    .is_some_and(|rest| rest.starts_with(|c: char| !c.is_alphanumeric()))
            }))
    }

    fn validate(&self, stream: &BaseStream) -> Result<ValidationResult, ContractError> {
        let malformed =
            |message: String| ValidationResult::of(vec![ValidationIssue::malformed(message)]);
        let text = match contract::text(stream)? {
            Ok(text) => text,
            Err(error) => return Ok(malformed(format!("not text: {error}"))),
        };
        let definitions = match parse(text) {
            Ok(definitions) => definitions,
            Err(error) => return Ok(malformed(error.message)),
        };
        let issues = self
            .schema
            .as_ref()
            .map_or_default(|schema| schema.issues(&definitions));
        Ok(ValidationResult::of(issues))
    }
}

/// Loads the contract a Location names: an empty reference is the bare
/// contract, anything else the path of a schema file in the definition
/// language.
#[cfg(feature = "default")]
#[derive(Debug)]
pub struct GraphqlSchemaFactory;

#[cfg(feature = "default")]
impl ContractFactory for GraphqlSchemaFactory {
    fn technology(&self) -> &'static str {
        declaration::NAME
    }

    fn settings(&self) -> &'static Settings {
        declaration::SETTINGS
    }

    fn load(&self, reference: &str) -> Result<Box<dyn Contract>, ContractError> {
        let reference = reference.trim();
        if reference.is_empty() {
            return Ok(Box::new(GraphqlSchema::new()));
        }
        let text = std::fs::read_to_string(reference).map_err(|error| {
            ContractError::new(format!("cannot read schema {reference}: {error}"))
        })?;
        Ok(Box::new(GraphqlSchema::against(
            Schema::parse(&text)?,
            reference,
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use contract::fixture::stream_as as stream;
    use stream::XmipStream;
    use xcore::XmipStreamId;

    const SCHEMA: &str = r"
        type Query { order(id: ID!): Order orders: [Order!]! }
        type Order { id: ID! lines: [Line!]! }
        type Line { sku: String! }
        extend type Query { me: Node }
        interface Node { id: ID! }
    ";

    #[test]
    fn a_sound_document_holds_bare_and_against_its_schema() {
        let bare = GraphqlSchema::new();
        let request = "query Q { orders { id lines { sku } } me { id } __typename }";
        let looked = "text should be looked at";
        let judged = "text should be judged";
        assert!(bare.identify(&stream(request, None)).expect(looked));
        assert!(
            bare.identify(&stream("x", Some("application/graphql; charset=utf-8")))
                .expect(looked)
        );
        assert!(!bare.identify(&stream("SELECT 1", None)).expect(looked));
        assert!(!bare.identify(&stream("typed", None)).expect(looked));
        assert!(bare.validate(&stream(request, None)).expect(judged).valid);
        assert!(bare.validate(&stream(SCHEMA, None)).expect(judged).valid);
        let bound = GraphqlSchema::against(
            Schema::parse(SCHEMA).expect("the schema should parse"),
            "orders",
        );
        assert!(bound.is_bound());
        assert_eq!(bound.descriptor().id.0, "graphql-schema:orders");
        assert!(bound.validate(&stream(request, None)).expect(judged).valid);
        let with_fragment = "fragment F on Order { id } { orders { ...F } }";
        assert!(
            bound
                .validate(&stream(with_fragment, None))
                .expect(judged)
                .valid
        );
    }

    #[test]
    fn a_request_that_does_not_fit_the_schema_is_named_at_the_root() {
        let judged = "text should be judged";
        let bound = GraphqlSchema::against(
            Schema::parse(SCHEMA).expect("the schema should parse"),
            "orders",
        );
        let result = bound
            .validate(&stream("query Q { orders { id } customers { id } }", None))
            .expect(judged);
        assert!(!result.valid);
        assert_eq!(result.issues[0].code, "schema");
        assert_eq!(result.issues[0].message, "Query has no field customers");
        assert_eq!(result.issues[0].path.as_deref(), Some("Q"));
        let result = bound
            .validate(&stream("mutation { placeOrder { id } }", None))
            .expect(judged);
        assert_eq!(
            result.issues[0].message,
            "the schema has no mutation root type"
        );
        assert_eq!(result.issues[0].path.as_deref(), Some("mutation 1"));
        let result = bound
            .validate(&stream(
                "fragment F on Customer { id } { orders { ...F } }",
                None,
            ))
            .expect(judged);
        assert_eq!(result.issues[0].message, "the schema has no type Customer");
        let renamed = "schema { query: Root } type Root { ping: String }";
        let bound = GraphqlSchema::against(
            Schema::parse(renamed).expect("the renamed schema should parse"),
            "r",
        );
        assert!(
            bound
                .validate(&stream("{ ping }", None))
                .expect(judged)
                .valid
        );
    }

    #[test]
    fn what_is_unsound_does_not_hold_and_the_factory_reads_a_file() {
        let judged = "text should be judged";
        let result = GraphqlSchema::new()
            .validate(&stream("query { }", None))
            .expect(judged);
        assert!(!result.valid);
        assert_eq!(result.issues[0].code, "malformed");
        assert!(result.issues[0].message.starts_with("line 1:"));
        let binary = XmipStream::new(XmipStreamId::new(1), vec![0xff], None);
        assert!(
            !GraphqlSchema::new()
                .validate(&binary)
                .expect("bytes that are not text should be judged")
                .valid
        );
        assert!(Schema::parse("query { a }").is_err(), "no types");
        let dir = file::temporary::Folder::new("graphql-schema");
        let path = dir.join("orders.graphql");
        std::fs::write(&path, SCHEMA).expect("the schema file should be written");
        let loaded = GraphqlSchemaFactory
            .load(path.to_str().expect("the temporary path should be UTF-8"))
            .expect("a schema file should load");
        assert!(loaded.descriptor().id.0.ends_with("orders.graphql"));
        assert!(GraphqlSchemaFactory.load("/no/such/file.graphql").is_err());
        assert!(
            !GraphqlSchemaFactory
                .load("")
                .expect("an empty reference should load the bare contract")
                .descriptor()
                .id
                .0
                .contains(':')
        );
    }

    #[test]
    fn graphql_schema_declares_its_settings_and_reads_through_them() {
        use declaration::SETTINGS;
        use xcore::settings::{Applies, given};
        SETTINGS.assert_sound();
        assert!(
            GraphqlSchemaFactory.open(Applies::Both, &[]).is_ok(),
            "bare"
        );
        let unread = GraphqlSchemaFactory
            .open(
                Applies::Receive,
                &[given("reference", "/no/such/orders.graphql")],
            )
            .err()
            .expect("an unread file should be refused");
        assert!(
            unread.message.contains("/no/such/orders.graphql"),
            "{}",
            unread.message
        );
        let refused = GraphqlSchemaFactory
            .open(Applies::Send, &[given("unheard_of", "x")])
            .err()
            .expect("an unknown setting should be refused");
        assert!(
            refused.message.contains("unheard_of"),
            "{}",
            refused.message
        );
    }
}
