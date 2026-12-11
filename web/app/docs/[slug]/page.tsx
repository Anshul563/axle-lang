import { readFile } from "node:fs/promises";
import { join } from "node:path";
import type { Metadata } from "next";
import { MDXRemote } from "next-mdx-remote/rsc";
import { notFound } from "next/navigation";
import remarkGfm from "remark-gfm";
import { DocsLayout } from "@/components/docs-layout";
import { docPages, getDocPage } from "@/lib/docs";

type DocsArticleProps = {
  params: Promise<{ slug: string }>;
};

export const dynamicParams = false;

export function generateStaticParams() {
  return docPages.map(({ slug }) => ({ slug }));
}

export async function generateMetadata({
  params,
}: DocsArticleProps): Promise<Metadata> {
  const { slug } = await params;
  const page = getDocPage(slug);
  if (!page) {
    return {};
  }
  return {
    title: page.title,
    description: page.description,
  };
}

export default async function DocsArticle({ params }: DocsArticleProps) {
  const { slug } = await params;
  const page = getDocPage(slug);
  if (!page) {
    notFound();
  }

  const sourcePath =
    slug === "language"
      ? join(process.cwd(), "..", "docs", "spec.md")
      : slug === "roadmap"
        ? join(process.cwd(), "..", "docs", "roadmap.md")
      : join(process.cwd(), "content", "docs", `${slug}.md`);
  let source: string;
  try {
    source = await readFile(sourcePath, "utf8");
  } catch (error) {
    throw new Error(`Could not load documentation page "${slug}".`, {
      cause: error,
    });
  }

  if (slug === "language" || slug === "roadmap") {
    source = source.replace(/^# .+\n+/, "");
  }

  return (
    <DocsLayout
      currentSlug={page.slug}
      description={page.description}
      section={page.section}
      title={page.title}
    >
      <MDXRemote
        options={{ mdxOptions: { remarkPlugins: [remarkGfm] } }}
        source={source}
      />
    </DocsLayout>
  );
}
