import Link from "next/link";
import { DocsLayout } from "@/components/docs-layout";
import { docGroups } from "@/lib/docs";

export const metadata = {
  title: "Documentation",
  description: "Guides and reference documentation for Axle 0.1.0.",
  alternates: {
    canonical: "/docs",
  },
};

export default function DocsPage() {
  return (
    <DocsLayout
      currentSlug="overview"
      description="Start building with Axle, learn the language, and explore the runtime and compiler tools."
      section="START HERE"
      title="Documentation"
    >
      <p className="docs-lead">
        Axle is an early-stage compiled language for backend services. These
        guides describe the Linux 0.1.0 compiler, its current capabilities, and
        which parts of the design are still evolving.
      </p>
      <div className="docs-callout">
        <strong>Prototype notice</strong>
        <p>
          The current prebuilt compiler targets Linux x86_64. Some backend and
          runtime features are experimental; each guide calls out important
          limitations.
        </p>
      </div>
      <div className="docs-index">
        {docGroups.map((group) => (
          <section className="docs-index-group" key={group.title}>
            <p className="sidebar-label">{group.title}</p>
            <div className="docs-index-cards">
              {group.pages.map((page, index) => (
                <Link
                  className="docs-index-card"
                  href={`/docs/${page.slug}`}
                  key={page.slug}
                >
                  <span className="docs-index-number">
                    {String(index + 1).padStart(2, "0")}
                  </span>
                  <strong>{page.title}</strong>
                  <span>{page.description}</span>
                  <span aria-hidden="true" className="docs-index-arrow">→</span>
                </Link>
              ))}
            </div>
          </section>
        ))}
      </div>
    </DocsLayout>
  );
}
