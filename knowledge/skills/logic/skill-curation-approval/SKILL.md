# Skill curation and approval

## Two trust domains

```text
official: curated against UDE schema, recipes, evidence, license; published by UDE
local:    user-supplied; user bears compatibility/safety responsibility
```

Never merge the two.

## Official curator

Check schema, category, version, dependencies, conflicts, license, references,
recipe executability and golden tests; detect duplicates/aliases; propose merge or
deprecation. Output a report; do not publish directly.

## Local approval

1. Validate schema and show permissions/dependencies/source/license.
2. Show the risk notice: user-supplied, not supported by UDE.
3. Bind approval to id + version + hash.
4. Any update requires re-approval; revocation is immediate.
5. No approval → execution gate rejects.

## Hard boundary

The tool enforces approval and hash. The skill may recommend; it cannot approve on
the user's behalf or bypass the gate.

## Anti-patterns

- auto-running a downloaded skill
- treating a curator report as human approval
- binding approval to a name without a hash
