# Skill governance and local approval

> Status: design. Official curation and user-local skills are separate trust domains.

## 0. First slice

```text
skill_approval approve/revoke/check
engine_apply.skill gate
cache/skill-approvals.json
ude://skill-approvals
```

Approval is bound to id + version + hash; changing the hash re-opens the gate.
The panel UI is still pending; the file/API is authoritative for now.

## 1. Two domains

```text
official catalog
  curated by a skill-curator subagent that knows the UDE spec
  validated, deduped, versioned, licensed, recipe-tested
  shipped/published by UDE

user-local
  imported by a user
  user bears compatibility/safety responsibility
  UDE provides schema/approval UI, not a guarantee
```

Never merge the two into one trust level.

## 2. Official curator

The `skill-curator` subagent:

```text
reads skill-schema + catalog + recipes
validates metadata/dependencies/version/license
detects duplicates/aliases
checks executable recipe + golden test presence
proposes merge/split/deprecate
outputs a curator report, never publishes directly
```

Human/maintainer approval is still required for the official catalog.

## 3. User-local approval

```text
import → schema check → permission/risk summary → user approval → local enable
```

- Approval binds `skill id + version + hash`.
- Any update requires re-approval.
- Unapproved skills cannot be auto-executed by agents.
- Show permissions (filesystem/network/process), dependencies, source, license.
- User can revoke at any time.
- Local skills are never uploaded/published automatically.

## 4. Risk notice

The approval UI must state:

```text
This is a user-supplied skill, not reviewed or supported by UDE.
The user accepts the risk of running it.
```

This is a product/legal boundary, not a hidden tooltip.

## 5. Runtime gate

```text
skill compiler/search/read
  → approval check
  → sandbox/limits (if applicable)
  → execute
```

No approval record → no execution. Panel and MCP use the same gate.

## 6. Audit

```text
who approved, when, skill version/hash
what ran, project, revision, result
revocation history
```

## 7. Acceptance

```text
official and local skills visually distinct
local skill cannot run before approval
hash/version change forces re-approval
revoke takes effect immediately
curator report exists for official changes
```
