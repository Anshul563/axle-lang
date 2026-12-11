import type { Metadata } from "next";
import { MDXRemote } from "next-mdx-remote/rsc";
import { notFound } from "next/navigation";
import remarkGfm from "remark-gfm";
import { DocsLayout } from "@/components/docs-layout";
import { readDocSource } from "@/lib/docs-content";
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
    alternates: {
      canonical: `/docs/${slug}`,
      types: {
        "text/markdown": `/api/docs/${slug}`,
      },
    },
  };
}

export default async function DocsArticle({ params }: DocsArticleProps) {
  const { slug } = await params;
  const page = getDocPage(slug);
  if (!page) {
    notFound();
  }

  let source = await readDocSource(slug);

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
