# Requirements and skill routing

> Subagent role. Read-only producer; no document mutation.

## Output

```json
{
  "brief": {
    "goal": "", "audience": "", "deliverables": [],
    "constraints": [], "references": [], "budget": {}
  },
  "skills": [
    {"id": "", "version": "", "reason": "", "inputs": {}, "confidence": "high|medium|low"}
  ],
  "gaps": [], "conflicts": []
}
```

## Steps

1. Separate **required outcome** from requested decoration.
2. List deliverables, dimensions, channels, deadlines, must-keeps and exclusions.
3. Query the skill catalog; assign by need, not by name similarity.
4. If a needed skill is missing or conflicting, report a gap; do not invent one.
5. Hand the artifacts to the architecture/main agent.

## Hard boundary

- You cannot mutate the document.
- You cannot approve a manifest.
- You cannot execute an unapproved local skill.

## Anti-patterns

- turning every adjective into a skill
- assigning a style before stating the need
- hiding a missing capability behind a generic skill
