# Language documentation

`spec.md` is the source of truth for Axle syntax and behavior, and
`roadmap.md` is the source of truth for project status. The web
documentation lives in `web/content/docs/`, with its navigation and page
metadata in `web/lib/docs.ts`. The `/docs/language` and `/docs/roadmap` pages
render their respective source files directly so those details do not drift
between copies.

Add a guide by creating a Markdown file in `web/content/docs/`, registering its
slug, title, section, and summary in `web/lib/docs.ts`, and linking it from the
relevant guides. The docs route statically renders every registered page.
Keep examples and version/platform claims aligned with the compiler and
runtime implementation.

AI-readable entry points are generated from the same registry:
`/llms.txt` lists the guides, `/llms-full.txt` combines their Markdown, and
`/api/docs/<slug>` serves an individual page as `text/markdown`. The site also
publishes `/robots.txt` and `/sitemap.xml` for crawler discovery.
The canonical deployment origin is configured in `web/lib/site.ts`.
