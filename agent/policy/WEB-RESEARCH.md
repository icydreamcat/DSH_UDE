# Web research protocol

Use this for subagents that research styles, techniques or references. The point
is to read the page, not to build a local mirror of the web.

## 1. Read directly first

Call `web_fetch` on the exact article URL. If it returns readable text:

1. extract only the claims needed for the task;
2. keep the URL and page title;
3. write the result directly to the requested JSON/report;
4. **do not save the full page to disk** unless the task explicitly needs a
   durable local copy.

`web_fetch` already returns the article body. Downloading it with shell/curl and
then re-reading the file adds a failure point without adding evidence.

## 2. When direct fetch fails

A transport-level failure (`fetch failed`, DNS, TLS, connection reset) is not a
page-level 404 and is not evidence. Do not retry the same URL more than once.

1. Try **one** alternative URL for the same claim: a different official page,
   museum collection page, institutional guide, or publisher page.
2. If that also fails, mark the claim `unverified` and finish.
3. Do not loop through search results or generic shells.

## 3. Reject generic pages

A page is only evidence if its title and content match the topic. Reject:

- search-result pages;
- site home pages;
- cookie/consent or bot-block shells;
- a generic "Eye on Design" shell that does not contain the article;
- a museum landing page when the claim needs the specific object/essay.

If the title does not match, it is not a source.

## 4. Cross-check

Every non-trivial claim needs at least **two independent sources**, or one
strong primary source plus a clear `unverified` note. Record:

```json
{"claim": "...", "evidence": ["url1", "url2"], "confidence": "high|medium|low"}
```

Do not treat a free LLM answer as a source. It may be used to generate a
candidate list only; every claim must be grounded in a fetched page.

## 5. Output shape

Write the final JSON/report directly. Do not leave partial `_pages/` dumps as the
deliverable. Each item should carry:

- exact source URLs and titles;
- verified/unverified claims;
- conflicts between sources;
- a short note on what could not be checked.

## 6. Fallback: local cache

Use a local file only when:

- the source is a PDF or very long document that needs repeated querying;
- the page was already fetched by a trusted process and the task is offline;
- reproducibility requires a snapshot.

If a local cache is used, keep it under the task cache directory and say so in
the report. It is a fallback, not the default workflow.
