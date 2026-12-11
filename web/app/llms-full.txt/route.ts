import { docPages } from "@/lib/docs";
import { readDocSource } from "@/lib/docs-content";
import { SITE_URL } from "@/lib/site";

export async function GET() {
  const origin = SITE_URL;
  const articles = await Promise.all(
    docPages.map(async (page) => {
      const source = await readDocSource(page.slug);
      return `# ${page.title}

${page.description}

Source: ${origin}/api/docs/${page.slug}

${source}
`;
    }),
  );
  const content = `# Axle documentation — full text

Axle v0.1.0 is an early-stage compiler release for Linux x86_64. This file
contains the documentation pages below as Markdown. Feature descriptions are
specific to this version and may change.

${articles.join("\n---\n\n")}
`;

  return new Response(content, {
    headers: {
      "Cache-Control": "public, max-age=3600, stale-while-revalidate=86400",
      "Content-Type": "text/plain; charset=utf-8",
      "X-Content-Type-Options": "nosniff",
    },
  });
}
