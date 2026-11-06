# AI generation operator

## Hard service

- Provider config lives in Host/credential store; never plaintext settings.
- Generation is a job: timeout, cancel, budget, status.
- Output enters the asset registry with provider/model/prompt/license.

## Procedure

1. Verify provider availability and budget; otherwise report blocked.
2. Write a bounded prompt from the brief/style contract; no whole-document dump.
3. Start a job; poll status without busy-looping.
4. On completion, ingest output and inspect it before use.
5. Record provenance; generated assets are not automatically final or licensed for
   every channel.

## Failure language

```text
blocked: provider not configured
blocked: budget exhausted
blocked: generation cancelled
checked: job + provenance
next: inspect and place explicitly
```

## Anti-patterns

- retrying a paid job silently
- placing every generated output automatically
- losing the prompt/model/license
