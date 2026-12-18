import { docGroups } from "@/lib/docs";
import { SITE_URL } from "@/lib/site";

export function GET() {
  const origin = SITE_URL;
  const pages = docGroups
    .map(
      (group) =>
        `## ${group.title}\n\n${group.pages
          .map(
            (page) =>
              `- [${page.title}](${origin}/docs/${page.slug}): ${page.description} (Markdown: ${origin}/api/docs/${page.slug})`,
          )
          .join("\n")}`,
    )
    .join("\n\n");
  const content = `# Axle

> Axle is an early-stage compiled language for backend services. The current v0.1.0 release targets Linux x86_64.

Use the documentation index to find a guide, or read the complete source in
[/llms-full.txt](${origin}/llms-full.txt). Each guide is also available as
Markdown from its guide link below.

## Documentation

- [Download Axle](${origin}/download): Detect your platform and download the Linux installer.
- [Documentation home](${origin}/docs): Browse all Axle guides.
- [Install Axle](${origin}/docs/installation): Install the compiler and native build tools.
- [Language reference](${origin}/docs/language): Syntax and behavior, sourced from the language specification.
- [Project status](${origin}/docs/roadmap): Implemented features and current limitations.

${pages}
`;

  return new Response(content, {
    headers: {
      "Cache-Control": "public, max-age=3600, stale-while-revalidate=86400",
      "Content-Type": "text/plain; charset=utf-8",
      "X-Content-Type-Options": "nosniff",
    },
  });
}
