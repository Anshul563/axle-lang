import Link from "next/link";
import type { ReactNode } from "react";
import { DocsSidebar } from "@/components/docs-sidebar";
import { docPages } from "@/lib/docs";

type DocsLayoutProps = {
  children: ReactNode;
  currentSlug: string;
  description: string;
  section: string;
  title: string;
};

export function DocsLayout({
  children,
  currentSlug,
  description,
  section,
  title,
}: DocsLayoutProps) {
  const currentIndex = docPages.findIndex((page) => page.slug === currentSlug);
  const previous = currentIndex > 0 ? docPages[currentIndex - 1] : undefined;
  const next =
    currentIndex >= 0 && currentIndex < docPages.length - 1
      ? docPages[currentIndex + 1]
      : undefined;

  return (
    <main className="docs-page">
      <div className="docs-intro">
        <p className="section-kicker">DOCUMENTATION / {section}</p>
        <h1>{title}</h1>
        <p>{description}</p>
      </div>
      <div className="docs-layout">
        <DocsSidebar />
        <article className="docs-content min-w-0">
          <p className="docs-breadcrumb">
            <Link href="/docs">Documentation</Link>
            <span aria-hidden="true">/</span>
            <span>{title}</span>
          </p>
          {children}
          {currentIndex >= 0 && (
            <nav aria-label="Article navigation" className="docs-pagination">
              {previous ? (
                <Link href={`/docs/${previous.slug}`}>
                  <span>← PREVIOUS</span>
                  <strong>{previous.title}</strong>
                </Link>
              ) : (
                <span />
              )}
              {next && (
                <Link className="docs-pagination-next" href={`/docs/${next.slug}`}>
                  <span>NEXT →</span>
                  <strong>{next.title}</strong>
                </Link>
              )}
            </nav>
          )}
        </article>
      </div>
    </main>
  );
}
