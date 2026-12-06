# xmip-core-contract-graphql-schema

GraphQL schema content contract: a sound document always, held at the root to a bound schema when a Location names one. A technology of [xmip-core-contract](https://github.com/xmip-io/xmip-core-contract).

Well-formed is the GraphQL specification's grammar, for an executable
document and for a schema in the definition language alike. Bound to a
schema, every operation's root type exists and every field it selects there
is that type's, and every fragment's type condition is a type the schema
defines; a selection below the root is not held yet.

A document is read through `xmip-core-library-codec`'s character reader.
Names are ASCII (American Standard Code for Information Interchange) and white space is what the specification names, so any
other character outside a string is refused with its line.

## The declaration

`src/declaration.rs`: `SETTINGS`, `reference`, the path of the schema
documents are held to, and `NAME`, `graphql-schema`, the word a Validate
step's `format` names it by ([Adding a
contract](../doc/adding-a-contract.md#the-declaration)).

## Verification

The included workflow is manual-only and calls the versioned shared workflow at
`xmip-io/.github@v1`.
