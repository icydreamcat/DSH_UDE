# Asset intake

## Broad types

```text
image vector icon video audio font 3d material texture lut template document other
```

Do not reject an unknown type; index it as `other` and mark preview unavailable.

## Procedure

1. Detect type/MIME and dimensions/duration where cheap.
2. Record source, license, hash; unknown license = warning.
3. Prefer indexing over copying; large files stay in place.
4. Deduplicate by hash; report duplicates instead of silently replacing.
5. Classify for the panel view (icon/material/sfx/user import) without losing the
   canonical type.
6. Run missing/unreadable checks before using in a deliverable.

## Hard boundary

The registry enforces metadata and missing-file checks. The skill may choose an
asset; it may not invent a license or skip provenance.

## Anti-patterns

- copying a 1 GB pack into the project
- treating an unknown license as public
- using a missing asset because the preview looked fine
